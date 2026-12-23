//! Workspace crate dependency layers, source pathspecs, and dead-code allowlists.

use crate::kit::rust::crate_layers::Layers;
use crate::kit::rust::dead_code::Allowed;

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
pub const DEAD_CODE_ALLOWLIST: &str = "xtask/src/repo/policy/crates.rs";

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
