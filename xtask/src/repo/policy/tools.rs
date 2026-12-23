//! Pinned Rust toolchain and external tool version requirements.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;
use crate::kit::toolchain::{self, Toolchain};
use crate::kit::tools::{Release, Tool, Version};

/// The tools a contributor needs besides the Rust toolchain. `just` reads `mod` lines from 1.31
/// and `set working-directory` from 1.33.
pub const REQUIRED_TOOLS: [Tool; 2] = [
    Tool {
        name: "git",
        release: Release::Any,
    },
    Tool {
        name: "just",
        release: Release::AtLeast(Version(1, 33, 0)),
    },
];

/// `actionlint` and `ShellCheck`; CI installs the releases `automation-quality.yml` pins.
pub const ACTIONLINT: Tool = Tool {
    name: "actionlint",
    release: Release::Any,
};
pub const SHELLCHECK: Tool = Tool {
    name: "shellcheck",
    release: Release::Any,
};
/// zizmor's audits change between releases, so local runs must match the one CI pins.
pub const ZIZMOR: Tool = Tool {
    name: "zizmor",
    release: Release::Exactly(Version(1, 30, 0)),
};

/// The toolchain `rust-toolchain.toml` pins under `root`, which must be one exact release so
/// every machine builds with the same compiler.
pub fn pin(root: &Path) -> Result<String, String> {
    let path = root.join("rust-toolchain.toml");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let channel = toolchain::channel(&text)?;
    if channel.parse::<Version>().is_err() {
        return Err(format!(
            "expected one exact Rust version in {}, got '{channel}'",
            path.display()
        ));
    }
    Ok(channel)
}

/// The pinned toolchain, installed with clippy and rustfmt, that every Cargo task runs.
pub fn toolchain(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
) -> Result<Toolchain, String> {
    toolchain::require(runner, &pin(root)?, cargo_override)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin_of(rust_toolchain_toml: &str) -> Result<String, String> {
        let root = tempfile::tempdir().map_err(|error| error.to_string())?;
        std::fs::write(root.path().join("rust-toolchain.toml"), rust_toolchain_toml)
            .map_err(|error| error.to_string())?;
        pin(root.path()).map_err(|error| error.replace(&root.path().display().to_string(), "ROOT"))
    }

    #[test]
    fn the_pin_is_one_exact_release() {
        assert_eq!(
            pin_of("[toolchain]\nchannel = \"1.96.0\"\n"),
            Ok("1.96.0".to_owned())
        );
        for channel in [
            "stable",
            "1.96",
            "nightly-2026-01-01",
            "1.96.0-x86_64-apple-darwin",
        ] {
            assert_eq!(
                pin_of(&format!("[toolchain]\nchannel = \"{channel}\"\n")),
                Err(format!(
                    "expected one exact Rust version in ROOT{}rust-toolchain.toml, got '{channel}'",
                    std::path::MAIN_SEPARATOR
                ))
            );
        }
    }

    #[test]
    fn this_repository_pins_an_exact_release() {
        assert!(pin(&crate::kit::cargo::workspace_root()).is_ok());
    }
}
