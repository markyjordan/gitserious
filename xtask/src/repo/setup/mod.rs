//! `cargo xtask setup`: whether this machine can work on gitserious.

pub mod cli;
mod doctor;
mod toolchain;
mod tools;

use std::ffi::OsStr;
use std::path::Path;
use std::process::ExitCode;

use crate::kit::cmd::Cmd;

pub use cli::Task;

/// Runs the `setup` task the command line names.
pub fn run(runner: &dyn Cmd, root: &Path, cargo_override: Option<&OsStr>, task: Task) -> ExitCode {
    match task {
        Task::Doctor => {
            let mut code = ExitCode::SUCCESS;
            for line in doctor::run(runner, root, cargo_override) {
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
    }
}
