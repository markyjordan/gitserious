//! The rules gitserious holds its checkout to.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;
use crate::kit::rust::crate_layers::Layers;
use crate::kit::rust::dead_code::Allowed;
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

/// The dependency invariants of `docs/eng/architecture/workspace-baseline.md`.
pub const CRATE_LAYERS: Layers = Layers {
    permitted: &[
        (
            "gitserious",
            &[
                "gitserious-app",
                "gitserious-cli",
                "gitserious-core",
                "gitserious-fs",
                "gitserious-manpage",
                "gitserious-tui",
            ],
        ),
        ("gitserious-app", &["gitserious-core"]),
        (
            "gitserious-cli",
            &["gitserious-app", "gitserious-core", "gitserious-manpage"],
        ),
        ("gitserious-core", &[]),
        ("gitserious-fs", &["gitserious-app", "gitserious-core"]),
        ("gitserious-manpage", &[]),
        (
            "gitserious-tui",
            &["gitserious-app", "gitserious-core", "gitserious-manpage"],
        ),
        ("xtask", &["gitserious-cli", "gitserious-manpage"]),
    ],
    presentation: &["clap", "crossterm", "ratatui", "tui-textarea"],
    presentation_free: &["gitserious-app", "gitserious-core", "gitserious-manpage"],
};

/// The folders whose tracked Rust files must all be compiled, as `git ls-files` pathspecs.
pub const SOURCES: [&str; 2] = ["crates/*.rs", "xtask/*.rs"];

/// The library crates whose public items must each be used by some workspace target. The
/// binary crate has no public API, and the scan restarts the build for each crate, so the rest
/// are left out.
pub const UNUSED_PUB_CRATES: [&str; 4] = [
    "gitserious-tui",
    "gitserious-app",
    "gitserious-core",
    "gitserious-manpage",
];

/// Where [`DEAD_CODE_ALLOWED`] lives, for the check's messages.
pub const DEAD_CODE_ALLOWLIST: &str = "xtask/src/repo/policy.rs";

/// Dead code the check accepts. Add an entry only with an issue that decides it; the check
/// fails on new offenders and on entries that no longer offend.
pub const DEAD_CODE_ALLOWED: &[Allowed] = &[
    // `AuthoredProperty` is the public value of `CommitDraft::new`. No library names it after
    // drafts moved to `from_responses`. Integration tests still construct it, and the scan
    // does not check tests. #390
    Allowed {
        path: "crates/gitserious-core/src/lib.rs",
        item: "AuthoredProperty",
    },
];

/// The branch a merge targets, which decides the checks it needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub enum Gate {
    Dev,
    Main,
    Release,
}

/// One part of a gate, each also its own `cargo xtask check` task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Component {
    Rust,
    Fmt,
    Lint,
    Test,
    Package,
}

impl Gate {
    /// The components to run, in order. Main and release also build and package for release.
    pub fn components(self) -> &'static [Component] {
        use Component::{Fmt, Lint, Package, Rust, Test};
        match self {
            Self::Dev => &[Rust, Fmt, Lint, Test],
            Self::Main | Self::Release => &[Rust, Fmt, Lint, Test, Package],
        }
    }
}

/// The operating system, which decides the checks that run here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Os {
    Linux,
    Windows,
    Other,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Other
        }
    }

    /// Unix-only modules such as `platform/xdg.rs` never compile on Windows, and crate metadata
    /// is the same everywhere, so compiled-sources and crate-dependency checks skip it.
    pub fn checks_sources(self) -> bool {
        self != Self::Windows
    }

    /// The dead-code scan rebuilds the workspace several times, and the man pages are the same
    /// everywhere, so one OS is enough for both.
    pub fn checks_dead_code_and_man(self) -> bool {
        self == Self::Linux
    }
}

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
