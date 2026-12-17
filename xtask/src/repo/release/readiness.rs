//! Whether the checkout can be released: the files a release ships, and for a tag, that it
//! is the release branch's head and the workspace and changelog are ready for its version.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;

use regex::Regex;

use super::tag::Tag;
use crate::kit::cmd::Cmd;
use crate::kit::rust;

/// The files every release ships or reads.
const REQUIRED_FILES: [&str; 6] = [
    "Cargo.toml",
    "Cargo.lock",
    "README.md",
    "CHANGELOG.md",
    "LICENSE-MIT",
    "LICENSE-APACHE-2.0",
];

/// What to check, as the workflow run gives it.
pub struct Readiness<'a> {
    /// `dry-run` or `publish`.
    pub mode: &'a str,
    /// The tag to release, or empty for an untagged run.
    pub tag: &'a str,
    /// The branch an untagged run is for, or empty.
    pub release_ref: &'a str,
}

/// Checks the checkout in `root`, returning what it validated for a tag. `cargo` gives the
/// pinned toolchain's Cargo, which only a tag needs.
pub fn check(
    runner: &dyn Cmd,
    root: &Path,
    readiness: &Readiness<'_>,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<Option<String>, String> {
    if let Some(missing) = REQUIRED_FILES
        .iter()
        .find(|file| !root.join(file).is_file())
    {
        return Err(format!("{missing} is required for release readiness."));
    }
    let Readiness {
        mode,
        tag,
        release_ref,
    } = *readiness;
    if !matches!(mode, "dry-run" | "publish") {
        return Err(format!(
            "RELEASE_MODE must be dry-run or publish; got {mode}."
        ));
    }
    if let Some(parsed) = Tag::parse(tag) {
        return check_tag(runner, root, tag, &parsed, cargo).map(Some);
    }
    if !tag.is_empty() {
        return Err(format!("Unsupported release tag: {tag}"));
    }
    if !release_ref.is_empty()
        && !matches!(release_ref, "main" | "dev")
        && !release_ref.starts_with("release/")
    {
        return Err(format!("Unsupported release ref: {release_ref}"));
    }
    Ok(None)
}

