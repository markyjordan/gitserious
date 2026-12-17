//! Cutting `release/X.Y` from main through the GitHub API, so the branch's protection
//! applies from its first commit.

use std::ffi::OsStr;

use super::tag;
use crate::kit::cmd::Cmd;

/// What the workflow run gives preparation.
pub struct Preparation<'a> {
    /// `X.Y`.
    pub family: &'a str,
    pub base_ref: &'a str,
    /// `owner/name`.
    pub repository: &'a str,
    pub actor: &'a str,
    /// Whether `GH_TOKEN` or `GITHUB_TOKEN` is set, which gh reads itself.
    pub has_token: bool,
    pub has_gh: bool,
}

/// Creates `release/<family>` at the fetched base, which must be the checkout, and says so.
pub fn prepare(runner: &dyn Cmd, preparation: &Preparation<'_>) -> Result<String, String> {
    let Preparation {
        family,
        base_ref,
        repository,
        actor,
        has_token,
        has_gh,
    } = *preparation;
    if base_ref != "main" {
        return Err(format!(
            "Release branches must be cut from main; got {base_ref}."
        ));
    }
    if !tag::is_family(family) {
        return Err(format!("VERSION_FAMILY must look like 0.1; got {family}."));
    }
    if !has_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required.".to_owned());
    }
    if !has_gh {
        return Err("gh is required to create the protected release ref.".to_owned());
    }
    let branch = format!("release/{family}");

    let refspec = format!("+refs/heads/{base_ref}:refs/remotes/origin/{base_ref}");
    let fetched = runner
        .stream(
            "git",
            &["fetch", "--no-tags", "origin", &refspec].map(OsStr::new),
        )
        .is_ok_and(|exit| exit.code == Some(0));
    if !fetched {
        return Err(format!("cannot fetch {base_ref} from origin"));
    }
    let base = commit(
        runner,
        &format!("refs/remotes/origin/{base_ref}^{{commit}}"),
    )?;
    if commit(runner, "HEAD^{commit}")? != base {
        return Err(format!(
            "Checked-out {base_ref} moved during preparation; rerun from {base}."
        ));
    }

    let lookup = format!("repos/{repository}/git/ref/heads/{branch}");
    if runner
        .run("gh", &["api", &lookup].map(OsStr::new))
        .is_ok_and(|output| output.success)
    {
        return Err(format!("Release branch already exists: {branch}"));
    }
    let refs = format!("repos/{repository}/git/refs");
    let new_ref = format!("ref=refs/heads/{branch}");
    let sha = format!("sha={base}");
    let args = ["api", "--method", "POST", &refs, "-f", &new_ref, "-f", &sha].map(OsStr::new);
    match runner.run("gh", &args) {
        Ok(output) if output.success => {}
        Ok(output) => return Err(format!("cannot create {branch}: {}", output.stderr.trim())),
        Err(error) => return Err(format!("cannot run gh: {error}")),
    }
    Ok(format!(
        "Created {branch} from {base_ref} at {base} for {family} by {actor}."
    ))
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

    const BASE: &str = "cccccccccccccccccccccccccccccccccccccccc";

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
            stderr: "HTTP 404".to_owned(),
        }
    }

    const LOOKUP: &str = "gh api repos/markyjordan/gitserious/git/ref/heads/release/0.1";
    const CREATE: &str = "gh api --method POST repos/markyjordan/gitserious/git/refs -f \
                          ref=refs/heads/release/0.1 -f sha=cccccccccccccccccccccccccccccccccccccccc";

    /// git resolving every revision to `BASE`, and GitHub without release/0.1, with
    /// `answers` taking precedence.
    fn runner(answers: Vec<(&str, Output)>) -> Fake {
        let mut all = vec![
            ("git", says("")),
            ("git rev-parse", says(&format!("{BASE}\n"))),
            ("gh", says("")),
            (LOOKUP, failing()),
        ];
        all.extend(answers);
        Fake::new(all)
    }

    fn preparation(family: &'static str, base_ref: &'static str) -> Preparation<'static> {
        Preparation {
            family,
            base_ref,
            repository: "markyjordan/gitserious",
            actor: "maintainer",
            has_token: true,
            has_gh: true,
        }
    }

    #[test]
    fn the_branch_is_created_at_the_fetched_base() {
        let runner = runner(Vec::new());

        assert_eq!(
            prepare(&runner, &preparation("0.1", "main")),
            Ok(format!(
                "Created release/0.1 from main at {BASE} for 0.1 by maintainer."
            ))
        );
        assert_eq!(
            runner.calls(),
            [
                "git fetch --no-tags origin +refs/heads/main:refs/remotes/origin/main",
                "git rev-parse refs/remotes/origin/main^{commit}",
                "git rev-parse HEAD^{commit}",
                LOOKUP,
                CREATE,
            ]
        );
    }

    #[test]
    fn nothing_is_created_for_a_bad_request() {
        let cases = [
            (
                preparation("0.1", "dev"),
                "Release branches must be cut from main; got dev.",
            ),
            (
                preparation("v0.1", "main"),
                "VERSION_FAMILY must look like 0.1; got v0.1.",
            ),
            (
                Preparation {
                    has_token: false,
                    ..preparation("0.1", "main")
                },
                "GH_TOKEN or GITHUB_TOKEN is required.",
            ),
            (
                Preparation {
                    has_gh: false,
                    ..preparation("0.1", "main")
                },
                "gh is required to create the protected release ref.",
            ),
        ];
        for (request, reason) in cases {
            let runner = runner(Vec::new());

            assert_eq!(prepare(&runner, &request), Err(reason.to_owned()));
            assert!(runner.calls().is_empty(), "{reason}: {:?}", runner.calls());
        }
    }

    #[test]
    fn nothing_is_created_from_a_moved_checkout_or_over_an_existing_branch() {
        let moved = runner(vec![(
            "git rev-parse HEAD^{commit}",
            says("dddddddddddddddddddddddddddddddddddddddd\n"),
        )]);
        let existing = runner(vec![(LOOKUP, says("{}"))]);

        assert_eq!(
            prepare(&moved, &preparation("0.1", "main")),
            Err(format!(
                "Checked-out main moved during preparation; rerun from {BASE}."
            ))
        );
        assert_eq!(
            prepare(&existing, &preparation("0.1", "main")),
            Err("Release branch already exists: release/0.1".to_owned())
        );
        for runner in [moved, existing] {
            assert!(!runner.calls().iter().any(|call| call.contains("POST")));
        }
    }
}
