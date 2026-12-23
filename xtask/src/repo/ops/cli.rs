//! `cargo xtask ops` CLI definitions.

use std::path::PathBuf;

use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum Task {
    /// Publish the install count the README badge shows to `GITHUB_REPOSITORY`'s `status`
    /// branch, with `GH_TOKEN`.
    Downloads,
    /// Archive a topic branch in the checkout: pull request `--pr-number` from GitHub, or
    /// `--head-ref` against `--base-ref`.
    ArchiveTopic {
        /// The branch the topic merges into, in local mode.
        #[arg(long, value_name = "REF", default_value = "dev")]
        base_ref: String,
        /// The topic's head in the checkout; archives a pull request when unset.
        #[arg(long, value_name = "REF")]
        head_ref: Option<String>,
        /// The folder to build the archive in, replacing it.
        #[arg(long, value_name = "DIR")]
        out_dir: Option<PathBuf>,
        /// The pull request to archive, which must target dev.
        #[arg(long, value_name = "NUMBER")]
        pr_number: Option<String>,
    },
}
