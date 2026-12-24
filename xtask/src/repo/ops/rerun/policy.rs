//! Pure rerun eligibility and freshness policy for completed `CI` workflow runs.

use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;

use time::OffsetDateTime;

use super::{DisqualifyReason, DisqualifyingJob, Request, SkipReason, StaleReason};

pub(super) const CI_WORKFLOW_PATH: &str = ".github/workflows/ci.yml";
pub(super) const RUNNER_TIMEOUT_MESSAGE: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts";
pub(super) const CONCURRENCY_CANCEL_PREFIX: &str =
    "Canceling since a higher priority waiting request for ";

pub(super) const AGGREGATORS: &[AggregatorScope] = &[
    AggregatorScope {
        job_name: "ci-pass",
        covers_exact: &["ref-policy", "package-inspect"],
        covers_prefix: &[
            "check-code / ",
            "check-fmt / ",
            "check-lint / ",
            "test / ",
            "evals-quality / ",
            "native-binaries / ",
        ],
    },
    AggregatorScope {
        job_name: "automation-quality / automation-quality",
        covers_exact: &[],
        covers_prefix: &["automation-quality / "],
    },
    AggregatorScope {
        job_name: "dependency-security / dependency-security",
        covers_exact: &[],
        covers_prefix: &["dependency-security / "],
    },
    AggregatorScope {
        job_name: "native-binaries / native-binaries",
        covers_exact: &[],
        covers_prefix: &["native-binaries / "],
    },
];

pub(super) struct AggregatorScope {
    pub(super) job_name: &'static str,
    covers_exact: &'static [&'static str],
    covers_prefix: &'static [&'static str],
}

impl AggregatorScope {
    fn covers(&self, job_name: &str) -> bool {
        job_name != self.job_name
            && (self.covers_exact.contains(&job_name)
                || self
                    .covers_prefix
                    .iter()
                    .any(|prefix| job_name.starts_with(prefix)))
    }
}

pub(super) struct RepoSlug {
    owner: String,
    name: String,
}

impl RepoSlug {
    pub(super) fn parse(raw: &str) -> Result<Self, String> {
        let Some((owner, name)) = raw.split_once('/') else {
            return Err(format!("repository must be OWNER/NAME, got {raw:?}"));
        };
        if name.contains('/') || !is_repo_segment(owner) || !is_repo_segment(name) {
            return Err(format!("repository must be OWNER/NAME, got {raw:?}"));
        }
        Ok(Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }
}

impl fmt::Display for RepoSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

fn is_repo_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub(super) struct RunSnapshot {
    pub(super) id: u64,
    pub(super) path: String,
    pub(super) event: CiEvent,
    pub(super) status: RunStatus,
    pub(super) conclusion: Option<Conclusion>,
    pub(super) attempt: NonZeroU32,
    pub(super) run_number: u64,
    pub(super) head_sha: String,
    pub(super) created_at: OffsetDateTime,
}

pub(super) enum CiEvent {
    PullRequest {
        head_branch: String,
        head_owner: Option<String>,
        pull_numbers: Vec<u64>,
    },
    Push {
        branch: String,
    },
    Other(String),
}

#[derive(Eq, PartialEq)]
pub(super) enum RunStatus {
    Completed,
    Other(String),
}

impl RunStatus {
    pub(super) fn parse(raw: String) -> Self {
        if raw == "completed" {
            Self::Completed
        } else {
            Self::Other(raw)
        }
    }
}

#[derive(Eq, PartialEq)]
pub(super) enum Conclusion {
    Success,
    Skipped,
    Failure,
    Cancelled,
    TimedOut,
    Other(String),
}

impl Conclusion {
    pub(super) fn parse(raw: String) -> Self {
        match raw.as_str() {
            "success" => Self::Success,
            "skipped" => Self::Skipped,
            "failure" => Self::Failure,
            "cancelled" => Self::Cancelled,
            "timed_out" => Self::TimedOut,
            _ => Self::Other(raw),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Success => "success",
            Self::Skipped => "skipped",
            Self::Failure => "failure",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
            Self::Other(other) => other,
        }
    }
}

pub(super) struct Job {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) status: RunStatus,
    pub(super) conclusion: Option<Conclusion>,
    pub(super) acquired_runner: bool,
    pub(super) ran_steps: bool,
}

