//! Git ref resolution, PR fetching, and bundle/diff/log export for topic archives.

use std::ffi::OsStr;
use std::path::Path;

use serde_json::Value;

use crate::kit::cmd::{self, Cmd};

use super::{Head, Topic};

/// The refs and commits one archive records.
pub(super) struct Refs {
    pub pr_number: String,
    pub pull_request_url: String,
    pub base_ref: String,
    pub head_ref: String,
    pub head_repository: String,
    /// The head's revision in the checkout, to bundle.
    pub head_rev: String,
    pub base_sha: String,
    pub head_sha: String,
}

pub(super) fn git(runner: &dyn Cmd, checkout: &Path, args: &[&str]) -> Result<String, String> {
    let args: Vec<&OsStr> = [OsStr::new("-C"), checkout.as_os_str()]
        .into_iter()
        .chain(args.iter().map(OsStr::new))
        .collect();
    let output = match runner.run("git", &args) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("git is required".to_owned());
        }
        Err(error) => return Err(format!("cannot run git: {error}")),
        Ok(output) => output,
    };
    if !output.success {
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("git", &args),
            output.stderr.trim()
        ));
    }
    Ok(output.stdout.trim_end().to_owned())
}

fn commit(runner: &dyn Cmd, checkout: &Path, rev: &str) -> Result<String, String> {
    git(
        runner,
        checkout,
        &["rev-parse", &format!("{rev}^{{commit}}")],
    )
}

fn text<'a>(pull: &'a Value, pointer: &str) -> &'a str {
    pull.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or("null")
}

/// The refs of pull request `number`, as GitHub names them and as fetched from `origin`.
fn pull_refs(runner: &dyn Cmd, topic: &Topic<'_>, number: &str) -> Result<Refs, String> {
    let Topic {
        checkout,
        repository,
        ..
    } = *topic;
    let path = format!("repos/{repository}/pulls/{number}");
    let output = match runner.run("gh", &[OsStr::new("api"), OsStr::new(&path)]) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("gh is required".to_owned());
        }
        Err(error) => return Err(format!("cannot run gh: {error}")),
        Ok(output) if !output.success => {
            return Err(format!("`gh api {path}` failed: {}", output.stderr.trim()));
        }
        Ok(output) => output,
    };
    let pull: Value = serde_json::from_str(&output.stdout)
        .map_err(|error| format!("cannot read pull request #{number}: {error}"))?;
    if text(&pull, "/base/ref") != "dev" {
        return Err(format!("PR #{number} must target dev"));
    }
    let api_head_sha = text(&pull, "/head/sha");
    if api_head_sha.len() != 40 || !api_head_sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("PR head SHA is invalid".to_owned());
    }

    git(
        runner,
        checkout,
        &[
            "fetch",
            "--no-tags",
            "origin",
            "+refs/heads/dev:refs/remotes/origin/dev",
        ],
    )?;
    let head_rev = format!("refs/remotes/pr/{number}/head");
    git(
        runner,
        checkout,
        &[
            "fetch",
            "--no-tags",
            "origin",
            &format!("pull/{number}/head:{head_rev}"),
        ],
    )?;
    let head_sha = commit(runner, checkout, &head_rev)?;
    if head_sha != api_head_sha {
        return Err("fetched PR head differs from GitHub metadata".to_owned());
    }
    Ok(Refs {
        pr_number: number.to_owned(),
        pull_request_url: text(&pull, "/html_url").to_owned(),
        base_ref: "dev".to_owned(),
        head_ref: text(&pull, "/head/ref").to_owned(),
        head_repository: text(&pull, "/head/repo/full_name").to_owned(),
        base_sha: commit(runner, checkout, "refs/remotes/origin/dev")?,
        head_rev,
        head_sha,
    })
}

pub(super) fn refs(runner: &dyn Cmd, topic: &Topic<'_>) -> Result<Refs, String> {
    match topic.head {
        Head::Local(head_ref) => Ok(Refs {
            pr_number: topic.pr_number.unwrap_or("local").to_owned(),
            pull_request_url: String::new(),
            base_ref: topic.base_ref.to_owned(),
            head_ref: head_ref.to_owned(),
            head_repository: topic.repository.to_owned(),
            head_rev: head_ref.to_owned(),
            base_sha: commit(runner, topic.checkout, topic.base_ref)?,
            head_sha: commit(runner, topic.checkout, head_ref)?,
        }),
        Head::Pull { number, has_token } => {
            if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("PR_NUMBER must be numeric".to_owned());
            }
            if !has_token {
                return Err("GitHub token is required".to_owned());
            }
            pull_refs(runner, topic, number)
        }
    }
}

/// The topic's commits as a bundle from `merge_base_sha`, and their log, diff, stat, and
/// changed files, in `folder`.
pub(super) fn write_history(
    runner: &dyn Cmd,
    checkout: &Path,
    refs: &Refs,
    merge_base_sha: &str,
    folder: &Path,
) -> Result<(), String> {
    let into = |file: &str| folder.join(file);
    let range = format!("{merge_base_sha}..{}", refs.head_sha);
    let output = |file: &str| format!("--output={}", into(file).display());

    let bundle = into("topic.bundle").display().to_string();
    git(
        runner,
        checkout,
        &[
            "bundle",
            "create",
            &bundle,
            &refs.head_rev,
            &format!("^{merge_base_sha}"),
        ],
    )?;
    git(
        runner,
        checkout,
        &[
            "log",
            "--reverse",
            "--date=iso-strict",
            "--pretty=format:%H%x09%aI%x09%an%x09%s",
            &output("commit-log.txt"),
            &range,
        ],
    )?;
    for (file, form) in [
        ("diff.patch", "--binary"),
        ("stat.txt", "--stat"),
        ("changed-files.txt", "--name-status"),
    ] {
        git(
            runner,
            checkout,
            &["diff", form, &output(file), merge_base_sha, &refs.head_sha],
        )?;
    }
    Ok(())
}
