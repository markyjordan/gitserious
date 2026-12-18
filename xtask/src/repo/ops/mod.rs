//! Operating the repository: its download count, topic archives, and tree.

pub mod downloads;
pub mod topic;
pub mod tree;

use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::kit::cmd::Cmd;
use crate::kit::github;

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

/// The variable `name`, unless unset or empty.
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Runs `task` on the checkout in the current folder; the tree draws the workspace `root`.
pub fn run(runner: &dyn Cmd, root: &Path, task: Task) -> Result<(), String> {
    match task {
        Task::Downloads => {
            let work = tempfile::tempdir()
                .map_err(|error| format!("cannot make a work folder: {error}"))?;
            let said = downloads::publish(
                runner,
                &downloads::Status {
                    repository: &env("GITHUB_REPOSITORY").unwrap_or_default(),
                    server_url: &env("GITHUB_SERVER_URL")
                        .unwrap_or_else(|| "https://github.com".to_owned()),
                    has_token: env("GH_TOKEN").is_some(),
                    work: work.path(),
                },
            )?;
            println!("{said}");
        }
        Task::ArchiveTopic {
            base_ref,
            head_ref,
            out_dir,
            pr_number,
        } => {
            let number = pr_number.as_deref();
            let head = match &head_ref {
                Some(head_ref) => topic::Head::Local(head_ref),
                None => topic::Head::Pull {
                    number: number.unwrap_or_default(),
                    has_token: env("GH_TOKEN").or_else(|| env("GITHUB_TOKEN")).is_some(),
                },
            };
            let built = topic::build(
                runner,
                &topic::Topic {
                    checkout: Path::new("."),
                    base_ref: &base_ref,
                    head,
                    out_dir: out_dir.as_deref(),
                    pr_number: number,
                    repository: &env("GITHUB_REPOSITORY").unwrap_or_else(|| "local".to_owned()),
                    actor: &env("GITHUB_ACTOR")
                        .or_else(|| env("USER"))
                        .unwrap_or_else(|| "unknown".to_owned()),
                },
            )?;
            github::write_outputs(
                std::env::var_os("GITHUB_OUTPUT")
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
                    .as_deref(),
                &[
                    ("artifact-name", built.name.clone()),
                    ("artifact-path", built.path.display().to_string()),
                ],
            )
            .map_err(|error| format!("cannot write the step outputs: {error}"))?;
            println!("Built topic archive artifact: {}", built.name);
        }
        Task::Tree {
            all,
            no_ignore,
            path,
        } => {
            let no_ignore =
                no_ignore || matches!(env("TREE_NO_IGNORE").as_deref(), Some("1" | "true"));
            let rules = tree::Rules::new(all, no_ignore, env("TREE_IGNORE_GLOB").as_deref());
            print!("{}", tree::tree(root, path.as_deref(), &rules)?);
        }
    }
    Ok(())
}
