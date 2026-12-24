use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroU64};
use std::path::Path;

use serde_json::{Value, json};

use crate::kit::cmd::{Fake, Output};

use super::api::{
    encode_query_value, encode_ref_path, is_not_found, parse_annotations_pages, parse_jobs_pages,
};
use super::policy::{
    AGGREGATORS, Annotation, AnnotationSignal, CI_WORKFLOW_PATH, Conclusion, Job, JobDecision,
    RUNNER_TIMEOUT_MESSAGE, RunStatus, classify_annotations, finalize_jobs, partition_jobs,
};
use super::{
    Action, DisqualifyReason, DisqualifyingJob, Outcome, Request, SkipReason, StaleReason, retry,
};

const REPO: &str = "markyjordan/gitserious";
const HEAD_SHA: &str = "abc1234567890000000000000000000000000001";
const NEW_SHA: &str = "def9876543210000000000000000000000000002";
const RUN_CREATED_AT: &str = "2026-12-20T10:00:00Z";
const NEWER_CREATED_AT: &str = "2026-12-20T10:30:00Z";
const TIMEOUT_FULL: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts.";
const CONCURRENCY_MSG: &str = "Canceling since a higher priority waiting request for CI-729 exists";

fn ok_json(value: &Value) -> Output {
    Output {
        success: true,
        stdout: value.to_string(),
        stderr: String::new(),
    }
}

fn ok_text(text: &str) -> Output {
    Output {
        success: true,
        stdout: text.to_owned(),
        stderr: String::new(),
    }
}

fn err_out(stderr: &str) -> Output {
    Output {
        success: false,
        stdout: String::new(),
        stderr: stderr.to_owned(),
    }
}

fn nonzero_u64(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap_or(NonZeroU64::MIN)
}

fn nonzero_u32(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap_or(NonZeroU32::MIN)
}

fn base_request(run_id: u64) -> Request<'static> {
    Request {
        repository: Some(REPO),
        run_id: nonzero_u64(run_id),
        expected_attempt: None,
        dry_run: false,
    }
}

fn pr_run_json(run_id: u64, attempt: u32, conclusion: &str, pull_numbers: &[u64]) -> Value {
    json!({
        "id": run_id,
        "path": CI_WORKFLOW_PATH,
        "event": "pull_request",
        "status": "completed",
        "conclusion": conclusion,
        "run_attempt": attempt,
        "run_number": 100,
        "head_branch": "fix-foo",
        "head_sha": HEAD_SHA,
        "head_repository": { "full_name": "markyjordan/gitserious" },
        "pull_requests": pull_numbers.iter().map(|n| json!({ "number": n })).collect::<Vec<_>>(),
        "created_at": RUN_CREATED_AT,
    })
}

fn push_run_json(run_id: u64, branch: &str) -> Value {
    json!({
        "id": run_id,
        "path": CI_WORKFLOW_PATH,
        "event": "push",
        "status": "completed",
        "conclusion": "failure",
        "run_attempt": 1,
        "run_number": 200,
        "head_branch": branch,
        "head_sha": HEAD_SHA,
        "head_repository": { "full_name": REPO },
        "pull_requests": [],
        "created_at": RUN_CREATED_AT,
    })
}

fn job_json(
    id: u64,
    name: &str,
    status: &str,
    conclusion: Option<&str>,
    runner_name: Option<&str>,
    steps: usize,
) -> Value {
    let step_list: Vec<Value> = (0..steps).map(|_| json!({})).collect();
    json!({
        "id": id,
        "name": name,
        "status": status,
        "conclusion": conclusion,
        "runner_name": runner_name,
        "steps": step_list,
    })
}

fn jobs_pages(jobs: &[Value]) -> Value {
    json!([{
        "total_count": jobs.len(),
        "jobs": jobs,
    }])
}

fn annotations_pages(items: Vec<(&str, &str)>) -> Value {
    json!([items
        .into_iter()
        .map(|(level, message)| json!({ "annotation_level": level, "message": message }))
        .collect::<Vec<_>>()])
}

