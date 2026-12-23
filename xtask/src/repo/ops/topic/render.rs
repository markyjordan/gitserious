//! Manifest, artifact record, prompt context, and restore guide rendering for topic archives.

use std::path::Path;

use serde_json::{Value, json};

use super::git::Refs;

/// What the records say besides the refs.
pub(super) struct Record<'a> {
    pub repository: &'a str,
    pub actor: &'a str,
    pub merge_base_sha: &'a str,
    pub commit_count: u64,
    pub changed_files: Vec<String>,
    pub created_at: &'a str,
    pub name: &'a str,
    pub bundle_head_ref: &'a str,
    pub folder: &'a Path,
}

pub(super) fn write(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn json_file(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    write(path, &format!("{text}\n"))
}

/// The archive's manifest and artifact record, then its guides.
pub(super) fn write_records(refs: &Refs, record: &Record<'_>) -> Result<(), String> {
    let Refs {
        pr_number,
        pull_request_url,
        base_ref,
        head_ref,
        head_repository,
        base_sha,
        head_sha,
        ..
    } = refs;
    let Record {
        repository,
        actor,
        merge_base_sha,
        commit_count,
        created_at,
        name,
        folder,
        ..
    } = *record;
    let short_sha = &head_sha[..12.min(head_sha.len())];
    let into = |file: &str| folder.join(file);

    json_file(
        &into("archive-manifest.v1.json"),
        &json!({
            "schema_version": "archive-manifest.v1",
            "type": "topic_branch_archive",
            "repository": repository,
            "pr_number": pr_number,
            "pull_request_url": pull_request_url,
            "base": {"ref": base_ref, "sha": base_sha},
            "merge_base_sha": merge_base_sha,
            "head": {"ref": head_ref, "sha": head_sha, "repository": head_repository},
            "artifact": {"name": name, "created_at": created_at, "created_by": actor},
            "topic_summary": {"commit_count": commit_count, "changed_files": record.changed_files},
            "privacy_note": "This archive may contain source code, diffs, commit messages, and \
                             project context. Review before sharing.",
        }),
    )?;
    json_file(
        &into("jibsa-artifact.v1.json"),
        &json!({
            "schema_version": "jibsa-artifact.v1",
            "artifact_type": "git_topic_branch_archive",
            "id": format!("git-topic-archive:{repository}:pr-{pr_number}:{short_sha}"),
            "status": "candidate",
            "provenance": {
                "source": "gitserious archive-topic-branch workflow",
                "repository": repository,
                "pr_number": pr_number,
                "actor": actor,
                "created_at": created_at,
            },
            "inputs": [
                {"type": "git_ref", "role": "base", "ref": base_ref, "sha": base_sha},
                {"type": "git_ref", "role": "merge_base", "sha": merge_base_sha},
                {"type": "git_ref", "role": "head", "ref": head_ref, "sha": head_sha},
            ],
            "outputs": [
                {"type": "git_bundle", "path": "topic.bundle"},
                {"type": "git_diff", "path": "diff.patch"},
                {"type": "commit_log", "path": "commit-log.txt"},
                {"type": "human_prompt_context", "path": "prompt-context.md"},
                {"type": "restore_instructions", "path": "RESTORE.md"},
            ],
            "evaluation_context": {
                "intended_use": "Optional human-owned topic provenance for review and workflow \
                                 evaluation.",
                "commit_count": commit_count,
                "merge_target": base_ref,
            },
        }),
    )?;
    write_guides(refs, record)
}

/// The archive's prompt context and restore steps.
fn write_guides(refs: &Refs, record: &Record<'_>) -> Result<(), String> {
    let Refs {
        pr_number,
        base_ref,
        head_ref,
        base_sha,
        head_sha,
        ..
    } = refs;
    let Record {
        repository,
        actor,
        merge_base_sha,
        created_at,
        bundle_head_ref,
        folder,
        ..
    } = *record;
    let short_sha = &head_sha[..12.min(head_sha.len())];
    let into = |file: &str| folder.join(file);
    write(
        &into("prompt-context.md"),
        &format!(
            "# Topic Branch Prompt Context\n\n\
             Repository: `{repository}`\n\
             Pull request: `{pr_number}`\n\
             Base: `{base_ref}` at `{base_sha}`\n\
             Head: `{head_ref}` at `{head_sha}`\n\
             Merge base: `{merge_base_sha}`\n\
             Created by: `{actor}` at `{created_at}`\n\n\
             This optional archive preserves human-owned topic history for later review.\n\
             Review it before sharing because it may contain code, diffs, and commit messages.\n"
        ),
    )?;
    let restore_branch = format!("restored-topic-{pr_number}-{short_sha}");
    write(
        &into("RESTORE.md"),
        &format!(
            "# Restore Topic Branch Archive\n\n\
             Verify and fetch the archived head:\n\n\
             ```sh\n\
             git bundle verify topic.bundle\n\
             git fetch ./topic.bundle '{bundle_head_ref}:refs/heads/{restore_branch}'\n\
             git switch {restore_branch}\n\
             ```\n\n\
             This export is not a project branch, release artifact, or merge requirement.\n"
        ),
    )
}
