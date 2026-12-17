//! Whether a workflow run may prepare a release branch, or release a tag, as asked.

use super::tag::{self, Tag};

/// What an accepted request hands to the steps after it, and what it says.
#[derive(Debug, Eq, PartialEq)]
pub struct Accepted {
    pub outputs: Vec<(&'static str, String)>,
    pub message: String,
}

/// A request to release, as the workflow run made it.
pub struct Release<'a> {
    /// The GitHub event: `push` or `workflow_dispatch`.
    pub event: &'a str,
    /// The ref the run is for, as `refs/heads/...` or `refs/tags/...`.
    pub git_ref: &'a str,
    /// `dry-run`, `vX.Y.Z`, or `vX.Y.Z-rcN`.
    pub tag: &'a str,
    /// `dry-run` or `publish`.
    pub mode: &'a str,
}

fn or_empty(text: &str) -> &str {
    if text.is_empty() { "<empty>" } else { text }
}

/// Accepts a dry run of a branch, a dry run of a pushed tag, or a dispatched release of a
/// tag, or says why not.
pub fn release(request: &Release<'_>) -> Result<Accepted, String> {
    let reject = |reason: String| format!("Release request rejected: {reason}");
    let Release {
        event,
        git_ref,
        tag,
        mode,
    } = *request;
    if !matches!(mode, "dry-run" | "publish") {
        return Err(reject(format!(
            "mode must be dry-run or publish; got {mode}"
        )));
    }
    let (checkout_ref, readiness_tag, source_ref, is_rc, is_dry_run);
    if tag == "dry-run" {
        if event != "workflow_dispatch" {
            return Err(reject(
                "tag=dry-run is available only through workflow_dispatch".to_owned(),
            ));
        }
        if mode != "dry-run" {
            return Err(reject("tag=dry-run cannot be published".to_owned()));
        }
        let Some(branch) = git_ref
            .strip_prefix("refs/heads/")
            .filter(|branch| *branch == "main" || branch.starts_with("release/"))
        else {
            return Err(reject(format!(
                "tag=dry-run must be dispatched from main or release/X.Y; got {}",
                or_empty(git_ref)
            )));
        };
        (checkout_ref, readiness_tag, source_ref) =
            (git_ref.to_owned(), String::new(), branch.to_owned());
        (is_rc, is_dry_run) = (false, true);
    } else {
        let Some(parsed) = Tag::parse(tag) else {
            return Err(reject(format!(
                "tag must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got {tag}"
            )));
        };
        let expected = format!("refs/tags/{tag}");
        match event {
            "push" => {
                if git_ref != expected {
                    return Err(reject(format!(
                        "tag push ref {} does not match {tag}",
                        or_empty(git_ref)
                    )));
                }
                if mode != "dry-run" {
                    return Err(reject("tag pushes may only run in dry-run mode".to_owned()));
                }
            }
            "workflow_dispatch" => {
                if git_ref != expected {
                    return Err(reject(format!(
                        "tag requests must be dispatched from {expected}; got {}",
                        or_empty(git_ref)
                    )));
                }
            }
            _ => return Err(reject(format!("unsupported event: {}", or_empty(event)))),
        }
        (checkout_ref, readiness_tag, source_ref) = (expected, tag.to_owned(), String::new());
        (is_rc, is_dry_run) = (parsed.candidate.is_some(), false);
    }
    Ok(Accepted {
        outputs: vec![
            ("release_tag", tag.to_owned()),
            ("release_mode", mode.to_owned()),
            ("is_rc", is_rc.to_string()),
            ("is_dry_run", is_dry_run.to_string()),
            ("checkout_ref", checkout_ref),
            ("readiness_tag", readiness_tag),
            ("source_ref", source_ref),
        ],
        message: format!("Accepted {mode} request for {tag} from {git_ref}."),
    })
}

/// A request to cut `release/<family>`, as the workflow run made it.
pub struct Preparation<'a> {
    pub event: &'a str,
    pub git_ref: &'a str,
    pub default_branch: &'a str,
    pub family: &'a str,
    pub base_ref: &'a str,
}