fn pull_json(number: u64, state: &str, sha: &str) -> Value {
    json!({
        "number": number,
        "state": state,
        "head": { "sha": sha },
    })
}

fn timeout_run_jobs() -> Vec<Value> {
    vec![
        job_json(
            101,
            "ref-policy",
            "completed",
            Some("success"),
            Some("ubuntu-1"),
            2,
        ),
        job_json(
            102,
            "check-code / cargo check (macos-15)",
            "completed",
            Some("cancelled"),
            Some(""),
            0,
        ),
        job_json(
            103,
            "test / cargo test (macos-15)",
            "completed",
            Some("cancelled"),
            None,
            0,
        ),
        job_json(
            104,
            "package-inspect",
            "completed",
            Some("skipped"),
            None,
            0,
        ),
        job_json(
            105,
            "ci-pass",
            "completed",
            Some("failure"),
            Some("ubuntu-2"),
            2,
        ),
    ]
}

fn timeout_annotations() -> Value {
    annotations_pages(vec![
        (
            "notice",
            "Requested macOS runner capacity is temporarily constrained.",
        ),
        ("failure", TIMEOUT_FULL),
    ])
}

fn has_post_call(runner: &Fake) -> bool {
    runner
        .calls()
        .iter()
        .any(|call| call.contains("--method POST"))
}

fn has_annotation_call(runner: &Fake) -> bool {
    runner
        .calls()
        .iter()
        .any(|call| call.contains("/annotations"))
}

#[test]
fn annotation_classification_handles_timeout_concurrency_and_extra_failure() {
    let timeout_with_notice = vec![
        Annotation {
            level: "notice".to_owned(),
            message: "Capacity warning".to_owned(),
        },
        Annotation {
            level: "failure".to_owned(),
            message: format!("  {TIMEOUT_FULL}  "),
        },
    ];
    assert!(matches!(
        classify_annotations(&timeout_with_notice),
        AnnotationSignal::RunnerAcquisitionTimeout
    ));

    let timeout_without_dot = vec![Annotation {
        level: "failure".to_owned(),
        message: RUNNER_TIMEOUT_MESSAGE.to_owned(),
    }];
    assert!(matches!(
        classify_annotations(&timeout_without_dot),
        AnnotationSignal::RunnerAcquisitionTimeout
    ));

    let concurrency = vec![Annotation {
        level: "failure".to_owned(),
        message: CONCURRENCY_MSG.to_owned(),
    }];
    assert!(matches!(
        classify_annotations(&concurrency),
        AnnotationSignal::ConcurrencyCancel
    ));

    let spoofed_extra_failure = vec![
        Annotation {
            level: "failure".to_owned(),
            message: TIMEOUT_FULL.to_owned(),
        },
        Annotation {
            level: "failure".to_owned(),
            message: "Process completed with exit code 1.".to_owned(),
        },
    ];
    assert!(matches!(
        classify_annotations(&spoofed_extra_failure),
        AnnotationSignal::Other
    ));

    assert!(matches!(classify_annotations(&[]), AnnotationSignal::Other));
}

#[test]
fn observed_timeout_run_51083084283_reruns_once_via_rerun_failed_jobs() {
    let run_id = 51_083_084_283;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_102 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/102/annotations?per_page=100");
    let ann_103 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/103/annotations?per_page=100");
    let pr_key = format!("gh api repos/{REPO}/pulls/729");
    let recent_runs_key = format!(
        "gh api repos/{REPO}/actions/workflows/ci.yml/runs?event=pull_request&branch=fix-foo&per_page=20"
    );
    let post_key =
        format!("gh api --method POST repos/{REPO}/actions/runs/{run_id}/rerun-failed-jobs");

    let runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&pr_key, ok_json(&pull_json(729, "open", HEAD_SHA))),
        (&recent_runs_key, ok_json(&json!({ "workflow_runs": [] }))),
        (&post_key, ok_json(&json!({}))),
    ]);

    let outcome = retry(&runner, &base_request(run_id));
    assert_eq!(
        outcome,
        Ok(Outcome {
            run_id,
            run_attempt: 1,
            action: Action::Reran {
                jobs: vec![
                    "check-code / cargo check (macos-15)".to_owned(),
                    "test / cargo test (macos-15)".to_owned(),
                ],
            },
        })
    );
    assert_eq!(
        outcome
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
        "Reran CI run 51083084283 (attempt 1 -> next) for runner acquisition timeout(s): \
         check-code / cargo check (macos-15), test / cargo test (macos-15)."
    );
    let post_calls: Vec<_> = runner
        .calls()
        .into_iter()
        .filter(|call| call.contains("--method POST"))
        .collect();
    assert_eq!(post_calls, vec![post_key]);
}

