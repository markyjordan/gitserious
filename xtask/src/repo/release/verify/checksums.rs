//! Checksum index parsing, SHA256 verification, and bundle file-set checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::kit::archive;

use super::Contract;

pub(crate) fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("{error}"))
}

static CHECKSUM: LazyLock<Regex> = LazyLock::new(|| regex(r"^([0-9a-f]{64}) [ *]([^/]+)$"));
pub(crate) static DIGEST: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9a-f]{64}$"));

/// A list as Python prints one, so messages read as the release scripts' did.
pub(crate) fn listed(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// A manifest value as Python's `str()` prints it.
pub(crate) fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        other => other.to_string(),
    }
}

/// Checks every file `dir`'s SHA256SUMS lists against its digest there, in the order
/// listed, as `shasum -a 256 -c SHA256SUMS` does.
pub fn check_index(dir: &Path) -> Result<(), String> {
    checksum_records(&dir.join("SHA256SUMS"))?;
    for (filename, recorded) in records_in_order(&dir.join("SHA256SUMS")) {
        if digest_of(&dir.join(&filename))? != recorded {
            return Err(format!("SHA256SUMS digest mismatch for {filename}"));
        }
    }
    Ok(())
}

/// Each file a checksum list names, and its digest, refusing an empty, malformed, or
/// repeated record.
pub(super) fn checksum_records(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read {name}: {error}"))?;
    if text.lines().next().is_none() {
        return Err(format!("{name} must not be empty"));
    }
    let mut records = BTreeMap::new();
    for line in text.lines() {
        let found = CHECKSUM
            .captures(line)
            .ok_or_else(|| format!("invalid checksum record in {name}: {line}"))?;
        let filename = found[2].to_owned();
        if records.contains_key(&filename) {
            return Err(format!(
                "duplicate checksum record for {filename} in {name}"
            ));
        }
        records.insert(filename, found[1].to_owned());
    }
    Ok(records)
}

/// The checksum list's records in file order, for checking digests in the order listed.
fn records_in_order(path: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            CHECKSUM
                .captures(line)
                .map(|found| (found[2].to_owned(), found[1].to_owned()))
        })
        .collect()
}

pub(super) fn digest_of(path: &Path) -> Result<String, String> {
    archive::sha256_file(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The bundle's files: exactly the contract's, each listed in SHA256SUMS with its digest.
/// Returns SHA256SUMS' records.
pub(super) fn check_files(
    root: &Path,
    contract: &Contract,
) -> Result<BTreeMap<String, String>, String> {
    let mut expected_files: BTreeSet<String> = [
        "CHANGELOG.md",
        "SHA256SUMS",
        "install.sh",
        "package-files.txt",
        "release-manifest.json",
        "release-notes.md",
    ]
    .map(str::to_owned)
    .into();
    expected_files.insert(contract.source_name.clone());
    for (_, filename) in &contract.targets {
        expected_files.insert(filename.clone());
        expected_files.insert(format!("{filename}.sha256"));
    }
    let mut actual_files = BTreeSet::new();
    for entry in
        std::fs::read_dir(root).map_err(|error| format!("cannot list the bundle: {error}"))?
    {
        let path = entry.map_err(|error| error.to_string())?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !path.is_file() {
            return Err(format!("release bundle contains a non-file entry: {name}"));
        }
        actual_files.insert(name);
    }
    if actual_files != expected_files {
        let missing: Vec<String> = expected_files.difference(&actual_files).cloned().collect();
        let extra: Vec<String> = actual_files.difference(&expected_files).cloned().collect();
        return Err(format!(
            "release bundle file set mismatch; missing={}, extra={}",
            listed(&missing),
            listed(&extra)
        ));
    }

    let sums = checksum_records(&root.join("SHA256SUMS"))?;
    expected_files.remove("SHA256SUMS");
    let recorded: BTreeSet<String> = sums.keys().cloned().collect();
    if recorded != expected_files {
        let missing: Vec<String> = expected_files.difference(&recorded).cloned().collect();
        let extra: Vec<String> = recorded.difference(&expected_files).cloned().collect();
        return Err(format!(
            "SHA256SUMS file set mismatch; missing={}, extra={}",
            listed(&missing),
            listed(&extra)
        ));
    }
    for (filename, recorded_digest) in records_in_order(&root.join("SHA256SUMS")) {
        if digest_of(&root.join(&filename))? != recorded_digest {
            return Err(format!("SHA256SUMS digest mismatch for {filename}"));
        }
    }
    Ok(sums)
}
