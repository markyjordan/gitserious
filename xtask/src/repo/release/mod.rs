//! `cargo xtask release`: the steps of making a release, one per workflow job. Each reads
//! the environment its workflow step sets, as the release scripts did.

pub mod prepare;
pub mod readiness;
pub mod request;
pub mod tag;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;
use clap::Subcommand;

use crate::kit::cmd::{self, Cmd};
use crate::kit::{github, rust, tools};

#[derive(Clone, Copy, Debug, Subcommand)]
pub enum Task {
    /// Accept or refuse a release request: `RELEASE_TAG`, `RELEASE_MODE`, `EVENT_NAME`, `RELEASE_REF`.
    Request,
    /// Accept or refuse a request to cut `release/X.Y`: `VERSION_FAMILY`, `BASE_REF`,
    /// `DEFAULT_BRANCH`, `EVENT_NAME`, `REQUEST_REF`.
    PrepareRequest,
    /// Cut `release/VERSION_FAMILY` from `BASE_REF` on GitHub.
    Prepare,
    /// Check the checkout can be released: `RELEASE_TAG` or `RELEASE_REF`, `RELEASE_MODE`.
    Readiness,
    /// Check readiness, then run the release gate.
    Check,
    /// Print each publishable crate and its version, in the order to publish them.
    ListPublishable,
}

/// The first of `names` set to something, else empty.
fn env(names: &[&str]) -> String {
    names
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

fn required(name: &str) -> Result<String, String> {
    Some(env(&[name]))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{name} is required"))
}

fn or(value: String, default: &str) -> String {
    if value.is_empty() {
        default.to_owned()
    } else {
        value
    }
}

/// The file the step's outputs go to, if the step has one.
fn outputs_file() -> Option<PathBuf> {
    std::env::var_os("GITHUB_OUTPUT")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn accept(accepted: &request::Accepted) -> Result<(), String> {
    github::write_outputs(outputs_file().as_deref(), &accepted.outputs)
        .map_err(|error| format!("cannot write the step outputs: {error}"))?;
    println!("{}", accepted.message);
    Ok(())
}

/// Runs `task` from the workspace root `root`. `cargo` gives the pinned toolchain's Cargo.
pub fn run(
    runner: &dyn Cmd,
    root: &Path,
    task: Task,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    match task {
        Task::Request => accept(&request::release(&request::Release {
            event: &env(&["EVENT_NAME", "GITHUB_EVENT_NAME"]),
            git_ref: &env(&["RELEASE_REF", "GITHUB_REF"]),
            tag: &required("RELEASE_TAG")?,
            mode: &or(env(&["RELEASE_MODE"]), "dry-run"),
        })?),
        Task::PrepareRequest => accept(&request::preparation(&request::Preparation {
            event: &env(&["EVENT_NAME", "GITHUB_EVENT_NAME"]),
            git_ref: &env(&["REQUEST_REF", "GITHUB_REF"]),
            default_branch: &required("DEFAULT_BRANCH")?,
            family: &required("VERSION_FAMILY")?,
            base_ref: &or(env(&["BASE_REF"]), "main"),
        })?),
        Task::Prepare => {
            let created = prepare::prepare(
                runner,
                &prepare::Preparation {
                    family: &required("VERSION_FAMILY")?,
                    base_ref: &or(env(&["BASE_REF"]), "main"),
                    repository: &required("GITHUB_REPOSITORY")?,
                    actor: &or(env(&["GITHUB_ACTOR"]), "unknown"),
                    has_token: !env(&["GH_TOKEN", "GITHUB_TOKEN"]).is_empty(),
                    has_gh: tools::on_path(OsStr::new("gh")).is_some(),
                },
            )?;
            println!("{created}");
            Ok(())
        }
        Task::Readiness => readiness(runner, root, &readiness_request(), cargo),
        Task::Check => check(runner, root, &readiness_request(), cargo),
        Task::ListPublishable => {
            let program = cargo()?;
            let args = ["metadata", "--locked", "--format-version", "1"].map(OsStr::new);
            let output = runner
                .read(&program, &args)
                .map_err(|error| format!("cannot run {program}: {error}"))?;
            if !output.success {
                return Err(format!("`{program} metadata` failed"));
            }
            let metadata = MetadataCommand::parse(&output.stdout)
                .map_err(|error| format!("cannot read cargo metadata: {error}"))?;
            for (name, version) in rust::publishable::order(&metadata)? {
                println!("{name}\t{version}");
            }
            Ok(())
        }
    }
}

/// What readiness checks, from `RELEASE_MODE`, `RELEASE_TAG`, and `RELEASE_REF` or
/// `GITHUB_REF_NAME`.
fn readiness_request() -> (String, String, String) {
    (
        or(env(&["RELEASE_MODE"]), "dry-run"),
        env(&["RELEASE_TAG"]),
        env(&["RELEASE_REF", "GITHUB_REF_NAME"]),
    )
}

/// Checks the checkout can be released, printing what it validated for a tag.
fn readiness(
    runner: &dyn Cmd,
    root: &Path,
    (mode, tag, release_ref): &(String, String, String),
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let request = readiness::Readiness {
        mode,
        tag,
        release_ref,
    };
    if let Some(validated) = readiness::check(runner, root, &request, cargo)? {
        println!("{validated}");
    }
    Ok(())
}

/// Checks readiness, then runs the release gate as its own command, as the release
/// workflow's job runs it, and only when the checkout is ready.
fn check(
    runner: &dyn Cmd,
    root: &Path,
    request: &(String, String, String),
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    readiness(runner, root, request, cargo)?;
    let program = cargo()?;
    cmd::succeed(
        runner,
        &program,
        &["xtask", "check", "gate", "release"].map(OsStr::new),
    )
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn untagged(release_ref: &str) -> (String, String, String) {
        ("dry-run".to_owned(), String::new(), release_ref.to_owned())
    }

    fn checkout() -> std::io::Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
            "CHANGELOG.md",
            "LICENSE-MIT",
            "LICENSE-APACHE-2.0",
        ] {
            std::fs::write(root.path().join(file), file)?;
        }
        Ok(root)
    }

    fn cargo_answers() -> Fake {
        Fake::new(vec![(
            "cargo",
            Output {
                success: true,
                stdout: String::new(),
                stderr: String::new(),
            },
        )])
    }

    #[test]
    fn check_runs_the_release_gate_once_the_checkout_is_ready() -> std::io::Result<()> {
        let root = checkout()?;
        let runner = cargo_answers();

        assert_eq!(
            check(&runner, root.path(), &untagged("main"), &mut || Ok(
                "cargo".to_owned()
            )),
            Ok(())
        );
        assert_eq!(runner.calls(), ["cargo xtask check gate release"]);
        Ok(())
    }

    #[test]
    fn check_runs_no_gate_for_a_checkout_that_is_not_ready() -> std::io::Result<()> {
        let root = checkout()?;
        let runner = cargo_answers();

        assert_eq!(
            check(&runner, root.path(), &untagged("marky/topic"), &mut || Ok(
                "cargo".to_owned()
            )),
            Err("Unsupported release ref: marky/topic".to_owned())
        );
        std::fs::remove_file(root.path().join("LICENSE-MIT"))?;
        assert_eq!(
            check(&runner, root.path(), &untagged("main"), &mut || Ok(
                "cargo".to_owned()
            )),
            Err("LICENSE-MIT is required for release readiness.".to_owned())
        );
        assert!(runner.calls().is_empty(), "{:?}", runner.calls());
        Ok(())
    }
}
