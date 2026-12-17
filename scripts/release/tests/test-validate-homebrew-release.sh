#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
validator="$script_dir/validate-homebrew-release.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

manifest="$fixture_dir/release-manifest.json"
metadata="$fixture_dir/release-metadata.json"
tag_commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa

write_valid_fixture() {
  python3 - "$manifest" "$metadata" "$tag_commit" <<'PY'
import json
import pathlib
import sys


manifest_path = pathlib.Path(sys.argv[1])
metadata_path = pathlib.Path(sys.argv[2])
tag_commit = sys.argv[3]
manifest_path.write_text(
    json.dumps(
        {
            "release_tag": "v0.1.0",
            "release_mode": "publish",
            "source_commit": tag_commit,
            "workspace_version": "0.1.0",
        }
    ),
    encoding="utf-8",
)
metadata_path.write_text(
    json.dumps(
        {
            "tagName": "v0.1.0",
            "isDraft": False,
            "isPrerelease": False,
            "url": "https://github.com/markyjordan/gitserious/releases/tag/v0.1.0",
        }
    ),
    encoding="utf-8",
)
PY
}

# Refuses `reason` with a stderr line starting with `message`, given these settings.
expect_rejected() {
  local reason="$1" message="$2"
  shift 2
  if env RELEASE_TAG=v0.1.0 SOURCE_REPOSITORY=markyjordan/gitserious \
    MANIFEST_FILE="$manifest" RELEASE_METADATA_FILE="$metadata" TAG_COMMIT="$tag_commit" \
    "$@" bash "$validator" >/dev/null 2>"$fixture_dir/error"; then
    echo "Stable release validator accepted ${reason}." >&2
    exit 1
  fi
  local line
  while IFS= read -r line; do
    [[ "$line" != "$message"* ]] || return 0
  done <"$fixture_dir/error"
  echo "Stable release validator refused ${reason} without saying: ${message}" >&2
  cat "$fixture_dir/error" >&2
  exit 1
}

mutate_json() {
  local path="$1"
  local key="$2"
  local value="$3"
  python3 - "$path" "$key" "$value" <<'PY'
import json
import pathlib
import sys


path = pathlib.Path(sys.argv[1])
key = sys.argv[2]
raw_value = sys.argv[3]
if raw_value == "true":
    value = True
elif raw_value == "false":
    value = False
else:
    value = raw_value
data = json.loads(path.read_text(encoding="utf-8"))
data[key] = value
path.write_text(json.dumps(data), encoding="utf-8")
PY
}

write_valid_fixture
RELEASE_TAG=v0.1.0 SOURCE_REPOSITORY=markyjordan/gitserious MANIFEST_FILE="$manifest" \
  RELEASE_METADATA_FILE="$metadata" TAG_COMMIT="$tag_commit" \
  bash "$validator" >"$fixture_dir/out"
grep -Fx "Validated stable GitHub Release v0.1.0 at ${tag_commit}." "$fixture_dir/out" >/dev/null || {
  echo "Stable release validator did not report what it validated." >&2
  exit 1
}

sha256_commit="$(printf 'c%.0s' {1..64})"
mutate_json "$manifest" source_commit "$sha256_commit"
RELEASE_TAG=v0.1.0 SOURCE_REPOSITORY=markyjordan/gitserious MANIFEST_FILE="$manifest" \
  RELEASE_METADATA_FILE="$metadata" TAG_COMMIT="$sha256_commit" \
  bash "$validator" >/dev/null || {
  echo "Stable release validator refused a SHA-256 repository's commit." >&2
  exit 1
}

write_valid_fixture
expect_rejected "a release candidate tag" \
  "Homebrew requires a stable vX.Y.Z release; got v0.1.0-rc1." RELEASE_TAG=v0.1.0-rc1
expect_rejected "a repository without an owner" \
  "SOURCE_REPOSITORY must look like owner/name; got gitserious." SOURCE_REPOSITORY=gitserious
expect_rejected "a repository URL" \
  "SOURCE_REPOSITORY must look like owner/name; got https://github.com/markyjordan/gitserious." \
  SOURCE_REPOSITORY=https://github.com/markyjordan/gitserious
expect_rejected "a missing manifest" \
  "Release manifest not found: ${fixture_dir}/missing.json." MANIFEST_FILE="$fixture_dir/missing.json"
expect_rejected "missing release metadata" \
  "GitHub Release metadata not found: ${fixture_dir}/missing.json." \
  RELEASE_METADATA_FILE="$fixture_dir/missing.json"
expect_rejected "an abbreviated tag commit" \
  "TAG_COMMIT is not a full commit object ID." TAG_COMMIT=aaaaaaa
expect_rejected "an uppercase tag commit" \
  "TAG_COMMIT is not a full commit object ID." TAG_COMMIT="$(printf 'A%.0s' {1..40})"

mkdir -p "$fixture_dir/no-python"
ln -s "$(command -v bash)" "$fixture_dir/no-python/bash"
expect_rejected "no Python" \
  "Python is required to validate the stable GitHub Release." PATH="$fixture_dir/no-python"

printf '%s\n' '{"release_tag":' >"$manifest"
expect_rejected "a manifest that is not JSON" "invalid release identity input: "
write_valid_fixture
printf '%s\n' 'not json' >"$metadata"
expect_rejected "metadata that is not JSON" "invalid release identity input: "

write_valid_fixture
mutate_json "$manifest" release_tag v0.1.1
expect_rejected "a manifest for another tag" \
  "release manifest tag does not match the requested Homebrew handoff"

write_valid_fixture
mutate_json "$manifest" workspace_version 0.1.1
expect_rejected "a workspace version unlike the tag" \
  "release manifest workspace version does not match its stable tag"

write_valid_fixture
mutate_json "$manifest" source_commit aaaaaaa
expect_rejected "an abbreviated manifest commit" "release manifest source commit is invalid"

write_valid_fixture
mutate_json "$metadata" isDraft true
expect_rejected "a draft GitHub Release" "Homebrew cannot consume a draft GitHub Release"

write_valid_fixture
python3 -c 'import json, sys; d = json.load(open(sys.argv[1])); d.pop("isDraft"); json.dump(d, open(sys.argv[1], "w"))' "$metadata"
expect_rejected "metadata that does not say it is not a draft" \
  "Homebrew cannot consume a draft GitHub Release"

write_valid_fixture
mutate_json "$metadata" isPrerelease true
expect_rejected "a GitHub prerelease" "Homebrew cannot consume a GitHub prerelease"

write_valid_fixture
mutate_json "$metadata" tagName v0.1.1
expect_rejected "a different GitHub Release tag" \
  "GitHub Release tag does not match the requested Homebrew handoff"

write_valid_fixture
mutate_json "$manifest" release_mode dry-run
expect_rejected "a dry-run release manifest" "Homebrew requires a bundle assembled in publish mode"

write_valid_fixture
mutate_json "$manifest" source_commit bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
expect_rejected "a tag and manifest commit mismatch" \
  "stable tag commit does not match the release manifest source commit"

write_valid_fixture
mutate_json "$metadata" url https://github.com/other/project/releases/tag/v0.1.0
expect_rejected "a release URL from another repository" \
  "GitHub Release URL does not match the source repository and tag"

echo "Stable Homebrew release identity fixtures passed."
