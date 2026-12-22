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

#[cfg(test)]
mod tests {
    use crate::kit::cmd::Fake;

    use super::*;

    #[test]
    fn missing_rustup_reports_install_guidance() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"9.8.7\"\n",
        )?;
        let runner = Fake::new(Vec::new());

        assert_eq!(
            check(&runner, root.path(), None),
            Err("install rustup and add it to PATH".to_owned())
        );
        Ok(())
    }
}
