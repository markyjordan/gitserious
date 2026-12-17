//! Cargo commands on the workspace in the current directory.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use super::cmd::{self, Cmd, Exit, Output};

/// The workspace root: the folder above this crate's own.
pub fn workspace_root() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask.parent().unwrap_or(xtask).to_path_buf()
}

/// One Cargo program. Every command but `fmt` and `audit` is `--locked`.
pub struct Cargo<'a> {
    runner: &'a dyn Cmd,
    program: &'a str,
}

impl<'a> Cargo<'a> {
    pub fn new(runner: &'a dyn Cmd, program: &'a str) -> Self {
        Self { runner, program }
    }

    pub fn program(&self) -> &str {
        self.program
    }

    /// `cargo build` for every workspace member.
    pub fn build_workspace(&self) -> io::Result<Exit> {
        self.runner
            .stream(self.program, &args(&["build", "--locked", "--workspace"]))
    }

    /// `cargo run` for `bin` in `package` with `bin_args`, sharing the terminal with it.
    pub fn run_bin(&self, package: &str, bin: &str, bin_args: &[&OsStr]) -> io::Result<Exit> {
        let mut all = args(&["run", "--locked", "--package", package, "--bin", bin]);
        if !bin_args.is_empty() {
            all.push(OsStr::new("--"));
            all.extend(bin_args);
        }
        self.runner.stream(self.program, &all)
    }

    /// Reads the workspace metadata, which fails when `Cargo.lock` is out of date.
    pub fn metadata(&self) -> Result<(), String> {
        let line = ["metadata", "--locked", "--no-deps", "--format-version", "1"];
        match self.runner.read(self.program, &args(&line)) {
            Ok(Output { success: true, .. }) => Ok(()),
            Ok(_) => Err(format!(
                "`{}` failed",
                cmd::command_line(self.program, &args(&line))
            )),
            Err(error) => Err(format!("cannot run {}: {error}", self.program)),
        }
    }

    /// `cargo check` for every target and feature, returning Cargo's JSON messages.
    pub fn check_messages(&self) -> Result<String, String> {
        let line = args(&[
            "check",
            "--locked",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--message-format=json-render-diagnostics",
        ]);
        match self.runner.read(self.program, &line) {
            Ok(Output {
                success: true,
                stdout,
                ..
            }) => Ok(stdout),
            Ok(_) => Err(format!(
                "`{}` failed",
                cmd::command_line(self.program, &line)
            )),
            Err(error) => Err(format!("cannot run {}: {error}", self.program)),
        }
    }

    pub fn fmt_check(&self) -> Result<(), String> {
        self.succeed(&["fmt", "--all", "--check"], None)
    }

    /// Clippy for every target and feature, with warnings denied.
    pub fn clippy(&self) -> Result<(), String> {
        self.succeed(
            &[
                "clippy",
                "--locked",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings",
            ],
            None,
        )
    }

    /// The tests of every target and feature, then the doctests, for `target` when given.
    pub fn test(&self, target: Option<&OsStr>) -> Result<(), String> {
        self.succeed(
            &[
                "test",
                "--locked",
                "--workspace",
                "--all-targets",
                "--all-features",
            ],
            target,
        )?;
        self.succeed(&["test", "--locked", "--workspace", "--doc"], target)
    }

    /// A release build of every target and feature, then the file list of every package.
    pub fn package(&self) -> Result<(), String> {
        self.succeed(
            &[
                "build",
                "--locked",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--release",
            ],
            None,
        )?;
        self.succeed(&["package", "--locked", "--workspace", "--list"], None)
    }

    /// `RustSec` advisories for every locked dependency, through the `cargo-audit` plugin.
    pub fn audit(&self) -> Result<(), String> {
        self.succeed(&["audit", "--file", "Cargo.lock"], None)
    }

    fn succeed(&self, line: &[&str], target: Option<&OsStr>) -> Result<(), String> {
        let mut all = args(line);
        if let Some(target) = target {
            all.extend([OsStr::new("--target"), target]);
        }
        cmd::succeed(self.runner, self.program, &all)
    }
}

fn args<'s>(line: &[&'s str]) -> Vec<&'s OsStr> {
    line.iter().map(|arg| OsStr::new(*arg)).collect()
}
