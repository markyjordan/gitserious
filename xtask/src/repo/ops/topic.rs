//! An archive of a topic branch's history for later review: a git bundle of its commits,
//! their diff and log, and records of where they came from.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::kit::archive;
use crate::kit::cmd::Cmd;

/// Where the topic's head comes from.
pub enum Head<'a> {
    /// A ref in the checkout.
    Local(&'a str),
    /// The head of pull request `number` against dev on GitHub, fetched from `origin`.
    Pull { number: &'a str, has_token: bool },
}

/// An archive to build, as the command line and the workflow step give it.
pub struct Topic<'a> {
    /// The repository to archive from, which the output folder is relative to.
    pub checkout: &'a Path,
    pub base_ref: &'a str,
    pub head: Head<'a>,
    /// `target/topic-archives/<artifact name>` when unset.
    pub out_dir: Option<&'a Path>,
    /// The pull request's number in local mode, `local` when unset.
    pub pr_number: Option<&'a str>,
    /// `owner/name`.
    pub repository: &'a str,
    pub actor: &'a str,
}

/// A built archive: its artifact name and folder.
#[derive(Debug, Eq, PartialEq)]
pub struct Built {
    pub name: String,
    pub path: PathBuf,
}

/// The refs and commits one archive records.
struct Refs {
    pr_number: String,
    pull_request_url: String,
    base_ref: String,
    head_ref: String,
    head_repository: String,
    /// The head's revision in the checkout, to bundle.
    head_rev: String,
    base_sha: String,
    head_sha: String,
}

fn git(runner: &dyn Cmd, checkout: &Path, args: &[&str]) -> Result<String, String> {
    let args: Vec<&OsStr> = [OsStr::new("-C"), checkout.as_os_str()]
        .into_iter()
        .chain(args.iter().map(OsStr::new))
        .collect();
    let output = match runner.run("git", &args) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("git is required".to_owned());
        }
        Err(error) => return Err(format!("cannot run git: {error}")),
        Ok(output) => output,
    };
    if !output.success {
        return Err(format!(
            "`{}` failed: {}",
            crate::kit::cmd::command_line("git", &args),
            output.stderr.trim()
        ));
    }
    Ok(output.stdout.trim_end().to_owned())
}

fn commit(runner: &dyn Cmd, checkout: &Path, rev: &str) -> Result<String, String> {
    git(
        runner,
        checkout,
        &["rev-parse", &format!("{rev}^{{commit}}")],
    )
}

fn text<'a>(pull: &'a Value, pointer: &str) -> &'a str {
    pull.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or("null")
}

/// The refs of pull request `number`, as GitHub names them and as fetched from `origin`.
fn pull_refs(runner: &dyn Cmd, topic: &Topic<'_>, number: &str) -> Result<Refs, String> {
    let Topic {
        checkout,
        repository,
        ..
    } = *topic;
    let path = format!("repos/{repository}/pulls/{number}");
    let output = match runner.run("gh", &[OsStr::new("api"), OsStr::new(&path)]) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("gh is required".to_owned());
        }
        Err(error) => return Err(format!("cannot run gh: {error}")),
        Ok(output) if !output.success => {
            return Err(format!("`gh api {path}` failed: {}", output.stderr.trim()));
        }
        Ok(output) => output,
    };
    let pull: Value = serde_json::from_str(&output.stdout)
        .map_err(|error| format!("cannot read pull request #{number}: {error}"))?;
    if text(&pull, "/base/ref") != "dev" {
        return Err(format!("PR #{number} must target dev"));
    }
    let api_head_sha = text(&pull, "/head/sha");
    if api_head_sha.len() != 40 || !api_head_sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("PR head SHA is invalid".to_owned());
    }

    git(
        runner,
        checkout,
        &[
            "fetch",
            "--no-tags",
            "origin",
            "+refs/heads/dev:refs/remotes/origin/dev",
        ],
    )?;
    let head_rev = format!("refs/remotes/pr/{number}/head");
    git(
        runner,
        checkout,
        &[
            "fetch",
            "--no-tags",
            "origin",
            &format!("pull/{number}/head:{head_rev}"),
        ],
    )?;
    let head_sha = commit(runner, checkout, &head_rev)?;
    if head_sha != api_head_sha {
        return Err("fetched PR head differs from GitHub metadata".to_owned());
    }
    Ok(Refs {
        pr_number: number.to_owned(),
        pull_request_url: text(&pull, "/html_url").to_owned(),
        base_ref: "dev".to_owned(),
        head_ref: text(&pull, "/head/ref").to_owned(),
        head_repository: text(&pull, "/head/repo/full_name").to_owned(),
        base_sha: commit(runner, checkout, "refs/remotes/origin/dev")?,
        head_rev,
        head_sha,
    })
}

