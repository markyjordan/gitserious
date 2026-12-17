#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
publisher="$script_dir/publish-stable.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
artifact_dir="$fixture_dir/artifacts"
publish_log="$fixture_dir/publish.log"
indexed_file="$fixture_dir/indexed.txt"
registry_checksum="$(printf '%s' package-content | shasum -a 256 | awk '{print $1}')"
mkdir -p "$fake_bin" "$artifact_dir"
: >"$publish_log"
: >"$indexed_file"

# shellcheck source=scripts/release/tests/toolchain-fixture.sh
source "$script_dir/tests/toolchain-fixture.sh"

cat >"$fake_bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == --version ]]; then
  printf 'cargo %s\n' "$FIXTURE_RUST_PIN"
  exit 0
fi
case "${1:-}" in
  metadata)
    if [[ -n "${FIXTURE_UNPUBLISHABLE:-}" ]]; then
      printf '%s\n' '{"workspace_members":["x 0.1.0"],"packages":[{"id":"x 0.1.0","name":"xtask","version":"0.1.0","source":null,"publish":[]}],"resolve":{"nodes":[{"id":"x 0.1.0","dependencies":[],"deps":[]}]}}'
      exit 0
    fi
    cat <<'JSON'
{"workspace_members":["app 0.1.0","cli 0.1.0"],"packages":[{"id":"app 0.1.0","name":"gitserious-app","version":"0.1.0","source":null,"publish":null},{"id":"cli 0.1.0","name":"gitserious","version":"0.1.0","source":null,"publish":null}],"resolve":{"nodes":[{"id":"app 0.1.0","dependencies":[],"deps":[]},{"id":"cli 0.1.0","dependencies":["app 0.1.0"],"deps":[{"pkg":"app 0.1.0"}]}]}}
JSON
    ;;
  info)
    package="${2%@*}"
    grep -Fx "$package" "${INDEXED_FILE:?INDEXED_FILE is required}" >/dev/null
    ;;
  publish)
    package=""
    dry_run=false
    for argument in "$@"; do
      [[ "$argument" == "--dry-run" ]] && dry_run=true
    done
    while (($#)); do
      if [[ "$1" == "-p" ]]; then
        package="$2"
        break
      fi
      shift
    done
    [[ -n "$package" ]] || exit 2
    if [[ "$dry_run" == true ]]; then
      printf 'dry-run %s\n' "$package" >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
    else
      printf 'publish %s\n' "$package" >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
      [[ -n "${FIXTURE_NEVER_INDEXED:-}" ]] ||
        printf '%s\n' "$package" >>"${INDEXED_FILE:?INDEXED_FILE is required}"
    fi
    ;;
  package)
    package=""
    while (($#)); do
      if [[ "$1" == "-p" ]]; then
        package="$2"
        break
      fi
      shift
    done
    [[ -n "$package" ]] || exit 2
    [[ -z "${FIXTURE_NO_CRATE:-}" ]] || exit 0
    mkdir -p target/package
    printf '%s' package-content >"target/package/${package}-0.1.0.crate"
    ;;
  *)
    exit 2
    ;;
esac
EOF

cat >"$fake_bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '{"version":{"checksum":"%s"}}\n' "${REGISTRY_CHECKSUM:?REGISTRY_CHECKSUM is required}"
EOF

cat >"$fake_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'gh %s\n' "$*" >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
if [[ "${1:-}" == "release" && "${2:-}" == "view" ]]; then
  exit "${VIEW_STATUS:-1}"
fi
EOF
cat >"$fake_bin/verify-release-bundle" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' verify-bundle >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
EOF
cat >"$fake_bin/sleep" <<'EOF'
#!/usr/bin/env bash
printf 'sleep %s\n' "$*" >>"${PUBLISH_LOG:?PUBLISH_LOG is required}"
EOF
chmod +x "$fake_bin/cargo" "$fake_bin/curl" "$fake_bin/gh" \
  "$fake_bin/verify-release-bundle" "$fake_bin/sleep"

printf '%s\n' '## [0.1.0]' >"$artifact_dir/release-notes.md"
printf '%s\n' artifact >"$artifact_dir/v0.1.0-gitserious"
(
  cd "$artifact_dir"
  shasum -a 256 release-notes.md v0.1.0-gitserious >SHA256SUMS
)

# Runs the publisher in publish mode for v0.1.0, with nothing indexed yet and these
# settings changed.
# It runs in the fixture folder, where `cargo package` writes its crates.
run_publisher() {
  : >"$indexed_file"
  rm -rf "$fixture_dir/target"
  (cd "$fixture_dir" && publish_from_fixture "$@")
}

publish_from_fixture() {
  env PATH="$fake_bin:$PATH" RELEASE_TAG=v0.1.0 RELEASE_MODE=publish \
    ARTIFACT_DIR="$artifact_dir" CRATES_IO_TOKEN=fixture GH_TOKEN=fixture \
    GITHUB_REPOSITORY=markyjordan/gitserious \
    INDEXED_FILE="$indexed_file" PUBLISH_LOG="$publish_log" REGISTRY_CHECKSUM="$registry_checksum" \
    BUNDLE_VERIFIER="$fake_bin/verify-release-bundle" "$@" bash "$publisher"
}

expect_rejected() {
  local name="$1" message="$2"
  shift 2
  : >"$publish_log"
  if run_publisher "$@" >/dev/null 2>"$fixture_dir/error"; then
    echo "Stable publisher accepted ${name}." >&2
    exit 1
  fi
  if [[ -n "$message" ]] && ! grep -Fx -- "$message" "$fixture_dir/error" >/dev/null; then
    echo "Stable publisher refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  fi
  if grep -F 'gh release create' "$publish_log" >/dev/null; then
    echo "Stable publisher created the GitHub release despite ${name}." >&2
    exit 1
  fi
}

# A folder holding only bash, dirname, and the named tools from the fake ones or the system.
tools_without() {
  local folder="$fixture_dir/$1" tool
  shift
  mkdir -p "$folder"
  for tool in bash dirname "$@"; do
    if [[ -x "$fake_bin/$tool" ]]; then
      ln -sf "$fake_bin/$tool" "$folder/$tool"
    else
      ln -sf "$(command -v "$tool")" "$folder/$tool"
    fi
  done
  printf '%s\n' "$folder"
}

: >"$publish_log"
run_publisher RELEASE_MODE=dry-run >"$fixture_dir/out"
if [[ -s "$publish_log" ]]; then
  echo "Dry-run stable publication published something." >&2
  exit 1
fi
grep -Fx 'Dry-run mode selected; stable publishing is skipped for v0.1.0.' \
  "$fixture_dir/out" >/dev/null || {
  echo "Dry-run stable publication did not say it skipped." >&2
  exit 1
}

: >"$publish_log"
run_publisher >"$fixture_dir/out"
expected=$'dry-run gitserious-app\npublish gitserious-app\ndry-run gitserious\npublish gitserious'
actual="$(grep -E '^(dry-run|publish) ' "$publish_log")"
if [[ "$actual" != "$expected" ]]; then
  echo "Stable publisher did not honor dependency order." >&2
  printf 'Expected:\n%s\nActual:\n%s\n' "$expected" "$actual" >&2
  exit 1
fi
if ! grep -F 'gh release create v0.1.0 ' "$publish_log" |
  grep -F -- "--repo markyjordan/gitserious --verify-tag --title v0.1.0 --notes-file ${artifact_dir}/release-notes.md" >/dev/null; then
  echo "Stable publisher did not create the GitHub release after crates.io publication." >&2
  exit 1
fi
[[ "$(head -1 "$publish_log")" == verify-bundle ]] || {
  echo "Stable publisher did not verify the assembled bundle first." >&2
  exit 1
}
if grep -E 'release upload|--clobber|^sleep' "$publish_log" >/dev/null; then
  echo "Stable publisher uploaded mutably or waited for a crate already indexed." >&2
  exit 1
fi
for line in 'Dry-running gitserious-app 0.1.0.' 'Publishing gitserious-app 0.1.0.' \
  'Verified indexed identity for gitserious-app 0.1.0.' 'Published stable release v0.1.0.'; do
  grep -Fx "$line" "$fixture_dir/out" >/dev/null || {
    echo "Stable publisher did not say: ${line}" >&2
    exit 1
  }
done

: >"$publish_log"
run_publisher CRATES_IO_TOKEN= CARGO_REGISTRY_TOKEN=fixture GH_TOKEN= GITHUB_TOKEN=fixture >/dev/null
grep -F 'gh release create v0.1.0 ' "$publish_log" >/dev/null || {
  echo "Stable publisher refused CARGO_REGISTRY_TOKEN and GITHUB_TOKEN." >&2
  exit 1
}

# A crate already indexed with identical contents is verified, not uploaded again.
: >"$publish_log"
printf '%s\n' gitserious-app >"$indexed_file"
(cd "$fixture_dir" && publish_from_fixture) >"$fixture_dir/out"
grep -Fx 'gitserious-app 0.1.0 is already indexed and identical; skipping upload.' \
  "$fixture_dir/out" >/dev/null || {
  echo "Stable publisher did not skip an identical indexed crate." >&2
  exit 1
}
if grep -Fx 'publish gitserious-app' "$publish_log" >/dev/null; then
  echo "Stable publisher uploaded a crate already indexed." >&2
  exit 1
fi

expect_rejected "a release candidate tag" \
  "Stable release tags must look like vX.Y.Z; got v0.1.0-rc1." RELEASE_TAG=v0.1.0-rc1
expect_rejected "an unknown mode" \
  "RELEASE_MODE must be dry-run or publish; got publish-now." RELEASE_MODE=publish-now
expect_rejected "no registry token" \
  "CARGO_REGISTRY_TOKEN or CRATES_IO_TOKEN is required for publication." \
  CRATES_IO_TOKEN= CARGO_REGISTRY_TOKEN=
expect_rejected "no GitHub token" "GH_TOKEN or GITHUB_TOKEN is required for publication." \
  GH_TOKEN= GITHUB_TOKEN=
expect_rejected "a missing repository" "GITHUB_REPOSITORY is required for publication." \
  GITHUB_REPOSITORY=
expect_rejected "no Python" "python3 is required to order workspace packages." \
  PATH="$(tools_without no-python)"
expect_rejected "no GitHub CLI" "gh is required to publish the GitHub release." \
  PATH="$(tools_without no-gh python3)"
expect_rejected "no curl" "curl is required to verify indexed crate identity." \
  PATH="$(tools_without no-curl python3 gh)"
expect_rejected "no jq" "jq is required to verify indexed crate identity." \
  PATH="$(tools_without no-jq python3 gh curl)"

mv "$artifact_dir/SHA256SUMS" "$fixture_dir/SHA256SUMS"
expect_rejected "a bundle without checksums" "Release artifact checksums are required."
mv "$fixture_dir/SHA256SUMS" "$artifact_dir/SHA256SUMS"

printf '%s\n' tampered >>"$artifact_dir/release-notes.md"
expect_rejected "modified artifacts" ""
if grep -Ex 'verify-bundle|(dry-run|publish) .*' "$publish_log" >/dev/null; then
  echo "Stable publisher went on past a broken checksum index." >&2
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
if grep -E '^(dry-run|publish) ' "$publish_log" >/dev/null; then
  echo "Stable publisher published crates from a bundle the verifier refused." >&2
  exit 1
fi

expect_rejected "an existing immutable release" \
  "GitHub release v0.1.0 already exists and will not be updated." VIEW_STATUS=0
if grep -E '^(dry-run|publish) ' "$publish_log" >/dev/null; then
  echo "Stable publisher published crates for a release that already exists." >&2
  exit 1
fi

expect_rejected "a workspace with nothing to publish" \
  "No publishable workspace packages found." FIXTURE_UNPUBLISHABLE=1
expect_rejected "a package step that writes no crate" \
  "Expected packaged crate at target/package/gitserious-app-0.1.0.crate." FIXTURE_NO_CRATE=1
expect_rejected "an indexed crate with different contents" \
  "Indexed gitserious-app 0.1.0 does not match the local package archive." \
  REGISTRY_CHECKSUM=ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff
expect_rejected "a crate that never reaches the index" \
  "gitserious-app 0.1.0 did not appear in the crates.io index in time." FIXTURE_NEVER_INDEXED=1
[[ "$(grep -c '^sleep 10$' "$publish_log")" == 30 ]] || {
  echo "Stable publisher did not wait 30 times 10 seconds for the index." >&2
  exit 1
}
if grep -Fx 'publish gitserious' "$publish_log" >/dev/null; then
  echo "Stable publisher published a dependent before its dependency was indexed." >&2
  exit 1
fi

echo "Stable publication fixtures passed."
