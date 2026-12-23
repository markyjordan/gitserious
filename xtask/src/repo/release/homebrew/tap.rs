//! GitHub Release identity validation and Homebrew tap repository orchestration.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::kit::archive;
use crate::kit::cmd::{self, Cmd};
use crate::repo::release::verify::regex;

use super::formula::{
    STABLE, declares, field, formula, mark_stable, pull_request_body, read_json, text,
};

static COMMIT_40: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9a-f]{40}$"));
static COMMIT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"));
static OWNER_NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$"));

/// A stable GitHub Release to check before Homebrew takes it, as the workflow gives it.
pub struct Identity<'a> {
    pub tag: &'a str,
    /// The source repository, as `owner/name`.
    pub repository: &'a str,
    pub manifest: &'a Path,
    /// `gh release view --json isDraft,isPrerelease,tagName,url` for the tag.
    pub metadata: &'a Path,
    /// The commit the tag points at.
    pub tag_commit: &'a str,
}

/// Checks the release is the published, stable one the bundle was built for, from the
/// tag's commit.
pub fn validate(identity: &Identity<'_>) -> Result<String, String> {
    let Identity {
        tag,
        repository,
        manifest,
        metadata,
        tag_commit,
    } = identity;
    if !STABLE.is_match(tag) {
        return Err(format!(
            "Homebrew requires a stable vX.Y.Z release; got {tag}."
        ));
    }
    if !OWNER_NAME.is_match(repository) {
        return Err(format!(
            "SOURCE_REPOSITORY must look like owner/name; got {repository}."
        ));
    }
    if !manifest.is_file() {
        return Err(format!(
            "Release manifest not found: {}.",
            manifest.display()
        ));
    }
    if !metadata.is_file() {
        return Err(format!(
            "GitHub Release metadata not found: {}.",
            metadata.display()
        ));
    }
    if !COMMIT.is_match(tag_commit) {
        return Err("TAG_COMMIT is not a full commit object ID.".to_owned());
    }
    let invalid = |error| format!("invalid release identity input: {error}");
    let manifest = read_json(manifest).map_err(invalid)?;
    let metadata = read_json(metadata).map_err(invalid)?;

    if field(&manifest, "release_tag").as_str() != Some(tag) {
        return Err(
            "release manifest tag does not match the requested Homebrew handoff".to_owned(),
        );
    }
    if field(&manifest, "release_mode").as_str() != Some("publish") {
        return Err("Homebrew requires a bundle assembled in publish mode".to_owned());
    }
    if field(&manifest, "workspace_version").as_str() != tag.strip_prefix('v') {
        return Err("release manifest workspace version does not match its stable tag".to_owned());
    }
    let source_commit = text(&manifest, "source_commit");
    if !COMMIT.is_match(source_commit) {
        return Err("release manifest source commit is invalid".to_owned());
    }
    if source_commit != *tag_commit {
        return Err(
            "stable tag commit does not match the release manifest source commit".to_owned(),
        );
    }

    if field(&metadata, "tagName").as_str() != Some(tag) {
        return Err("GitHub Release tag does not match the requested Homebrew handoff".to_owned());
    }
    if field(&metadata, "isDraft") != &Value::Bool(false) {
        return Err("Homebrew cannot consume a draft GitHub Release".to_owned());
    }
    if field(&metadata, "isPrerelease") != &Value::Bool(false) {
        return Err("Homebrew cannot consume a GitHub prerelease".to_owned());
    }
    if text(&metadata, "url") != format!("https://github.com/{repository}/releases/tag/{tag}") {
        return Err("GitHub Release URL does not match the source repository and tag".to_owned());
    }
    Ok(format!(
        "Validated stable GitHub Release {tag} at {tag_commit}."
    ))
}

/// A tap pull request to open or update for a published stable release, as the workflow
/// gives it.
pub struct Handoff<'a> {
    pub tag: &'a str,
    /// The source repository, as `owner/name`.
    pub source_repository: &'a str,
    /// The tap repository, as `owner/name`.
    pub tap_repository: &'a str,
    pub manifest: &'a Path,
    /// The folder holding the release's downloaded assets.
    pub asset_dir: &'a Path,
    /// A checkout of the tap.
    pub tap_dir: &'a Path,
    pub has_token: bool,
    pub has_gh: bool,
}

