//! The release authorization summary a maintainer reads before approving publication.

use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::verify::{self, regex};
use crate::kit::archive;

static CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+-rc[1-9][0-9]*$"));
static STABLE: LazyLock<Regex> = LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+$"));

/// A summary to write, as the workflow step gives it.
pub struct Summary<'a> {
    pub artifact_dir: &'a Path,
    /// The ref the release was requested from.
    pub source_ref: &'a str,
    /// The step summary file, appended to.
    pub file: &'a Path,
}

/// What a release tag is, and the branch and tag commit it is released from.
fn classify<'a>(
    tag: &str,
    source_ref: &'a str,
    source_commit: &'a str,
) -> Result<(&'static str, String, &'a str), String> {
    if tag == "dry-run" {
        let branch = source_ref.strip_prefix("refs/heads/").unwrap_or(source_ref);
        return Ok(("dry run", branch.to_owned(), "not applicable"));
    }
    let kind = if CANDIDATE.is_match(tag) {
        "release candidate"
    } else if STABLE.is_match(tag) {
        "stable release"
    } else {
        return Err(format!("unsupported release tag in manifest: {tag}"));
    };
    let mut parts = tag.trim_start_matches('v').split('.');
    let (major, minor) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    Ok((kind, format!("release/{major}.{minor}"), source_commit))
}

fn text<'a>(manifest: &'a Value, name: &str) -> Result<&'a str, String> {
    manifest
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("release-manifest.json has no {name}"))
}

