//! `cargo xtask check`: checks that change nothing in the repository.

use crate::kit::cmd::Cmd;
use crate::kit::man::{self, Lint};

use super::build;

/// Builds every man page into a temporary folder and lints each one. Passes with a summary when
/// every page is clean, or with the reason when no linter is installed outside CI. Fails with
/// the findings otherwise, and in CI when there is nothing to lint with, so the check can never
/// pass without checking.
pub fn man(runner: &dyn Cmd, ci: bool) -> Result<String, String> {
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