/// Accepts a dispatch from the default branch that cuts `release/X.Y` from main, or says why
/// not.
pub fn preparation(request: &Preparation<'_>) -> Result<Accepted, String> {
    let reject = |reason: String| format!("Release preparation request rejected: {reason}");
    let Preparation {
        event,
        git_ref,
        default_branch,
        family,
        base_ref,
    } = *request;
    if event != "workflow_dispatch" {
        return Err(reject(format!("unsupported event: {}", or_empty(event))));
    }
    if git_ref != format!("refs/heads/{default_branch}") {
        return Err(reject(format!(
            "dispatch from refs/heads/{default_branch}; got {}",
            or_empty(git_ref)
        )));
    }
    if base_ref != "main" {
        return Err(reject(format!(
            "release branches must be cut from main; got {base_ref}"
        )));
    }
    if !tag::is_family(family) {
        return Err(reject(format!(
            "version family must look like 0.1; got {family}"
        )));
    }
    Ok(Accepted {
        outputs: vec![
            ("base_ref", base_ref.to_owned()),
            ("release_branch", format!("release/{family}")),
        ],
        message: format!("Accepted release/{family} preparation from {git_ref} using {base_ref}."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_of(event: &str, git_ref: &str, tag: &str, mode: &str) -> Result<Accepted, String> {
        release(&Release {
            event,
            git_ref,
            tag,
            mode,
        })
    }

    #[test]
    fn accepted_releases_say_what_to_check_out() {
        let cases = [
            (
                "push",
                "refs/tags/v0.1.0",
                "v0.1.0",
                "dry-run",
                false,
                false,
                "refs/tags/v0.1.0",
                "v0.1.0",
                "",
            ),
            (
                "push",
                "refs/tags/v0.1.0-rc1",
                "v0.1.0-rc1",
                "dry-run",
                true,
                false,
                "refs/tags/v0.1.0-rc1",
                "v0.1.0-rc1",
                "",
            ),
            (
                "workflow_dispatch",
                "refs/heads/main",
                "dry-run",
                "dry-run",
                false,
                true,
                "refs/heads/main",
                "",
                "main",
            ),
            (
                "workflow_dispatch",
                "refs/heads/release/0.1",
                "dry-run",
                "dry-run",
                false,
                true,
                "refs/heads/release/0.1",
                "",
                "release/0.1",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.0",
                "v0.1.0",
                "publish",
                false,
                false,
                "refs/tags/v0.1.0",
                "v0.1.0",
                "",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.0-rc2",
                "v0.1.0-rc2",
                "publish",
                true,
                false,
                "refs/tags/v0.1.0-rc2",
                "v0.1.0-rc2",
                "",
            ),
        ];
        for (event, git_ref, tag, mode, rc, dry_run, checkout, readiness, source) in cases {
            assert_eq!(
                release_of(event, git_ref, tag, mode),
                Ok(Accepted {
                    outputs: vec![
                        ("release_tag", tag.to_owned()),
                        ("release_mode", mode.to_owned()),
                        ("is_rc", rc.to_string()),
                        ("is_dry_run", dry_run.to_string()),
                        ("checkout_ref", checkout.to_owned()),
                        ("readiness_tag", readiness.to_owned()),
                        ("source_ref", source.to_owned()),
                    ],
                    message: format!("Accepted {mode} request for {tag} from {git_ref}."),
                }),
                "{event} {git_ref} {tag} {mode}"
            );
        }
    }

    #[test]
    fn rejected_pushes_and_dry_runs_say_why() {
        let cases = [
            (
                "push",
                "refs/tags/v0.1.0",
                "v0.1.0",
                "publish",
                "tag pushes may only run in dry-run mode",
            ),
            (
                "push",
                "refs/tags/v0.1.1",
                "v0.1.0",
                "dry-run",
                "tag push ref refs/tags/v0.1.1 does not match v0.1.0",
            ),
            (
                "push",
                "",
                "v0.1.0",
                "dry-run",
                "tag push ref <empty> does not match v0.1.0",
            ),
            (
                "push",
                "refs/tags/dry-run",
                "dry-run",
                "dry-run",
                "tag=dry-run is available only through workflow_dispatch",
            ),
            (
                "workflow_dispatch",
                "refs/heads/dev",
                "dry-run",
                "dry-run",
                "tag=dry-run must be dispatched from main or release/X.Y; got refs/heads/dev",
            ),
            (
                "workflow_dispatch",
                "",
                "dry-run",
                "dry-run",
                "tag=dry-run must be dispatched from main or release/X.Y; got <empty>",
            ),
            (
                "workflow_dispatch",
                "refs/heads/main",
                "dry-run",
                "publish",
                "tag=dry-run cannot be published",
            ),
        ];
        for (event, git_ref, tag, mode, reason) in cases {
            assert_eq!(
                release_of(event, git_ref, tag, mode),
                Err(format!("Release request rejected: {reason}")),
                "{event} {git_ref} {tag} {mode}"
            );
        }
    }

    #[test]
    fn rejected_tag_requests_say_why() {
        let cases = [
            (
                "workflow_dispatch",
                "refs/heads/main",
                "v0.1.0",
                "dry-run",
                "tag requests must be dispatched from refs/tags/v0.1.0; got refs/heads/main",
            ),
            (
                "workflow_dispatch",
                "refs/heads/dev",
                "v0.1.0",
                "publish",
                "tag requests must be dispatched from refs/tags/v0.1.0; got refs/heads/dev",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.1",
                "v0.1.0",
                "publish",
                "tag requests must be dispatched from refs/tags/v0.1.0; got refs/tags/v0.1.1",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.0",
                "v0.1.0-rc1",
                "publish",
                "tag requests must be dispatched from refs/tags/v0.1.0-rc1; got refs/tags/v0.1.0",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.0",
                "v0.1",
                "dry-run",
                "tag must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got v0.1",
            ),
            (
                "workflow_dispatch",
                "refs/tags/v0.1.0",
                "v0.1.0",
                "simulate",
                "mode must be dry-run or publish; got simulate",
            ),
            (
                "pull_request",
                "refs/pull/1/merge",
                "v0.1.0",
                "dry-run",
                "unsupported event: pull_request",
            ),
            (
                "",
                "refs/tags/v0.1.0",
                "v0.1.0",
                "dry-run",
                "unsupported event: <empty>",
            ),
        ];
        for (event, git_ref, tag, mode, reason) in cases {
            assert_eq!(
                release_of(event, git_ref, tag, mode),
                Err(format!("Release request rejected: {reason}")),
                "{event} {git_ref} {tag} {mode}"
            );
        }
    }

    fn preparation_of(
        event: &str,
        git_ref: &str,
        family: &str,
        base_ref: &str,
    ) -> Result<Accepted, String> {
        preparation(&Preparation {
            event,
            git_ref,
            default_branch: "dev",
            family,
            base_ref,
        })
    }

    #[test]
    fn an_accepted_preparation_names_the_branch_to_cut() {
        assert_eq!(
            preparation_of("workflow_dispatch", "refs/heads/dev", "0.1", "main"),
            Ok(Accepted {
                outputs: vec![
                    ("base_ref", "main".to_owned()),
                    ("release_branch", "release/0.1".to_owned()),
                ],
                message: "Accepted release/0.1 preparation from refs/heads/dev using main."
                    .to_owned(),
            })
        );
    }

    #[test]
    fn rejected_preparations_say_why() {
        let cases = [
            (
                "push",
                "refs/heads/dev",
                "0.1",
                "main",
                "unsupported event: push",
            ),
            (
                "workflow_dispatch",
                "refs/heads/main",
                "0.1",
                "main",
                "dispatch from refs/heads/dev; got refs/heads/main",
            ),
            (
                "workflow_dispatch",
                "refs/heads/topic",
                "0.1",
                "main",
                "dispatch from refs/heads/dev; got refs/heads/topic",
            ),
            (
                "workflow_dispatch",
                "",
                "0.1",
                "main",
                "dispatch from refs/heads/dev; got <empty>",
            ),
            (
                "workflow_dispatch",
                "refs/heads/dev",
                "v0.1",
                "main",
                "version family must look like 0.1; got v0.1",
            ),
            (
                "workflow_dispatch",
                "refs/heads/dev",
                "0.1",
                "dev",
                "release branches must be cut from main; got dev",
            ),
        ];
        for (event, git_ref, family, base_ref, reason) in cases {
            assert_eq!(
                preparation_of(event, git_ref, family, base_ref),
                Err(format!("Release preparation request rejected: {reason}")),
                "{event} {git_ref} {family} {base_ref}"
            );
        }
    }
}
