#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
publisher="$script_dir/publish-downloads.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
server="$fixture_dir/server"
remote="$server/markyjordan/gitserious.git"
caller="$fixture_dir/caller"
gh_log="$fixture_dir/gh.log"
curl_log="$fixture_dir/curl.log"
push_log="$fixture_dir/push.log"
output="$fixture_dir/output"
mkdir -p "$fake_bin" "$fixture_dir/home" "$fixture_dir/crates"

cat >"$fake_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${GH_LOG:?}"
[[ -z "${FAKE_GH_EXIT:-}" ]] || exit "$FAKE_GH_EXIT"
cat "${FAKE_RELEASES:?}"
EOF

cat >"$fake_bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${CURL_LOG:?}"
[[ -z "${FAKE_CURL_EXIT:-}" ]] || exit "$FAKE_CURL_EXIT"
url="${*: -1}"
cat "${FAKE_CRATES:?}/${url#https://crates.io/api/v1/crates/}.json"
EOF
chmod +x "$fake_bin"/*

printf '[[{"tag_name":"v0.2.0","assets":[%s,%s]}]]\n' \
  '{"name":"gitserious-0.2.0-aarch64-apple-darwin.tar.gz","download_count":10}' \
  '{"name":"install.sh","download_count":1000}' >"$fixture_dir/releases.json"

set_crate_downloads() {
  printf '{"crate":{"name":"gitserious","downloads":%s}}\n' "$1" \
    >"$fixture_dir/crates/gitserious.json"
}
# cargo install fetches the internal crates too; any of them in the total
# would count one install twice.
printf '{"crate":{"name":"gitserious-core","downloads":50000}}\n' \
  >"$fixture_dir/crates/gitserious-core.json"

remote_git() {
  git --git-dir="$remote" "$@"
}

git init -q --bare "$remote"
git init -q -b dev "$fixture_dir/seed"
git -C "$fixture_dir/seed" -c user.name=Seed -c user.email=seed@example.com \
  commit -q --allow-empty -m seed
git -C "$fixture_dir/seed" push -q "$remote" dev
cat >"$remote/hooks/update" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$1" >>"$push_log"
EOF
chmod +x "$remote/hooks/update"
dev_head="$(remote_git rev-parse refs/heads/dev)"

git init -q -b topic "$caller"
git -C "$caller" -c user.name=Caller -c user.email=caller@example.com \
  commit -q --allow-empty -m caller
caller_head="$(git -C "$caller" rev-parse HEAD)"
caller_config="$(git -C "$caller" config --local --list)"

run_publisher() {
  : >"$gh_log"
  : >"$curl_log"
  : >"$push_log"
  (
    cd "$caller"
    env -i \
      HOME="$fixture_dir/home" \
      PATH="$fake_bin:$PATH" \
      GIT_CONFIG_NOSYSTEM=1 \
      GIT_DIR="$caller/.git" \
      GH_TOKEN=fixture-token \
      GITHUB_REPOSITORY=markyjordan/gitserious \
      GITHUB_SERVER_URL="file://$server" \
      GH_LOG="$gh_log" \
      CURL_LOG="$curl_log" \
      FAKE_RELEASES="$fixture_dir/releases.json" \
      FAKE_CRATES="$fixture_dir/crates" \
      "$@" bash "$publisher"
  ) >"$output" 2>&1
}

expect_pass() {
  local name="$1"
  shift
  if ! run_publisher "$@"; then
    cat "$output" >&2
    echo "Expected publisher case to pass: ${name}" >&2
    exit 1
  fi
}

expect_fail() {
  local name="$1"
  shift
  local before
  before="$(remote_git for-each-ref)"
  if run_publisher "$@"; then
    cat "$output" >&2
    echo "Expected publisher case to fail: ${name}" >&2
    exit 1
  fi
  if [[ "$(remote_git for-each-ref)" != "$before" || -s "$push_log" ]]; then
    echo "Failed publisher case changed the remote: ${name}" >&2
    exit 1
  fi
}

fail() {
  echo "$1" >&2
  exit 1
}

expect_output() {
  [[ "$(cat "$output")" == "$1" ]] || fail "Expected output ${1}, got $(cat "$output")"
}

# A refusal's message, with whatever prefix the shell or the program adds.
expect_said() {
  grep -F -- "$1" "$output" >/dev/null || fail "Expected ${1} in $(cat "$output")"
}

expect_badge() {
  local expected
  expected="{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"$1\""
  expected+=',"labelColor":"b13b89","color":"ffffff"}'
  [[ "$(remote_git show status:downloads.json)" == "$expected" ]] ||
    fail "status:downloads.json is not the ${1} badge"
}

expect_only_status_pushed() {
  [[ "$(cat "$push_log")" == refs/heads/status ]] ||
    fail "Publisher pushed refs other than exactly refs/heads/status: $(cat "$push_log")"
  [[ "$(remote_git rev-parse refs/heads/dev)" == "$dev_head" ]] ||
    fail "Publisher moved dev"
}

set_crate_downloads 200
expect_pass "first run creates the status branch"
expect_output $'Creating the status branch.\nPublished downloads 210 to status.'
expect_badge 210
expect_only_status_pushed
[[ "$(remote_git rev-list --count status)" == 1 ]] || fail "First run made more than one commit"
[[ "$(remote_git rev-list --max-parents=0 status)" == "$(remote_git rev-parse status)" ]] ||
  fail "status is not an orphan branch"
[[ "$(remote_git ls-tree --name-only status)" == downloads.json ]] ||
  fail "status holds files other than downloads.json"
[[ "$(remote_git log -1 --format='%an <%ae>|%cn <%ce>' status)" == \
  'github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>|github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>' ]] ||
  fail "status commit is not authored by github-actions[bot]"
[[ "$(cat "$gh_log")" == 'api --paginate --slurp repos/markyjordan/gitserious/releases?per_page=100' ]] ||
  fail "Unexpected gh call: $(cat "$gh_log")"
[[ "$(wc -l <"$curl_log" | tr -d ' ')" == 1 ]] || fail "Publisher fetched more than one crate"
grep -F -- '--user-agent gitserious-status' "$curl_log" >/dev/null ||
  fail "crates.io request sends no descriptive User-Agent"
grep -E ' https://crates\.io/api/v1/crates/gitserious$' "$curl_log" >/dev/null ||
  fail "Publisher did not fetch the gitserious crate"
[[ "$(git -C "$caller" for-each-ref --format='%(refname)')" == refs/heads/topic ]] ||
  fail "Publisher created refs in the caller's repository"
[[ "$(git -C "$caller" rev-parse HEAD)" == "$caller_head" ]] || fail "Publisher moved the caller's HEAD"
[[ "$(git -C "$caller" config --local --list)" == "$caller_config" ]] ||
  fail "Publisher changed the caller's git config"
first_commit="$(remote_git rev-parse status)"

expect_pass "unchanged count"
[[ "$(remote_git rev-parse status)" == "$first_commit" ]] || fail "Unchanged count made a commit"
[[ ! -s "$push_log" ]] || fail "Unchanged count pushed"
expect_output "Downloads unchanged at 210; nothing to publish."

set_crate_downloads 290
expect_pass "changed count"
expect_badge 300
expect_output "Published downloads 300 to status."
expect_only_status_pushed
[[ "$(remote_git rev-list --count status)" == 2 ]] || fail "Changed count did not add one commit"
[[ "$(remote_git rev-parse status^)" == "$first_commit" ]] || fail "Changed count rewrote history"
[[ "$(remote_git log -1 --format=%s status)" == 'Update downloads to 300' ]] ||
  fail "Unexpected status commit subject"

expect_fail "releases fetch fails" FAKE_GH_EXIT=1
expect_fail "crates.io fetch fails" FAKE_CURL_EXIT=22
printf '{"message":"Bad credentials"}\n' >"$fixture_dir/bad-releases.json"
expect_fail "releases fetch returns an error body" FAKE_RELEASES="$fixture_dir/bad-releases.json"
expect_said "releases JSON is not a list of pages"
mkdir -p "$fixture_dir/bad-crates"
printf '{"errors":[{"detail":"Not Found"}]}\n' >"$fixture_dir/bad-crates/gitserious.json"
expect_fail "crates.io returns an error body" FAKE_CRATES="$fixture_dir/bad-crates"
expect_said "crate JSON does not describe the gitserious crate"
expect_fail "unreachable remote" GITHUB_SERVER_URL="file://$fixture_dir/nowhere"
expect_fail "missing token" GH_TOKEN=
expect_said "GH_TOKEN must hold a token that can push the status branch"
[[ ! -s "$gh_log" ]] || fail "Publisher fetched releases without a token"
expect_fail "missing repository" GITHUB_REPOSITORY=
expect_said "GITHUB_REPOSITORY must name the OWNER/REPO to count"

echo "Download publisher fixtures passed."
