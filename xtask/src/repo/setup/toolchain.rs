//! Pinned Rust toolchain requirement check for `cargo xtask setup`.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;

use crate::repo::policy;

pub(super) fn check(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
) -> Result<String, String> {
    policy::toolchain(runner, root, cargo_override).map(|toolchain| {
        format!(
            "Rust toolchain with clippy and rustfmt in {}",
            toolchain.bin.display()
        )
    })
}
