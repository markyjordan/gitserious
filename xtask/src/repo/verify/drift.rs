//! Generated-file drift checks (`brand`, `completions`, `man`, and `drift`).

use std::path::Path;

use clap_complete::Shell;

use crate::kit::cmd::Cmd;
use crate::kit::completions::{self, Parsed};
use crate::kit::generated;
use crate::kit::man::{self, Lint};

use crate::repo::build;
use crate::repo::policy::Os;

/// Checks every file the repository generates: the committed brand assets match the
/// wordmark, outside Windows the completions parse, and on Linux the man pages lint clean.
pub(super) fn run(runner: &dyn Cmd, root: &Path, os: Os, ci: bool) -> Result<(), String> {
    println!("{}", brand(root)?);
    // The scripts are the same everywhere, and on Windows `bash` can resolve to WSL's
    // launcher, which cannot read a Windows path.
    if os == Os::Windows {
        println!("Skipping the completions parse; it runs on the Unix legs.");
    } else {
        println!("{}", completions(runner, ci)?);
    }
    if os.checks_dead_code_and_man() {
        println!("{}", man(runner, ci)?);
    } else {
        println!("Skipping the man-page lint; it runs on the Linux leg.");
    }
    Ok(())
}

/// Checks that the brand assets under `root` match the TUI Home wordmark.
pub(super) fn brand(root: &Path) -> Result<String, String> {
    let assets = build::brand::assets(root)?;
    let stale = generated::stale(&assets);
    if stale.is_empty() {
        return Ok(format!(
            "The brand assets match the wordmark in {}.",
            build::brand::SOURCE
        ));
    }
    Err(stale
        .iter()
        .map(|path| {
            let shown: Vec<_> = path
                .strip_prefix(root)
                .unwrap_or(path)
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            format!("{} is stale; run cargo xtask build brand", shown.join("/"))
        })
        .collect::<Vec<_>>()
        .join("\nerror: "))
}

/// Writes the completions into a temporary folder and parses each with its shell. Passes with
/// a summary naming any shell that could not parse its script, except that CI must have bash.
pub(super) fn completions(runner: &dyn Cmd, ci: bool) -> Result<String, String> {
    let folder = tempfile::tempdir().map_err(|error| format!("cannot make a folder: {error}"))?;
    let written = build::completions::build(folder.path())
        .map_err(|error| format!("cannot write the completions: {error}"))?;
    let mut findings = String::new();
    let mut skipped = Vec::new();
    for (shell, path) in completions::SHELLS.iter().zip(&written) {
        match completions::parse(runner, *shell, path)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))?
        {
            Parsed::Clean => {}
            Parsed::Findings(found) => findings.push_str(&found),
            Parsed::Skipped(reason) if ci && *shell == Shell::Bash => {
                return Err(format!("{reason}, and CI must parse the bash completions"));
            }
            Parsed::Skipped(reason) => skipped.push(format!("{shell}: {reason}")),
        }
    }
    if !findings.is_empty() {
        return Err(findings);
    }
    let parsed = written.len() - skipped.len();
    if skipped.is_empty() {
        Ok(format!("All {parsed} completion scripts parse."))
    } else {
        Ok(format!(
            "{parsed} of {} completion scripts parse; skipped {}.",
            written.len(),
            skipped.join(", ")
        ))
    }
}

/// Builds every man page into a temporary folder and lints each one. Passes with a summary when
/// every page is clean, or with the reason when no linter is installed outside CI. Fails with
/// the findings otherwise, and in CI when there is nothing to lint with, so the check can never
/// pass without checking.
pub(super) fn man(runner: &dyn Cmd, ci: bool) -> Result<String, String> {
    let folder = tempfile::tempdir().map_err(|error| format!("cannot make a folder: {error}"))?;
    let written = build::man::build(folder.path())
        .map_err(|error| format!("cannot write the man pages: {error}"))?;
    let mut findings = String::new();
    for path in &written {
        match man::lint(runner, path) {
            Ok(Lint::Clean) => {}
            Ok(Lint::Findings(found)) => findings.push_str(&found),
            Ok(Lint::Skipped(reason)) if ci => {
                return Err(format!("{reason}, and CI must lint the man pages"));
            }
            Ok(Lint::Skipped(reason)) => {
                return Ok(format!("Skipped linting the man pages: {reason}."));
            }
            Err(error) => return Err(format!("cannot lint {}: {error}", path.display())),
        }
    }
    if findings.is_empty() {
        Ok(format!("All {} man pages lint clean.", written.len()))
    } else {
        Err(findings)
    }
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn ok() -> Output {
        Output {
            success: true,
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    fn mandoc(success: bool, stderr: &str) -> Fake {
        Fake::new(vec![(
            "mandoc",
            Output {
                success,
                stdout: String::new(),
                stderr: stderr.to_owned(),
            },
        )])
    }

    #[test]
    fn drift_fails_when_the_wordmark_changes_without_its_assets() -> std::io::Result<()> {
        let workspace = crate::kit::cargo::workspace_root();
        let root = tempfile::tempdir()?;
        let source = root.path().join(build::brand::SOURCE);
        std::fs::create_dir_all(source.parent().unwrap_or(root.path()))?;
        let wordmark = std::fs::read_to_string(workspace.join(build::brand::SOURCE))?;
        std::fs::write(&source, wordmark.replacen('▀', "▄", 1))?;
        std::fs::create_dir_all(root.path().join("assets/brand"))?;
        for asset in ["logo.svg", "wordmark-dark.svg", "wordmark-light.svg"] {
            let path = Path::new("assets/brand").join(asset);
            std::fs::copy(workspace.join(&path), root.path().join(&path))?;
        }
        let runner = Fake::new(vec![("bash", ok())]);

        let result = run(&runner, root.path(), Os::Other, true);
        assert!(
            result.as_ref().is_err_and(|error| error.starts_with(
                "assets/brand/wordmark-light.svg is stale; run cargo xtask build brand"
            )),
            "{result:?}"
        );
        Ok(())
    }

    #[test]
    fn every_built_page_is_linted() {
        let runner = mandoc(true, "");

        assert_eq!(
            man(&runner, true),
            Ok("All 5 man pages lint clean.".to_owned())
        );
        assert_eq!(runner.calls().len(), 5);
        assert!(
            runner
                .calls()
                .iter()
                .all(|call| call.starts_with("mandoc -Tlint -Wstyle ") && call.ends_with(".1")),
            "{:?}",
            runner.calls()
        );
    }

    #[test]
    fn any_finding_fails_the_check_and_is_reported() {
        let runner = mandoc(false, "mandoc: gitserious.1:2:1: WARNING: missing date\n");

        assert_eq!(
            man(&runner, false),
            Err("mandoc: gitserious.1:2:1: WARNING: missing date\n".repeat(5))
        );
    }

    #[test]
    fn without_a_linter_the_check_passes_locally_and_fails_in_ci() {
        let runner = Fake::new(Vec::new());

        assert_eq!(
            man(&runner, false),
            Ok("Skipped linting the man pages: neither mandoc nor groff is installed.".to_owned())
        );
        assert_eq!(
            man(&runner, true),
            Err("neither mandoc nor groff is installed, and CI must lint the man pages".to_owned())
        );
    }
}
