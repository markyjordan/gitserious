//! Cargo commands on the workspace that holds this crate.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use super::cmd::{Cmd, Exit};

/// The workspace root: the folder above this crate's own.
pub fn workspace_root() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask.parent().unwrap_or(xtask).to_path_buf()
}

/// One Cargo program run against one workspace manifest, always with `--locked`.
pub struct Cargo<'a> {
    runner: &'a dyn Cmd,
    program: &'a str,
    manifest: PathBuf,
}

impl<'a> Cargo<'a> {
    pub fn new(runner: &'a dyn Cmd, program: &'a str, root: &Path) -> Self {
        Self {
            runner,
            program,
            manifest: root.join("Cargo.toml"),
        }
    }

    /// `cargo build` for every workspace member, streaming its output.
    pub fn build_workspace(&self) -> io::Result<Exit> {
        self.stream(&["build", "--workspace"].map(OsStr::new), &[])
    }

    /// `cargo run` for `bin` in `package` with `args`, sharing the terminal with it.
    pub fn run_bin(&self, package: &str, bin: &str, args: &[&OsStr]) -> io::Result<Exit> {
        self.stream(
            &["run", "--package", package, "--bin", bin].map(OsStr::new),
            args,
        )
    }

    /// `cargo <command> --locked --manifest-path <manifest> [-- <args>]`.
    fn stream(&self, command: &[&OsStr], args: &[&OsStr]) -> io::Result<Exit> {
        let mut all: Vec<&OsStr> = command.to_vec();
        all.extend([OsStr::new("--locked"), OsStr::new("--manifest-path")]);
        all.push(self.manifest.as_os_str());
        if !args.is_empty() {
            all.push(OsStr::new("--"));
            all.extend(args);
        }
        self.runner.stream(self.program, &all)
    }
}
