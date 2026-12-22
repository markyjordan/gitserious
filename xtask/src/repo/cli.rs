//! `cargo xtask <stage> <task>`, as clap reads it.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use super::policy;
use super::{build, ops, release, setup, verify};
use crate::kit::cargo::workspace_root;
use crate::kit::cmd::{Exit, System};
use crate::kit::generated;

/// Build and check the gitserious repository.
#[derive(Debug, Parser)]
#[command(name = "xtask", bin_name = "cargo xtask")]
struct Xtask {
    #[command(subcommand)]
    stage: Stage,
}

#[derive(Debug, Subcommand)]
enum Stage {
    /// Check that this machine can work on the repository.
    #[command(subcommand)]
    Setup(setup::Task),
    /// Make files from the repository, and change nothing outside their folder.
    #[command(subcommand)]
    Build(Build),
    /// Check the repository, and change nothing in it.
    #[command(subcommand, visible_alias = "check")]
    Verify(verify::Task),
    /// Prepare, check, and make a release, one workflow step at a time.
    #[command(subcommand)]
    Release(release::Task),
    /// Operate the repository: its download count, topic archives, and tree.
    #[command(subcommand)]
    Ops(ops::Task),
}

#[derive(Debug, Subcommand)]
enum Build {
    /// Build every workspace member with the pinned toolchain.
    Bin,
    /// Run gitserious, built with the pinned toolchain, on this terminal.
    Run {
        /// Arguments for gitserious.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Draw the brand assets under assets/brand from the TUI Home wordmark.
    Brand,
    /// Write a shell completion script for bash, zsh, fish, and PowerShell.
    Completions {
        /// The folder that gets one script per shell.
        #[arg(long, value_name = "DIR", default_value_os_t = target("completions"))]
        out: PathBuf,
    },
    /// Write gitserious's man pages, one for each page `gitserious help` shows.
    Man {
        /// The folder that gets `man1/`, as a MANPATH entry does.
        #[arg(long, value_name = "DIR", default_value_os_t = target("man"))]
        out: PathBuf,
    },
}

/// `name` in the workspace's `target` folder, wherever `cargo xtask` runs from.
fn target(name: &str) -> PathBuf {
    workspace_root().join("target").join(name)
}

/// Runs the task the command line names.
pub fn run() -> ExitCode {
    let root = workspace_root();
    let cargo = std::env::var_os("CARGO");
    let mut stage = Xtask::parse().stage;
    if let Stage::Build(Build::Man { out } | Build::Completions { out }) = &mut stage {
        match std::path::absolute(&*out) {
            Ok(absolute) => *out = absolute,
            Err(error) => return fail(&format!("cannot resolve {}: {error}", out.display())),
        }
    }
    // A release step works on the checkout it runs in, as the workflow's job checks it out;
    // every other task works on this crate's workspace.
    if let Stage::Release(task) = stage {
        let checkout = match std::env::current_dir() {
            Ok(checkout) => checkout,
            Err(error) => return fail(&format!("cannot read the current folder: {error}")),
        };
        // Checked once, however many steps of the task need Cargo.
        let mut checked: Option<Result<String, String>> = None;
        let mut pinned = || {
            checked
                .get_or_insert_with(|| {
                    policy::toolchain(&System, &checkout, cargo.as_deref())
                        .map(|toolchain| toolchain.cargo)
                })
                .clone()
        };
        return outcome(release::run(&System, &checkout, task, &mut pinned));
    }
    // An archive is of the checkout the job runs in, as a release step's is.
    if let Stage::Ops(task) = stage {
        return outcome(ops::run(&System, &root, task));
    }
    if let Err(error) = std::env::set_current_dir(&root) {
        return fail(&format!("cannot enter {}: {error}", root.display()));
    }
    match stage {
        Stage::Setup(task) => setup::run(&System, &root, cargo.as_deref(), task),
        Stage::Build(Build::Bin) => exit(build::bin(&System, &root, cargo.as_deref())),
        Stage::Build(Build::Run { args }) => {
            let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
            exit(build::run(&System, &root, cargo.as_deref(), &args))
        }
        Stage::Build(Build::Brand) => outcome(build::brand::assets(&root).and_then(|assets| {
            generated::write(&assets)
                .map_err(|error| format!("cannot write the brand assets: {error}"))?;
            for asset in &assets {
                println!("{}", asset.path.display());
            }
            Ok(())
        })),
        Stage::Build(Build::Completions { out }) => outcome(
            build::completions::build(&out)
                .map(|written| {
                    for path in written {
                        println!("{}", path.display());
                    }
                })
                .map_err(|error| {
                    format!("cannot write the completions to {}: {error}", out.display())
                }),
        ),
        Stage::Build(Build::Man { out }) => match build::man::build(&out) {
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
        Stage::Verify(task) => verify::dispatch(&root, cargo.as_deref(), task),
        Stage::Release(_) | Stage::Ops(_) => unreachable!("release and ops tasks return above"),
    }
}

fn outcome(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => fail(&problem),
    }
}

fn fail(problem: &str) -> ExitCode {
    eprintln!("error: {problem}");
    ExitCode::FAILURE
}

/// The exit code a streamed program ended with, or failure when it could not start or a signal
/// ended it.
fn exit(result: Result<Exit, String>) -> ExitCode {
    match result {
        Ok(Exit { code: Some(code) }) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Ok(Exit { code: None }) => ExitCode::FAILURE,
        Err(problem) => fail(&problem),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        Xtask::command().debug_assert();
    }

    #[test]
    fn run_takes_its_arguments_with_or_without_a_separator() {
        for line in [
            ["cargo xtask", "build", "run", "--", "--version"].as_slice(),
            ["cargo xtask", "build", "run", "--version"].as_slice(),
        ] {
            assert!(
                matches!(
                    Xtask::parse_from(line).stage,
                    Stage::Build(Build::Run { args }) if args == [OsString::from("--version")]
                ),
                "{line:?}"
            );
        }
    }

    #[test]
    fn verify_and_its_check_alias_parse_identically() {
        for line in [
            ["cargo xtask", "verify", "fmt"].as_slice(),
            ["cargo xtask", "check", "fmt"].as_slice(),
        ] {
            assert!(
                matches!(
                    Xtask::parse_from(line).stage,
                    Stage::Verify(verify::Task::Fmt)
                ),
                "{line:?}"
            );
        }
    }
}