pub(super) struct Annotation {
    pub(super) level: String,
    pub(super) message: String,
}

pub(super) enum AnnotationSignal {
    RunnerAcquisitionTimeout,
    ConcurrencyCancel,
    Other,
}

pub(super) struct JobPartition<'a> {
    pub(super) timeout_candidates: Vec<&'a Job>,
    pending_aggregators: Vec<(&'a Job, &'static AggregatorScope)>,
    pub(super) disqualified: Vec<DisqualifyingJob>,
}

pub(super) enum JobDecision {
    Eligible { timeout_jobs: Vec<String> },
    Refused(SkipReason),
}

pub(super) struct PullState {
    pub(super) number: u64,
    pub(super) open: bool,
    pub(super) head_sha: String,
}

pub(super) struct RunSummary {
    pub(super) id: u64,
    pub(super) run_number: u64,
    pub(super) head_owner: Option<String>,
    pub(super) head_branch: Option<String>,
    pub(super) pull_numbers: Vec<u64>,
    pub(super) created_at: OffsetDateTime,
}

pub(super) fn check_run_gate(run: &RunSnapshot, request: &Request<'_>) -> Option<SkipReason> {
    if let RunStatus::Other(status) = &run.status {
        return Some(SkipReason::RunNotCompleted {
            status: status.clone(),
        });
    }
    if let Some(expected) = request.expected_attempt
        && expected != run.attempt
    {
        return Some(SkipReason::AttemptChanged {
            expected: expected.get(),
            actual: run.attempt.get(),
        });
    }
    if let Some(conclusion @ (Conclusion::Success | Conclusion::Skipped)) = &run.conclusion {
        return Some(SkipReason::RunPassed {
            conclusion: conclusion.as_str().to_owned(),
        });
    }
    if let CiEvent::Other(event) = &run.event {
        return Some(SkipReason::UnsupportedEvent {
            event: event.clone(),
        });
    }
    None
}

fn aggregator_for(job_name: &str) -> Option<&'static AggregatorScope> {
    AGGREGATORS.iter().find(|scope| scope.job_name == job_name)
}

pub(super) fn partition_jobs(jobs: &[Job]) -> JobPartition<'_> {
    let mut ordered: Vec<&Job> = jobs.iter().collect();
    ordered.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));

    let mut timeout_candidates = Vec::new();
    let mut pending_aggregators = Vec::new();
    let mut disqualified = Vec::new();

    for job in ordered {
        if job.status != RunStatus::Completed {
            disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::Incomplete,
            });
            continue;
        }
        match &job.conclusion {
            Some(Conclusion::Success | Conclusion::Skipped) => {}
            Some(Conclusion::Cancelled) if !job.acquired_runner && !job.ran_steps => {
                timeout_candidates.push(job);
            }
            Some(Conclusion::Failure) => {
                if let Some(scope) = aggregator_for(&job.name) {
                    pending_aggregators.push((job, scope));
                } else {
                    disqualified.push(DisqualifyingJob {
                        name: job.name.clone(),
                        reason: DisqualifyReason::Failure,
                    });
                }
            }
            Some(Conclusion::TimedOut) => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::TimedOut,
            }),
            Some(Conclusion::Cancelled) => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::CancelledAfterStart,
            }),
            Some(Conclusion::Other(other)) => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::OtherConclusion(other.clone()),
            }),
            None => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::OtherConclusion("missing".to_owned()),
            }),
        }
    }

    JobPartition {
        timeout_candidates,
        pending_aggregators,
        disqualified,
    }
}

fn normalize_message(message: &str) -> &str {
    let trimmed = message.trim();
    trimmed.strip_suffix('.').unwrap_or(trimmed)
}

pub(super) fn classify_annotations(annotations: &[Annotation]) -> AnnotationSignal {
    if annotations.iter().any(|annotation| {
        annotation
            .message
            .trim()
            .starts_with(CONCURRENCY_CANCEL_PREFIX)
    }) {
        return AnnotationSignal::ConcurrencyCancel;
    }
    let mut failure_messages = annotations
        .iter()
        .filter(|annotation| annotation.level == "failure")
        .map(|annotation| normalize_message(&annotation.message));
    let Some(first) = failure_messages.next() else {
        return AnnotationSignal::Other;
    };
    if first == RUNNER_TIMEOUT_MESSAGE && failure_messages.all(|msg| msg == RUNNER_TIMEOUT_MESSAGE)
    {
        AnnotationSignal::RunnerAcquisitionTimeout
    } else {
        AnnotationSignal::Other
    }
}

