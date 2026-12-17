//! Shell completion scripts for a clap command line.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use clap_complete::Shell;

use super::cmd::Cmd;

/// The shells gitserious's archives ship completions for: the three Unix shells and
/// PowerShell for Windows.
pub const SHELLS: [Shell; 4] = [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::PowerShell];

/// Writes a completion script for each of [`SHELLS`] into `out`, returning their paths.
pub fn write(command: &clap::Command, bin: &str, out: &Path) -> io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out)?;
    SHELLS
        .iter()
        .map(|shell| clap_complete::generate_to(*shell, &mut command.clone(), bin, out))
        .collect()
}

/// The program and flags that parse a script for `shell` without running it.
fn parser(shell: Shell) -> Option<(&'static str, &'static str)> {
    match shell {
        Shell::Bash => Some(("bash", "-n")),
        Shell::Zsh => Some(("zsh", "-n")),
        Shell::Fish => Some(("fish", "--no-execute")),
        _ => None,
    }
}

/// What parsing one script found.
#[derive(Debug, Eq, PartialEq)]
pub enum Parsed {
    Clean,
    Findings(String),
    /// The shell that would parse it is not installed, or there is none to run.
    Skipped(String),
}

/// Parses the script for `shell` at `path` with that shell.
pub fn parse(runner: &dyn Cmd, shell: Shell, path: &Path) -> io::Result<Parsed> {
    let Some((program, flag)) = parser(shell) else {
        return Ok(Parsed::Skipped(format!("nothing parses {shell} scripts")));
    };
    match runner.run(program, &[OsStr::new(flag), path.as_os_str()]) {
        Ok(output) if output.success => Ok(Parsed::Clean),
        Ok(output) => Ok(Parsed::Findings(format!(
            "{}{}",
            output.stdout, output.stderr
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Ok(Parsed::Skipped(format!("{program} is not installed")))
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    #[test]
    fn every_shell_gets_a_script() -> io::Result<()> {
        let out = tempfile::tempdir()?;
        let command = clap::Command::new("demo").subcommand(clap::Command::new("go"));

        let written = write(&command, "demo", out.path())?;
        let names: Vec<_> = written
            .iter()
            .filter_map(|path| path.file_name()?.to_str())
            .collect();
        assert_eq!(names, ["demo.bash", "_demo", "demo.fish", "_demo.ps1"]);
        assert!(std::fs::read_to_string(&written[0])?.contains("go"));
        Ok(())
    }

    #[test]
    fn each_script_is_parsed_by_its_own_shell() -> io::Result<()> {
        let runner = Fake::new(vec![(
            "bash",
            Output {
                success: false,
                stdout: String::new(),
                stderr: "line 3: syntax error\n".to_owned(),
            },
        )]);
        let path = Path::new("demo.bash");

        assert_eq!(
            parse(&runner, Shell::Bash, path)?,
            Parsed::Findings("line 3: syntax error\n".to_owned())
        );
        assert_eq!(
            parse(&runner, Shell::Fish, path)?,
            Parsed::Skipped("fish is not installed".to_owned())
        );
        assert_eq!(
            parse(&runner, Shell::PowerShell, path)?,
            Parsed::Skipped("nothing parses powershell scripts".to_owned())
        );
        assert_eq!(
            runner.calls(),
            ["bash -n demo.bash", "fish --no-execute demo.bash"]
        );
        Ok(())
    }
}
