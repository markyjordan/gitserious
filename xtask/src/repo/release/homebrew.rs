//! The Homebrew handoff of a stable release: its formula, the check that the GitHub
//! Release is the one the bundle was built for, and the tap pull request.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::TARGETS;
use super::verify::{DIGEST, listed, regex, shown};
use crate::kit::archive;
use crate::kit::cmd::{self, Cmd};

const REPOSITORY: &str = "https://github.com/markyjordan/gitserious";

static STABLE: LazyLock<Regex> = LazyLock::new(|| regex(r"^v([0-9]+\.[0-9]+\.[0-9]+)$"));
static COMMIT_40: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9a-f]{40}$"));
static COMMIT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"));
static OWNER_NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$"));
static FORMULA_DIGEST: LazyLock<Regex> = LazyLock::new(|| regex(r#"sha256 "([0-9a-f]{64})""#));

/// A manifest value as Python's `repr()` prints it.
fn repr(value: &Value) -> String {
    match value {
        Value::String(text) => format!("'{text}'"),
        other => shown(other),
    }
}

fn field<'a>(object: &'a Value, name: &str) -> &'a Value {
    object.get(name).unwrap_or(&Value::Null)
}

fn text<'a>(object: &'a Value, name: &str) -> &'a str {
    field(object, name).as_str().unwrap_or_default()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let read = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&read).map_err(|error| error.to_string())
}

/// The formula for the stable release `manifest` describes, refusing a manifest that is
/// not exactly the six release targets with their names and digests.
pub fn formula(manifest: &Value) -> Result<String, String> {
    let tag_value = manifest
        .get("release_tag")
        .cloned()
        .unwrap_or(Value::from(""));
    let tag = tag_value.as_str().unwrap_or_default();
    let Some(version) = STABLE.captures(tag).map(|found| found[1].to_owned()) else {
        return Err(format!(
            "Homebrew formulas require a stable vX.Y.Z manifest; got {}",
            repr(&tag_value)
        ));
    };
    if field(manifest, "workspace_version").as_str() != Some(version.as_str()) {
        return Err("manifest workspace version does not match its stable tag".to_owned());
    }
    let mut digests = BTreeMap::new();
    for entry in field(manifest, "targets").as_array().into_iter().flatten() {
        let target = shown(field(entry, "target"));
        if digests.contains_key(&target) {
            return Err(format!("duplicate target in manifest: {target}"));
        }
        if !TARGETS.contains(&target.as_str()) {
            return Err(format!("unexpected target in manifest: {target}"));
        }
        let extension = if target.contains("-windows-") {
            "zip"
        } else {
            "tar.gz"
        };
        if text(entry, "filename") != format!("gitserious-{version}-{target}.{extension}") {
            return Err(format!("unexpected filename for {target}"));
        }
        let digest = text(entry, "sha256");
        if !DIGEST.is_match(digest) {
            return Err(format!("invalid SHA256 for {target}"));
        }
        digests.insert(
            target,
            (text(entry, "filename").to_owned(), digest.to_owned()),
        );
    }
    let mut missing: Vec<String> = TARGETS
        .iter()
        .filter(|target| !digests.contains_key(**target))
        .map(|target| (*target).to_owned())
        .collect();
    if !missing.is_empty() {
        missing.sort();
        return Err(format!(
            "manifest is missing required targets: {}",
            listed(&missing)
        ));
    }
    let url = |target: &str| format!("{REPOSITORY}/releases/download/{tag}/{}", digests[target].0);
    let sha = |target: &str| digests[target].1.clone();
    Ok(format!(
        r#"class Gitserious < Formula
  desc "Semantic Git policy CLI for humans and agents"
  homepage "{REPOSITORY}"
  version "{version}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    depends_on arch: :arm64

    on_arm do
      url "{}"
      sha256 "{}"
    end
  end

  on_linux do
    on_intel do
      url "{}"
      sha256 "{}"
    end
  end

  def install
    bin.install "gitserious"
    man1.install Dir["man/man1/*.1"]
    bash_completion.install "completions/gitserious.bash" => "gitserious"
    zsh_completion.install "completions/_gitserious"
    fish_completion.install "completions/gitserious.fish"
  end

  test do
    system bin/"gitserious"
  end
end
"#,
        url("aarch64-apple-darwin"),
        sha("aarch64-apple-darwin"),
        url("x86_64-unknown-linux-gnu"),
        sha("x86_64-unknown-linux-gnu"),
    ))
}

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

