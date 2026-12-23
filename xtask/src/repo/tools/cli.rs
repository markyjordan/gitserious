//! `cargo xtask tools` CLI definitions.

use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum Task {
    /// Print the tree under PATH, or the repository root. `TREE_NO_IGNORE=1` is
    /// `--no-ignore`, and `TREE_IGNORE_GLOB` replaces the ignores with `|`-separated globs.
    Tree {
        /// Show hidden files and folders, but not what .git, .gradle, and .idea hold.
        #[arg(short, long)]
        all: bool,
        /// Ignore nothing.
        #[arg(long)]
        no_ignore: bool,
        /// A folder or file from the root, or a folder's name or trailing folders.
        path: Option<String>,
    },
}
