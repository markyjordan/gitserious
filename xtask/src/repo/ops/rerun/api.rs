//! GitHub REST metadata loading and rerun requests via `gh api`.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io;
use std::num::{NonZeroU32, NonZeroU64};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::kit::cmd::{self, Cmd};

use super::StaleReason;
use super::policy::{
    Annotation, CiEvent, Conclusion, Job, PullState, RepoSlug, RunSnapshot, RunStatus, RunSummary,
    check_pull_freshness, check_push_freshness,
};

#[derive(Deserialize)]
struct RawWorkflowRun {
    id: u64,
    path: String,
    event: String,
    status: String,
    conclusion: Option<String>,
    run_attempt: u32,
    run_number: u64,
    head_branch: Option<String>,
    head_sha: String,
    head_repository: Option<RawRepo>,
    pull_requests: Vec<RawPullRef>,
    created_at: String,
}

#[derive(Deserialize)]
struct RawRepo {
    full_name: String,
}

#[derive(Deserialize)]
struct RawPullRef {
    number: u64,
}

#[derive(Deserialize)]
struct RawJobsPage {
    total_count: usize,
    jobs: Vec<RawJob>,
}

#[derive(Deserialize)]
struct RawJob {
    id: u64,
    name: String,
    status: String,
    conclusion: Option<String>,
    runner_name: Option<String>,
    steps: Vec<RawStep>,
}

#[derive(Deserialize)]
struct RawStep {}

#[derive(Deserialize)]
struct RawAnnotation {
    annotation_level: String,
    message: String,
}

#[derive(Deserialize)]
struct RawPullRequest {
    number: u64,
    state: String,
    head: RawGitRef,
}

#[derive(Deserialize)]
struct RawGitRef {
    sha: String,
}

#[derive(Deserialize)]
struct RawGitRefResponse {
    object: RawGitObject,
}

#[derive(Deserialize)]
struct RawGitObject {
    sha: String,
}

#[derive(Deserialize)]
struct RawRunsList {
    workflow_runs: Vec<RawSummaryRun>,
}

#[derive(Deserialize)]
struct RawSummaryRun {
    id: u64,
    run_number: u64,
    head_branch: Option<String>,
    head_repository: Option<RawRepo>,
    pull_requests: Vec<RawPullRef>,
    created_at: String,
}

fn owner_from_repo(repo: Option<RawRepo>) -> Option<String> {
    repo.and_then(|repo| {
        repo.full_name
            .split_once('/')
            .map(|(owner, _)| owner.to_owned())
    })
}

fn parse_run(stdout: &str) -> Result<RunSnapshot, String> {
    let raw: RawWorkflowRun = serde_json::from_str(stdout)
        .map_err(|error| format!("cannot parse workflow run: {error}"))?;
    let attempt = NonZeroU32::new(raw.run_attempt)
        .ok_or_else(|| format!("workflow run {} has invalid run_attempt 0", raw.id))?;
    let created_at = OffsetDateTime::parse(&raw.created_at, &Rfc3339)
        .map_err(|error| format!("workflow run {} has invalid created_at: {error}", raw.id))?;
    let head_owner = owner_from_repo(raw.head_repository);
    let event = match raw.event.as_str() {
        "pull_request" => {
            let head_branch = raw
                .head_branch
                .filter(|branch| !branch.is_empty())
                .ok_or_else(|| format!("workflow run {} is missing head_branch", raw.id))?;
            CiEvent::PullRequest {
                head_branch,
                head_owner,
                pull_numbers: raw
                    .pull_requests
                    .into_iter()
                    .map(|pull| pull.number)
                    .collect(),
            }
        }
        "push" => {
            let branch = raw
                .head_branch
                .filter(|branch| !branch.is_empty())
                .ok_or_else(|| format!("workflow run {} is missing head_branch", raw.id))?;
            CiEvent::Push { branch }
        }
        _ => CiEvent::Other(raw.event),
    };
    Ok(RunSnapshot {
        id: raw.id,
        path: raw.path,
        event,
        status: RunStatus::parse(raw.status),
        conclusion: raw.conclusion.map(Conclusion::parse),
        attempt,
        run_number: raw.run_number,
        head_sha: raw.head_sha,
        created_at,
    })
}

