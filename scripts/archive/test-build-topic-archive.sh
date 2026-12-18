#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
builder="$script_dir/build-topic-archive.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

repo="$fixture_dir/repo"
origin="$fixture_dir/origin.git"
output="$fixture_dir/output"
gh_log="$fixture_dir/gh.log"
github_output="$fixture_dir/github-output"

fail() {
  echo "$1" >&2
  exit 1
}

# The builder runs with only these programs, so a case can take git or gh away.
tools="$fixture_dir/tools"
git_bin="$fixture_dir/git-bin"
gh_bin="$fixture_dir/gh-bin"
mkdir -p "$tools" "$git_bin" "$gh_bin" "$fixture_dir/home"
for tool in awk bash cat date find jq mkdir mktemp mv rm shasum sort; do
  ln -s "$(command -v "$tool")" "$tools/$tool"
done
ln -s "$(command -v git)" "$git_bin/git"

cat >"$gh_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${GH_LOG:?}"
cat "${FAKE_PULL:?}"
EOF
chmod +x "$gh_bin/gh"

repo_git() {
  git -C "$repo" "$@"
}

git init -q -b dev "$repo"
repo_git config user.name "Archive Fixture"
repo_git config user.email "archive-fixture@example.invalid"
printf '%s\n' base >"$repo/base.txt"
printf '%s\n' old >"$repo/old.txt"
repo_git add base.txt old.txt
repo_git commit -qm base
repo_git switch -qc topic
printf '%s\n' one >"$repo/topic.txt"
repo_git add topic.txt
repo_git commit -qm one
printf '%s\n' changed >>"$repo/base.txt"
repo_git rm -q old.txt
repo_git commit -qam two
repo_git switch -q dev
printf '%s\n' later >"$repo/later.txt"
repo_git add later.txt
repo_git commit -qm later
base_sha="$(repo_git rev-parse dev)"
merge_base_sha="$(repo_git merge-base dev topic)"
head_sha="$(repo_git rev-parse topic)"
short_sha="${head_sha:0:12}"

# GitHub keeps each pull request's head at refs/pull/N/head on the base repository.
git init -q --bare "$origin"
repo_git push -q "$origin" dev "topic:refs/pull/42/head"
repo_git remote add origin "$origin"

# PR 42's metadata, with FIELD=VALUE pairs as jq assignments over it.
write_pull() {
  # $head is jq's, not the shell's.
  # shellcheck disable=SC2016
  local pull='{"base":{"ref":"dev"},"head":{"ref":"topic","sha":$head,"repo":{"full_name":"contributor/gitserious"}},"html_url":"https://github.com/markyjordan/gitserious/pull/42"}'
  local change
  for change in "$@"; do
    pull+=" | ${change}"
  done
  jq -n --arg head "$head_sha" "$pull" >"$fixture_dir/pull.json"
}

run_builder() {
  : >"$gh_log"
  rm -f "$github_output"
  (
    cd "$repo"
    env -i \
      HOME="$fixture_dir/home" \
      PATH="$gh_bin:$git_bin:$tools" \
      GIT_CONFIG_NOSYSTEM=1 \
      GH_LOG="$gh_log" \
      FAKE_PULL="$fixture_dir/pull.json" \
      "$@"
  ) >"$output" 2>&1
}

build() {
  run_builder "$@" || {
    cat "$output" >&2
    fail "Expected the builder to pass: $*"
  }
}

# Fails, says MESSAGE as its last line, and writes no archive.
expect_refusal() {
  local message="$1"
  shift
  rm -rf "$repo/target" "$repo/archive"
  if run_builder "$@"; then
    fail "Expected the builder to refuse: $*"
  fi
  [[ "$(tail -n 1 "$output")" == "$message" ]] ||
    fail "Expected ${message}, got $(cat "$output")"
  [[ ! -e "$repo/target" && ! -e "$repo/archive" ]] ||
    fail "The builder wrote an archive while refusing: $*"
}

