//! `cargo xtask <stage> <task>`, as clap reads it.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use super::policy;
use super::{build, ops, release, setup, tools, verify};
use crate::kit::cargo::workspace_root;
use crate::kit::cmd::System;

/// Build and check the gitserious repository.
#[derive(Debug, Parser)]
#[command(name = "xtask", bin_name = "cargo xtask")]
struct Xtask {
    #[command(subcommand)]
    stage: Stage,
}

#[derive(Debug, Subcommand)]
enum Stage {
    /// Check that this machine can work on the repository.
    #[command(subcommand)]
    Setup(setup::Task),
    /// Make files from the repository, and change nothing outside their folder.
    #[command(subcommand)]
    Build(build::Task),
    /// Check the repository, and change nothing in it.
    #[command(subcommand)]
    Verify(verify::Task),
    /// Prepare, check, and make a release, one workflow step at a time.
    #[command(subcommand)]
    Release(release::Task),
    /// Operate the repository: its download count, topic archives, and CI reruns.
    #[command(subcommand)]
    Ops(ops::Task),
    /// Local developer-experience utilities.
    #[command(subcommand)]
    Tools(tools::Task),
}

/// Runs the task the command line names.
pub fn run() -> ExitCode {
    let root = workspace_root();
    let cargo = std::env::var_os("CARGO");
    let mut stage = Xtask::parse().stage;
    if let Stage::Build(task) = &mut stage
        && let Err(problem) = task.resolve_paths()
    {
        return fail(&problem);
    }
    // A release step works on the checkout it runs in, as the workflow's job checks it out;
    // every other task works on this crate's workspace.
    if let Stage::Release(task) = stage {
        let checkout = match std::env::current_dir() {
            Ok(checkout) => checkout,
            Err(error) => return fail(&format!("cannot read the current folder: {error}")),
        };
        // Checked once, however many steps of the task need Cargo.
        let mut checked: Option<Result<String, String>> = None;
        let mut pinned = || {
            checked
                .get_or_insert_with(|| {
                    policy::toolchain(&System, &checkout, cargo.as_deref())
                        .map(|toolchain| toolchain.cargo)
                })
                .clone()
        };
        return outcome(release::run(&System, &checkout, task, &mut pinned));
    }
    // An archive is of the checkout the job runs in, as a release step's is.
    if let Stage::Ops(task) = stage {
        return outcome(ops::run(&System, task));
    }
    if let Stage::Tools(task) = stage {
        return outcome(tools::run(&root, task));
    }
    if let Err(error) = std::env::set_current_dir(&root) {
        return fail(&format!("cannot enter {}: {error}", root.display()));
    }
    match stage {
        Stage::Setup(task) => setup::run(&System, &root, cargo.as_deref(), task),
        Stage::Build(task) => build::dispatch(&System, &root, cargo.as_deref(), task),
        Stage::Verify(task) => verify::dispatch(&root, cargo.as_deref(), task),
        Stage::Release(_) | Stage::Ops(_) | Stage::Tools(_) => {
            unreachable!("release, ops, and tools tasks return above")
        }
    }
}

fn outcome(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => fail(&problem),
    }
}

fn fail(problem: &str) -> ExitCode {
    eprintln!("error: {problem}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        Xtask::command().debug_assert();
    }

    #[test]
    fn run_takes_its_arguments_with_or_without_a_separator() {
        for line in [
            ["cargo xtask", "build", "run", "--", "--version"].as_slice(),
            ["cargo xtask", "build", "run", "--version"].as_slice(),
        ] {
            assert!(
                matches!(
                    Xtask::parse_from(line).stage,
                    Stage::Build(build::Task::Run { args }) if args == [OsString::from("--version")]
                ),
                "{line:?}"
            );
        }
    }

    #[test]
    fn verify_parses_and_retired_check_alias_is_rejected() {
        assert!(matches!(
            Xtask::parse_from(["cargo xtask", "verify", "fmt"]).stage,
            Stage::Verify(verify::Task::Fmt)
        ));
        assert!(Xtask::try_parse_from(["cargo xtask", "check", "fmt"]).is_err());
    }

    #[test]
    fn ops_rerun_queued_ci_parses_flags() {
        assert!(matches!(
            Xtask::parse_from([
                "cargo xtask",
                "ops",
                "rerun-queued-ci",
                "--run-id",
                "42",
                "--repo",
                "owner/name",
                "--expected-attempt",
                "2",
                "--dry-run",
            ])
            .stage,
            Stage::Ops(ops::Task::RerunQueuedCi {
                run_id,
                repo: Some(repo),
                expected_attempt: Some(expected_attempt),
                dry_run: true,
            }) if run_id.get() == 42 && repo == "owner/name" && expected_attempt.get() == 2
        ));
        assert!(matches!(
            Xtask::parse_from(["cargo xtask", "ops", "rerun-queued-ci", "--run-id", "42"]).stage,
            Stage::Ops(ops::Task::RerunQueuedCi {
                run_id,
                repo: None,
                expected_attempt: None,
                dry_run: false,
            }) if run_id.get() == 42
        ));
        for invalid in [
            ["cargo xtask", "ops", "rerun-queued-ci", "--run-id", "0"].as_slice(),
            [
                "cargo xtask",
                "ops",
                "rerun-queued-ci",
                "--run-id",
                "42",
                "--expected-attempt",
                "0",
            ]
            .as_slice(),
            [
                "cargo xtask",
                "ops",
                "rerun-queued-ci",
                "--run-id",
                "42",
                "--max-attempts",
                "3",
            ]
            .as_slice(),
        ] {
            assert!(Xtask::try_parse_from(invalid).is_err(), "{invalid:?}");
        }
    }
}