pub(super) fn parse_jobs_pages(stdout: &str) -> Result<Vec<Job>, String> {
    let pages: Vec<RawJobsPage> = serde_json::from_str(stdout)
        .map_err(|error| format!("cannot parse jobs pages: {error}"))?;
    let Some(first) = pages.first() else {
        return Err("workflow run jobs response contained no pages".to_owned());
    };
    let expected = first.total_count;
    let mut jobs = Vec::new();
    for page in pages {
        for raw in page.jobs {
            jobs.push(Job {
                id: raw.id,
                name: raw.name,
                status: RunStatus::parse(raw.status),
                conclusion: raw.conclusion.map(Conclusion::parse),
                acquired_runner: raw
                    .runner_name
                    .as_deref()
                    .is_some_and(|name| !name.is_empty()),
                ran_steps: !raw.steps.is_empty(),
            });
        }
    }
    if jobs.is_empty() {
        return Err("workflow run returned no jobs".to_owned());
    }
    if jobs.len() != expected {
        return Err(format!(
            "workflow run jobs response was truncated: got {} of {expected}",
            jobs.len()
        ));
    }
    Ok(jobs)
}

pub(super) fn parse_annotations_pages(stdout: &str) -> Result<Vec<Annotation>, String> {
    let pages: Vec<Vec<RawAnnotation>> = serde_json::from_str(stdout)
        .map_err(|error| format!("cannot parse annotations pages: {error}"))?;
    Ok(pages
        .into_iter()
        .flatten()
        .map(|raw| Annotation {
            level: raw.annotation_level,
            message: raw.message,
        })
        .collect())
}

fn parse_recent_runs(stdout: &str) -> Result<Vec<RunSummary>, String> {
    let list: RawRunsList = serde_json::from_str(stdout)
        .map_err(|error| format!("cannot parse workflow runs list: {error}"))?;
    list.workflow_runs
        .into_iter()
        .map(|raw| {
            let created_at = OffsetDateTime::parse(&raw.created_at, &Rfc3339).map_err(|error| {
                format!("workflow run {} has invalid created_at: {error}", raw.id)
            })?;
            Ok(RunSummary {
                id: raw.id,
                run_number: raw.run_number,
                head_owner: owner_from_repo(raw.head_repository),
                head_branch: raw.head_branch,
                pull_numbers: raw
                    .pull_requests
                    .into_iter()
                    .map(|pull| pull.number)
                    .collect(),
                created_at,
            })
        })
        .collect()
}

fn parse_pull(raw: RawPullRequest) -> PullState {
    PullState {
        number: raw.number,
        open: raw.state == "open",
        head_sha: raw.head.sha,
    }
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

pub(super) fn encode_query_value(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if is_unreserved(byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub(super) fn encode_ref_path(branch: &str) -> String {
    branch
        .split('/')
        .map(encode_query_value)
        .collect::<Vec<_>>()
        .join("/")
}

fn run_gh(runner: &dyn Cmd, args: &[&str]) -> Result<cmd::Output, String> {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    match runner.run("gh", &args) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err("gh is required".to_owned()),
        Err(error) => Err(format!("cannot run gh: {error}")),
        Ok(output) => Ok(output),
    }
}

fn gh_api(runner: &dyn Cmd, args: &[&str]) -> Result<String, String> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push("api");
    full.extend_from_slice(args);
    let output = run_gh(runner, &full)?;
    if !output.success {
        let os_args: Vec<&OsStr> = full.iter().map(OsStr::new).collect();
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("gh", &os_args),
            output.stderr.trim()
        ));
    }
    Ok(output.stdout)
}

pub(super) fn is_not_found(output: &cmd::Output) -> bool {
    output.stderr.contains("HTTP 404")
        || serde_json::from_str::<Value>(&output.stdout)
            .ok()
            .and_then(|value| {
                value
                    .get("status")
                    .and_then(Value::as_str)
                    .map(|status| status == "404")
            })
            .unwrap_or(false)
}

fn gh_api_optional(runner: &dyn Cmd, args: &[&str]) -> Result<Option<String>, String> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push("api");
    full.extend_from_slice(args);
    let output = run_gh(runner, &full)?;
    if output.success {
        return Ok(Some(output.stdout));
    }
    if is_not_found(&output) {
        return Ok(None);
    }
    let os_args: Vec<&OsStr> = full.iter().map(OsStr::new).collect();
    Err(format!(
        "`{}` failed: {}",
        cmd::command_line("gh", &os_args),
        output.stderr.trim()
    ))
}

fn gh_json<T: DeserializeOwned>(runner: &dyn Cmd, args: &[&str], what: &str) -> Result<T, String> {
    let stdout = gh_api(runner, args)?;
    serde_json::from_str(&stdout).map_err(|error| format!("cannot parse {what}: {error}"))
}

pub(super) fn resolve_repository(
    runner: &dyn Cmd,
    explicit: Option<&str>,
) -> Result<RepoSlug, String> {
    if let Some(raw) = explicit {
        return RepoSlug::parse(raw);
    }
    let args = [
        "repo",
        "view",
        "--json",
        "nameWithOwner",
        "--jq",
        ".nameWithOwner",
    ];
    let output = run_gh(runner, &args)?;
    if !output.success {
        let os_args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("gh", &os_args),
            output.stderr.trim()
        ));
    }
    RepoSlug::parse(output.stdout.trim())
}

