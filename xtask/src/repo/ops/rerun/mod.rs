//! Reruns a completed `CI` workflow run when every non-passing non-aggregator job was
//! cancelled because GitHub failed to acquire a hosted runner.

mod api;
mod policy;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};

use crate::kit::cmd::Cmd;

use api::{
    check_freshness, fetch_annotations, fetch_jobs, fetch_run, post_rerun_failed_jobs,
    resolve_repository,
};
use policy::{CI_WORKFLOW_PATH, JobDecision, check_run_gate, finalize_jobs, partition_jobs};

pub struct Request<'a> {
    /// `owner/name`; resolved via `gh repo view` when `None`.
    pub repository: Option<&'a str>,
    pub run_id: NonZeroU64,
    /// Refuse to act when the live run has moved to a different attempt.
    pub expected_attempt: Option<NonZeroU32>,
    /// Report eligibility without posting `rerun-failed-jobs`.
    pub dry_run: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Outcome {
    pub run_id: u64,
    pub run_attempt: u32,
    pub action: Action,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.action {
            Action::Reran { jobs } => write!(
                f,
                "Reran CI run {} (attempt {} -> next) for runner acquisition timeout(s): {}.",
                self.run_id,
                self.run_attempt,
                jobs.join(", ")
            ),
            Action::WouldRerun { jobs } => write!(
                f,
                "Would rerun CI run {} (attempt {}) for runner acquisition timeout(s): {}.",
                self.run_id,
                self.run_attempt,
                jobs.join(", ")
            ),
            Action::Skipped(reason) => write!(
                f,
                "Skipped CI run {} (attempt {}): {reason}.",
                self.run_id, self.run_attempt
            ),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Action {
    /// Posted `POST /repos/{owner}/{repo}/actions/runs/{run_id}/rerun-failed-jobs`.
    Reran {
        jobs: Vec<String>,
    },
    WouldRerun {
        jobs: Vec<String>,
    },
    /// Clean policy refusal so event-driven invocations stay green.
    Skipped(SkipReason),
}

#[derive(Debug, Eq, PartialEq)]
pub enum SkipReason {
    RunNotCompleted { status: String },
    AttemptChanged { expected: u32, actual: u32 },
    RunPassed { conclusion: String },
    UnsupportedEvent { event: String },
    NoRunnerTimeoutJobs,
    DisqualifyingJobs { jobs: Vec<DisqualifyingJob> },
    StaleRun(StaleReason),
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RunNotCompleted { status } => write!(f, "run status is {status}"),
            Self::AttemptChanged { expected, actual } => {
                write!(f, "attempt changed from {expected} to {actual}")
            }
            Self::RunPassed { conclusion } => write!(f, "run concluded {conclusion}"),
            Self::UnsupportedEvent { event } => write!(f, "unsupported event {event}"),
            Self::NoRunnerTimeoutJobs => write!(f, "no runner acquisition timeout jobs found"),
            Self::DisqualifyingJobs { jobs } => {
                write!(f, "disqualifying jobs: ")?;
                for (index, job) in jobs.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{} ({})", job.name, job.reason)?;
                }
                Ok(())
            }
            Self::StaleRun(reason) => write!(f, "stale run: {reason}"),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct DisqualifyingJob {
    pub name: String,
    pub reason: DisqualifyReason,
}

#[derive(Debug, Eq, PartialEq)]
pub enum DisqualifyReason {
    Failure,
    TimedOut,
    CancelledAfterStart,
    CancelledByConcurrency,
    CancelledOther,
    UnexplainedAggregatorFailure,
    Incomplete,
    OtherConclusion(String),
}

impl fmt::Display for DisqualifyReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failure => f.write_str("failure"),
            Self::TimedOut => f.write_str("timed out"),
            Self::CancelledAfterStart => f.write_str("cancelled after starting"),
            Self::CancelledByConcurrency => f.write_str("cancelled by concurrency"),
            Self::CancelledOther => f.write_str("cancelled"),
            Self::UnexplainedAggregatorFailure => {
                f.write_str("aggregator failed without upstream timeout")
            }
            Self::Incomplete => f.write_str("incomplete"),
            Self::OtherConclusion(conclusion) => f.write_str(conclusion),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum StaleReason {
    PullRequestClosed {
        number: u64,
    },
    PullRequestNotFound,
    PullRequestHeadMoved {
        number: u64,
        current_sha: String,
        run_sha: String,
    },
    BranchDeleted {
        branch: String,
    },
    BranchMoved {
        branch: String,
        current_sha: String,
        run_sha: String,
    },
    SupersededByRun {
        newer_run_id: u64,
    },
}

impl fmt::Display for StaleReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PullRequestClosed { number } => write!(f, "PR #{number} is closed"),
            Self::PullRequestNotFound => f.write_str("pull request not found"),
            Self::PullRequestHeadMoved {
                number,
                current_sha,
                run_sha,
            } => write!(
                f,
                "PR #{number} head moved from {} to {}",
                short_sha(run_sha),
                short_sha(current_sha)
            ),
            Self::BranchDeleted { branch } => write!(f, "branch {branch} no longer exists"),
            Self::BranchMoved {
                branch,
                current_sha,
                run_sha,
            } => write!(
                f,
                "branch {branch} moved from {} to {}",
                short_sha(run_sha),
                short_sha(current_sha)
            ),
            Self::SupersededByRun { newer_run_id } => {
                write!(f, "superseded by newer CI run {newer_run_id}")
            }
        }
    }
}

