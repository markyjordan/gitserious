//! `cargo xtask build`: files made from the repository.

pub(crate) mod brand;
pub mod cli;
pub(crate) mod completions;
pub(crate) mod man;

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::ExitCode;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::{Cmd, Exit};
use crate::kit::generated;

pub use cli::Task;

use super::policy;

/// Runs the `build` task the command line names, from the workspace root.
pub fn dispatch(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
    task: Task,
) -> ExitCode {
    match task {
        Task::Bin => exit(bin(runner, root, cargo_override)),
        Task::Run { args } => {
            let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
            exit(run(runner, root, cargo_override, &args))
        }
        Task::Brand => outcome(brand::assets(root).and_then(|assets| {
            generated::write(&assets)
                .map_err(|error| format!("cannot write the brand assets: {error}"))?;
            for asset in &assets {
                println!("{}", asset.path.display());
            }
            Ok(())
        })),
        Task::Completions { out } => outcome(
            completions::build(&out)
                .map(|written| {
                    for path in written {
                        println!("{}", path.display());
                    }
                })
                .map_err(|error| {
                    format!("cannot write the completions to {}: {error}", out.display())
                }),
        ),
        Task::Man { out } => match man::build(&out) {
            Ok(written) => {
                for path in written {
                    println!("{}", path.display());
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!(
                    "error: cannot write the man pages to {}: {error}",
                    out.display()
                );
                ExitCode::FAILURE
            }
        },
    }
}

fn outcome(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn exit(result: Result<Exit, String>) -> ExitCode {
    match result {
        Ok(Exit { code: Some(code) }) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Ok(Exit { code: None }) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::FAILURE
        }
    }
}

/// Builds every workspace member with the pinned toolchain.
pub fn bin(runner: &dyn Cmd, root: &Path, cargo_override: Option<&OsStr>) -> Result<Exit, String> {
    let toolchain = policy::toolchain(runner, root, cargo_override)?;
    Cargo::new(runner, &toolchain.cargo)
        .build_workspace()
        .map_err(|error| format!("cannot run {}: {error}", toolchain.cargo))
}

/// Runs the gitserious binary with `args` on this terminal, built with the pinned toolchain.
pub fn run(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
    args: &[&OsStr],
) -> Result<Exit, String> {
    let toolchain = policy::toolchain(runner, root, cargo_override)?;
    Cargo::new(runner, &toolchain.cargo)
        .run_bin("gitserious", "gitserious", args)
        .map_err(|error| format!("cannot run {}: {error}", toolchain.cargo))
}

#[cfg(test)]
mod tests {
    use std::env::consts::EXE_SUFFIX;

    use crate::kit::cmd::{Fake, Output};
    use crate::kit::toolchain::PROGRAMS;

    use super::*;

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    /// A checkout pinning 9.8.7, and a fake rustup and Cargo that have it installed.
    fn pinned() -> std::io::Result<(tempfile::TempDir, Fake, String)> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"9.8.7\"\n",
        )?;
        let bin = root.path().join("toolchain");
        std::fs::create_dir(&bin)?;
        for program in PROGRAMS {
            std::fs::write(bin.join(format!("{program}{EXE_SUFFIX}")), "")?;
        }
        let cargo = bin.join(format!("cargo{EXE_SUFFIX}")).display().to_string();
        let rustc = bin.join(format!("rustc{EXE_SUFFIX}")).display().to_string();
        let runner = Fake::new(vec![
            ("rustup", says(&rustc)),
            (&cargo, says("cargo 9.8.7 (0123abc 2026-01-01)\n")),
        ]);
        Ok((root, runner, cargo))
    }

    #[test]
    fn bin_builds_the_workspace_with_the_pinned_cargo() -> std::io::Result<()> {
        let (root, runner, cargo) = pinned()?;

        assert_eq!(bin(&runner, root.path(), None), Ok(Exit { code: Some(0) }));
        assert_eq!(
            runner.calls().last(),
            Some(&format!("{cargo} build --locked --workspace"))
        );
        Ok(())
    }

    #[test]
    fn run_passes_every_argument_to_gitserious() -> std::io::Result<()> {
        let (root, runner, cargo) = pinned()?;

        let args = ["--version", "--", "-x"].map(OsStr::new);
        assert_eq!(
            run(&runner, root.path(), None, &args),
            Ok(Exit { code: Some(0) })
        );
        assert_eq!(
            runner.calls().last(),
            Some(&format!(
                "{cargo} run --locked --package gitserious --bin gitserious -- --version -- -x"
            ))
        );
        Ok(())
    }

    #[test]
    fn nothing_builds_without_the_pinned_toolchain() -> std::io::Result<()> {
        let (root, _, _) = pinned()?;
        let runner = Fake::new(Vec::new());

        assert_eq!(
            bin(&runner, root.path(), None),
            Err("install rustup and add it to PATH".to_owned())
        );
        assert_eq!(runner.calls(), vec!["rustup which --toolchain 9.8.7 rustc"]);
        Ok(())
    }
}
