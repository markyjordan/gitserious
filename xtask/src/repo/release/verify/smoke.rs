//! Archive layout, binary executable, source tarball, and shipped-text smoke checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::kit::archive::{self, Kind, Member};

use super::Contract;
use super::checksums::{checksum_records, listed, regex};

static MAN_PAGE: LazyLock<Regex> = LazyLock::new(|| regex(r"^man/man1/gitserious(-[a-z]+)?\.1$"));

/// The members every archive holds besides its binary and, on Unix, its man pages.
pub(super) const ARCHIVE_MEMBERS: [&str; 7] = [
    "LICENSE-APACHE-2.0",
    "LICENSE-MIT",
    "README.md",
    "completions/gitserious.bash",
    "completions/_gitserious",
    "completions/gitserious.fish",
    "completions/_gitserious.ps1",
];

/// Each target: its manifest record, its sibling checksum, and its archive's members.
pub(super) fn check_targets(
    root: &Path,
    manifest: &Value,
    contract: &Contract,
    sums: &BTreeMap<String, String>,
) -> Result<(), String> {
    let targets = manifest["targets"]
        .as_array()
        .filter(|targets| targets.len() == contract.targets.len())
        .ok_or_else(|| {
            format!(
                "release-manifest.json must contain exactly {} targets",
                contract.targets.len()
            )
        })?;
    let mut unix_man_pages: Option<BTreeSet<String>> = None;
    for (position, ((target, filename), record)) in contract.targets.iter().zip(targets).enumerate()
    {
        let record = record
            .as_object()
            .filter(|record| {
                record.len() == 3
                    && ["target", "filename", "sha256"]
                        .iter()
                        .all(|key| record.contains_key(*key))
            })
            .ok_or_else(|| {
                format!("release-manifest.json contains an invalid target record at {position}")
            })?;
        if record["target"].as_str() != Some(target)
            || record["filename"].as_str() != Some(filename)
        {
            return Err(format!(
                "release-manifest.json target order or filename mismatch at {position}"
            ));
        }
        if record["sha256"].as_str() != Some(sums[filename].as_str()) {
            return Err(format!(
                "release-manifest.json digest mismatch for {filename}"
            ));
        }
        let sibling = checksum_records(&root.join(format!("{filename}.sha256")))?;
        if sibling != BTreeMap::from([(filename.clone(), sums[filename].clone())]) {
            return Err(format!("invalid sibling checksum for {filename}"));
        }
        let windows = target.contains("-windows-");
        let path = root.join(filename);
        let members: Vec<Member> = if windows {
            archive::read_zip(&path)
        } else {
            archive::read_tar_gz(&path)
        }
        .map_err(|error| format!("cannot read {filename}: {error}"))?;
        let mut expected_members: BTreeSet<String> = ARCHIVE_MEMBERS.map(str::to_owned).into();
        expected_members.insert(
            if windows {
                "gitserious.exe"
            } else {
                "gitserious"
            }
            .to_owned(),
        );
        if windows {
            if members.iter().any(|member| member.kind == Kind::Folder) {
                return Err(format!("{filename} contains an unexpected directory"));
            }
        } else {
            let man_pages = check_unix_members(filename, &members, unix_man_pages.as_ref())?;
            expected_members.extend(man_pages.iter().cloned());
            unix_man_pages = Some(man_pages);
        }
        let mut names: Vec<String> = members.iter().map(|member| member.name.clone()).collect();
        let unique: BTreeSet<String> = names.iter().cloned().collect();
        if unique.len() != names.len() || unique != expected_members {
            names.sort();
            return Err(format!(
                "{filename} archive layout does not match the release contract: {}",
                listed(&names)
            ));
        }
    }
    Ok(())
}

/// A Unix archive holds only files, an executable gitserious, and the same man pages as the
/// other Unix archives, which it returns.
fn check_unix_members(
    filename: &str,
    members: &[Member],
    other_man_pages: Option<&BTreeSet<String>>,
) -> Result<BTreeSet<String>, String> {
    if members.iter().any(|member| member.kind != Kind::File) {
        return Err(format!("{filename} contains a non-file member"));
    }
    if !members
        .iter()
        .any(|member| member.name == "gitserious" && member.mode & 0o111 != 0)
    {
        return Err(format!(
            "{filename} does not contain an executable gitserious binary"
        ));
    }
    let man_pages: BTreeSet<String> = members
        .iter()
        .map(|member| member.name.clone())
        .filter(|name| MAN_PAGE.is_match(name))
        .collect();
    if !man_pages.contains("man/man1/gitserious.1") {
        return Err(format!(
            "{filename} does not contain the gitserious(1) man page"
        ));
    }
    if other_man_pages.is_some_and(|pages| *pages != man_pages) {
        return Err(format!(
            "{filename} holds different man pages than the other Unix archives"
        ));
    }
    Ok(man_pages)
}

/// The source archive: the digest SHA256SUMS records, and only paths inside its folder,
/// among them the workspace Cargo.toml.
pub(super) fn check_source(
    root: &Path,
    contract: &Contract,
    sums: &BTreeMap<String, String>,
) -> Result<(), String> {
    let name = &contract.source_name;
    if contract.source_digest != sums[name] {
        return Err(
            "release-manifest.json source archive digest does not match SHA256SUMS".to_owned(),
        );
    }
    let version_folder = name.trim_end_matches("-source.tar.gz");
    let prefix = format!("{version_folder}/");
    let members = archive::read_tar_gz(&root.join(name))
        .map_err(|error| format!("cannot read {name}: {error}"))?;
    if members.is_empty() {
        return Err(format!("{name} must not be empty"));
    }
    for member in &members {
        let path = member.name.as_str();
        if path.starts_with('/') || path.split('/').any(|part| part == "..") {
            return Err(format!("{name} contains an unsafe path: {path}"));
        }
        if path != version_folder && !path.starts_with(&prefix) {
            return Err(format!("{name} contains a path outside {prefix}: {path}"));
        }
    }
    if !members
        .iter()
        .any(|member| member.name == format!("{prefix}Cargo.toml"))
    {
        return Err(format!("{name} does not contain the workspace Cargo.toml"));
    }
    Ok(())
}

/// The installer is the verified commit's, and the changelog, notes, and package list say
/// what a release needs them to.
pub(super) fn check_texts(root: &Path, installer: &Path, version: &str) -> Result<(), String> {
    let read = |path: &Path| {
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
    };
    if read(&root.join("install.sh"))? != read(installer)? {
        return Err(
            "install.sh does not match scripts/release/install.sh at the verified commit"
                .to_owned(),
        );
    }
    let heading = format!("## [{version}]");
    for notes in ["CHANGELOG.md", "release-notes.md"] {
        if !String::from_utf8_lossy(&read(&root.join(notes))?).contains(&heading) {
            return Err(format!("{notes} does not contain {heading}"));
        }
    }
    if String::from_utf8_lossy(&read(&root.join("package-files.txt"))?)
        .trim()
        .is_empty()
    {
        return Err("package-files.txt must not be empty".to_owned());
    }
    Ok(())
}