#[test]
fn dry_run_performs_freshness_check_without_posting() {
    let run_id = 51_083_084_283;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_102 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/102/annotations?per_page=100");
    let ann_103 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/103/annotations?per_page=100");
    let pr_key = format!("gh api repos/{REPO}/pulls/729");
    let recent_runs_key = format!(
        "gh api repos/{REPO}/actions/workflows/ci.yml/runs?event=pull_request&branch=fix-foo&per_page=20"
    );
    let runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&pr_key, ok_json(&pull_json(729, "open", HEAD_SHA))),
        (&recent_runs_key, ok_json(&json!({ "workflow_runs": [] }))),
    ]);
    let request = Request {
        dry_run: true,
        ..base_request(run_id)
    };
    let outcome = retry(&runner, &request);
    assert_eq!(
        outcome,
        Ok(Outcome {
            run_id,
            run_attempt: 1,
            action: Action::WouldRerun {
                jobs: vec![
                    "check-code / cargo check (macos-15)".to_owned(),
                    "test / cargo test (macos-15)".to_owned(),
                ],
            },
        })
    );
    assert!(!has_post_call(&runner));
    assert!(runner.calls().iter().any(|call| call == &recent_runs_key));
}

#[test]
fn observed_concurrency_cancel_51144178187_skips_rerun() {
    let run_id = 51_144_178_187;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_201 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/201/annotations?per_page=100");
    let jobs = vec![job_json(
        201,
        "check-code / cargo check (macos-15)",
        "completed",
        Some("cancelled"),
        None,
        0,
    )];
    let runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "cancelled", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&jobs))),
        (
            &ann_201,
            ok_json(&annotations_pages(vec![("failure", CONCURRENCY_MSG)])),
        ),
    ]);
    let outcome = retry(&runner, &base_request(run_id));
    assert_eq!(
        outcome,
        Ok(Outcome {
            run_id,
            run_attempt: 1,
            action: Action::Skipped(SkipReason::DisqualifyingJobs {
                jobs: vec![DisqualifyingJob {
                    name: "check-code / cargo check (macos-15)".to_owned(),
                    reason: DisqualifyReason::CancelledByConcurrency,
                }],
            }),
        })
    );
    assert!(!has_post_call(&runner));
}

#[test]
fn observed_mixed_failure_50039133388_skips_without_fetching_annotations() {
    let run_id = 50_039_133_388;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let jobs = vec![
        job_json(
            301,
            "automation-quality / shellcheck",
            "completed",
            Some("failure"),
            Some("ubuntu-1"),
            3,
        ),
        job_json(
            302,
            "automation-quality / release-policy-fixtures",
            "completed",
            Some("failure"),
            Some("ubuntu-2"),
            3,
        ),
        job_json(
            303,
            "automation-quality / automation-quality",
            "completed",
            Some("failure"),
            Some("ubuntu-3"),
            2,
        ),
        job_json(
            304,
            "check-code / cargo check (macos-15)",
            "completed",
            Some("cancelled"),
            None,
            0,
        ),
        job_json(
            305,
            "ci-pass",
            "completed",
            Some("failure"),
            Some("ubuntu-4"),
            2,
        ),
    ];
    let runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&jobs))),
    ]);
    let outcome = retry(&runner, &base_request(run_id));
    assert_eq!(
        outcome,
        Ok(Outcome {
            run_id,
            run_attempt: 1,
            action: Action::Skipped(SkipReason::DisqualifyingJobs {
                jobs: vec![
                    DisqualifyingJob {
                        name: "automation-quality / release-policy-fixtures".to_owned(),
                        reason: DisqualifyReason::Failure,
                    },
                    DisqualifyingJob {
                        name: "automation-quality / shellcheck".to_owned(),
                        reason: DisqualifyReason::Failure,
                    },
                ],
            }),
        })
    );
    assert!(!has_annotation_call(&runner));
    assert!(!has_post_call(&runner));
}