fn check_tag(
    runner: &dyn Cmd,
    root: &Path,
    tag: &str,
    parsed: &Tag,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<String, String> {
    let branch = format!("release/{}", parsed.family);
    let fetch = |refspec: String, failure: String| {
        let args = ["fetch", "--no-tags", "origin", &refspec].map(OsStr::new);
        match runner.stream("git", &args) {
            Ok(exit) if exit.code == Some(0) => Ok(()),
            _ => Err(failure),
        }
    };
    fetch(
        format!("refs/tags/{tag}:refs/tags/{tag}"),
        format!("Expected release tag {tag} on origin."),
    )?;
    fetch(
        format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"),
        format!("Expected release branch origin/{branch} for {tag}."),
    )?;
    let tag_commit = commit(runner, &format!("refs/tags/{tag}^{{commit}}"))?;
    let head = commit(runner, &format!("refs/remotes/origin/{branch}^{{commit}}"))?;
    if tag_commit != head {
        return Err(format!(
            "Release tag {tag} must point at the current {branch} head.\nTag commit: \
             {tag_commit}\nRelease head: {head}"
        ));
    }

    let cargo = cargo()?;
    let versions: BTreeSet<String> = rust::workspace(runner, &cargo)?
        .packages
        .into_iter()
        .map(|package| package.version)
        .collect();
    let version = &parsed.version;
    if versions.len() != 1 {
        return Err(format!(
            "Expected one workspace version, got: {}",
            versions.into_iter().collect::<Vec<_>>().join("\n")
        ));
    }
    if !versions.contains(version) {
        let found = versions.into_iter().next().unwrap_or_default();
        return Err(format!(
            "Workspace version {found} does not match tag version {version}."
        ));
    }

    let changelog = std::fs::read_to_string(root.join("CHANGELOG.md"))
        .map_err(|error| format!("cannot read CHANGELOG.md: {error}"))?;
    if !changelog.contains(&format!("## [{version}]")) {
        return Err(format!(
            "CHANGELOG.md must contain a section for {version}."
        ));
    }
    if parsed.candidate.is_some() {
        return Ok(format!("Validated release candidate {tag} from {branch}."));
    }
    let dated = Regex::new(&format!(
        r"(?m)^## \[{}\] - [0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}$",
        regex::escape(version)
    ))
    .map_err(|error| error.to_string())?;
    if !dated.is_match(&changelog) {
        return Err(format!(
            "Stable release notes for {version} require a finalized YYYY-MM-DD date."
        ));
    }
    Ok(format!("Validated stable release {tag} from {branch}."))
}

/// The commit `revision` names.
fn commit(runner: &dyn Cmd, revision: &str) -> Result<String, String> {
    match runner.run("git", &["rev-parse", revision].map(OsStr::new)) {
        Ok(output) if output.success => Ok(output.stdout.trim().to_owned()),
        Ok(output) => Err(format!(
            "cannot resolve {revision}: {}",
            output.stderr.trim()
        )),
        Err(error) => Err(format!("cannot run git: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    const HEAD: &str = "cccccccccccccccccccccccccccccccccccccccc";

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    fn failing() -> Output {
        Output {
            success: false,
            stdout: String::new(),
            stderr: "fatal: couldn't find remote ref".to_owned(),
        }
    }

    /// What `cargo metadata --no-deps` prints for one crate per version.
    fn metadata(versions: &[&str]) -> String {
        let packages: Vec<String> = versions
            .iter()
            .enumerate()
            .map(|(index, version)| {
                format!(
                    r#"{{"name":"crate-{index}","version":"{version}","id":"path+file:///r/crate-{index}#{version}","source":null,"dependencies":[],"targets":[],"features":{{}},"manifest_path":"/r/crate-{index}/Cargo.toml"}}"#
                )
            })
            .collect();
        let members: Vec<String> = versions
            .iter()
            .enumerate()
            .map(|(index, version)| format!(r#""path+file:///r/crate-{index}#{version}""#))
            .collect();
        format!(
            r#"{{"packages":[{}],"workspace_members":[{}],"resolve":null,"workspace_root":"/r","target_directory":"/r/target","version":1}}"#,
            packages.join(","),
            members.join(",")
        )
    }

    /// A checkout of release/0.1 whose files are all present, with `changelog`.
    fn checkout(changelog: &str) -> std::io::Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for file in REQUIRED_FILES {
            std::fs::write(root.path().join(file), file)?;
        }
        std::fs::write(root.path().join("CHANGELOG.md"), changelog)?;
        Ok(root)
    }

    const STABLE: &str = "# Changelog\n\n## [0.1.0] - 2026-08-01\n\n- Fixture release.\n";
    const UNDATED: &str = "# Changelog\n\n## [0.1.0] - Unreleased\n";

    /// git answering every fetch and resolving every revision to `HEAD`, and Cargo listing
    /// `versions`, with `answers` taking precedence.
    fn runner(versions: &[&str], answers: Vec<(&str, Output)>) -> Fake {
        let metadata = metadata(versions);
        let mut all = vec![
            ("git", says("")),
            ("git rev-parse", says(&format!("{HEAD}\n"))),
            ("cargo", says(&metadata)),
        ];
        all.extend(answers);
        Fake::new(all)
    }

    fn readiness_of(
        runner: &Fake,
        root: &Path,
        mode: &str,
        tag: &str,
        release_ref: &str,
    ) -> Result<Option<String>, String> {
        check(
            runner,
            root,
            &Readiness {
                mode,
                tag,
                release_ref,
            },
            &mut || Ok("cargo".to_owned()),
        )
    }

    #[test]
    fn a_tag_at_the_release_head_is_validated_with_its_kind() -> std::io::Result<()> {
        let root = checkout(STABLE)?;
        let runner = runner(&["0.1.0", "0.1.0"], Vec::new());

        assert_eq!(
            readiness_of(&runner, root.path(), "publish", "v0.1.0", ""),
            Ok(Some(
                "Validated stable release v0.1.0 from release/0.1.".to_owned()
            ))
        );
        assert_eq!(
            runner.calls()[..4],
            [
                "git fetch --no-tags origin refs/tags/v0.1.0:refs/tags/v0.1.0",
                "git fetch --no-tags origin +refs/heads/release/0.1:refs/remotes/origin/release/0.1",
                "git rev-parse refs/tags/v0.1.0^{commit}",
                "git rev-parse refs/remotes/origin/release/0.1^{commit}",
            ]
        );
        assert_eq!(
            readiness_of(&runner, root.path(), "dry-run", "v0.1.0-rc1", ""),
            Ok(Some(
                "Validated release candidate v0.1.0-rc1 from release/0.1.".to_owned()
            ))
        );
        Ok(())
    }

    #[test]
    fn a_candidate_needs_no_release_date() -> std::io::Result<()> {
        let root = checkout(UNDATED)?;
        let runner = runner(&["0.1.0"], Vec::new());

        assert_eq!(
            readiness_of(&runner, root.path(), "dry-run", "v0.1.0-rc1", ""),
            Ok(Some(
                "Validated release candidate v0.1.0-rc1 from release/0.1.".to_owned()
            ))
        );
        assert_eq!(
            readiness_of(&runner, root.path(), "dry-run", "v0.1.0", ""),
            Err("Stable release notes for 0.1.0 require a finalized YYYY-MM-DD date.".to_owned())
        );
        Ok(())
    }

    #[test]
    fn untagged_runs_need_only_a_release_ref() -> std::io::Result<()> {
        let root = checkout(STABLE)?;
        let runner = runner(&["0.1.0"], Vec::new());

        for release_ref in ["", "main", "dev", "release/0.1"] {
            assert_eq!(
                readiness_of(&runner, root.path(), "dry-run", "", release_ref),
                Ok(None),
                "{release_ref:?}"
            );
        }
        assert!(runner.calls().is_empty(), "{:?}", runner.calls());
        assert_eq!(
            readiness_of(&runner, root.path(), "dry-run", "", "marky/topic"),
            Err("Unsupported release ref: marky/topic".to_owned())
        );
        Ok(())
    }

    #[test]
    fn the_request_itself_must_be_releasable() -> std::io::Result<()> {
        let root = checkout(STABLE)?;
        let runner = runner(&["0.1.0"], Vec::new());

        assert_eq!(
            readiness_of(&runner, root.path(), "publish-now", "v0.1.0", ""),
            Err("RELEASE_MODE must be dry-run or publish; got publish-now.".to_owned())
        );
        for tag in ["0.1.0", "v0.1", "v0.1.0-rc0", "v0.1.0-beta1", "dry-run"] {
            assert_eq!(
                readiness_of(&runner, root.path(), "dry-run", tag, ""),
                Err(format!("Unsupported release tag: {tag}")),
                "{tag}"
            );
        }
        Ok(())
    }

    #[test]
    fn every_shipped_file_must_exist() -> std::io::Result<()> {
        for missing in REQUIRED_FILES {
            let root = checkout(STABLE)?;
            std::fs::remove_file(root.path().join(missing))?;
            let runner = runner(&["0.1.0"], Vec::new());

            assert_eq!(
                readiness_of(&runner, root.path(), "dry-run", "v0.1.0", ""),
                Err(format!("{missing} is required for release readiness.")),
                "{missing}"
            );
        }
        Ok(())
    }

    #[test]
    fn the_tag_and_branch_must_be_on_origin() -> std::io::Result<()> {
        let root = checkout(STABLE)?;
        let missing_tag = runner(
            &["0.1.0"],
            vec![(
                "git fetch --no-tags origin refs/tags/v0.1.0:refs/tags/v0.1.0",
                failing(),
            )],
        );
        let missing_branch = runner(
            &["0.1.0"],
            vec![(
                "git fetch --no-tags origin +refs/heads/release/0.1:refs/remotes/origin/release/0.1",
                failing(),
            )],
        );

        assert_eq!(
            readiness_of(&missing_tag, root.path(), "dry-run", "v0.1.0", ""),
            Err("Expected release tag v0.1.0 on origin.".to_owned())
        );
        assert_eq!(
            readiness_of(&missing_branch, root.path(), "dry-run", "v0.1.0", ""),
            Err("Expected release branch origin/release/0.1 for v0.1.0.".to_owned())
        );
        Ok(())
    }

    #[test]
    fn the_tag_must_be_the_release_head() -> std::io::Result<()> {
        let root = checkout(STABLE)?;
        let behind = "dddddddddddddddddddddddddddddddddddddddd";
        let runner = runner(
            &["0.1.0"],
            vec![(
                "git rev-parse refs/tags/v0.1.0^{commit}",
                says(&format!("{behind}\n")),
            )],
        );

        assert_eq!(
            readiness_of(&runner, root.path(), "dry-run", "v0.1.0", ""),
            Err(format!(
                "Release tag v0.1.0 must point at the current release/0.1 head.\nTag commit: \
                 {behind}\nRelease head: {HEAD}"
            ))
        );
        Ok(())
    }

    #[test]
    fn the_workspace_must_have_the_tag_version_alone() -> std::io::Result<()> {
        let root = checkout(STABLE)?;

        assert_eq!(
            readiness_of(
                &runner(&["0.1.0", "0.2.0"], Vec::new()),
                root.path(),
                "dry-run",
                "v0.1.0",
                ""
            ),
            Err("Expected one workspace version, got: 0.1.0\n0.2.0".to_owned())
        );
        assert_eq!(
            readiness_of(
                &runner(&["0.1.1"], Vec::new()),
                root.path(),
                "dry-run",
                "v0.1.0",
                ""
            ),
            Err("Workspace version 0.1.1 does not match tag version 0.1.0.".to_owned())
        );
        Ok(())
    }

    #[test]
    fn the_changelog_must_have_the_version() -> std::io::Result<()> {
        let root = checkout("# Changelog\n\n## [0.0.9] - 2026-07-01\n")?;

        assert_eq!(
            readiness_of(
                &runner(&["0.1.0"], Vec::new()),
                root.path(),
                "dry-run",
                "v0.1.0",
                ""
            ),
            Err("CHANGELOG.md must contain a section for 0.1.0.".to_owned())
        );
        Ok(())
    }
}
