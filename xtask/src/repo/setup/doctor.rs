//! Machine readiness checks for `cargo xtask setup doctor`.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;

use super::{toolchain, tools};

/// One line per requirement: what was found, or what to do about it.
pub fn run(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
) -> Vec<Result<String, String>> {
    std::iter::once(toolchain::check(runner, root, cargo_override))
        .chain(tools::check(runner))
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
            run(&runner, root.path(), None),
            vec![
                Err("install rustup and add it to PATH".to_owned()),
                Ok("git version 2.47.1".to_owned()),
                Err("just 1.20.0 is older than 1.33.0; install just 1.33.0 or newer".to_owned()),
            ]
        );
        Ok(())
    }
}
