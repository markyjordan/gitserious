//! `cargo xtask setup`: whether this machine can work on gitserious.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;
use crate::kit::tools;

use super::policy;

/// One line per requirement: what was found, or what to do about it.
pub fn doctor(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
) -> Vec<Result<String, String>> {
    let toolchain = policy::toolchain(runner, root, cargo_override).map(|toolchain| {
        format!(
            "Rust toolchain with clippy and rustfmt in {}",
            toolchain.bin.display()
        )
    });
    std::iter::once(toolchain)
        .chain(
            policy::REQUIRED_TOOLS
                .iter()
                .map(|tool| tools::require(runner, tool)),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    #[test]
    fn every_requirement_is_reported_even_after_one_fails() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"9.8.7\"\n",
        )?;
        let runner = Fake::new(vec![
            ("git", says("git version 2.47.1\n")),
            ("just", says("just 1.20.0\n")),
        ]);

        assert_eq!(
            doctor(&runner, root.path(), None),
            vec![
                Err("install rustup and add it to PATH".to_owned()),
                Ok("git version 2.47.1".to_owned()),
                Err("just 1.20.0 is older than 1.33.0; install just 1.33.0 or newer".to_owned()),
            ]
        );
        Ok(())
    }
}