#[test]
fn manual_cancel_and_started_then_cancelled_skip_rerun() {
    let manual_jobs = vec![Job {
        id: 1,
        name: "check-code / cargo check (macos-15)".to_owned(),
        status: RunStatus::Completed,
        conclusion: Some(Conclusion::Cancelled),
        acquired_runner: false,
        ran_steps: false,
    }];
    let mut manual_annotations = BTreeMap::new();
    manual_annotations.insert(
        1,
        vec![Annotation {
            level: "failure".to_owned(),
            message: "The operation was canceled.".to_owned(),
        }],
    );
    assert!(matches!(
        finalize_jobs(partition_jobs(&manual_jobs), &manual_annotations),
        JobDecision::Refused(SkipReason::DisqualifyingJobs { jobs })
            if jobs == vec![DisqualifyingJob {
                name: "check-code / cargo check (macos-15)".to_owned(),
                reason: DisqualifyReason::CancelledOther,
            }]
    ));

    let started_jobs = vec![Job {
        id: 2,
        name: "check-code / cargo check (macos-15)".to_owned(),
        status: RunStatus::Completed,
        conclusion: Some(Conclusion::Cancelled),
        acquired_runner: true,
        ran_steps: false,
    }];
    let partition = partition_jobs(&started_jobs);
    assert!(partition.timeout_candidates.is_empty());
    assert_eq!(
        partition.disqualified,
        vec![DisqualifyingJob {
            name: "check-code / cargo check (macos-15)".to_owned(),
            reason: DisqualifyReason::CancelledAfterStart,
        }]
    );
}

#[test]
fn aggregator_rules_retry_timed_out_aggregator_and_reject_cross_subgraph_and_solo_failures() {
    let timed_out_agg = vec![Job {
        id: 10,
        name: "ci-pass".to_owned(),
        status: RunStatus::Completed,
        conclusion: Some(Conclusion::Cancelled),
        acquired_runner: false,
        ran_steps: false,
    }];
    let mut agg_annotations = BTreeMap::new();
    agg_annotations.insert(
        10,
        vec![Annotation {
            level: "failure".to_owned(),
            message: TIMEOUT_FULL.to_owned(),
        }],
    );
    assert!(matches!(
        finalize_jobs(partition_jobs(&timed_out_agg), &agg_annotations),
        JobDecision::Eligible { timeout_jobs } if timeout_jobs == vec!["ci-pass".to_owned()]
    ));

    let cross_subgraph = vec![
        Job {
            id: 11,
            name: "check-code / cargo check (macos-15)".to_owned(),
            status: RunStatus::Completed,
            conclusion: Some(Conclusion::Cancelled),
            acquired_runner: false,
            ran_steps: false,
        },
        Job {
            id: 12,
            name: "automation-quality / automation-quality".to_owned(),
            status: RunStatus::Completed,
            conclusion: Some(Conclusion::Failure),
            acquired_runner: true,
            ran_steps: true,
        },
    ];
    let mut cross_annotations = BTreeMap::new();
    cross_annotations.insert(
        11,
        vec![Annotation {
            level: "failure".to_owned(),
            message: TIMEOUT_FULL.to_owned(),
        }],
    );
    assert!(matches!(
        finalize_jobs(partition_jobs(&cross_subgraph), &cross_annotations),
        JobDecision::Refused(SkipReason::DisqualifyingJobs { jobs })
            if jobs == vec![DisqualifyingJob {
                name: "automation-quality / automation-quality".to_owned(),
                reason: DisqualifyReason::UnexplainedAggregatorFailure,
            }]
    ));

    let solo_agg = vec![Job {
        id: 13,
        name: "ci-pass".to_owned(),
        status: RunStatus::Completed,
        conclusion: Some(Conclusion::Failure),
        acquired_runner: true,
        ran_steps: true,
    }];
    assert!(matches!(
        finalize_jobs(partition_jobs(&solo_agg), &BTreeMap::new()),
        JobDecision::Refused(SkipReason::DisqualifyingJobs { jobs })
            if jobs == vec![DisqualifyingJob {
                name: "ci-pass".to_owned(),
                reason: DisqualifyReason::UnexplainedAggregatorFailure,
            }]
    ));

    let passing_only = vec![Job {
        id: 14,
        name: "ref-policy".to_owned(),
        status: RunStatus::Completed,
        conclusion: Some(Conclusion::Success),
        acquired_runner: true,
        ran_steps: true,
    }];
    assert!(matches!(
        finalize_jobs(partition_jobs(&passing_only), &BTreeMap::new()),
        JobDecision::Refused(SkipReason::NoRunnerTimeoutJobs)
    ));
}

