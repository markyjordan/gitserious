//! Whether a release bundle is exactly what the release contract allows: the files, their
//! digests, the manifest, every archive's members, the source archive, and the installer.

mod checksums;
mod smoke;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::repo::release::TARGETS;
use crate::repo::release::tag::Tag;

pub use checksums::check_index;
pub(crate) use checksums::{DIGEST, listed, regex, shown};

static COMMIT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"));
static VERSION: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9]+\.[0-9]+\.[0-9]+$"));

/// The step outputs naming each target's archive, in target order.
const OUTPUT_NAMES: [&str; 6] = [
    "linux_x86_64_gnu_archive",
    "linux_x86_64_musl_archive",
    "linux_aarch64_musl_archive",
    "macos_x86_64_archive",
    "macos_aarch64_archive",
    "windows_x86_64_archive",
];

/// What to verify, as the workflow step gives it.
pub struct Verification<'a> {
    pub tag: &'a str,
    pub mode: &'a str,
    pub artifact_dir: &'a Path,
    /// The commit the bundle must have been built from.
    pub source_commit: &'a str,
    /// The installer the bundle's install.sh must equal.
    pub installer: &'a Path,
}

/// A verified bundle's step outputs and message.
#[derive(Debug)]
pub struct Verified {
    pub outputs: Vec<(&'static str, String)>,
    pub message: String,
}

/// What the manifest's own fields establish for the rest of the checks.
pub(super) struct Contract {
    pub version: String,
    /// Each target and its archive's name, in manifest order.
    pub targets: Vec<(&'static str, String)>,
    pub source_name: String,
    pub source_digest: String,
}

/// The checks before the bundle is read: the request itself.
pub fn check_request(tag: &str, mode: &str, artifact_dir: &Path) -> Result<(), String> {
    if !matches!(mode, "dry-run" | "publish") {
        return Err(format!(
            "RELEASE_MODE must be dry-run or publish; got {mode}."
        ));
    }
    if tag == "dry-run" {
        if mode != "dry-run" {
            return Err("The dry-run sentinel cannot be verified in publish mode.".to_owned());
        }
    } else if Tag::parse(tag).is_none() {
        return Err(format!(
            "RELEASE_TAG must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got {tag}."
        ));
    }
    if !artifact_dir.is_dir() {
        return Err(format!(
            "Release artifact directory does not exist: {}.",
            artifact_dir.display()
        ));
    }
    Ok(())
}

/// Verifies the bundle, returning its step outputs, or the first rule it breaks.
pub fn verify(request: &Verification<'_>) -> Result<Verified, String> {
    let root = request.artifact_dir;
    let manifest_path = root.join("release-manifest.json");
    let manifest: Value = std::fs::read_to_string(&manifest_path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .map_err(|error| format!("invalid release-manifest.json: {error}"))?;
    let contract = check_manifest(&manifest, request)?;
    let sums = checksums::check_files(root, &contract)?;
    smoke::check_targets(root, &manifest, &contract, &sums)?;
    smoke::check_source(root, &contract, &sums)?;
    smoke::check_texts(root, request.installer, &contract.version)?;

    let manifest_digest = checksums::digest_of(&manifest_path)?;
    let mut outputs: Vec<(&'static str, String)> = OUTPUT_NAMES
        .iter()
        .zip(&contract.targets)
        .map(|(name, (_, filename))| (*name, filename.clone()))
        .collect();
    outputs.push(("source_archive", contract.source_name));
    outputs.push(("manifest_digest", manifest_digest.clone()));
    let Verification {
        tag,
        mode,
        source_commit,
        ..
    } = *request;
    Ok(Verified {
        outputs,
        message: format!(
            "Verified {mode} release bundle for {tag} at {source_commit} ({manifest_digest})."
        ),
    })
}

/// The manifest's fields: exactly the contract's, for the authorized tag, mode, and commit,
/// with a valid version, toolchain, time, and source record.
fn check_manifest(manifest: &Value, request: &Verification<'_>) -> Result<Contract, String> {
    let Verification {
        tag,
        mode,
        source_commit,
        ..
    } = *request;
    let fields: BTreeSet<String> = manifest
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default();
    let expected_fields: BTreeSet<String> = [
        "release_tag",
        "release_mode",
        "source_commit",
        "workspace_version",
        "rust_toolchain",
        "created_at",
        "targets",
        "source_archive",
    ]
    .map(str::to_owned)
    .into();
    if fields != expected_fields {
        return Err(format!(
            "release-manifest.json fields do not match the release contract: {}",
            listed(&fields.into_iter().collect::<Vec<_>>())
        ));
    }
    let field = |name: &str| &manifest[name];
    for (name, expected, what, against) in [
        ("release_tag", tag, "tag", "authorized tag"),
        ("release_mode", mode, "mode", "authorized mode"),
        (
            "source_commit",
            source_commit,
            "commit",
            "checked-out commit",
        ),
    ] {
        if field(name).as_str() != Some(expected) {
            return Err(format!(
                "release-manifest.json {what} does not match the {against}: {} != {expected}",
                shown(field(name))
            ));
        }
    }
    if !COMMIT.is_match(source_commit) {
        return Err("release-manifest.json contains an invalid source commit".to_owned());
    }
    let version = field("workspace_version")
        .as_str()
        .filter(|version| VERSION.is_match(version))
        .ok_or("release-manifest.json contains an invalid workspace version")?;
    if tag != "dry-run" && Tag::parse(tag).map(|parsed| parsed.version).as_deref() != Some(version)
    {
        return Err(format!("workspace version {version} does not match {tag}"));
    }
    let artifact_version = if tag == "dry-run" {
        version
    } else {
        tag.trim_start_matches('v')
    };
    let targets = TARGETS
        .iter()
        .map(|target| {
            let extension = if target.contains("-windows-") {
                "zip"
            } else {
                "tar.gz"
            };
            (
                *target,
                format!("gitserious-{artifact_version}-{target}.{extension}"),
            )
        })
        .collect();

    if field("rust_toolchain").as_str().is_none_or(str::is_empty) {
        return Err("release-manifest.json contains an invalid Rust toolchain".to_owned());
    }
    let timestamp =
        time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
    if field("created_at")
        .as_str()
        .is_none_or(|created| time::PrimitiveDateTime::parse(created, timestamp).is_err())
    {
        return Err("release-manifest.json contains an invalid created_at timestamp".to_owned());
    }
    let (source_name, source_digest) =
        check_source_record(field("source_archive"), artifact_version)?;
    Ok(Contract {
        version: version.to_owned(),
        targets,
        source_name,
        source_digest,
    })
}

/// The manifest's source record: the source archive's name for this version, and a digest.
fn check_source_record(record: &Value, artifact_version: &str) -> Result<(String, String), String> {
    let source_name = format!("gitserious-{artifact_version}-source.tar.gz");
    let source = record
        .as_object()
        .filter(|record| {
            record.len() == 2 && record.contains_key("filename") && record.contains_key("sha256")
        })
        .ok_or("release-manifest.json contains an invalid source_archive record")?;
    if source["filename"].as_str() != Some(source_name.as_str()) {
        return Err(
            "release-manifest.json source archive filename does not match the artifact version"
                .to_owned(),
        );
    }
    let digest = source["sha256"]
        .as_str()
        .filter(|digest| DIGEST.is_match(digest))
        .ok_or("release-manifest.json contains an invalid source archive digest")?;
    Ok((source_name, digest.to_owned()))
}