/// The sorted digests a formula declares.
fn declared_digests(formula: &str) -> Vec<&str> {
    let mut digests: Vec<&str> = FORMULA_DIGEST
        .captures_iter(formula)
        .filter_map(|found| found.get(1).map(|digest| digest.as_str()))
        .collect();
    digests.sort_unstable();
    digests
}

/// Whether `existing` declares `version`, and if so whether with `rendered`'s digests.
fn declares(existing: &str, version: &str, rendered: &str) -> Option<bool> {
    existing
        .contains(&format!("version \"{version}\""))
        .then(|| declared_digests(existing) == declared_digests(rendered))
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

/// The README with the gitserious registry row marking `tag` stable.
fn mark_stable(readme: &str, tag: &str, release_url: &str) -> Result<String, String> {
    let mut lines: Vec<String> = readme.lines().map(str::to_owned).collect();
    let row = lines
        .iter_mut()
        .find(|line| line.starts_with("| `gitserious` |"))
        .ok_or("README tap registry has no gitserious row")?;
    let mut cells: Vec<String> = row
        .trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect();
    if cells.len() != 5 {
        return Err("unexpected gitserious tap registry row".to_owned());
    }
    cells[3] = format!("Stable [{tag}]({release_url}) available");
    *row = format!("| {} |", cells.join(" | "));
    Ok(lines.join("\n") + "\n")
}

/// The tap pull request's body: the release, its commit, the assets the formula installs,
/// and how to check them.
fn pull_request_body(manifest: &Value, release_url: &str, source: &str, formula: &str) -> String {
    let tag = text(manifest, "release_tag");
    let rows: Vec<String> = field(manifest, "targets")
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| formula.contains(text(entry, "sha256")))
        .map(|entry| {
            format!(
                "| `{}` | `{}` | `{}` |\n",
                text(entry, "target"),
                text(entry, "filename"),
                text(entry, "sha256")
            )
        })
        .collect();
    format!(
        "Updates `gitserious` to [{tag}]({release_url}).\n\nSource commit: `{}`\n\n\
         | Target | Asset | SHA256 |\n| --- | --- | --- |\n{}\nVerification:\n\n\
         ```sh\ngh release download {tag} --repo {source}\nshasum -a 256 -c SHA256SUMS\n\
         gh attestation verify release-manifest.json --repo {source}\n\
         brew install markyjordan/tap/gitserious\nbrew test markyjordan/tap/gitserious\n```\n",
        text(manifest, "source_commit"),
        rows.concat()
    )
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

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;
    use crate::kit::cmd::{Fake, Output, RealGit};

    /// A change to one manifest, or to a manifest and its release metadata.
    type Edit = dyn Fn(&mut Value);
    type EditBoth = dyn Fn(&mut Value, &mut Value);
    /// A change to a tap before a handoff, and to the handoff request.
    type Setup = dyn Fn(&Tap) -> io::Result<()>;
    type Change = dyn Fn(&mut Handoff<'_>);

    const FORMULA: &str = r#"class Gitserious < Formula
  desc "Semantic Git policy CLI for humans and agents"
  homepage "https://github.com/markyjordan/gitserious"
  version "0.1.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    depends_on arch: :arm64

    on_arm do
      url "https://github.com/markyjordan/gitserious/releases/download/v0.1.0/gitserious-0.1.0-aarch64-apple-darwin.tar.gz"
      sha256 "3333333333333333333333333333333333333333333333333333333333333333"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/markyjordan/gitserious/releases/download/v0.1.0/gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "1111111111111111111111111111111111111111111111111111111111111111"
    end
  end

  def install
    bin.install "gitserious"
    man1.install Dir["man/man1/*.1"]
    bash_completion.install "completions/gitserious.bash" => "gitserious"
    zsh_completion.install "completions/_gitserious"
    fish_completion.install "completions/gitserious.fish"
  end

  test do
    system bin/"gitserious"
  end
end
"#;

    /// A stable manifest whose targets carry repeated-digit digests, in the order the
    /// shell fixture listed them.
    fn manifest() -> Value {
        let digits = ["1", "5", "6", "2", "3", "4"];
        let targets: Vec<Value> = TARGETS
            .iter()
            .zip(digits)
            .map(|(target, digit)| {
                let extension = if target.contains("-windows-") {
                    "zip"
                } else {
                    "tar.gz"
                };
                json!({
                    "target": target,
                    "filename": format!("gitserious-0.1.0-{target}.{extension}"),
                    "sha256": digit.repeat(64),
                })
            })
            .collect();
        json!({"release_tag": "v0.1.0", "workspace_version": "0.1.0", "targets": targets})
    }

    #[test]
    fn the_formula_installs_the_arm_mac_and_gnu_linux_archives_alone() {
        assert_eq!(formula(&manifest()).as_deref(), Ok(FORMULA));
    }

    #[test]
    fn a_manifest_other_than_the_six_release_targets_has_no_formula() {
        let all = "['aarch64-apple-darwin', 'aarch64-unknown-linux-musl', 'x86_64-apple-darwin', \
                   'x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu', 'x86_64-unknown-linux-musl']";
        let cases: [(&str, &Edit, String); 13] = [
            ("a prerelease", &|m| m["release_tag"] = json!("v0.1.0-rc1"),
                "Homebrew formulas require a stable vX.Y.Z manifest; got 'v0.1.0-rc1'".to_owned()),
            ("no tag", &|m| { m.as_object_mut().map(|m| m.remove("release_tag")); },
                "Homebrew formulas require a stable vX.Y.Z manifest; got ''".to_owned()),
            ("a numeric tag", &|m| m["release_tag"] = json!(1),
                "Homebrew formulas require a stable vX.Y.Z manifest; got 1".to_owned()),
            ("another workspace version", &|m| m["workspace_version"] = json!("0.1.1"),
                "manifest workspace version does not match its stable tag".to_owned()),
            ("a target listed twice", &|m| {
                let first = m["targets"][0].clone();
                if let Some(targets) = m["targets"].as_array_mut() {
                    targets.push(first);
                }
            }, "duplicate target in manifest: x86_64-unknown-linux-gnu".to_owned()),
            ("an unknown target", &|m| m["targets"][2]["target"] = json!("riscv64gc-unknown-linux-gnu"),
                "unexpected target in manifest: riscv64gc-unknown-linux-gnu".to_owned()),
            ("a target with no name", &|m| { m["targets"][2].as_object_mut().map(|t| t.remove("target")); },
                "unexpected target in manifest: None".to_owned()),
            ("another version's filename", &|m| {
                m["targets"][4]["filename"] = json!("gitserious-0.0.9-aarch64-apple-darwin.tar.gz");
            }, "unexpected filename for aarch64-apple-darwin".to_owned()),
            ("a Windows tarball", &|m| {
                m["targets"][5]["filename"] = json!("gitserious-0.1.0-x86_64-pc-windows-msvc.tar.gz");
            }, "unexpected filename for x86_64-pc-windows-msvc".to_owned()),
            ("an uppercase digest", &|m| m["targets"][0]["sha256"] = json!("A".repeat(64)),
                "invalid SHA256 for x86_64-unknown-linux-gnu".to_owned()),
            ("a short digest", &|m| m["targets"][3]["sha256"] = json!("2".repeat(63)),
                "invalid SHA256 for x86_64-apple-darwin".to_owned()),
            ("two missing targets", &|m| { if let Some(targets) = m["targets"].as_array_mut() {
                    targets.truncate(4);
                } },
                "manifest is missing required targets: ['aarch64-apple-darwin', 'x86_64-pc-windows-msvc']".to_owned()),
            ("no targets", &|m| { m.as_object_mut().map(|m| m.remove("targets")); },
                format!("manifest is missing required targets: {all}")),
        ];
        for (name, edit, message) in cases {
            let mut broken = manifest();
            edit(&mut broken);
            assert_eq!(formula(&broken), Err(message), "{name}");
        }
    }

    const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// The manifest and release metadata of a published stable release, after `edit`.
    fn identity_files(
        edit: &dyn Fn(&mut Value, &mut Value),
    ) -> io::Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let folder = tempfile::tempdir()?;
        let mut manifest = json!({
            "release_tag": "v0.1.0", "release_mode": "publish",
            "source_commit": COMMIT, "workspace_version": "0.1.0",
        });
        let mut metadata = json!({
            "tagName": "v0.1.0", "isDraft": false, "isPrerelease": false,
            "url": "https://github.com/markyjordan/gitserious/releases/tag/v0.1.0",
        });
        edit(&mut manifest, &mut metadata);
        let (manifest_path, metadata_path) = (
            folder.path().join("manifest.json"),
            folder.path().join("metadata.json"),
        );
        std::fs::write(&manifest_path, manifest.to_string())?;
        std::fs::write(&metadata_path, metadata.to_string())?;
        Ok((folder, manifest_path, metadata_path))
    }

    fn validated<'a>(
        manifest: &'a Path,
        metadata: &'a Path,
        change: &dyn Fn(&mut Identity<'a>),
    ) -> Result<String, String> {
        let mut identity = Identity {
            tag: "v0.1.0",
            repository: "markyjordan/gitserious",
            manifest,
            metadata,
            tag_commit: COMMIT,
        };
        change(&mut identity);
        validate(&identity)
    }

    #[test]
    fn the_published_stable_release_is_validated_at_its_commit() -> io::Result<()> {
        let (_folder, manifest, metadata) = identity_files(&|_, _| {})?;
        assert_eq!(
            validated(&manifest, &metadata, &|_| {}),
            Ok(format!(
                "Validated stable GitHub Release v0.1.0 at {COMMIT}."
            ))
        );
        let sha256 = "c".repeat(64);
        let (_folder, manifest, metadata) =
            identity_files(&|m, _| m["source_commit"] = json!("c".repeat(64)))?;
        assert!(
            validated(&manifest, &metadata, &|identity| identity.tag_commit =
                &sha256)
            .is_ok()
        );
        Ok(())
    }

    #[test]
    fn a_request_for_another_release_is_refused_before_reading_it() -> io::Result<()> {
        let (folder, manifest, metadata) = identity_files(&|_, _| {})?;
        let missing = folder.path().join("missing.json");
        let uppercase = "A".repeat(40);
        let refused = |change: &dyn Fn(&mut Identity<'_>)| validated(&manifest, &metadata, change);
        assert_eq!(
            refused(&|i| i.tag = "v0.1.0-rc1"),
            Err("Homebrew requires a stable vX.Y.Z release; got v0.1.0-rc1.".to_owned())
        );
        assert_eq!(
            refused(&|i| i.repository = "gitserious"),
            Err("SOURCE_REPOSITORY must look like owner/name; got gitserious.".to_owned())
        );
        assert_eq!(
            refused(&|i| i.repository = "https://github.com/markyjordan/gitserious"),
            Err("SOURCE_REPOSITORY must look like owner/name; got https://github.com/markyjordan/gitserious.".to_owned())
        );
        assert_eq!(
            validated(&missing, &metadata, &|_| {}),
            Err(format!(
                "Release manifest not found: {}.",
                missing.display()
            ))
        );
        assert_eq!(
            validated(&manifest, &missing, &|_| {}),
            Err(format!(
                "GitHub Release metadata not found: {}.",
                missing.display()
            ))
        );
        assert_eq!(
            refused(&|i| i.tag_commit = "aaaaaaa"),
            Err("TAG_COMMIT is not a full commit object ID.".to_owned())
        );
        assert_eq!(
            validated(&manifest, &metadata, &|i| i.tag_commit = &uppercase),
            Err("TAG_COMMIT is not a full commit object ID.".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_release_other_than_the_one_built_is_refused_by_name() -> io::Result<()> {
        let cases: [(&EditBoth, &str); 12] = [
            (
                &|m, _| m["release_tag"] = json!("v0.1.1"),
                "release manifest tag does not match the requested Homebrew handoff",
            ),
            (
                &|m, _| m["release_mode"] = json!("dry-run"),
                "Homebrew requires a bundle assembled in publish mode",
            ),
            (
                &|m, _| m["workspace_version"] = json!("0.1.1"),
                "release manifest workspace version does not match its stable tag",
            ),
            (
                &|m, _| m["source_commit"] = json!("aaaaaaa"),
                "release manifest source commit is invalid",
            ),
            (
                &|m, _| m["source_commit"] = json!("b".repeat(40)),
                "stable tag commit does not match the release manifest source commit",
            ),
            (
                &|_, r| r["tagName"] = json!("v0.1.1"),
                "GitHub Release tag does not match the requested Homebrew handoff",
            ),
            (
                &|_, r| r["isDraft"] = json!(true),
                "Homebrew cannot consume a draft GitHub Release",
            ),
            (
                &|_, r| {
                    r.as_object_mut().map(|r| r.remove("isDraft"));
                },
                "Homebrew cannot consume a draft GitHub Release",
            ),
            (
                &|_, r| r["isPrerelease"] = json!(true),
                "Homebrew cannot consume a GitHub prerelease",
            ),
            (
                &|_, r| r["url"] = json!("https://github.com/other/project/releases/tag/v0.1.0"),
                "GitHub Release URL does not match the source repository and tag",
            ),
            (
                &|m, _| *m = json!("not an object"),
                "release manifest tag does not match the requested Homebrew handoff",
            ),
            (
                &|_, r| r["isPrerelease"] = json!(0),
                "Homebrew cannot consume a GitHub prerelease",
            ),
        ];
        for (edit, message) in cases {
            let (_folder, manifest, metadata) = identity_files(edit)?;
            assert_eq!(
                validated(&manifest, &metadata, &|_| {}),
                Err(message.to_owned())
            );
        }
        let (_folder, manifest, metadata) = identity_files(&|_, _| {})?;
        std::fs::write(&manifest, "{\"release_tag\":")?;
        let refused = validated(&manifest, &metadata, &|_| {});
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.starts_with("invalid release identity input: ")),
            "{refused:?}"
        );
        Ok(())
    }

    /// A tap checkout and its remote, whose main holds a README with `row`, and published
    /// assets with a manifest naming them.
    struct Tap {
        _folder: tempfile::TempDir,
        checkout: PathBuf,
        origin: PathBuf,
        assets: PathBuf,
        manifest: PathBuf,
    }

    const ROW: &str = "| `gitserious` | Semantic Git policy CLI for humans and agents | source | Candidate only | install |";

    impl Tap {
        fn new(row: &str) -> io::Result<Self> {
            let folder = tempfile::tempdir()?;
            let assets = folder.path().join("assets");
            let tap = Self {
                checkout: folder.path().join("tap"),
                origin: folder.path().join("origin.git"),
                manifest: assets.join("release-manifest.json"),
                assets,
                _folder: folder,
            };
            std::fs::create_dir_all(tap.checkout())?;
            std::fs::write(
                tap.checkout().join("README.md"),
                format!(
                    "# Homebrew Tap\n\n## Tap Registry Table\n\n| Formula | Description | Source | Status | Install |\n| --- | --- | --- | --- | --- |\n{row}\n"
                ),
            )?;
            tap.git(&["init", "-q", "-b", "main"])?;
            tap.git(&["add", "README.md"])?;
            tap.git(&["commit", "-qm", "tap main"])?;
            tap.git(&["init", "-q", "--bare", &tap.origin().display().to_string()])?;
            tap.git(&[
                "remote",
                "add",
                "origin",
                &tap.origin().display().to_string(),
            ])?;
            tap.git(&["push", "-q", "-u", "origin", "main"])?;
            let assets = tap.assets();
            std::fs::create_dir_all(&assets)?;
            let mut targets = Vec::new();
            for target in TARGETS {
                let extension = if target.contains("-windows-") {
                    "zip"
                } else {
                    "tar.gz"
                };
                let name = format!("gitserious-0.1.0-{target}.{extension}");
                std::fs::write(assets.join(&name), format!("{target}.{extension}\n"))?;
                targets.push(json!({
                    "target": target,
                    "filename": name,
                    "sha256": archive::sha256_file(&assets.join(&name))?,
                }));
            }
            let manifest = json!({
                "release_tag": "v0.1.0", "workspace_version": "0.1.0",
                "source_commit": "a".repeat(40), "targets": targets,
            });
            std::fs::write(tap.manifest(), manifest.to_string())?;
            Ok(tap)
        }

        fn checkout(&self) -> PathBuf {
            self.checkout.clone()
        }

        fn origin(&self) -> PathBuf {
            self.origin.clone()
        }

        fn assets(&self) -> PathBuf {
            self.assets.clone()
        }

        fn manifest(&self) -> PathBuf {
            self.manifest.clone()
        }

        /// Runs git in the checkout, as a fixture identity, without the caller's repository.
        fn git(&self, args: &[&str]) -> io::Result<String> {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(self.checkout())
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                ])
                .args(args)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other(format!(
                    "git {args:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                )));
            }
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        }

        /// The formula a branch of the remote holds.
        fn formula_on(&self, branch: &str) -> io::Result<String> {
            self.git(&["fetch", "-q", "origin"])?;
            self.git(&["show", &format!("origin/{branch}:Formula/gitserious.rb")])
        }

        /// Commits `formula` to `branch` of the remote, from main or the branch as it is.
        fn push_formula(&self, branch: &str, formula: &str) -> io::Result<()> {
            self.git(&["fetch", "-q", "origin"])?;
            let start = if self
                .git(&["rev-parse", "--verify", "-q", &format!("origin/{branch}")])
                .is_ok()
            {
                format!("origin/{branch}")
            } else {
                "origin/main".to_owned()
            };
            self.git(&["switch", "-q", "-C", "scratch", &start])?;
            std::fs::create_dir_all(self.checkout().join("Formula"))?;
            std::fs::write(self.checkout().join("Formula/gitserious.rb"), formula)?;
            self.git(&["add", "Formula/gitserious.rb"])?;
            self.git(&["commit", "-qm", "formula"])?;
            self.git(&["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")])?;
            self.git(&["switch", "-q", "main"])?;
            Ok(())
        }

        fn rendered(&self) -> io::Result<String> {
            let manifest: Value = serde_json::from_str(&std::fs::read_to_string(self.manifest())?)?;
            formula(&manifest).map_err(io::Error::other)
        }

        fn hand_off<'a>(
            &'a self,
            runner: &RealGit,
            change: &dyn Fn(&mut Handoff<'a>),
        ) -> Result<String, String> {
            let mut request = Handoff {
                tag: "v0.1.0",
                source_repository: "markyjordan/gitserious",
                tap_repository: "markyjordan/homebrew-tap",
                manifest: &self.manifest,
                asset_dir: &self.assets,
                tap_dir: &self.checkout,
                has_token: true,
                has_gh: true,
            };
            change(&mut request);
            handoff(runner, &request)
        }
    }

    /// `formula` with its first digest replaced.
    fn with_other_digest(formula: &str) -> String {
        let first = formula.find("sha256 \"").map_or(0, |at| at + 8);
        formula.replacen(&formula[first..first + 64], &"f".repeat(64), 1)
    }

    /// gh answering `gh pr list` with `open`, an open pull request's number or nothing.
    fn gh(open: &str) -> RealGit {
        let says = |stdout: &str| Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        };
        RealGit(Fake::new(vec![
            ("gh", says("")),
            ("gh pr list", says(open)),
        ]))
    }

    fn pull_request_calls(runner: &RealGit) -> Vec<String> {
        runner
            .0
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("gh pr create") || call.starts_with("gh pr edit"))
            .collect()
    }

    #[test]
    fn the_handoff_opens_a_pull_request_from_a_versioned_branch() -> io::Result<()> {
        let tap = Tap::new(ROW)?;
        let runner = gh("");

        assert_eq!(
            tap.hand_off(&runner, &|_| {}),
            Ok("Opened tap pull request for v0.1.0.".to_owned())
        );
        assert_eq!(
            tap.formula_on("automation/gitserious-v0.1.0")?,
            tap.rendered()?
        );
        assert!(
            tap.git(&["show", "origin/main:Formula/gitserious.rb"])
                .is_err(),
            "main changed"
        );
        assert_eq!(
            tap.git(&["show", "origin/automation/gitserious-v0.1.0:README.md"])?
                .lines()
                .last(),
            Some(
                "| `gitserious` | Semantic Git policy CLI for humans and agents | source | Stable [v0.1.0](https://github.com/markyjordan/gitserious/releases/tag/v0.1.0) available | install |"
            )
        );
        assert_eq!(
            tap.git(&[
                "log",
                "-1",
                "--format=%an <%ae> %s",
                "origin/automation/gitserious-v0.1.0"
            ])?
            .trim(),
            "gitserious release automation <41898282+github-actions[bot]@users.noreply.github.com> gitserious v0.1.0"
        );
        let calls = pull_request_calls(&runner);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(
            calls[0].starts_with("gh pr create --repo markyjordan/homebrew-tap --base main --head automation/gitserious-v0.1.0 --title gitserious v0.1.0 --body-file "),
            "{calls:?}"
        );

        let again = gh("7");
        assert_eq!(
            tap.hand_off(&again, &|_| {}),
            Ok("Updated tap pull request #7 for v0.1.0.".to_owned())
        );
        let calls = pull_request_calls(&again);
        assert!(calls.len() == 1 && calls[0].starts_with("gh pr edit 7 --repo markyjordan/homebrew-tap --title gitserious v0.1.0 --body-file "), "{calls:?}");
        Ok(())
    }

    #[test]
    fn the_pull_request_lists_the_assets_the_formula_installs() -> io::Result<()> {
        let tap = Tap::new(ROW)?;
        let manifest: Value = serde_json::from_str(&std::fs::read_to_string(tap.manifest())?)?;
        let digest = |name: &str| archive::sha256_file(&tap.assets().join(name));
        let expected = format!(
            "Updates `gitserious` to [v0.1.0](https://github.com/markyjordan/gitserious/releases/tag/v0.1.0).\n\n\
             Source commit: `{}`\n\n| Target | Asset | SHA256 |\n| --- | --- | --- |\n\
             | `x86_64-unknown-linux-gnu` | `gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz` | `{}` |\n\
             | `aarch64-apple-darwin` | `gitserious-0.1.0-aarch64-apple-darwin.tar.gz` | `{}` |\n\n\
             Verification:\n\n```sh\ngh release download v0.1.0 --repo markyjordan/gitserious\n\
             shasum -a 256 -c SHA256SUMS\ngh attestation verify release-manifest.json --repo markyjordan/gitserious\n\
             brew install markyjordan/tap/gitserious\nbrew test markyjordan/tap/gitserious\n```\n",
            "a".repeat(40),
            digest("gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz")?,
            digest("gitserious-0.1.0-aarch64-apple-darwin.tar.gz")?,
        );
        let body = pull_request_body(
            &manifest,
            "https://github.com/markyjordan/gitserious/releases/tag/v0.1.0",
            "markyjordan/gitserious",
            &tap.rendered()?,
        );
        assert_eq!(body, expected);
        Ok(())
    }

    #[test]
    fn main_holding_the_release_is_the_end_state_and_other_digests_are_refused() -> io::Result<()> {
        let tap = Tap::new(ROW)?;
        tap.push_formula("main", &tap.rendered()?)?;
        let runner = gh("");
        assert_eq!(
            tap.hand_off(&runner, &|_| {}),
            Ok("Tap main already contains v0.1.0 with the published digests.".to_owned())
        );
        assert!(runner.0.calls().is_empty(), "{:?}", runner.0.calls());

        tap.push_formula("main", &with_other_digest(&tap.rendered()?))?;
        assert_eq!(
            tap.hand_off(&gh(""), &|_| {}),
            Err("Tap main already declares 0.1.0 with different published digests.".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_branch_left_by_another_version_is_replaced_and_other_digests_are_refused() -> io::Result<()>
    {
        let tap = Tap::new(ROW)?;
        let branch = "automation/gitserious-v0.1.0";
        tap.push_formula(
            branch,
            &format!(
                "class Gitserious < Formula\n  version \"0.0.9\"\n  sha256 \"{}\"\nend\n",
                "e".repeat(64)
            ),
        )?;
        assert_eq!(
            tap.hand_off(&gh(""), &|_| {}),
            Ok("Opened tap pull request for v0.1.0.".to_owned())
        );
        assert_eq!(tap.formula_on(branch)?, tap.rendered()?);

        assert_eq!(
            tap.hand_off(&gh("7"), &|_| {}),
            Ok("Updated tap pull request #7 for v0.1.0.".to_owned())
        );
        tap.push_formula(branch, &with_other_digest(&tap.rendered()?))?;
        assert_eq!(
            tap.hand_off(&gh("7"), &|_| {}),
            Err(format!(
                "Existing {branch} declares 0.1.0 with different published digests."
            ))
        );
        Ok(())
    }

    #[test]
    fn a_bad_request_or_release_is_refused_before_any_pull_request() -> io::Result<()> {
        let cases: [(&Setup, &Change, String); 9] = [
            (&|_| Ok(()), &|h| h.tag = "v0.1.0-rc1", "Homebrew handoff requires a stable vX.Y.Z tag; got v0.1.0-rc1.".to_owned()),
            (&|_| Ok(()), &|h| h.has_gh = false, "gh is required to open or update the tap pull request.".to_owned()),
            (&|_| Ok(()), &|h| h.has_token = false, "GH_TOKEN or GITHUB_TOKEN is required for the tap handoff.".to_owned()),
            (&|_| Ok(()), &|h| h.tag = "v0.2.0", "release manifest tag does not match the requested handoff".to_owned()),
            (&|tap| edit(tap, &|m| m["source_commit"] = json!("a".repeat(39))), &|_| {}, "release manifest source commit is invalid".to_owned()),
            (&|tap| edit(tap, &|m| m["workspace_version"] = json!("0.1.1")), &|_| {}, "manifest workspace version does not match its stable tag".to_owned()),
            (&|tap| edit(tap, &|m| { m["targets"].as_array_mut().map(Vec::pop); }), &|_| {},
                "manifest is missing required targets: ['x86_64-pc-windows-msvc']".to_owned()),
            (&|tap| edit(tap, &|m| m["targets"][1]["sha256"] = json!("0".repeat(64))), &|_| {},
                "published asset checksum mismatch: gitserious-0.1.0-x86_64-unknown-linux-musl.tar.gz".to_owned()),
            (&|tap| std::fs::remove_file(tap.assets().join("gitserious-0.1.0-x86_64-pc-windows-msvc.zip")), &|_| {},
                "missing published asset: gitserious-0.1.0-x86_64-pc-windows-msvc.zip".to_owned()),
        ];
        for (setup, change, message) in cases {
            let tap = Tap::new(ROW)?;
            setup(&tap)?;
            let runner = gh("");
            assert_eq!(tap.hand_off(&runner, change), Err(message.clone()));
            assert!(pull_request_calls(&runner).is_empty());
        }
        Ok(())
    }

    fn edit(tap: &Tap, change: &dyn Fn(&mut Value)) -> io::Result<()> {
        let mut manifest: Value = serde_json::from_str(&std::fs::read_to_string(tap.manifest())?)?;
        change(&mut manifest);
        std::fs::write(tap.manifest(), manifest.to_string())
    }

    #[test]
    fn a_tap_without_its_checkout_manifest_or_registry_row_is_refused() -> io::Result<()> {
        let tap = Tap::new(ROW)?;
        let (assets, missing) = (tap.assets(), tap.assets().join("missing.json"));
        assert_eq!(
            tap.hand_off(&gh(""), &|h| h.tap_dir = &assets),
            Err(format!(
                "TAP_DIR must be a Git checkout: {}.",
                assets.display()
            ))
        );
        assert_eq!(
            tap.hand_off(&gh(""), &|h| h.manifest = &missing),
            Err(format!(
                "Release manifest not found: {}.",
                missing.display()
            ))
        );
        for (row, message) in [
            (
                "| `gitserious` | Semantic Git policy CLI | source | install |",
                "unexpected gitserious tap registry row",
            ),
            (
                "| `other` | Another formula | source | Stable | install |",
                "README tap registry has no gitserious row",
            ),
        ] {
            let tap = Tap::new(row)?;
            let runner = gh("");
            assert_eq!(tap.hand_off(&runner, &|_| {}), Err(message.to_owned()));
            assert!(pull_request_calls(&runner).is_empty());
        }
        Ok(())
    }
}