#[test]
fn run_gates_reject_incomplete_attempt_mismatch_passing_unsupported_and_cap() {
    let run_id = 42;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");

    let cases = [
        (
            json!({
                "id": run_id,
                "path": CI_WORKFLOW_PATH,
                "event": "pull_request",
                "status": "in_progress",
                "conclusion": null,
                "run_attempt": 1,
                "run_number": 1,
                "head_branch": "fix-foo",
                "head_sha": HEAD_SHA,
                "head_repository": { "full_name": REPO },
                "pull_requests": [{ "number": 1 }],
                "created_at": RUN_CREATED_AT,
            }),
            base_request(run_id),
            SkipReason::RunNotCompleted {
                status: "in_progress".to_owned(),
            },
        ),
        (
            pr_run_json(run_id, 2, "failure", &[1]),
            Request {
                expected_attempt: Some(nonzero_u32(1)),
                ..base_request(run_id)
            },
            SkipReason::AttemptChanged {
                expected: 1,
                actual: 2,
            },
        ),
        (
            pr_run_json(run_id, 1, "success", &[1]),
            base_request(run_id),
            SkipReason::RunPassed {
                conclusion: "success".to_owned(),
            },
        ),
        (
            json!({
                "id": run_id,
                "path": CI_WORKFLOW_PATH,
                "event": "workflow_dispatch",
                "status": "completed",
                "conclusion": "failure",
                "run_attempt": 1,
                "run_number": 1,
                "head_branch": "dev",
                "head_sha": HEAD_SHA,
                "head_repository": { "full_name": REPO },
                "pull_requests": [],
                "created_at": RUN_CREATED_AT,
            }),
            base_request(run_id),
            SkipReason::UnsupportedEvent {
                event: "workflow_dispatch".to_owned(),
            },
        ),
    ];

    for (payload, request, expected_reason) in cases {
        let runner = Fake::new(vec![(&run_key, ok_json(&payload))]);
        let outcome = retry(&runner, &request);
        assert_eq!(
            outcome.map(|result| result.action),
            Ok(Action::Skipped(expected_reason))
        );
        assert_eq!(runner.calls().len(), 1);
    }
}

