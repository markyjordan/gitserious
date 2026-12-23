//! An archive of a topic branch's history for later review: a git bundle of its commits,
//! their diff and log, and records of where they came from.

mod git;
mod render;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use time::OffsetDateTime;
use time::macros::format_description;

use crate::kit::archive;
use crate::kit::cmd::Cmd;

use render::Record;

/// Where the topic's head comes from.
pub enum Head<'a> {
    /// A ref in the checkout.
    Local(&'a str),
    /// The head of pull request `number` against dev on GitHub, fetched from `origin`.
    Pull { number: &'a str, has_token: bool },
}

/// An archive to build, as the command line and the workflow step give it.
pub struct Topic<'a> {
    /// The repository to archive from, which the output folder is relative to.
    pub checkout: &'a Path,
    pub base_ref: &'a str,
    pub head: Head<'a>,
    /// `target/topic-archives/<artifact name>` when unset.
    pub out_dir: Option<&'a Path>,
    /// The pull request's number in local mode, `local` when unset.
    pub pr_number: Option<&'a str>,
    /// `owner/name`.
    pub repository: &'a str,
    pub actor: &'a str,
}

/// A built archive: its artifact name and folder.
#[derive(Debug, Eq, PartialEq)]
pub struct Built {
    pub name: String,
    pub path: PathBuf,
}

/// Refuses an output folder that names no folder of its own, such as `.`, `..`, or `/`,
/// since building replaces it.
pub(super) fn refuse_unsafe(out_dir: &Path) -> Result<(), String> {
    if out_dir
        .components()
        .any(|part| matches!(part, std::path::Component::Normal(_)))
    {
        Ok(())
    } else {
        Err(format!(
            "refusing unsafe output directory: {}",
            out_dir.display()
        ))
    }
}

/// Builds the archive of the topic `topic` names into its folder, replacing whatever was
/// there.
pub fn build(runner: &dyn Cmd, topic: &Topic<'_>) -> Result<Built, String> {
    let checkout = topic.checkout;
    let refs = git::refs(runner, topic)?;
    let git::Refs {
        pr_number,
        base_sha,
        head_sha,
        ..
    } = &refs;
    let merge_base_sha = git::git(runner, checkout, &["merge-base", base_sha, head_sha])?;
    let range = format!("{merge_base_sha}..{head_sha}");
    let commit_count: u64 = git::git(runner, checkout, &["rev-list", "--count", &range])?
        .parse()
        .map_err(|error| format!("cannot count the topic's commits: {error}"))?;
    if commit_count == 0 {
        return Err("topic head has no commits after its merge base".to_owned());
    }

    let short_sha = &head_sha[..12.min(head_sha.len())];
    let name = format!("topic-archive-pr-{pr_number}-{short_sha}");
    let out_dir = topic.out_dir.map_or_else(
        || Path::new("target/topic-archives").join(&name),
        Path::to_path_buf,
    );
    refuse_unsafe(&out_dir)?;
    let folder = checkout.join(&out_dir);
    if folder.exists() {
        std::fs::remove_dir_all(&folder)
            .map_err(|error| format!("cannot clear {}: {error}", out_dir.display()))?;
    }
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot make {}: {error}", out_dir.display()))?;
    let into = |file: &str| folder.join(file);
    let bundle = into("topic.bundle").display().to_string();
    git::write_history(runner, checkout, &refs, &merge_base_sha, &folder)?;

    let created_at = OffsetDateTime::now_utc()
        .format(format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
        ))
        .map_err(|error| format!("cannot format the time: {error}"))?;
    let changed_files: Vec<String> = std::fs::read_to_string(into("changed-files.txt"))
        .map_err(|error| format!("cannot read changed-files.txt: {error}"))?
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let heads = git::git(runner, checkout, &["bundle", "list-heads", &bundle])?;
    let bundle_head_ref = heads
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();

    render::write_records(
        &refs,
        &Record {
            repository: topic.repository,
            actor: topic.actor,
            merge_base_sha: &merge_base_sha,
            commit_count,
            changed_files,
            created_at: &created_at,
            name: &name,
            bundle_head_ref,
            folder: &folder,
        },
    )?;
    let sums = archive::checksum_index(&folder)
        .map_err(|error| format!("cannot index {}: {error}", out_dir.display()))?;
    render::write(&into("SHA256SUMS"), &sums)?;
    Ok(Built {
        name,
        path: out_dir,
    })
}
