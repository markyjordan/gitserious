//! `cargo xtask <stage> <task>`: the repository's automation, in Rust.

#![allow(clippy::print_stdout, clippy::print_stderr)]

mod kit;
mod repo;

use std::process::ExitCode;

fn main() -> ExitCode {
    repo::cli::run()
}
