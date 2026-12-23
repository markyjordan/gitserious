//! Publishing a verified release bundle: a release candidate as an immutable GitHub
//! prerelease, a stable release to crates.io and then as an immutable GitHub release.

mod crates;
mod github;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

use crate::kit::cmd::Cmd;
use crate::repo::release::verify::regex;

pub use crates::{Crates, Packages};

static CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+-rc[1-9][0-9]*$"));
static STABLE: LazyLock<Regex> = LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+$"));

/// A publication, as the workflow step gives it.
pub struct Publication<'a> {
    pub tag: &'a str,
    pub mode: &'a str,
    pub artifact_dir: &'a Path,
    /// The source repository, as `owner/name`, or empty.
    pub repository: &'a str,
    pub has_gh_token: bool,
    pub has_gh: bool,
}

/// The steps a publication hands off: verifying the bundle, waiting between looks at the
/// index, and saying what it does as it goes.
pub struct Steps<'a> {
    pub verify: &'a mut dyn FnMut() -> Result<(), String>,
    pub wait: &'a mut dyn FnMut(Duration),
    pub say: &'a mut dyn FnMut(String),
}

/// Checks the mode, refusing an unknown one. Returns whether it publishes.
fn publishes(mode: &str) -> Result<bool, String> {
    match mode {
        "dry-run" => Ok(false),
        "publish" => Ok(true),
        _ => Err(format!(
            "RELEASE_MODE must be dry-run or publish; got {mode}."
        )),
    }
}

/// Publishes a release candidate as an immutable GitHub prerelease.
pub fn candidate(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    steps: &mut Steps<'_>,
) -> Result<String, String> {
    let tag = publication.tag;
    if !CANDIDATE.is_match(tag) {
        return Err(format!(
            "Release candidate tags must look like vX.Y.Z-rcN; got {tag}."
        ));
    }
    if !publishes(publication.mode)? {
        return Ok(format!(
            "Dry-run mode selected; prerelease publishing is skipped for {tag}."
        ));
    }
    if !publication.has_gh_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required for prerelease publication.".to_owned());
    }
    if publication.repository.is_empty() {
        return Err("GITHUB_REPOSITORY is required for prerelease publication.".to_owned());
    }
    if !publication.has_gh {
        return Err("gh is required to publish the GitHub prerelease.".to_owned());
    }
    if !publication.artifact_dir.join("SHA256SUMS").is_file() {
        return Err("Release artifact checksums are required.".to_owned());
    }
    if !publication.artifact_dir.join("release-notes.md").is_file() {
        return Err("Release notes are required.".to_owned());
    }
    github::check_bundle(runner, publication, steps)?;
    github::create_release(runner, publication, true)?;
    Ok(format!("Published release candidate {tag}."))
}

/// Publishes a stable release: each crate to crates.io in dependency order, checking each
/// indexed crate is the one packaged here, then the immutable GitHub release.
/// `cargo` gives the pinned Cargo, and `packages` the crates it would publish, in order.
pub fn stable(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    crates: &Crates<'_>,
    steps: &mut Steps<'_>,
    cargo: &mut dyn FnMut() -> Result<String, String>,
    packages: &mut dyn FnMut(&str) -> Result<Packages, String>,
) -> Result<String, String> {
    let tag = publication.tag;
    if !STABLE.is_match(tag) {
        return Err(format!(
            "Stable release tags must look like vX.Y.Z; got {tag}."
        ));
    }
    if !publishes(publication.mode)? {
        return Ok(format!(
            "Dry-run mode selected; stable publishing is skipped for {tag}."
        ));
    }
    if !crates.has_registry_token {
        return Err("CARGO_REGISTRY_TOKEN is required for publication.".to_owned());
    }
    if !publication.has_gh_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required for publication.".to_owned());
    }
    if publication.repository.is_empty() {
        return Err("GITHUB_REPOSITORY is required for publication.".to_owned());
    }
    if !publication.has_gh {
        return Err("gh is required to publish the GitHub release.".to_owned());
    }
    if !crates.has_curl {
        return Err("curl is required to verify indexed crate identity.".to_owned());
    }
    if !publication.artifact_dir.join("SHA256SUMS").is_file() {
        return Err("Release artifact checksums are required.".to_owned());
    }
    github::check_bundle(runner, publication, steps)?;
    let cargo = cargo()?;
    let packages = packages(&cargo)?;
    if packages.is_empty() {
        return Err("No publishable workspace packages found.".to_owned());
    }
    crates::publish_all(runner, &cargo, crates.folder, &packages, steps)?;
    github::create_release(runner, publication, false)?;
    Ok(format!("Published stable release {tag}."))
}