/// Appends the bundle's authorization state to the step summary, once its checksum index
/// holds. `packages` gives the crates to publish, in order.
pub fn write(
    summary: &Summary<'_>,
    packages: &mut dyn FnMut() -> Result<Vec<(String, String)>, String>,
) -> Result<String, String> {
    let Summary {
        artifact_dir,
        source_ref,
        file,
    } = summary;
    for required in ["SHA256SUMS", "release-manifest.json"] {
        if !artifact_dir.join(required).is_file() {
            return Err(format!(
                "{}/{required} is required for the release summary.",
                artifact_dir.display()
            ));
        }
    }
    verify::check_index(artifact_dir)?;
    let packages = packages()?;
    if packages.is_empty() {
        return Err("No publishable workspace packages found for the release summary.".to_owned());
    }

    let manifest_path = artifact_dir.join("release-manifest.json");
    let manifest: Value = std::fs::read_to_string(&manifest_path)
        .map_err(|error| error.to_string())
        .and_then(|read| serde_json::from_str(&read).map_err(|error| error.to_string()))
        .map_err(|error| format!("cannot read release-manifest.json: {error}"))?;
    let manifest_digest = archive::sha256_file(&manifest_path)
        .map_err(|error| format!("cannot read release-manifest.json: {error}"))?;
    let tag = text(&manifest, "release_tag")?;
    let source_commit = text(&manifest, "source_commit")?;
    let (classification, release_branch, tag_commit) = classify(tag, source_ref, source_commit)?;

    let mut lines = vec![
        "# Release authorization state".to_owned(),
        String::new(),
        "| Field | Value |".to_owned(),
        "| --- | --- |".to_owned(),
        format!("| Tag | `{tag}` |"),
        format!("| Mode | `{}` |", text(&manifest, "release_mode")?),
        format!("| Classification | {classification} |"),
        format!("| Requested ref | `{source_ref}` |"),
        format!("| Release branch | `{release_branch}` |"),
        format!("| Release-branch head | `{source_commit}` |"),
        format!("| Tag commit | `{tag_commit}` |"),
        format!(
            "| Workspace version | `{}` |",
            text(&manifest, "workspace_version")?
        ),
        format!(
            "| Rust toolchain | `{}` |",
            text(&manifest, "rust_toolchain")?
        ),
        format!("| `release-manifest.json` SHA256 | `{manifest_digest}` |"),
        String::new(),
        "## Required native targets".to_owned(),
        String::new(),
    ];
    for target in manifest
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        lines.push(format!("- `{}`", text(target, "target")?));
    }
    lines.extend([
        String::new(),
        "## Stable crate publication order".to_owned(),
        String::new(),
    ]);
    for (position, (name, version)) in packages.iter().enumerate() {
        lines.push(format!("{}. `{name}` `{version}`", position + 1));
    }
    lines.extend([
        String::new(),
        "> The checksum index was verified before this summary was written. Protected \
         publication jobs consume this exact run's assembled bundle."
            .to_owned(),
        String::new(),
    ]);

    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .and_then(|mut file| file.write_all(lines.join("\n").as_bytes()))
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    Ok(format!(
        "Wrote release authorization state to {}.",
        file.display()
    ))
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;
    use crate::repo::release::TARGETS;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// A bundle holding a manifest for `tag` in `mode`, with its checksum index, and a step
    /// summary that already has earlier output.
    fn bundle(tag: &str, mode: &str) -> io::Result<(tempfile::TempDir, PathBuf)> {
        let folder = tempfile::tempdir()?;
        let artifacts = folder.path().join("artifacts");
        std::fs::create_dir(&artifacts)?;
        let targets: Vec<Value> = TARGETS
            .iter()
            .map(|target| json!({"target": target}))
            .collect();
        let manifest = json!({
            "release_tag": tag, "release_mode": mode, "source_commit": COMMIT,
            "workspace_version": "0.1.0", "rust_toolchain": "1.96.0", "targets": targets,
        });
        std::fs::write(
            artifacts.join("release-manifest.json"),
            format!("{manifest:#}\n"),
        )?;
        let digest = archive::sha256_file(&artifacts.join("release-manifest.json"))?;
        std::fs::write(
            artifacts.join("SHA256SUMS"),
            format!("{digest}  release-manifest.json\n"),
        )?;
        std::fs::write(folder.path().join("summary.md"), "Earlier step output.\n")?;
        Ok((folder, artifacts))
    }

    fn crates() -> Vec<(String, String)> {
        vec![
            ("gitserious-app".to_owned(), "0.1.0".to_owned()),
            ("gitserious".to_owned(), "0.1.0".to_owned()),
        ]
    }

    fn written(
        folder: &Path,
        artifacts: &Path,
        source_ref: &str,
        packages: &mut dyn FnMut() -> Result<Vec<(String, String)>, String>,
    ) -> Result<String, String> {
        write(
            &Summary {
                artifact_dir: artifacts,
                source_ref,
                file: &folder.join("summary.md"),
            },
            packages,
        )
    }

    /// A release's tag, mode, classification, requested ref, branch, and tag commit.
    type Case<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str);

    /// The summary for `case`, after the earlier output.
    fn expected(case: Case<'_>, digest: &str) -> String {
        let (tag, mode, classification, requested, branch, tag_commit) = case;
        let targets: String = TARGETS
            .iter()
            .map(|target| format!("- `{target}`\n"))
            .collect::<Vec<_>>()
            .concat();
        format!(
            "Earlier step output.\n# Release authorization state\n\n| Field | Value |\n| --- | --- |\n\
             | Tag | `{tag}` |\n| Mode | `{mode}` |\n| Classification | {classification} |\n\
             | Requested ref | `{requested}` |\n| Release branch | `{branch}` |\n\
             | Release-branch head | `{COMMIT}` |\n| Tag commit | `{tag_commit}` |\n\
             | Workspace version | `0.1.0` |\n| Rust toolchain | `1.96.0` |\n\
             | `release-manifest.json` SHA256 | `{digest}` |\n\n## Required native targets\n\n{targets}\n\
             ## Stable crate publication order\n\n1. `gitserious-app` `0.1.0`\n2. `gitserious` `0.1.0`\n\n\
             > The checksum index was verified before this summary was written. Protected publication \
             jobs consume this exact run's assembled bundle.\n"
        )
    }

    #[test]
    fn each_kind_of_release_is_summarized_after_earlier_output() -> io::Result<()> {
        let cases = [
            (
                "v0.1.0",
                "publish",
                "stable release",
                "refs/tags/v0.1.0",
                "release/0.1",
                COMMIT,
            ),
            (
                "v0.1.0-rc2",
                "publish",
                "release candidate",
                "refs/tags/v0.1.0-rc2",
                "release/0.1",
                COMMIT,
            ),
            (
                "dry-run",
                "dry-run",
                "dry run",
                "refs/heads/dev",
                "dev",
                "not applicable",
            ),
        ];
        for case in cases {
            let (tag, mode, _, requested, ..) = case;
            let (folder, artifacts) = bundle(tag, mode)?;
            let summary = folder.path().join("summary.md");
            assert_eq!(
                written(folder.path(), &artifacts, requested, &mut || Ok(crates())),
                Ok(format!(
                    "Wrote release authorization state to {}.",
                    summary.display()
                ))
            );
            let digest = archive::sha256_file(&artifacts.join("release-manifest.json"))?;
            assert_eq!(
                std::fs::read_to_string(&summary)?,
                expected(case, &digest),
                "{tag}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_bundle_that_cannot_be_summarized_is_refused_by_name() -> io::Result<()> {
        for required in ["SHA256SUMS", "release-manifest.json"] {
            let (folder, artifacts) = bundle("v0.1.0", "publish")?;
            std::fs::remove_file(artifacts.join(required))?;
            assert_eq!(
                written(folder.path(), &artifacts, "refs/tags/v0.1.0", &mut || Ok(
                    crates()
                )),
                Err(format!(
                    "{}/{required} is required for the release summary.",
                    artifacts.display()
                ))
            );
        }
        let (folder, artifacts) = bundle("v0.1.0", "publish")?;
        assert_eq!(
            written(folder.path(), &artifacts, "refs/tags/v0.1.0", &mut || Ok(
                Vec::new()
            )),
            Err("No publishable workspace packages found for the release summary.".to_owned())
        );
        for tag in ["v0.1", "v0.1.0-rc0"] {
            let (folder, artifacts) = bundle(tag, "publish")?;
            assert_eq!(
                written(folder.path(), &artifacts, "refs/tags/v0.1.0", &mut || Ok(
                    crates()
                )),
                Err(format!("unsupported release tag in manifest: {tag}"))
            );
        }
        Ok(())
    }

    #[test]
    fn a_corrupted_checksum_index_writes_nothing() -> io::Result<()> {
        let (folder, artifacts) = bundle("v0.1.0", "publish")?;
        let mut manifest = std::fs::read_to_string(artifacts.join("release-manifest.json"))?;
        manifest.push_str("corrupt\n");
        std::fs::write(artifacts.join("release-manifest.json"), manifest)?;
        let mut asked = false;

        assert_eq!(
            written(folder.path(), &artifacts, "refs/tags/v0.1.0", &mut || {
                asked = true;
                Ok(crates())
            }),
            Err("SHA256SUMS digest mismatch for release-manifest.json".to_owned())
        );
        assert!(!asked, "read the workspace for a corrupted bundle");
        assert_eq!(
            std::fs::read_to_string(folder.path().join("summary.md"))?,
            "Earlier step output.\n"
        );
        Ok(())
    }
}
