//! `cargo xtask release`: the steps of making a release, one per workflow job. Each reads
//! the environment its workflow step sets, as the release scripts did.

pub mod prepare;
pub mod readiness;
pub mod request;
pub mod tag;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::kit::cmd::{self, Cmd};
use crate::kit::{github, tools};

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
        Task::Readiness => readiness(runner, root, cargo),
        // The gate runs as its own command, as the release workflow's job runs it.
        Task::Check => {
            readiness(runner, root, cargo)?;
            let program = cargo()?;
            cmd::succeed(
                runner,
                &program,
                &["xtask", "check", "gate", "release"].map(OsStr::new),
            )
        }
    }
}

/// Checks the checkout can be released, printing what it validated for a tag.
pub fn readiness(
    runner: &dyn Cmd,
    root: &Path,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let validated = readiness::check(
        runner,
        root,
        &readiness::Readiness {
            mode: &or(env(&["RELEASE_MODE"]), "dry-run"),
            tag: &env(&["RELEASE_TAG"]),
            release_ref: &env(&["RELEASE_REF", "GITHUB_REF_NAME"]),
        },
        cargo,
    )?;
    if let Some(validated) = validated {
        println!("{validated}");
    }
    Ok(())
}