expect_file() {
  [[ "$(cat "$1")" == "$2" ]] || fail "Unexpected $(basename "$1"): $(cat "$1")"
}

# Every file the archive holds, compared with what it should say.
check_archive() {
  local archive="$1" pr_number="$2" base_sha="$3" head_ref="$4" head_repository="$5"
  local url="$6" actor="$7" name="topic-archive-pr-${2}-${short_sha}"
  local manifest="$archive/archive-manifest.v1.json" file

  for file in topic.bundle archive-manifest.v1.json jibsa-artifact.v1.json commit-log.txt \
    diff.patch stat.txt changed-files.txt prompt-context.md RESTORE.md SHA256SUMS; do
    [[ -f "$archive/$file" ]] || fail "Missing topic archive file: ${file}"
  done
  [[ "$(find "$archive" -type f | wc -l | tr -d ' ')" == 10 ]] ||
    fail "The archive holds files it should not: $(find "$archive" -type f)"

  local created_at
  created_at="$(jq -r .artifact.created_at "$manifest")"
  [[ "$created_at" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]] ||
    fail "Unexpected creation time: ${created_at}"

  [[ "$(jq -S . "$manifest")" == "$(jq -S -n \
    --arg pr "$pr_number" --arg url "$url" --arg base "$base_sha" \
    --arg merge_base "$merge_base_sha" --arg head "$head_sha" --arg head_ref "$head_ref" \
    --arg head_repository "$head_repository" --arg name "$name" \
    --arg created_at "$created_at" --arg actor "$actor" \
    '{schema_version:"archive-manifest.v1",type:"topic_branch_archive",
      repository:"markyjordan/gitserious",pr_number:$pr,pull_request_url:$url,
      base:{ref:"dev",sha:$base},merge_base_sha:$merge_base,
      head:{ref:$head_ref,sha:$head,repository:$head_repository},
      artifact:{name:$name,created_at:$created_at,created_by:$actor},
      topic_summary:{commit_count:2,changed_files:["M\tbase.txt","D\told.txt","A\ttopic.txt"]},
      privacy_note:"This archive may contain source code, diffs, commit messages, and project context. Review before sharing."}')" ]] ||
    fail "Unexpected archive manifest: $(cat "$manifest")"

  [[ "$(jq -S . "$archive/jibsa-artifact.v1.json")" == "$(jq -S -n \
    --arg id "git-topic-archive:markyjordan/gitserious:pr-${pr_number}:${short_sha}" \
    --arg pr "$pr_number" --arg base "$base_sha" --arg merge_base "$merge_base_sha" \
    --arg head "$head_sha" --arg head_ref "$head_ref" --arg actor "$actor" \
    --arg created_at "$created_at" \
    '{schema_version:"jibsa-artifact.v1",artifact_type:"git_topic_branch_archive",id:$id,status:"candidate",
      provenance:{source:"gitserious archive-topic-branch workflow",repository:"markyjordan/gitserious",pr_number:$pr,actor:$actor,created_at:$created_at},
      inputs:[{type:"git_ref",role:"base",ref:"dev",sha:$base},{type:"git_ref",role:"merge_base",sha:$merge_base},{type:"git_ref",role:"head",ref:$head_ref,sha:$head}],
      outputs:[{type:"git_bundle",path:"topic.bundle"},{type:"git_diff",path:"diff.patch"},{type:"commit_log",path:"commit-log.txt"},{type:"human_prompt_context",path:"prompt-context.md"},{type:"restore_instructions",path:"RESTORE.md"}],
      evaluation_context:{intended_use:"Optional human-owned topic provenance for review and workflow evaluation.",commit_count:2,merge_target:"dev"}}')" ]] ||
    fail "Unexpected artifact record: $(cat "$archive/jibsa-artifact.v1.json")"

  expect_file "$archive/commit-log.txt" "$(repo_git log --reverse --date=iso-strict \
    --pretty=format:'%H%x09%aI%x09%an%x09%s' "${merge_base_sha}..${head_sha}")"
  cmp -s "$archive/diff.patch" <(repo_git diff --binary "$merge_base_sha" "$head_sha") ||
    fail "Unexpected diff.patch"
  expect_file "$archive/stat.txt" "$(repo_git diff --stat "$merge_base_sha" "$head_sha")"
  expect_file "$archive/changed-files.txt" $'M\tbase.txt\nD\told.txt\nA\ttopic.txt'

  expect_file "$archive/prompt-context.md" "# Topic Branch Prompt Context

Repository: \`markyjordan/gitserious\`
Pull request: \`${pr_number}\`
Base: \`dev\` at \`${base_sha}\`
Head: \`${head_ref}\` at \`${head_sha}\`
Merge base: \`${merge_base_sha}\`
Created by: \`${actor}\` at \`${created_at}\`

This optional archive preserves human-owned topic history for later review.
Review it before sharing because it may contain code, diffs, and commit messages."

  local bundle_ref
  bundle_ref="$(git bundle list-heads "$archive/topic.bundle" | awk 'NR == 1 {print $2}')"
  expect_file "$archive/RESTORE.md" "# Restore Topic Branch Archive

Verify and fetch the archived head:

\`\`\`sh
git bundle verify topic.bundle
git fetch ./topic.bundle '${bundle_ref}:refs/heads/restored-topic-${pr_number}-${short_sha}'
git switch restored-topic-${pr_number}-${short_sha}
\`\`\`

This export is not a project branch, release artifact, or merge requirement."

  # Every other file, in byte order, as `shasum -a 256` lists it.
  expect_file "$archive/SHA256SUMS" "$(
    cd "$archive"
    for file in RESTORE.md archive-manifest.v1.json changed-files.txt commit-log.txt \
      diff.patch jibsa-artifact.v1.json prompt-context.md stat.txt topic.bundle; do
      shasum -a 256 "$file"
    done
  )"

  (
    cd "$archive"
    git bundle verify -q topic.bundle >/dev/null 2>&1
  ) || fail "topic.bundle does not verify"
  rm -rf "$fixture_dir/restored"
  git clone -q --branch dev --single-branch "$repo" "$fixture_dir/restored"
  git -C "$fixture_dir/restored" fetch -q "$archive/topic.bundle" \
    "${bundle_ref}:refs/heads/restored-topic"
  [[ "$(git -C "$fixture_dir/restored" rev-parse restored-topic)" == "$head_sha" ]] ||
    fail "Restored archive head did not match the topic head."

  # Git's fetches report on stderr before it.
  [[ "$(tail -n 1 "$output")" == "Built topic archive artifact: ${name}" ]] ||
    fail "Unexpected builder output: $(cat "$output")"
}

# Local mode reads both refs from the checkout and names no pull request URL.
build GITHUB_REPOSITORY=markyjordan/gitserious GITHUB_ACTOR=maintainer \
  GITHUB_OUTPUT="$github_output" \
  bash "$builder" --base-ref dev --head-ref topic --pr-number 42 --out-dir archive
check_archive "$repo/archive" 42 "$base_sha" topic markyjordan/gitserious "" maintainer
expect_file "$github_output" $'artifact-name=topic-archive-pr-42-'"${short_sha}"$'\nartifact-path=archive'
[[ ! -s "$gh_log" ]] || fail "Local mode asked GitHub: $(cat "$gh_log")"

# A second build replaces the folder, so nothing stale survives.
touch "$repo/archive/stale.txt"
build GITHUB_REPOSITORY=markyjordan/gitserious GITHUB_ACTOR=maintainer \
  bash "$builder" --base-ref dev --head-ref topic --pr-number 42 --out-dir archive
check_archive "$repo/archive" 42 "$base_sha" topic markyjordan/gitserious "" maintainer
rm -rf "$repo/archive"

# Without a number, repository, or actor, local mode names them local and the user.
build USER=someone BASE_REF=dev bash "$builder" --head-ref topic
local_archive="$repo/target/topic-archives/topic-archive-pr-local-${short_sha}"
[[ "$(jq -r '[.repository, .pr_number, .artifact.created_by] | join(" ")' \
  "$local_archive/archive-manifest.v1.json")" == "local local someone" ]] ||
  fail "Unexpected local defaults: $(cat "$local_archive/archive-manifest.v1.json")"
rm -rf "$repo/target"

# GitHub mode fetches dev and the pull request's head, and takes the refs from GitHub.
write_pull
build GITHUB_REPOSITORY=markyjordan/gitserious GITHUB_ACTOR=maintainer GH_TOKEN=token \
  PR_NUMBER=42 GITHUB_OUTPUT="$github_output" bash "$builder"
github_archive="target/topic-archives/topic-archive-pr-42-${short_sha}"
check_archive "$repo/$github_archive" 42 "$base_sha" topic contributor/gitserious \
  https://github.com/markyjordan/gitserious/pull/42 maintainer
expect_file "$gh_log" "api repos/markyjordan/gitserious/pulls/42"
expect_file "$github_output" $'artifact-name=topic-archive-pr-42-'"${short_sha}"$'\nartifact-path='"$github_archive"
[[ "$(repo_git rev-parse refs/remotes/pr/42/head)" == "$head_sha" ]] ||
  fail "GitHub mode did not fetch the pull request head"
rm -rf "$repo/target"

# GITHUB_TOKEN serves when GH_TOKEN is unset.
build GITHUB_REPOSITORY=markyjordan/gitserious GITHUB_ACTOR=maintainer GITHUB_TOKEN=token \
  bash "$builder" --pr-number 42
rm -rf "$repo/target"

github=(GITHUB_REPOSITORY=markyjordan/gitserious GH_TOKEN=token)
for flag in --base-ref --head-ref --out-dir --pr-number; do
  if run_builder bash "$builder" "$flag"; then
    fail "Expected ${flag} without a value to fail"
  fi
  grep -F -- "${flag} requires a value" "$output" >/dev/null ||
    fail "Expected ${flag} requires a value, got $(cat "$output")"
done
expect_refusal "error: unknown argument: --bogus" bash "$builder" --bogus
expect_refusal "error: git is required" PATH="$gh_bin:$tools" \
  bash "$builder" --head-ref topic
expect_refusal "error: PR_NUMBER must be numeric" "${github[@]}" bash "$builder"
expect_refusal "error: PR_NUMBER must be numeric" "${github[@]}" PR_NUMBER=4a bash "$builder"
expect_refusal "error: GitHub token is required" GITHUB_REPOSITORY=markyjordan/gitserious \
  bash "$builder" --pr-number 42
expect_refusal "error: gh is required" "${github[@]}" PATH="$git_bin:$tools" \
  bash "$builder" --pr-number 42
write_pull '.base.ref = "main"'
expect_refusal "error: PR #42 must target dev" "${github[@]}" bash "$builder" --pr-number 42
write_pull '.head.sha = "abc123"'
expect_refusal "error: PR head SHA is invalid" "${github[@]}" bash "$builder" --pr-number 42
write_pull ".head.sha = \"${base_sha}\""
expect_refusal "error: fetched PR head differs from GitHub metadata" "${github[@]}" \
  bash "$builder" --pr-number 42
expect_refusal "error: topic head has no commits after its merge base" \
  bash "$builder" --base-ref dev --head-ref dev --out-dir archive
# An output folder of `/` meets the same guard, but a regression there would erase
# the machine, so only the relative spellings run.
for out_dir in . ./; do
  expect_refusal "error: refusing unsafe output directory: ${out_dir}" \
    bash "$builder" --base-ref dev --head-ref topic --out-dir "$out_dir"
  [[ -f "$repo/base.txt" ]] || fail "The builder erased the checkout for ${out_dir}"
done

echo "Topic archive fixtures passed."