/// Checks the published assets are the ones the manifest names, by digest.
fn check_assets(manifest: &Value, handoff: &Handoff<'_>) -> Result<(), String> {
    if field(manifest, "release_tag").as_str() != Some(handoff.tag) {
        return Err("release manifest tag does not match the requested handoff".to_owned());
    }
    if !COMMIT_40.is_match(text(manifest, "source_commit")) {
        return Err("release manifest source commit is invalid".to_owned());
    }
    for entry in field(manifest, "targets").as_array().into_iter().flatten() {
        let filename = text(entry, "filename");
        let path = handoff.asset_dir.join(filename);
        if !path.is_file() {
            return Err(format!("missing published asset: {filename}"));
        }
        let digest = archive::sha256_file(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if digest != text(entry, "sha256") {
            return Err(format!("published asset checksum mismatch: {filename}"));
        }
    }
    Ok(())
}

/// Runs `git -C tap args` and keeps what it printed.
fn git(runner: &dyn Cmd, tap: &Path, args: &[&str]) -> Result<cmd::Output, String> {
    let mut all = vec![OsStr::new("-C"), tap.as_os_str()];
    all.extend(args.iter().map(OsStr::new));
    runner
        .run("git", &all)
        .map_err(|error| format!("cannot run git: {error}"))
}

/// Runs `git -C tap args` on this terminal, failing unless it succeeds.
fn git_shown(runner: &dyn Cmd, tap: &Path, args: &[&str]) -> Result<(), String> {
    let mut all = vec![OsStr::new("-C"), tap.as_os_str()];
    all.extend(args.iter().map(OsStr::new));
    cmd::succeed(runner, "git", &all)
}

/// Fetches the tap and checks out `branch` to put the release's formula on: the branch
/// as an earlier handoff left it, else main. Returns what to say instead when main already
/// has the release.
fn checkout_branch(
    runner: &dyn Cmd,
    tap: &Path,
    tag: &str,
    branch: &str,
    version: &str,
    rendered: &str,
) -> Result<Option<String>, String> {
    if !git(runner, tap, &["fetch", "--prune", "origin", "main", branch])?.success {
        git_shown(runner, tap, &["fetch", "--prune", "origin", "main"])?;
    }
    let main = git(runner, tap, &["show", "origin/main:Formula/gitserious.rb"])?;
    if main.success {
        match declares(&main.stdout, version, rendered) {
            Some(true) => {
                return Ok(Some(format!(
                    "Tap main already contains {tag} with the published digests."
                )));
            }
            Some(false) => {
                return Err(format!(
                    "Tap main already declares {version} with different published digests."
                ));
            }
            None => {}
        }
    }
    let remote_branch = format!("refs/remotes/origin/{branch}");
    if git(
        runner,
        tap,
        &["show-ref", "--verify", "--quiet", &remote_branch],
    )?
    .success
    {
        git_shown(
            runner,
            tap,
            &["switch", "-C", branch, &format!("origin/{branch}")],
        )?;
        let existing = git(
            runner,
            tap,
            &["show", &format!("origin/{branch}:Formula/gitserious.rb")],
        )?;
        if existing.success && declares(&existing.stdout, version, rendered) == Some(false) {
            return Err(format!(
                "Existing {branch} declares {version} with different published digests."
            ));
        }
    } else {
        git_shown(runner, tap, &["switch", "-C", branch, "origin/main"])?;
    }
    Ok(None)
}

/// Opens or updates the tap pull request putting the release's formula on the tap,
/// unless the tap's main already has it.
pub fn handoff(runner: &dyn Cmd, handoff: &Handoff<'_>) -> Result<String, String> {
    let Handoff {
        tag,
        source_repository,
        manifest,
        tap_dir: tap,
        ..
    } = handoff;
    if !STABLE.is_match(tag) {
        return Err(format!(
            "Homebrew handoff requires a stable vX.Y.Z tag; got {tag}."
        ));
    }
    if !tap.join(".git").is_dir() {
        return Err(format!(
            "TAP_DIR must be a Git checkout: {}.",
            tap.display()
        ));
    }
    if !manifest.is_file() {
        return Err(format!(
            "Release manifest not found: {}.",
            manifest.display()
        ));
    }
    if !handoff.has_gh {
        return Err("gh is required to open or update the tap pull request.".to_owned());
    }
    if !handoff.has_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required for the tap handoff.".to_owned());
    }
    let manifest = read_json(manifest)
        .map_err(|error| format!("cannot read {}: {error}", manifest.display()))?;
    let rendered = formula(&manifest)?;
    check_assets(&manifest, handoff)?;
    let version = text(&manifest, "workspace_version");
    let branch = format!("automation/gitserious-{tag}");
    let release_url = format!("https://github.com/{source_repository}/releases/tag/{tag}");

    if let Some(already) = checkout_branch(runner, tap, tag, &branch, version, &rendered)? {
        return Ok(already);
    }

    let formula_path = tap.join("Formula/gitserious.rb");
    let readme_path = tap.join("README.md");
    let write = |path: &Path, contents: &str| {
        std::fs::write(path, contents)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    };
    std::fs::create_dir_all(tap.join("Formula"))
        .map_err(|error| format!("cannot make the tap's Formula folder: {error}"))?;
    write(&formula_path, &rendered)?;
    let readme = std::fs::read_to_string(&readme_path)
        .map_err(|error| format!("cannot read {}: {error}", readme_path.display()))?;
    write(&readme_path, &mark_stable(&readme, tag, &release_url)?)?;

    git_shown(
        runner,
        tap,
        &["config", "user.name", "gitserious release automation"],
    )?;
    git_shown(
        runner,
        tap,
        &[
            "config",
            "user.email",
            "41898282+github-actions[bot]@users.noreply.github.com",
        ],
    )?;
    git_shown(runner, tap, &["add", "Formula/gitserious.rb", "README.md"])?;
    if !git(runner, tap, &["diff", "--cached", "--quiet"])?.success {
        git_shown(runner, tap, &["commit", "-m", &format!("gitserious {tag}")])?;
        git_shown(
            runner,
            tap,
            &["push", "origin", &format!("HEAD:refs/heads/{branch}")],
        )?;
    }
    let body = pull_request_body(&manifest, &release_url, source_repository, &rendered);
    open_pull_request(runner, handoff, &branch, &body)
}

