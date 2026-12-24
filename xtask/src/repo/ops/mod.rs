//! Operating the repository: its download count, topic archives, and CI reruns.

pub mod cli;
pub mod downloads;
pub mod rerun;
pub mod topic;

use std::path::{Path, PathBuf};

use crate::kit::cmd::Cmd;
use crate::kit::github;

pub use cli::Task;

/// The variable `name`, unless unset or empty.
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Runs `task` on the checkout in the current folder.
pub fn run(runner: &dyn Cmd, task: Task) -> Result<(), String> {
    match task {
        Task::Downloads => {
            let work = tempfile::tempdir()
                .map_err(|error| format!("cannot make a work folder: {error}"))?;
            let said = downloads::publish(
                runner,
                &downloads::Status {
                    repository: &env("GITHUB_REPOSITORY").unwrap_or_default(),
                    server_url: &env("GITHUB_SERVER_URL")
                        .unwrap_or_else(|| "https://github.com".to_owned()),
                    has_token: env("GH_TOKEN").is_some(),
                    work: work.path(),
                },
            )?;
            println!("{said}");
        }
        Task::ArchiveTopic {
            base_ref,
            head_ref,
            out_dir,
            pr_number,
        } => {
            let number = pr_number.as_deref();
            let head = match &head_ref {
                Some(head_ref) => topic::Head::Local(head_ref),
                None => topic::Head::Pull {
                    number: number.unwrap_or_default(),
                    has_token: env("GH_TOKEN").or_else(|| env("GITHUB_TOKEN")).is_some(),
                },
            };
            let built = topic::build(
                runner,
                &topic::Topic {
                    checkout: Path::new("."),
                    base_ref: &base_ref,
                    head,
                    out_dir: out_dir.as_deref(),
                    pr_number: number,
                    repository: &env("GITHUB_REPOSITORY").unwrap_or_else(|| "local".to_owned()),
                    actor: &env("GITHUB_ACTOR")
                        .or_else(|| env("USER"))
                        .unwrap_or_else(|| "unknown".to_owned()),
                },
            )?;
            github::write_outputs(
                std::env::var_os("GITHUB_OUTPUT")
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
                    .as_deref(),
                &[
                    ("artifact-name", built.name.clone()),
                    ("artifact-path", built.path.display().to_string()),
                ],
            )
            .map_err(|error| format!("cannot write the step outputs: {error}"))?;
            println!("Built topic archive artifact: {}", built.name);
        }
        Task::RerunQueuedCi {
            run_id,
            repo,
            expected_attempt,
            dry_run,
        } => {
            let outcome = rerun::retry(
                runner,
                &rerun::Request {
                    repository: repo.as_deref(),
                    run_id,
                    expected_attempt,
                    dry_run,
                },
            )?;
            println!("{outcome}");
        }
    }
    Ok(())
}
