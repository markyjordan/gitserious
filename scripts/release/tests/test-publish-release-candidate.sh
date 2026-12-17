#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
publisher="$script_dir/publish-release-candidate.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
artifact_dir="$fixture_dir/artifacts"
publish_log="$fixture_dir/publish.log"
mkdir -p "$fake_bin" "$artifact_dir"
: >"$publish_log"

cat >"$fake_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'gh %s\n' "$*" >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
if [[ "${1:-}" == release && "${2:-}" == view ]]; then
  exit "${VIEW_STATUS:-1}"
fi
EOF
cat >"$fake_bin/verify-release-bundle" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' verify-bundle >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
EOF
chmod +x "$fake_bin/gh" "$fake_bin/verify-release-bundle"

printf '%s\n' '## [0.1.0]' >"$artifact_dir/release-notes.md"
printf '%s\n' artifact >"$artifact_dir/v0.1.0-rc1-gitserious"
(
  cd "$artifact_dir"
  shasum -a 256 release-notes.md v0.1.0-rc1-gitserious >SHA256SUMS
)

# Runs the publisher in publish mode for v0.1.0-rc1 with these settings changed.
run_publisher() {
  env PATH="$fake_bin:$PATH" RELEASE_TAG=v0.1.0-rc1 RELEASE_MODE=publish \
    ARTIFACT_DIR="$artifact_dir" GH_TOKEN=fixture GITHUB_REPOSITORY=markyjordan/gitserious \
    PUBLISH_LOG="$publish_log" BUNDLE_VERIFIER="$fake_bin/verify-release-bundle" \
    "$@" bash "$publisher"
}

expect_rejected() {
  local name="$1" message="$2"
  shift 2
  : >"$publish_log"
  if run_publisher "$@" >/dev/null 2>"$fixture_dir/error"; then
    echo "Prerelease publisher accepted ${name}." >&2
    exit 1
  fi
  if [[ -n "$message" ]] && ! grep -Fx -- "$message" "$fixture_dir/error" >/dev/null; then
    echo "Prerelease publisher refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  fi
  if grep -F 'gh release create' "$publish_log" >/dev/null; then
    echo "Prerelease publisher published despite ${name}." >&2
    exit 1
  fi
}

run_publisher RELEASE_MODE=dry-run >"$fixture_dir/out"
if [[ -s "$publish_log" ]]; then
  echo "Dry-run prerelease publication invoked GitHub CLI." >&2
  exit 1
fi
grep -Fx 'Dry-run mode selected; prerelease publishing is skipped for v0.1.0-rc1.' \
  "$fixture_dir/out" >/dev/null || {
  echo "Dry-run prerelease publication did not say it skipped." >&2
  exit 1
}

: >"$publish_log"
run_publisher >"$fixture_dir/out"
# Assets are uploaded in whatever order the shell lists them, which follows the locale.
assets="$(sed -n 's/^gh release create v0.1.0-rc1 \(.*\) --repo .*/\1/p' "$publish_log" |
  tr ' ' '\n' | LC_ALL=C sort | tr '\n' ' ')"
[[ "$assets" == "${artifact_dir}/SHA256SUMS ${artifact_dir}/release-notes.md ${artifact_dir}/v0.1.0-rc1-gitserious " ]] || {
  echo "Prerelease publisher did not upload every bundle file: ${assets}" >&2
  exit 1
}
expected="$(printf '%s\n' verify-bundle \
  'gh release view v0.1.0-rc1 --repo markyjordan/gitserious' \
  'gh release create v0.1.0-rc1 ASSETS --repo markyjordan/gitserious --verify-tag --prerelease --title v0.1.0-rc1 --notes-file '"${artifact_dir}/release-notes.md")"
if [[ "$(sed 's/^\(gh release create v0.1.0-rc1 \).* --repo /\1ASSETS --repo /' "$publish_log")" != "$expected" ]]; then
  echo "Prerelease publisher did not verify, then create the release in the selected repository." >&2
  printf 'Expected:\n%s\nActual:\n%s\n' "$expected" "$(cat "$publish_log")" >&2
  exit 1
fi
grep -Fx 'Published release candidate v0.1.0-rc1.' "$fixture_dir/out" >/dev/null || {
  echo "Prerelease publisher did not report the release it published." >&2
  exit 1
}

: >"$publish_log"
run_publisher GH_TOKEN= GITHUB_TOKEN=fixture >/dev/null
grep -F 'gh release create v0.1.0-rc1 ' "$publish_log" >/dev/null || {
  echo "Prerelease publisher refused a GITHUB_TOKEN." >&2
  exit 1
}

expect_rejected "a stable tag" \
  "Release candidate tags must look like vX.Y.Z-rcN; got v0.1.0." RELEASE_TAG=v0.1.0
expect_rejected "a zeroth release candidate" \
  "Release candidate tags must look like vX.Y.Z-rcN; got v0.1.0-rc0." RELEASE_TAG=v0.1.0-rc0
expect_rejected "an unknown mode" \
  "RELEASE_MODE must be dry-run or publish; got publish-now." RELEASE_MODE=publish-now
expect_rejected "no GitHub token" \
  "GH_TOKEN or GITHUB_TOKEN is required for prerelease publication." GH_TOKEN= GITHUB_TOKEN=
expect_rejected "no repository" \
  "GITHUB_REPOSITORY is required for prerelease publication." GITHUB_REPOSITORY=

mkdir -p "$fixture_dir/no-gh"
ln -s "$(command -v bash)" "$fixture_dir/no-gh/bash"
expect_rejected "no GitHub CLI" "gh is required to publish the GitHub prerelease." \
  PATH="$fixture_dir/no-gh"

mv "$artifact_dir/SHA256SUMS" "$fixture_dir/SHA256SUMS"
expect_rejected "a bundle without checksums" "Release artifact checksums are required."
mv "$fixture_dir/SHA256SUMS" "$artifact_dir/SHA256SUMS"
mv "$artifact_dir/release-notes.md" "$fixture_dir/release-notes.md"
expect_rejected "a bundle without release notes" "Release notes are required."
mv "$fixture_dir/release-notes.md" "$artifact_dir/release-notes.md"

printf '%s\n' tampered >>"$artifact_dir/release-notes.md"
expect_rejected "modified artifacts" ""
if grep -Fx verify-bundle "$publish_log" >/dev/null; then
  echo "Prerelease publisher verified the bundle before its checksum index." >&2
  exit 1
fi
printf '%s\n' '## [0.1.0]' >"$artifact_dir/release-notes.md"

cat >"$fake_bin/reject-bundle" <<'EOF'
#!/usr/bin/env bash
echo "bundle rejected" >&2
exit 1
EOF
chmod +x "$fake_bin/reject-bundle"
expect_rejected "a bundle the verifier refuses" "bundle rejected" \
  BUNDLE_VERIFIER="$fake_bin/reject-bundle"

expect_rejected "an existing release" \
  "GitHub release v0.1.0-rc1 already exists and will not be updated." VIEW_STATUS=0

echo "Release-candidate publication fixtures passed."