fn refs(runner: &dyn Cmd, topic: &Topic<'_>) -> Result<Refs, String> {
    match topic.head {
        Head::Local(head_ref) => Ok(Refs {
            pr_number: topic.pr_number.unwrap_or("local").to_owned(),
            pull_request_url: String::new(),
            base_ref: topic.base_ref.to_owned(),
            head_ref: head_ref.to_owned(),
            head_repository: topic.repository.to_owned(),
            head_rev: head_ref.to_owned(),
            base_sha: commit(runner, topic.checkout, topic.base_ref)?,
            head_sha: commit(runner, topic.checkout, head_ref)?,
        }),
        Head::Pull { number, has_token } => {
            if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("PR_NUMBER must be numeric".to_owned());
            }
            if !has_token {
                return Err("GitHub token is required".to_owned());
            }
            pull_refs(runner, topic, number)
        }
    }
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn json_file(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    write(path, &format!("{text}\n"))
}

/// Refuses an output folder that names no folder of its own, such as `.`, `..`, or `/`,
/// since building replaces it.
fn refuse_unsafe(out_dir: &Path) -> Result<(), String> {
    if out_dir
        .components()
        .any(|part| matches!(part, std::path::Component::Normal(_)))
    {
        Ok(())
    } else {
        Err(format!(
            "refusing unsafe output directory: {}",
            out_dir.display()
        ))
    }
}

/// The topic's commits as a bundle from `merge_base_sha`, and their log, diff, stat, and
/// changed files, in `folder`.
fn write_history(
    runner: &dyn Cmd,
    checkout: &Path,
    refs: &Refs,
    merge_base_sha: &str,
    folder: &Path,
) -> Result<(), String> {
    let into = |file: &str| folder.join(file);
    let range = format!("{merge_base_sha}..{}", refs.head_sha);
    let output = |file: &str| format!("--output={}", into(file).display());

    let bundle = into("topic.bundle").display().to_string();
    git(
        runner,
        checkout,
        &[
            "bundle",
            "create",
            &bundle,
            &refs.head_rev,
            &format!("^{merge_base_sha}"),
        ],
    )?;
    git(
        runner,
        checkout,
        &[
            "log",
            "--reverse",
            "--date=iso-strict",
            "--pretty=format:%H%x09%aI%x09%an%x09%s",
            &output("commit-log.txt"),
            &range,
        ],
    )?;
    for (file, form) in [
        ("diff.patch", "--binary"),
        ("stat.txt", "--stat"),
        ("changed-files.txt", "--name-status"),
    ] {
        git(
            runner,
            checkout,
            &["diff", form, &output(file), merge_base_sha, &refs.head_sha],
        )?;
    }
    Ok(())
}

/// Builds the archive of the topic `topic` names into its folder, replacing whatever was
/// there.
pub fn build(runner: &dyn Cmd, topic: &Topic<'_>) -> Result<Built, String> {
    let checkout = topic.checkout;
    let refs = refs(runner, topic)?;
    let Refs {
        pr_number,
        base_sha,
        head_sha,
        ..
    } = &refs;
    let merge_base_sha = git(runner, checkout, &["merge-base", base_sha, head_sha])?;
    let range = format!("{merge_base_sha}..{head_sha}");
    let commit_count: u64 = git(runner, checkout, &["rev-list", "--count", &range])?
        .parse()
        .map_err(|error| format!("cannot count the topic's commits: {error}"))?;
    if commit_count == 0 {
        return Err("topic head has no commits after its merge base".to_owned());
    }

    let short_sha = &head_sha[..12.min(head_sha.len())];
    let name = format!("topic-archive-pr-{pr_number}-{short_sha}");
    let out_dir = topic.out_dir.map_or_else(
        || Path::new("target/topic-archives").join(&name),
        Path::to_path_buf,
    );
    refuse_unsafe(&out_dir)?;
    let folder = checkout.join(&out_dir);
    if folder.exists() {
        std::fs::remove_dir_all(&folder)
            .map_err(|error| format!("cannot clear {}: {error}", out_dir.display()))?;
    }
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot make {}: {error}", out_dir.display()))?;
    let into = |file: &str| folder.join(file);
    let bundle = into("topic.bundle").display().to_string();
    write_history(runner, checkout, &refs, &merge_base_sha, &folder)?;

    let created_at = OffsetDateTime::now_utc()
        .format(format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
        ))
        .map_err(|error| format!("cannot format the time: {error}"))?;
    let changed_files: Vec<String> = std::fs::read_to_string(into("changed-files.txt"))
        .map_err(|error| format!("cannot read changed-files.txt: {error}"))?
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let heads = git(runner, checkout, &["bundle", "list-heads", &bundle])?;
    let bundle_head_ref = heads
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or_default();

    write_records(
        &refs,
        &Record {
            repository: topic.repository,
            actor: topic.actor,
            merge_base_sha: &merge_base_sha,
            commit_count,
            changed_files,
            created_at: &created_at,
            name: &name,
            bundle_head_ref,
            folder: &folder,
        },
    )?;
    let sums = archive::checksum_index(&folder)
        .map_err(|error| format!("cannot index {}: {error}", out_dir.display()))?;
    write(&into("SHA256SUMS"), &sums)?;
    Ok(Built {
        name,
        path: out_dir,
    })
}

