//! Homebrew formula rendering, digest comparison, tap README row update, and PR body formatting.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::repo::release::TARGETS;
use crate::repo::release::verify::{DIGEST, listed, regex, shown};

const REPOSITORY: &str = "https://github.com/markyjordan/gitserious";

pub(super) static STABLE: LazyLock<Regex> = LazyLock::new(|| regex(r"^v([0-9]+\.[0-9]+\.[0-9]+)$"));
static FORMULA_DIGEST: LazyLock<Regex> = LazyLock::new(|| regex(r#"sha256 "([0-9a-f]{64})""#));

/// A manifest value as Python's `repr()` prints it.
fn repr(value: &Value) -> String {
    match value {
        Value::String(text) => format!("'{text}'"),
        other => shown(other),
    }
}

pub(super) fn field<'a>(object: &'a Value, name: &str) -> &'a Value {
    object.get(name).unwrap_or(&Value::Null)
}

pub(super) fn text<'a>(object: &'a Value, name: &str) -> &'a str {
    field(object, name).as_str().unwrap_or_default()
}

pub(super) fn read_json(path: &Path) -> Result<Value, String> {
    let read = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&read).map_err(|error| error.to_string())
}

/// The formula for the stable release `manifest` describes, refusing a manifest that is
/// not exactly the six release targets with their names and digests.
pub(super) fn formula(manifest: &Value) -> Result<String, String> {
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
pub(super) fn declares(existing: &str, version: &str, rendered: &str) -> Option<bool> {
    existing
        .contains(&format!("version \"{version}\""))
        .then(|| declared_digests(existing) == declared_digests(rendered))
}

/// The README with the gitserious registry row marking `tag` stable.
pub(super) fn mark_stable(readme: &str, tag: &str, release_url: &str) -> Result<String, String> {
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
pub(super) fn pull_request_body(
    manifest: &Value,
    release_url: &str,
    source: &str,
    formula: &str,
) -> String {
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
