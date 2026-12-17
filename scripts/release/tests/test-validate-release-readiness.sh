#!/usr/bin/env bash
set -euo pipefail
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
validator="$script_dir/validate-release-readiness.sh"
fixture_dir="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
mkdir -p "$fake_bin"
# shellcheck source=scripts/release/tests/toolchain-fixture.sh
source "$script_dir/tests/toolchain-fixture.sh"

# Workspace versions come from WORKSPACE_VERSIONS, one per published package.
cat >"$fake_bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == --version ]]; then
  printf 'cargo %s\n' "$FIXTURE_RUST_PIN"
  exit 0
fi
[[ "${1:-}" == metadata ]] || exit 2
packages=""
for version in ${WORKSPACE_VERSIONS:-0.1.0}; do
  packages+="${packages:+,}{\"source\":null,\"version\":\"$version\"}"
done
printf '{"packages":[%s,{"source":"registry+https://github.com/rust-lang/crates.io-index","version":"9.9.9"}]}\n' "$packages"
EOF
chmod +x "$fake_bin/cargo"

export GIT_AUTHOR_NAME=Fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=Fixture GIT_COMMITTER_EMAIL=fixture@example.invalid

# A checkout of release/0.1 whose origin holds the branch and tags v0.1.0-rc1 and
# v0.1.0 at its head, with the changelog given.
make_repo() {
  local changelog="$1"
  rm -rf "$fixture_dir/repo" "$fixture_dir/origin.git"
  mkdir -p "$fixture_dir/repo"
  for file in Cargo.toml Cargo.lock README.md LICENSE-MIT LICENSE-APACHE-2.0; do
    printf '%s\n' "$file" >"$fixture_dir/repo/$file"
  done
  printf '%s\n' "$changelog" >"$fixture_dir/repo/CHANGELOG.md"
  cp "$script_dir/../../rust-toolchain.toml" "$fixture_dir/repo/"
  git -C "$fixture_dir/repo" init -q -b release/0.1
  git -C "$fixture_dir/repo" add .
  git -C "$fixture_dir/repo" commit -qm release
  git -C "$fixture_dir/repo" tag v0.1.0-rc1
  git -C "$fixture_dir/repo" tag v0.1.0
  git init -q --bare "$fixture_dir/origin.git"
  git -C "$fixture_dir/repo" remote add origin "$fixture_dir/origin.git"
  git -C "$fixture_dir/repo" push -q origin release/0.1 v0.1.0-rc1 v0.1.0
}

# FIXTURE_PATH=<dir> among the arguments replaces PATH entirely.
run_validator() {
  local path="$fake_bin:$PATH" argument
  for argument in "$@"; do
    [[ "$argument" != FIXTURE_PATH=* ]] || path="${argument#FIXTURE_PATH=}"
  done
  # A runner sets GITHUB_REF_NAME, which the validator reads when RELEASE_REF is unset.
  (cd "$fixture_dir/repo" && env -u GITHUB_REF_NAME -u RELEASE_REF -u RELEASE_TAG \
    -u RELEASE_MODE PATH="$path" "$@" bash "$validator")
}

expect_pass() {
  local name="$1" message="$2"
  shift 2
  if ! run_validator "$@" >"$fixture_dir/output" 2>&1; then
    echo "Release readiness rejected ${name}:" >&2
    cat "$fixture_dir/output" >&2
    exit 1
  fi
  [[ -z "$message" ]] || grep -Fx "$message" "$fixture_dir/output" >/dev/null || {
    echo "Release readiness accepted ${name} without saying: ${message}" >&2
    cat "$fixture_dir/output" >&2
    exit 1
  }
}

expect_fail() {
  local name="$1" message="$2"
  shift 2
  if run_validator "$@" >"$fixture_dir/output" 2>&1; then
    echo "Release readiness accepted ${name}." >&2
    exit 1
  fi
  grep -F "$message" "$fixture_dir/output" >/dev/null || {
    echo "Release readiness rejected ${name} without saying: ${message}" >&2
    cat "$fixture_dir/output" >&2
    exit 1
  }
}

