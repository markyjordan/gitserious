//! Immutable GitHub Release verification and creation.

use std::ffi::{OsStr, OsString};

use crate::kit::cmd::{self, Cmd};
use crate::repo::release::verify;

use super::{Publication, Steps};

/// Checks the bundle's checksum index, then has it verified, then checks no release
/// exists yet for the tag.
pub(super) fn check_bundle(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    steps: &mut Steps<'_>,
) -> Result<(), String> {
    verify::check_index(publication.artifact_dir)?;
    (steps.verify)()?;
    let viewed = runner
        .run(
            "gh",
            &[
                "release",
                "view",
                publication.tag,
                "--repo",
                publication.repository,
            ]
            .map(OsStr::new),
        )
        .map_err(|error| format!("cannot run gh: {error}"))?;
    if viewed.success {
        return Err(format!(
            "GitHub release {} already exists and will not be updated.",
            publication.tag
        ));
    }
    Ok(())
}

/// Creates the GitHub release from every file in the bundle, in name order.
pub(super) fn create_release(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    prerelease: bool,
) -> Result<(), String> {
    let dir = publication.artifact_dir;
    let mut names: Vec<OsString> = std::fs::read_dir(dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .collect();
    names.sort();
    let assets: Vec<OsString> = names
        .iter()
        .map(|name| dir.join(name).into_os_string())
        .collect();
    let notes = dir.join("release-notes.md");
    let mut args: Vec<&OsStr> = vec![
        OsStr::new("release"),
        OsStr::new("create"),
        OsStr::new(publication.tag),
    ];
    args.extend(assets.iter().map(OsString::as_os_str));
    args.extend(["--repo", publication.repository, "--verify-tag"].map(OsStr::new));
    if prerelease {
        args.push(OsStr::new("--prerelease"));
    }
    args.extend([
        OsStr::new("--title"),
        OsStr::new(publication.tag),
        OsStr::new("--notes-file"),
        notes.as_os_str(),
    ]);
    cmd::succeed(runner, "gh", &args)
}
