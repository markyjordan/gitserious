//! Workflow lint, `ShellCheck`, and shell fixture suites (`cargo xtask verify automation`).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::kit::cmd::{self, Cmd};
use crate::kit::tools;

use crate::repo::policy;

use super::cli::Automation;

pub(super) fn run(runner: &dyn Cmd, check: Automation) -> Result<(), String> {
    let bash = |script: &str| cmd::succeed(runner, "bash", &[OsStr::new(script)]);
    match check {
        Automation::Actionlint => tools::run(runner, &policy::ACTIONLINT, &[]),
        Automation::Shellcheck => {
            let scripts = shell_scripts(Path::new("scripts"))
                .map_err(|error| format!("cannot list scripts/: {error}"))?;
            let args: Vec<&OsStr> = scripts.iter().map(|path| path.as_os_str()).collect();
            tools::run(runner, &policy::SHELLCHECK, &args)
        }
        Automation::ScriptFixtures => ["setup", "govern"]
            .iter()
            .try_for_each(|folder| bash(&format!("scripts/{folder}/tests/run.sh"))),
        Automation::ReleaseFixtures => bash("scripts/release/tests/run.sh"),
    }
}

/// Every `.sh` file under `folder`, sorted.
fn shell_scripts(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(shell_scripts(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "sh") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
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

    fn says(stdout: &str) -> Output {
        Output {
            stdout: stdout.to_owned(),
            ..ok()
        }
    }

    #[test]
    fn each_automation_check_runs_its_tool_or_suites() {
        let runner = Fake::new(vec![("actionlint", says("1.7.12\n")), ("bash", ok())]);

        for check in [
            Automation::Actionlint,
            Automation::ScriptFixtures,
            Automation::ReleaseFixtures,
        ] {
            assert_eq!(run(&runner, check), Ok(()), "{check:?}");
        }
        assert_eq!(
            runner.calls(),
            [
                "actionlint --version",
                "actionlint",
                "bash scripts/setup/tests/run.sh",
                "bash scripts/govern/tests/run.sh",
                "bash scripts/release/tests/run.sh",
            ]
        );
    }

    #[test]
    fn shellcheck_reads_every_shell_script_in_order() -> std::io::Result<()> {
        let scripts = tempfile::tempdir()?;
        std::fs::create_dir(scripts.path().join("tests"))?;
        for file in ["b.sh", "a.sh", "notes.md", "tests/run.sh"] {
            std::fs::write(scripts.path().join(file), "")?;
        }

        let found: Vec<_> = shell_scripts(scripts.path())?
            .into_iter()
            .map(|path| path.strip_prefix(scripts.path()).map(Path::to_path_buf))
            .collect::<Result<_, _>>()
            .map_err(std::io::Error::other)?;
        assert_eq!(found, ["a.sh", "b.sh", "tests/run.sh"].map(PathBuf::from));
        Ok(())
    }
}