fn short_sha(sha: &str) -> &str {
    if sha.len() > 12 && sha.is_ascii() {
        &sha[..12]
    } else {
        sha
    }
}

/// Evaluates `request` against live GitHub REST metadata and reruns failed or cancelled jobs
/// if and only if every non-passing non-aggregator job is a hosted-runner acquisition timeout
/// and the run is fresh and current.
///
/// # Errors
///
/// Returns `Err` for invalid arguments, wrong workflow path, `gh` failures, or malformed or
/// truncated API responses. Policy refusals return `Ok(Outcome { action: Action::Skipped(..), .. })`.
pub fn retry(runner: &dyn Cmd, request: &Request<'_>) -> Result<Outcome, String> {
    let repo = resolve_repository(runner, request.repository)?;
    let run = fetch_run(runner, &repo, request.run_id)?;
    if run.path != CI_WORKFLOW_PATH {
        return Err(format!(
            "workflow run {} belongs to {}, expected {CI_WORKFLOW_PATH}",
            run.id, run.path
        ));
    }
    let skipped = |reason| {
        Ok(Outcome {
            run_id: run.id,
            run_attempt: run.attempt.get(),
            action: Action::Skipped(reason),
        })
    };
    if let Some(reason) = check_run_gate(&run, request) {
        return skipped(reason);
    }
    let jobs = fetch_jobs(runner, &repo, request.run_id, run.attempt)?;
    let partition = partition_jobs(&jobs);
    if !partition.disqualified.is_empty() {
        return skipped(SkipReason::DisqualifyingJobs {
            jobs: partition.disqualified,
        });
    }
    if partition.timeout_candidates.is_empty() {
        return skipped(SkipReason::NoRunnerTimeoutJobs);
    }
    let mut annotations = BTreeMap::new();
    for candidate in &partition.timeout_candidates {
        annotations.insert(
            candidate.id,
            fetch_annotations(runner, &repo, candidate.id)?,
        );
    }
    let timeout_jobs = match finalize_jobs(partition, &annotations) {
        JobDecision::Eligible { timeout_jobs } => timeout_jobs,
        JobDecision::Refused(reason) => return skipped(reason),
    };
    if let Some(stale) = check_freshness(runner, &repo, &run)? {
        return skipped(SkipReason::StaleRun(stale));
    }
    let action = if request.dry_run {
        Action::WouldRerun { jobs: timeout_jobs }
    } else {
        post_rerun_failed_jobs(runner, &repo, request.run_id)?;
        Action::Reran { jobs: timeout_jobs }
    };
    Ok(Outcome {
        run_id: run.id,
        run_attempt: run.attempt.get(),
        action,
    })
}