#[test]
fn wrong_workflow_path_truncated_jobs_and_invalid_repo_return_err() {
    let invalid_runner = Fake::new(Vec::new());
    for bad in [
        "",
        "noslash",
        "a/b/c",
        "../repo",
        "owner/.",
        "owner/bad name",
    ] {
        assert!(
            retry(
                &invalid_runner,
                &Request {
                    repository: Some(bad),
                    ..base_request(1)
                },
            )
            .is_err(),
            "{bad:?}"
        );
    }
    assert!(invalid_runner.calls().is_empty());

    let run_key = format!("gh api repos/{REPO}/actions/runs/7");
    let wrong_wf = Fake::new(vec![(
        &run_key,
        ok_json(&json!({
            "id": 7,
            "path": ".github/workflows/release.yml",
            "event": "push",
            "status": "completed",
            "conclusion": "failure",
            "run_attempt": 1,
            "run_number": 1,
            "head_branch": "main",
            "head_sha": HEAD_SHA,
            "head_repository": { "full_name": REPO },
            "pull_requests": [],
            "created_at": RUN_CREATED_AT,
        })),
    )]);
    assert!(retry(&wrong_wf, &base_request(7)).is_err());

    let truncated = json!([{
        "total_count": 2,
        "jobs": [job_json(1, "ref-policy", "completed", Some("success"), Some("u1"), 1)],
    }]);
    assert!(parse_jobs_pages(&truncated.to_string()).is_err());
    assert!(parse_jobs_pages("[]").is_err());
    assert!(parse_jobs_pages(r#"[{"total_count":0,"jobs":[]}]"#).is_err());
}

#[test]
fn repository_falls_back_to_gh_repo_view_when_unset() {
    let run_id = 9;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let runner = Fake::new(vec![
        (
            "gh repo view --json nameWithOwner --jq .nameWithOwner",
            ok_text(&format!("{REPO}\n")),
        ),
        (&run_key, ok_json(&pr_run_json(run_id, 1, "success", &[1]))),
    ]);
    let outcome = retry(
        &runner,
        &Request {
            repository: None,
            ..base_request(run_id)
        },
    );
    assert_eq!(
        outcome,
        Ok(Outcome {
            run_id,
            run_attempt: 1,
            action: Action::Skipped(SkipReason::RunPassed {
                conclusion: "success".to_owned(),
            }),
        })
    );
    assert_eq!(
        runner.calls().first().map(String::as_str),
        Some("gh repo view --json nameWithOwner --jq .nameWithOwner")
    );
}

#[test]
fn push_freshness_handles_moved_deleted_release_encoding_and_newer_run() {
    let run_id = 55;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_102 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/102/annotations?per_page=100");
    let ann_103 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/103/annotations?per_page=100");
    let ref_key = format!("gh api repos/{REPO}/git/ref/heads/release/0.1");
    let recent_runs_key = format!(
        "gh api repos/{REPO}/actions/workflows/ci.yml/runs?event=push&branch=release%2F0.1&per_page=20"
    );

    let moved_runner = Fake::new(vec![
        (&run_key, ok_json(&push_run_json(run_id, "release/0.1"))),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&ref_key, ok_json(&json!({ "object": { "sha": NEW_SHA } }))),
    ]);
    assert_eq!(
        retry(&moved_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::BranchMoved {
                branch: "release/0.1".to_owned(),
                current_sha: NEW_SHA.to_owned(),
                run_sha: HEAD_SHA.to_owned(),
            }
        )))
    );

    let deleted_runner = Fake::new(vec![
        (&run_key, ok_json(&push_run_json(run_id, "release/0.1"))),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&ref_key, err_out("gh: Not Found (HTTP 404)")),
    ]);
    assert_eq!(
        retry(&deleted_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::BranchDeleted {
                branch: "release/0.1".to_owned(),
            }
        )))
    );

    let newer_runner = Fake::new(vec![
        (&run_key, ok_json(&push_run_json(run_id, "release/0.1"))),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&ref_key, ok_json(&json!({ "object": { "sha": HEAD_SHA } }))),
        (
            &recent_runs_key,
            ok_json(&json!({
                "workflow_runs": [{
                    "id": 999,
                    "run_number": 201,
                    "head_branch": "release/0.1",
                    "head_repository": { "full_name": REPO },
                    "pull_requests": [],
                    "created_at": NEWER_CREATED_AT,
                }]
            })),
        ),
    ]);
    assert_eq!(
        retry(&newer_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::SupersededByRun { newer_run_id: 999 }
        )))
    );
    assert!(
        newer_runner
            .calls()
            .iter()
            .any(|call| call == &recent_runs_key)
    );
    assert!(newer_runner.calls().iter().any(|call| call == &ref_key));

    let server_error_runner = Fake::new(vec![
        (&run_key, ok_json(&push_run_json(run_id, "release/0.1"))),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&ref_key, err_out("gh: Server Error (HTTP 500)")),
    ]);
    assert!(retry(&server_error_runner, &base_request(run_id)).is_err());
}