pub(super) fn fetch_run(
    runner: &dyn Cmd,
    repo: &RepoSlug,
    run_id: NonZeroU64,
) -> Result<RunSnapshot, String> {
    let path = format!("repos/{repo}/actions/runs/{run_id}");
    parse_run(&gh_api(runner, &[&path])?)
}

pub(super) fn fetch_jobs(
    runner: &dyn Cmd,
    repo: &RepoSlug,
    run_id: NonZeroU64,
    attempt: NonZeroU32,
) -> Result<Vec<Job>, String> {
    let path = format!("repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100");
    parse_jobs_pages(&gh_api(runner, &["--paginate", "--slurp", &path])?)
}

pub(super) fn fetch_annotations(
    runner: &dyn Cmd,
    repo: &RepoSlug,
    job_id: u64,
) -> Result<Vec<Annotation>, String> {
    let path = format!("repos/{repo}/check-runs/{job_id}/annotations?per_page=100");
    parse_annotations_pages(&gh_api(runner, &["--paginate", "--slurp", &path])?)
}

pub(super) fn check_freshness(
    runner: &dyn Cmd,
    repo: &RepoSlug,
    run: &RunSnapshot,
) -> Result<Option<StaleReason>, String> {
    match &run.event {
        CiEvent::PullRequest {
            head_branch,
            head_owner,
            pull_numbers,
        } => {
            let pulls = if pull_numbers.is_empty() {
                let Some(owner) = head_owner.as_deref() else {
                    return Ok(Some(StaleReason::PullRequestNotFound));
                };
                let head = encode_query_value(&format!("{owner}:{head_branch}"));
                let path = format!("repos/{repo}/pulls?state=all&head={head}&per_page=10");
                let raw: Vec<RawPullRequest> = gh_json(runner, &[&path], "pull requests list")?;
                raw.into_iter().map(parse_pull).collect()
            } else {
                let mut found = Vec::with_capacity(pull_numbers.len());
                for number in pull_numbers {
                    let path = format!("repos/{repo}/pulls/{number}");
                    let raw: RawPullRequest =
                        gh_json(runner, &[&path], &format!("pull request #{number}"))?;
                    found.push(parse_pull(raw));
                }
                found
            };
            if let Some(reason) =
                check_pull_freshness(run, &pulls, &[], head_owner.as_deref(), head_branch)
            {
                return Ok(Some(reason));
            }
            let branch = encode_query_value(head_branch);
            let runs_path = format!(
                "repos/{repo}/actions/workflows/ci.yml/runs?event=pull_request&branch={branch}&per_page=20"
            );
            let recent_runs = parse_recent_runs(&gh_api(runner, &[&runs_path])?)?;
            Ok(check_pull_freshness(
                run,
                &pulls,
                &recent_runs,
                head_owner.as_deref(),
                head_branch,
            ))
        }
        CiEvent::Push { branch } => {
            let ref_path = format!("repos/{repo}/git/ref/heads/{}", encode_ref_path(branch));
            let Some(stdout) = gh_api_optional(runner, &[&ref_path])? else {
                return Ok(Some(StaleReason::BranchDeleted {
                    branch: branch.clone(),
                }));
            };
            let git_ref: RawGitRefResponse = serde_json::from_str(&stdout)
                .map_err(|error| format!("cannot parse branch ref {branch}: {error}"))?;
            if let Some(reason) = check_push_freshness(run, branch, Some(&git_ref.object.sha), &[])
            {
                return Ok(Some(reason));
            }
            let encoded = encode_query_value(branch);
            let runs_path = format!(
                "repos/{repo}/actions/workflows/ci.yml/runs?event=push&branch={encoded}&per_page=20"
            );
            let recent_runs = parse_recent_runs(&gh_api(runner, &[&runs_path])?)?;
            Ok(check_push_freshness(
                run,
                branch,
                Some(&git_ref.object.sha),
                &recent_runs,
            ))
        }
        CiEvent::Other(event) => Err(format!("unexpected unsupported event {event}")),
    }
}

pub(super) fn post_rerun_failed_jobs(
    runner: &dyn Cmd,
    repo: &RepoSlug,
    run_id: NonZeroU64,
) -> Result<(), String> {
    let path = format!("repos/{repo}/actions/runs/{run_id}/rerun-failed-jobs");
    gh_api(runner, &["--method", "POST", &path])?;
    Ok(())
}
