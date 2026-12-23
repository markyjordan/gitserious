//! `cargo xtask setup` CLI definitions.

use clap::Subcommand;

#[derive(Clone, Copy, Debug, Subcommand)]
pub enum Task {
    /// Check for the pinned Rust toolchain with clippy and rustfmt, and the other tools.
    Doctor,
}
