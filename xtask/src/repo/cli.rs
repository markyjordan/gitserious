//! `cargo xtask <stage> <task>`, as clap reads it.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use super::{build, check, setup};
use crate::kit::cargo::workspace_root;
use crate::kit::cmd::System;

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
    Setup(Setup),
    /// Make files from the repository, and change nothing outside their folder.
    #[command(subcommand)]
    Build(Build),
    /// Check the repository, and change nothing in it.
    #[command(subcommand)]
    Check(Check),
}

#[derive(Debug, Subcommand)]
enum Setup {
    /// Check for the pinned Rust toolchain with clippy and rustfmt, and the other tools.
    Doctor,
}

#[derive(Debug, Subcommand)]
enum Build {
    /// Write gitserious's man pages, one for each page `gitserious help` shows.
    Man {
        /// The folder that gets `man1/`, as a MANPATH entry does.
        #[arg(long, value_name = "DIR", default_value_os_t = target("man"))]
        out: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum Check {
    /// Build the man pages into a temporary folder and lint each with mandoc, else groff.
    Man,
}

/// `name` in the workspace's `target` folder, wherever `cargo xtask` runs from.
fn target(name: &str) -> PathBuf {
    workspace_root().join("target").join(name)
}

/// Runs the task the command line names.
pub fn run() -> ExitCode {
    let root = workspace_root();
    let cargo = std::env::var_os("CARGO");
    match Xtask::parse().stage {
        Stage::Setup(Setup::Doctor) => {
            let mut code = ExitCode::SUCCESS;
            for line in setup::doctor(&System, &root, cargo.as_deref()) {
                match line {
                    Ok(found) => println!("ok: {found}"),
                    Err(problem) => {
                        eprintln!("error: {problem}");
                        code = ExitCode::FAILURE;
                    }
                }
            }
            code
        }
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
        Stage::Check(Check::Man) => match check::man(&System, std::env::var_os("CI").is_some()) {
            Ok(summary) => {
                println!("{summary}");
                ExitCode::SUCCESS
            }
            Err(findings) => {
                eprint!("{findings}");
                if !findings.ends_with('\n') {
                    eprintln!();
                }
                ExitCode::FAILURE
            }
        },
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
}