/// What the records say besides the refs.
struct Record<'a> {
    repository: &'a str,
    actor: &'a str,
    merge_base_sha: &'a str,
    commit_count: u64,
    changed_files: Vec<String>,
    created_at: &'a str,
    name: &'a str,
    bundle_head_ref: &'a str,
    folder: &'a Path,
}

/// The archive's manifest and artifact record, then its guides.
fn write_records(refs: &Refs, record: &Record<'_>) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use std::io;
    use std::process::Command;

    use super::*;
    use crate::kit::cmd::{Fake, Output, RealGit};

    fn git_in(folder: &Path, args: &[&str]) -> io::Result<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args([
                "-c",
                "user.name=Archive Fixture",
                "-c",
                "user.email=archive@example.invalid",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "git {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned())
    }

    /// A checkout whose topic branch adds, changes, and removes a file over two commits
    /// after dev, with dev one commit on, and an origin holding pull request 42's head.
    struct Repo {
        folder: tempfile::TempDir,
        base: String,
        merge_base: String,
        head: String,
    }

    impl Repo {
        fn new() -> io::Result<Self> {
            let folder = tempfile::tempdir()?;
            let checkout = folder.path().join("repo");
            std::fs::create_dir(&checkout)?;
            let git = |args: &[&str]| git_in(&checkout, args);
            let write = |name: &str, text: &str| std::fs::write(checkout.join(name), text);
            git(&["init", "-q", "-b", "dev"])?;
            write("base.txt", "base\n")?;
            write("old.txt", "old\n")?;
            git(&["add", "base.txt", "old.txt"])?;
            git(&["commit", "-qm", "base"])?;
            git(&["switch", "-qc", "topic"])?;
            write("topic.txt", "one\n")?;
            git(&["add", "topic.txt"])?;
            git(&["commit", "-qm", "one"])?;
            write("base.txt", "base\nchanged\n")?;
            git(&["rm", "-q", "old.txt"])?;
            git(&["commit", "-qam", "two"])?;
            git(&["switch", "-q", "dev"])?;
            write("later.txt", "later\n")?;
            git(&["add", "later.txt"])?;
            git(&["commit", "-qm", "later"])?;
            let origin = folder.path().join("origin.git").display().to_string();
            git(&["init", "-q", "--bare", &origin])?;
            git(&["push", "-q", &origin, "dev", "topic:refs/pull/42/head"])?;
            git(&["remote", "add", "origin", &origin])?;
            Ok(Self {
                base: git(&["rev-parse", "dev"])?,
                merge_base: git(&["merge-base", "dev", "topic"])?,
                head: git(&["rev-parse", "topic"])?,
                folder,
            })
        }

        fn checkout(&self) -> PathBuf {
            self.folder.path().join("repo")
        }

        fn git(&self, args: &[&str]) -> io::Result<String> {
            git_in(&self.checkout(), args)
        }

        fn short(&self) -> &str {
            &self.head[..12]
        }

        fn build(
            &self,
            runner: &dyn Cmd,
            head: Head<'_>,
            out_dir: Option<&Path>,
            pr_number: Option<&str>,
        ) -> Result<Built, String> {
            let checkout = self.checkout();
            build(
                runner,
                &Topic {
                    checkout: &checkout,
                    base_ref: "dev",
                    head,
                    out_dir,
                    pr_number,
                    repository: "markyjordan/gitserious",
                    actor: "maintainer",
                },
            )
        }

        /// gh answering with pull request 42 as GitHub returns it, changed by `change`.
        fn gh(&self, change: impl FnOnce(&mut Value)) -> RealGit {
            let mut pull = json!({
                "base": {"ref": "dev"},
                "head": {
                    "ref": "topic",
                    "sha": self.head,
                    "repo": {"full_name": "contributor/gitserious"},
                },
                "html_url": "https://github.com/markyjordan/gitserious/pull/42",
            });
            change(&mut pull);
            RealGit(Fake::new(vec![(
                "gh",
                Output {
                    success: true,
                    stdout: pull.to_string(),
                    stderr: String::new(),
                },
            )]))
        }

        fn read(&self, archive: &Path, file: &str) -> io::Result<String> {
            std::fs::read_to_string(self.checkout().join(archive).join(file))
        }

        fn json(&self, archive: &Path, file: &str) -> io::Result<Value> {
            serde_json::from_str(&self.read(archive, file)?).map_err(io::Error::other)
        }

        /// Checks every file `archive` holds against what it should say, and that its
        /// bundle restores the head.
        fn check(&self, archive: &Path, pull: &Pull<'_>) -> io::Result<()> {
            let created_at = self.check_records(archive, pull)?;
            self.check_history(archive, pull, &created_at)
        }

        /// Checks the files `archive` holds and its two JSON records. Returns when they say it
        /// was made.
        fn check_records(&self, archive: &Path, pull: &Pull<'_>) -> io::Result<String> {
            let Pull {
                number,
                head_ref,
                head_repository,
                url,
            } = *pull;
            let folder = self.checkout().join(archive);
            let mut files: Vec<String> = std::fs::read_dir(&folder)?
                .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
                .collect::<io::Result<_>>()?;
            files.sort();
            assert_eq!(
                files,
                [
                    "RESTORE.md",
                    "SHA256SUMS",
                    "archive-manifest.v1.json",
                    "changed-files.txt",
                    "commit-log.txt",
                    "diff.patch",
                    "jibsa-artifact.v1.json",
                    "prompt-context.md",
                    "stat.txt",
                    "topic.bundle",
                ]
            );

            let manifest = self.json(archive, "archive-manifest.v1.json")?;
            let created_at = manifest["artifact"]["created_at"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            assert_eq!(
                created_at.len(),
                "2026-01-01T00:00:00Z".len(),
                "{created_at}"
            );
            assert_eq!(
                manifest,
                json!({
                    "schema_version": "archive-manifest.v1",
                    "type": "topic_branch_archive",
                    "repository": "markyjordan/gitserious",
                    "pr_number": number,
                    "pull_request_url": url,
                    "base": {"ref": "dev", "sha": self.base},
                    "merge_base_sha": self.merge_base,
                    "head": {"ref": head_ref, "sha": self.head, "repository": head_repository},
                    "artifact": {
                        "name": format!("topic-archive-pr-{number}-{}", self.short()),
                        "created_at": created_at,
                        "created_by": "maintainer",
                    },
                    "topic_summary": {
                        "commit_count": 2,
                        "changed_files": ["M\tbase.txt", "D\told.txt", "A\ttopic.txt"],
                    },
                    "privacy_note": "This archive may contain source code, diffs, commit \
                                     messages, and project context. Review before sharing.",
                })
            );
            let artifact = self.json(archive, "jibsa-artifact.v1.json")?;
            assert_eq!(
                artifact["id"],
                format!(
                    "git-topic-archive:markyjordan/gitserious:pr-{number}:{}",
                    self.short()
                )
            );
            assert_eq!(
                artifact["inputs"],
                json!([
                    {"type": "git_ref", "role": "base", "ref": "dev", "sha": self.base},
                    {"type": "git_ref", "role": "merge_base", "sha": self.merge_base},
                    {"type": "git_ref", "role": "head", "ref": head_ref, "sha": self.head},
                ])
            );
            assert_eq!(artifact["provenance"]["created_at"], created_at.as_str());
            assert_eq!(artifact["evaluation_context"]["commit_count"], 2);

            Ok(created_at)
        }

        /// Checks the history and guides `archive` holds, made at `created_at`, and that its
        /// bundle restores the head.
        fn check_history(
            &self,
            archive: &Path,
            pull: &Pull<'_>,
            created_at: &str,
        ) -> io::Result<()> {
            let Pull {
                number, head_ref, ..
            } = *pull;
            let folder = self.checkout().join(archive);
            let range = format!("{}..{}", self.merge_base, self.head);
            assert_eq!(
                self.read(archive, "commit-log.txt")?,
                self.git(&[
                    "log",
                    "--reverse",
                    "--date=iso-strict",
                    "--pretty=format:%H%x09%aI%x09%an%x09%s",
                    &range,
                ])?
            );
            for (file, form) in [("diff.patch", "--binary"), ("stat.txt", "--stat")] {
                assert_eq!(
                    self.read(archive, file)?.trim_end(),
                    self.git(&["diff", form, &self.merge_base, &self.head])?,
                    "{file}"
                );
            }
            assert_eq!(
                self.read(archive, "changed-files.txt")?,
                "M\tbase.txt\nD\told.txt\nA\ttopic.txt\n"
            );
            assert_eq!(
                self.read(archive, "prompt-context.md")?,
                format!(
                    "# Topic Branch Prompt Context\n\nRepository: `markyjordan/gitserious`\n\
                     Pull request: `{number}`\nBase: `dev` at `{}`\n\
                     Head: `{head_ref}` at `{}`\nMerge base: `{}`\n\
                     Created by: `maintainer` at `{created_at}`\n\n\
                     This optional archive preserves human-owned topic history for later \
                     review.\nReview it before sharing because it may contain code, diffs, \
                     and commit messages.\n",
                    self.base, self.head, self.merge_base
                )
            );
            let bundle = folder.join("topic.bundle").display().to_string();
            let heads = self.git(&["bundle", "list-heads", &bundle])?;
            let bundle_ref = heads.split_whitespace().nth(1).unwrap_or_default();
            let restore = format!("restored-topic-{number}-{}", self.short());
            assert_eq!(
                self.read(archive, "RESTORE.md")?,
                format!(
                    "# Restore Topic Branch Archive\n\nVerify and fetch the archived head:\n\n\
                     ```sh\ngit bundle verify topic.bundle\n\
                     git fetch ./topic.bundle '{bundle_ref}:refs/heads/{restore}'\n\
                     git switch {restore}\n```\n\n\
                     This export is not a project branch, release artifact, or merge \
                     requirement.\n"
                )
            );
            assert_eq!(
                self.read(archive, "SHA256SUMS")?,
                archive::checksum_index(&folder)?
            );

            let restored = self.folder.path().join(format!("restored-{number}"));
            git_in(
                self.folder.path(),
                &[
                    "clone",
                    "-q",
                    "--branch",
                    "dev",
                    "--single-branch",
                    &self.checkout().display().to_string(),
                    &restored.display().to_string(),
                ],
            )?;
            git_in(
                &restored,
                &[
                    "fetch",
                    "-q",
                    &bundle,
                    &format!("{bundle_ref}:refs/heads/restored"),
                ],
            )?;
            assert_eq!(git_in(&restored, &["rev-parse", "restored"])?, self.head);
            Ok(())
        }
    }

    /// The pull request an archive should record.
    struct Pull<'a> {
        number: &'a str,
        head_ref: &'a str,
        head_repository: &'a str,
        url: &'a str,
    }

    #[test]
    fn a_local_topic_is_archived_against_its_base() -> io::Result<()> {
        let repo = Repo::new()?;
        let runner = RealGit(Fake::new(Vec::new()));
        let archive = Path::new("archive");
        std::fs::create_dir(repo.checkout().join(archive))?;
        std::fs::write(repo.checkout().join(archive).join("stale.txt"), "")?;

        assert_eq!(
            repo.build(&runner, Head::Local("topic"), Some(archive), Some("42")),
            Ok(Built {
                name: format!("topic-archive-pr-42-{}", repo.short()),
                path: archive.to_path_buf(),
            })
        );
        let local = Pull {
            number: "42",
            head_ref: "topic",
            head_repository: "markyjordan/gitserious",
            url: "",
        };
        repo.check(archive, &local)?;
        assert!(runner.0.calls().iter().all(|call| call.starts_with("git")));

        let name = format!("topic-archive-pr-local-{}", repo.short());
        let path = Path::new("target/topic-archives").join(&name);
        assert_eq!(
            repo.build(&runner, Head::Local("topic"), None, None),
            Ok(Built {
                name,
                path: path.clone()
            })
        );
        assert_eq!(
            repo.json(&path, "archive-manifest.v1.json")?["pr_number"],
            "local"
        );
        Ok(())
    }

    #[test]
    fn a_pull_request_is_archived_from_the_head_github_names() -> io::Result<()> {
        let repo = Repo::new()?;
        let runner = repo.gh(|_| {});
        let head = Head::Pull {
            number: "42",
            has_token: true,
        };

        let built = repo
            .build(&runner, head, None, Some("42"))
            .map_err(io::Error::other)?;
        assert_eq!(
            built.path,
            Path::new("target/topic-archives").join(&built.name)
        );
        let pull = Pull {
            number: "42",
            head_ref: "topic",
            head_repository: "contributor/gitserious",
            url: "https://github.com/markyjordan/gitserious/pull/42",
        };
        repo.check(&built.path, &pull)?;
        let asked: Vec<String> = runner
            .0
            .calls()
            .into_iter()
            .filter(|call| !call.starts_with("git"))
            .collect();
        assert_eq!(asked, ["gh api repos/markyjordan/gitserious/pulls/42"]);
        assert_eq!(
            repo.git(&["rev-parse", "refs/remotes/pr/42/head"])?,
            repo.head
        );
        Ok(())
    }

    #[test]
    fn a_topic_that_cannot_be_archived_is_refused_by_name() -> io::Result<()> {
        let repo = Repo::new()?;
        let pull = |number| Head::Pull {
            number,
            has_token: true,
        };
        let refused = |runner: &dyn Cmd, head, out_dir: Option<&str>| {
            let built = repo.build(runner, head, out_dir.map(Path::new), None);
            let wrote = repo.checkout().join("target").exists();
            (built.map(|built| built.name), wrote)
        };
        let refusal = |message: &str| (Err(message.to_owned()), false);
        let no_gh = RealGit(Fake::new(Vec::new()));

        for number in ["", "4a"] {
            assert_eq!(
                refused(&no_gh, pull(number), None),
                refusal("PR_NUMBER must be numeric")
            );
        }
        let no_token = Head::Pull {
            number: "42",
            has_token: false,
        };
        assert_eq!(
            refused(&no_gh, no_token, None),
            refusal("GitHub token is required")
        );
        assert_eq!(refused(&no_gh, pull("42"), None), refusal("gh is required"));
        let main = repo.gh(|pull| pull["base"]["ref"] = json!("main"));
        assert_eq!(
            refused(&main, pull("42"), None),
            refusal("PR #42 must target dev")
        );
        let short = repo.gh(|pull| pull["head"]["sha"] = json!("abc123"));
        assert_eq!(
            refused(&short, pull("42"), None),
            refusal("PR head SHA is invalid")
        );
        let base = repo.base.clone();
        let moved = repo.gh(|pull| pull["head"]["sha"] = json!(base));
        assert_eq!(
            refused(&moved, pull("42"), None),
            refusal("fetched PR head differs from GitHub metadata")
        );
        assert_eq!(
            refused(&no_gh, Head::Local("dev"), None),
            refusal("topic head has no commits after its merge base")
        );
        for out_dir in ["", ".", "./", ".."] {
            assert_eq!(
                refused(&no_gh, Head::Local("topic"), Some(out_dir)),
                refusal(&format!("refusing unsafe output directory: {out_dir}"))
            );
        }
        assert!(repo.checkout().join("base.txt").exists());
        let no_git = Fake::new(Vec::new());
        assert_eq!(
            refused(&no_git, Head::Local("topic"), None),
            refusal("git is required")
        );
        Ok(())
    }

    #[test]
    fn an_output_folder_must_name_a_folder_of_its_own() {
        for unsafe_dir in ["", ".", "./", "..", "/"] {
            assert_eq!(
                refuse_unsafe(Path::new(unsafe_dir)),
                Err(format!("refusing unsafe output directory: {unsafe_dir}"))
            );
        }
        for safe in [
            "archive",
            "./archive",
            "target/topic-archives/x",
            "/tmp/archive",
        ] {
            assert_eq!(refuse_unsafe(Path::new(safe)), Ok(()), "{safe}");
        }
    }
}