pub(super) fn finalize_jobs(
    partition: JobPartition<'_>,
    annotations: &BTreeMap<u64, Vec<Annotation>>,
) -> JobDecision {
    let mut timeout_jobs = Vec::new();
    let mut disqualified = partition.disqualified;

    for job in partition.timeout_candidates {
        let job_annotations = annotations.get(&job.id).map_or(&[][..], Vec::as_slice);
        match classify_annotations(job_annotations) {
            AnnotationSignal::RunnerAcquisitionTimeout => timeout_jobs.push(job.name.clone()),
            AnnotationSignal::ConcurrencyCancel => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::CancelledByConcurrency,
            }),
            AnnotationSignal::Other => disqualified.push(DisqualifyingJob {
                name: job.name.clone(),
                reason: DisqualifyReason::CancelledOther,
            }),
        }
    }

    for (aggregator, scope) in partition.pending_aggregators {
        if !timeout_jobs.iter().any(|name| scope.covers(name)) {
            disqualified.push(DisqualifyingJob {
                name: aggregator.name.clone(),
                reason: DisqualifyReason::UnexplainedAggregatorFailure,
            });
        }
    }

    disqualified.sort_by(|left, right| left.name.cmp(&right.name));
    if !disqualified.is_empty() {
        return JobDecision::Refused(SkipReason::DisqualifyingJobs { jobs: disqualified });
    }
    if timeout_jobs.is_empty() {
        return JobDecision::Refused(SkipReason::NoRunnerTimeoutJobs);
    }
    timeout_jobs.sort();
    JobDecision::Eligible { timeout_jobs }
}

fn is_newer_run(candidate: &RunSummary, run: &RunSnapshot) -> bool {
    candidate.id != run.id
        && (candidate.created_at, candidate.run_number) > (run.created_at, run.run_number)
}

pub(super) fn check_pull_freshness(
    run: &RunSnapshot,
    pulls: &[PullState],
    recent_runs: &[RunSummary],
    head_owner: Option<&str>,
    head_branch: &str,
) -> Option<StaleReason> {
    let Some(first_pull) = pulls.first() else {
        return Some(StaleReason::PullRequestNotFound);
    };
    let Some(open_match) = pulls
        .iter()
        .find(|pull| pull.open && pull.head_sha == run.head_sha)
    else {
        if let Some(moved) = pulls.iter().find(|pull| pull.open) {
            return Some(StaleReason::PullRequestHeadMoved {
                number: moved.number,
                current_sha: moved.head_sha.clone(),
                run_sha: run.head_sha.clone(),
            });
        }
        return Some(StaleReason::PullRequestClosed {
            number: first_pull.number,
        });
    };
    for candidate in recent_runs {
        if !is_newer_run(candidate, run) {
            continue;
        }
        let matches_pr = if candidate.pull_numbers.is_empty() {
            head_owner.is_some()
                && candidate.head_owner.as_deref() == head_owner
                && candidate.head_branch.as_deref() == Some(head_branch)
        } else {
            candidate.pull_numbers.contains(&open_match.number)
        };
        if matches_pr {
            return Some(StaleReason::SupersededByRun {
                newer_run_id: candidate.id,
            });
        }
    }
    None
}

pub(super) fn check_push_freshness(
    run: &RunSnapshot,
    branch: &str,
    current_sha: Option<&str>,
    recent_runs: &[RunSummary],
) -> Option<StaleReason> {
    let Some(current_sha) = current_sha else {
        return Some(StaleReason::BranchDeleted {
            branch: branch.to_owned(),
        });
    };
    if current_sha != run.head_sha {
        return Some(StaleReason::BranchMoved {
            branch: branch.to_owned(),
            current_sha: current_sha.to_owned(),
            run_sha: run.head_sha.clone(),
        });
    }
    for candidate in recent_runs {
        if is_newer_run(candidate, run) && candidate.head_branch.as_deref() == Some(branch) {
            return Some(StaleReason::SupersededByRun {
                newer_run_id: candidate.id,
            });
        }
    }
    None
}
