//! `cargo xtask verify` CLI definitions.

use clap::Subcommand;

use crate::repo::policy::Gate;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Subcommand)]
pub enum Task {
    /// Run every Rust check a merge into BRANCH requires.
    Gate {
        #[arg(value_enum, default_value_t = Gate::Dev, value_name = "BRANCH")]
        gate: Gate,
    },
    /// Check that every target builds, every source compiles, and crates depend as allowed.
    Rust,
    /// Check the formatting.
    Fmt,
    /// Run Clippy with warnings denied.
    Lint,
    /// Run the tests and doctests, for $TARGET when set.
    Test,
    /// Build for release and list each package's files.
    Package,
    /// Build the man pages into a temporary folder and lint each with mandoc, else groff.
    Man,
    /// Check that the brand assets match the TUI Home wordmark.
    Brand,
    /// Write the completions into a temporary folder and parse each with its shell.
    Completions,
    /// Check every generated file: brand assets, completions, and on Linux the man pages.
    Drift,
    /// Check that each workspace crate depends only on what the architecture allows.
    Deps,
    /// Check that some build compiles every tracked Rust file.
    CompiledSources,
    /// Check that no crate source suppresses dead code or holds an unused public item.
    DeadCode,
    /// List each public item of the scanned library crates that no workspace target uses.
    UnusedPub,
    /// Audit the dependencies and workflows: both, or the one named.
    Security {
        #[arg(value_enum)]
        check: Option<Security>,
        /// Skip zizmor's online audits, which need `GH_TOKEN` or `GITHUB_TOKEN`.
        #[arg(long)]
        offline: bool,
    },
    /// Lint the workflows and scripts and run their fixtures: all, or the one named.
    Automation {
        #[arg(value_enum)]
        check: Option<Automation>,
    },
}

/// The supply-chain checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub enum Security {
    /// `RustSec` advisories for the locked dependencies, with `cargo-audit`.
    Audit,
    /// The GitHub Actions workflows, with zizmor.
    Zizmor,
}

/// The checks of the repository's automation: workflows, shell scripts, and their fixtures.
#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub enum Automation {
    /// Lint the GitHub Actions workflows.
    Actionlint,
    /// Lint every shell script under scripts/.
    Shellcheck,
    /// Run the setup and governance script fixtures.
    ScriptFixtures,
    /// Run the release script fixtures.
    ReleaseFixtures,
}
