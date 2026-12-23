//! Publishing the downloads badge JSON to the `status` branch.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cmd::Cmd;

use super::fetch;

const BRANCH: &str = "status";

/// Hands git `GH_TOKEN` when it asks, so the token never enters argv or a credential file.
const TOKEN_HELPER: &str = "credential.helper=!f() { test \"$1\" = get && \
    printf \"username=x-access-token\\npassword=%s\\n\" \"$GH_TOKEN\"; }; f";

/// Where the count is read from and published to, as the workflow step gives it.
pub struct Status<'a> {
    /// `owner/name`.
    pub repository: &'a str,
    /// `https://github.com`, or another server holding the repository.
    pub server_url: &'a str,
    /// Whether `GH_TOKEN` is set, which gh and the push read themselves.
    pub has_token: bool,
    /// An empty folder to clone the status branch into.
    pub work: &'a Path,
}

/// Runs git in `checkout` alone, failing unless it succeeds. The explicit folders outrank a
/// caller's `GIT_DIR` and `GIT_WORK_TREE`.
fn git(runner: &dyn Cmd, checkout: &Path, args: &[&str]) -> Result<String, String> {
    let git_dir = format!("--git-dir={}", checkout.join(".git").display());
    let work_tree = format!("--work-tree={}", checkout.display());
    let mut all = vec![
        OsStr::new("-C"),
        checkout.as_os_str(),
        OsStr::new(&git_dir),
        OsStr::new(&work_tree),
        OsStr::new("-c"),
        OsStr::new("credential.helper="),
        OsStr::new("-c"),
        OsStr::new(TOKEN_HELPER),
    ];
    all.extend(args.iter().map(OsStr::new));
    let output = runner
        .run("git", &all)
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.success {
        return Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            output.stderr.trim()
        ));
    }
    Ok(output.stdout)
}

/// Counts gitserious's installs and commits the badge to the `status` branch when the count
/// changed. Says what it did.
pub fn publish(runner: &dyn Cmd, status: &Status<'_>) -> Result<String, String> {
    let Status {
        repository,
        server_url,
        has_token,
        work,
    } = *status;
    if !has_token {
        return Err("GH_TOKEN must hold a token that can push the status branch".to_owned());
    }
    if repository.is_empty() {
        return Err("GITHUB_REPOSITORY must name the OWNER/REPO to count".to_owned());
    }
    let (badge, message) = fetch::fetch_badge(runner, repository)?;

    let remote = format!("{server_url}/{repository}.git");
    let checkout = work.join(BRANCH);
    std::fs::create_dir_all(&checkout)
        .map_err(|error| format!("cannot make {}: {error}", checkout.display()))?;
    let git = |args: &[&str]| git(runner, &checkout, args);
    git(&["init", "-q", "-b", BRANCH])?;
    let mut said = Vec::new();
    let branch_ref = format!("refs/heads/{BRANCH}");
    if git(&["ls-remote", "--heads", &remote, &branch_ref])?.is_empty() {
        said.push(format!("Creating the {BRANCH} branch."));
    } else {
        git(&["fetch", "-q", &remote, &branch_ref])?;
        git(&["reset", "-q", "--hard", "FETCH_HEAD"])?;
    }

    let file = checkout.join("downloads.json");
    std::fs::write(&file, badge)
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    git(&["add", "downloads.json"])?;
    if git(&["diff", "--cached", "--name-only"])?.is_empty() {
        return Ok(format!(
            "Downloads unchanged at {message}; nothing to publish."
        ));
    }
    git(&[
        "-c",
        "user.name=github-actions[bot]",
        "-c",
        "user.email=41898282+github-actions[bot]@users.noreply.github.com",
        "commit",
        "-q",
        "-m",
        &format!("Update downloads to {message}"),
    ])?;
    git(&["push", "-q", &remote, &format!("HEAD:{branch_ref}")])?;
    said.push(format!("Published downloads {message} to {BRANCH}."));
    Ok(said.join("\n"))
}