#[test]
fn pr_freshness_handles_closed_moved_and_newer_run() {
    let run_id = 77;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_102 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/102/annotations?per_page=100");
    let ann_103 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/103/annotations?per_page=100");
    let pr_key = format!("gh api repos/{REPO}/pulls/729");
    let recent_runs_key = format!(
        "gh api repos/{REPO}/actions/workflows/ci.yml/runs?event=pull_request&branch=fix-foo&per_page=20"
    );

    let closed_runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&pr_key, ok_json(&pull_json(729, "closed", HEAD_SHA))),
    ]);
    assert_eq!(
        retry(&closed_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::PullRequestClosed { number: 729 }
        )))
    );

    let moved_runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&pr_key, ok_json(&pull_json(729, "open", NEW_SHA))),
    ]);
    assert_eq!(
        retry(&moved_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::PullRequestHeadMoved {
                number: 729,
                current_sha: NEW_SHA.to_owned(),
                run_sha: HEAD_SHA.to_owned(),
            }
        )))
    );

    let superseded_pr_runner = Fake::new(vec![
        (
            &run_key,
            ok_json(&pr_run_json(run_id, 1, "failure", &[729])),
        ),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&pr_key, ok_json(&pull_json(729, "open", HEAD_SHA))),
        (
            &recent_runs_key,
            ok_json(&json!({
                "workflow_runs": [{
                    "id": 901,
                    "run_number": 101,
                    "head_branch": "fix-foo",
                    "head_repository": { "full_name": REPO },
                    "pull_requests": [{ "number": 729 }],
                    "created_at": NEWER_CREATED_AT,
                }]
            })),
        ),
    ]);
    assert_eq!(
        retry(&superseded_pr_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::SupersededByRun { newer_run_id: 901 }
        )))
    );
}

#[test]
fn fork_pr_freshness_uses_owner_branch_fallback() {
    let run_id = 77;
    let run_key = format!("gh api repos/{REPO}/actions/runs/{run_id}");
    let jobs_key = format!(
        "gh api --paginate --slurp repos/{REPO}/actions/runs/{run_id}/attempts/1/jobs?per_page=100"
    );
    let ann_102 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/102/annotations?per_page=100");
    let ann_103 =
        format!("gh api --paginate --slurp repos/{REPO}/check-runs/103/annotations?per_page=100");
    let recent_runs_key = format!(
        "gh api repos/{REPO}/actions/workflows/ci.yml/runs?event=pull_request&branch=fix-foo&per_page=20"
    );
    let fork_run = json!({
        "id": run_id,
        "path": CI_WORKFLOW_PATH,
        "event": "pull_request",
        "status": "completed",
        "conclusion": "failure",
        "run_attempt": 1,
        "run_number": 100,
        "head_branch": "fix-foo",
        "head_sha": HEAD_SHA,
        "head_repository": { "full_name": "alice/gitserious" },
        "pull_requests": [],
        "created_at": RUN_CREATED_AT,
    });
    let fork_pulls_key =
        format!("gh api repos/{REPO}/pulls?state=all&head=alice%3Afix-foo&per_page=10");
    let post_key =
        format!("gh api --method POST repos/{REPO}/actions/runs/{run_id}/rerun-failed-jobs");
    let fork_runner = Fake::new(vec![
        (&run_key, ok_json(&fork_run)),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (
            &fork_pulls_key,
            ok_json(&json!([pull_json(801, "open", HEAD_SHA)])),
        ),
        (
            &recent_runs_key,
            ok_json(&json!({
                "workflow_runs": [{
                    "id": 900,
                    "run_number": 101,
                    "head_branch": "fix-foo",
                    "head_repository": { "full_name": "bob/gitserious" },
                    "pull_requests": [],
                    "created_at": NEWER_CREATED_AT,
                }]
            })),
        ),
        (&post_key, ok_json(&json!({}))),
    ]);
    assert_eq!(
        retry(&fork_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Reran {
            jobs: vec![
                "check-code / cargo check (macos-15)".to_owned(),
                "test / cargo test (macos-15)".to_owned(),
            ],
        })
    );

    let missing_fork_runner = Fake::new(vec![
        (&run_key, ok_json(&fork_run)),
        (&jobs_key, ok_json(&jobs_pages(&timeout_run_jobs()))),
        (&ann_102, ok_json(&timeout_annotations())),
        (&ann_103, ok_json(&timeout_annotations())),
        (&fork_pulls_key, ok_json(&json!([]))),
    ]);
    assert_eq!(
        retry(&missing_fork_runner, &base_request(run_id)).map(|result| result.action),
        Ok(Action::Skipped(SkipReason::StaleRun(
            StaleReason::PullRequestNotFound
        )))
    );
}