/// Updates the tap's open pull request from `branch`, or opens one.
fn open_pull_request(
    runner: &dyn Cmd,
    handoff: &Handoff<'_>,
    branch: &str,
    body: &str,
) -> Result<String, String> {
    let Handoff {
        tag,
        tap_repository,
        ..
    } = handoff;
    let listed = runner
        .run(
            "gh",
            &[
                "pr",
                "list",
                "--repo",
                tap_repository,
                "--state",
                "open",
                "--head",
                branch,
                "--json",
                "number",
                "--jq",
                ".[0].number // empty",
            ]
            .map(OsStr::new),
        )
        .map_err(|error| format!("cannot run gh: {error}"))?;
    if !listed.success {
        return Err(format!("cannot list {tap_repository}'s pull requests"));
    }
    let body_file = tempfile::NamedTempFile::new()
        .map_err(|error| format!("cannot write the pull request body: {error}"))?;
    std::fs::write(body_file.path(), body)
        .map_err(|error| format!("cannot write the pull request body: {error}"))?;
    let title = format!("gitserious {tag}");
    let body_path = body_file.path().as_os_str();
    let number = listed.stdout.trim();
    if number.is_empty() {
        let args = [
            OsStr::new("pr"),
            OsStr::new("create"),
            OsStr::new("--repo"),
            OsStr::new(tap_repository),
            OsStr::new("--base"),
            OsStr::new("main"),
            OsStr::new("--head"),
            OsStr::new(branch),
            OsStr::new("--title"),
            OsStr::new(&title),
            OsStr::new("--body-file"),
            body_path,
        ];
        cmd::succeed(runner, "gh", &args)?;
        Ok(format!("Opened tap pull request for {tag}."))
    } else {
        let args = [
            OsStr::new("pr"),
            OsStr::new("edit"),
            OsStr::new(number),
            OsStr::new("--repo"),
            OsStr::new(tap_repository),
            OsStr::new("--title"),
            OsStr::new(&title),
            OsStr::new("--body-file"),
            body_path,
        ];
        cmd::succeed(runner, "gh", &args)?;
        Ok(format!("Updated tap pull request #{number} for {tag}."))
    }
}