stable=$'# Changelog\n\n## [0.1.0] - 2026-08-01\n\n- Fixture release.'
unreleased=$'# Changelog\n\n## [0.1.0] - Unreleased\n\n- Fixture release.'
make_repo "$stable"

expect_pass "a stable tag at the release head" \
  "Validated stable release v0.1.0 from release/0.1." RELEASE_TAG=v0.1.0
expect_pass "a candidate tag at the release head" \
  "Validated release candidate v0.1.0-rc1 from release/0.1." RELEASE_TAG=v0.1.0-rc1
expect_pass "a publish-mode stable tag" "Validated stable release v0.1.0 from release/0.1." \
  RELEASE_TAG=v0.1.0 RELEASE_MODE=publish
for ref in main dev release/0.1; do
  expect_pass "an untagged run from ${ref}" "" RELEASE_REF="$ref"
done
expect_pass "an untagged run named by GITHUB_REF_NAME" "" RELEASE_REF= GITHUB_REF_NAME=main
expect_pass "a run with neither tag nor ref" ""

expect_fail "an unknown mode" "RELEASE_MODE must be dry-run or publish; got publish-now." \
  RELEASE_MODE=publish-now RELEASE_TAG=v0.1.0
for tag in 0.1.0 v0.1 v0.1.0-rc0 v0.1.0-beta1 dry-run; do
  expect_fail "tag ${tag}" "Unsupported release tag: ${tag}" RELEASE_TAG="$tag"
done
expect_fail "an untagged run from a topic branch" "Unsupported release ref: marky/topic" \
  RELEASE_REF=marky/topic
expect_fail "a tag origin does not hold" "Expected release tag v0.2.0 on origin." RELEASE_TAG=v0.2.0
git -C "$fixture_dir/repo" tag v0.3.0
git -C "$fixture_dir/repo" push -q origin v0.3.0
expect_fail "a tag without its release branch" \
  "Expected release branch origin/release/0.3 for v0.3.0." RELEASE_TAG=v0.3.0
expect_fail "two workspace versions" "Expected one workspace version, got: 0.1.0" \
  RELEASE_TAG=v0.1.0 WORKSPACE_VERSIONS="0.1.0 0.2.0"
expect_fail "a workspace version other than the tag's" \
  "Workspace version 0.1.1 does not match tag version 0.1.0." \
  RELEASE_TAG=v0.1.0 WORKSPACE_VERSIONS=0.1.1

git -C "$fixture_dir/repo" commit -q --allow-empty -m "after the tag"
git -C "$fixture_dir/repo" push -q origin release/0.1
expect_fail "a tag behind the release head" \
  "Release tag v0.1.0 must point at the current release/0.1 head." RELEASE_TAG=v0.1.0

make_repo $'# Changelog\n\n## [0.0.9] - 2026-07-01'
expect_fail "a changelog without the version" "CHANGELOG.md must contain a section for 0.1.0." \
  RELEASE_TAG=v0.1.0
make_repo "$unreleased"
expect_fail "an undated stable section" \
  "Stable release notes for 0.1.0 require a finalized YYYY-MM-DD date." RELEASE_TAG=v0.1.0
expect_pass "an undated candidate section" \
  "Validated release candidate v0.1.0-rc1 from release/0.1." RELEASE_TAG=v0.1.0-rc1

make_repo "$stable"
for file in Cargo.toml Cargo.lock README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE-2.0; do
  mv "$fixture_dir/repo/$file" "$fixture_dir/$file.kept"
  expect_fail "a checkout without ${file}" "${file} is required for release readiness."
  mv "$fixture_dir/$file.kept" "$fixture_dir/repo/$file"
done

# Only this folder is on PATH, so no jq is found.
no_jq="$fixture_dir/no-jq"
mkdir -p "$no_jq"
for tool in bash env; do
  ln -s "$(command -v "$tool")" "$no_jq/$tool"
done
expect_fail "a machine without jq" "jq is required to inspect Cargo metadata." \
  FIXTURE_PATH="$no_jq" RELEASE_TAG=v0.1.0

echo "Release readiness fixtures passed."