#[test]
fn multipage_jobs_annotations_and_json_404_parse_cleanly() {
    let jobs = json!([
        {
            "total_count": 2,
            "jobs": [job_json(1, "ref-policy", "completed", Some("success"), Some("u1"), 1)],
        },
        {
            "total_count": 2,
            "jobs": [job_json(2, "ci-pass", "completed", Some("success"), Some("u2"), 1)],
        },
    ]);
    let parsed_jobs = parse_jobs_pages(&jobs.to_string());
    assert_eq!(parsed_jobs.as_ref().map(Vec::len), Ok(2));

    let annotations = json!([
        [{ "annotation_level": "notice", "message": "page one" }],
        [{ "annotation_level": "failure", "message": TIMEOUT_FULL }],
    ]);
    let parsed_annotations = parse_annotations_pages(&annotations.to_string());
    assert_eq!(parsed_annotations.as_ref().map(Vec::len), Ok(2));

    let json_404 = Output {
        success: false,
        stdout: r#"{"message":"Not Found","status":"404"}"#.to_owned(),
        stderr: String::new(),
    };
    assert!(is_not_found(&json_404));
    assert!(!is_not_found(&err_out("gh: Server Error (HTTP 500)")));
}

#[test]
fn query_and_ref_encoding_follow_rfc3986() {
    assert_eq!(encode_query_value("release/0.2"), "release%2F0.2");
    assert_eq!(
        encode_query_value("alice:fix foo+1"),
        "alice%3Afix%20foo%2B1"
    );
    assert_eq!(encode_ref_path("release/0.2"), "release/0.2");
    assert_eq!(encode_ref_path("feat/my branch"), "feat/my%20branch");
}

#[test]
fn aggregators_cover_every_always_job_in_ci_and_its_callees() {
    let workflows_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|root| root.join(".github/workflows"));
    let Some(workflows_dir) = workflows_dir else {
        return;
    };
    let callers = [
        ("ci.yml", ""),
        ("automation-quality.yml", "automation-quality / "),
        ("dependency-security.yml", "dependency-security / "),
        ("build-release-binaries.yml", "native-binaries / "),
    ];
    let mut discovered = Vec::new();
    for (file, prefix) in callers {
        let content = std::fs::read_to_string(workflows_dir.join(file)).unwrap_or_default();
        assert!(!content.is_empty(), "missing workflow {file}");
        let mut in_jobs = false;
        let mut current_job: Option<String> = None;
        for line in content.lines() {
            if line == "jobs:" {
                in_jobs = true;
                continue;
            }
            if !in_jobs {
                continue;
            }
            if !line.starts_with(' ') && !line.is_empty() {
                break;
            }
            if let Some(rest) = line.strip_prefix("  ")
                && !rest.starts_with(' ')
                && let Some(job_id) = rest.strip_suffix(':')
            {
                current_job = Some(job_id.to_owned());
                continue;
            }
            if line == "    if: always()"
                && let Some(job_id) = &current_job
            {
                discovered.push(format!("{prefix}{job_id}"));
            }
        }
    }
    assert!(discovered.len() >= 4, "found {discovered:?}");
    for job_name in discovered {
        assert!(
            AGGREGATORS.iter().any(|scope| scope.job_name == job_name),
            "AGGREGATORS missing always() job {job_name:?}"
        );
    }
}
