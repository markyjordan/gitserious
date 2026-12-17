#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
writer="$script_dir/write-release-summary.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
artifact_dir="$fixture_dir/artifacts"
summary_file="$fixture_dir/summary.md"
mkdir -p "$fake_bin" "$artifact_dir"

# shellcheck source=scripts/release/tests/toolchain-fixture.sh
source "$script_dir/tests/toolchain-fixture.sh"

cat >"$fake_bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == --version ]]; then
  printf 'cargo %s\n' "$FIXTURE_RUST_PIN"
  exit 0
fi
[[ "${1:-}" == metadata ]] || exit 2
if [[ -n "${FIXTURE_UNPUBLISHABLE:-}" ]]; then
  printf '%s\n' '{"workspace_members":["x 0.1.0"],"packages":[{"id":"x 0.1.0","name":"xtask","version":"0.1.0","source":null,"publish":[]}],"resolve":{"nodes":[{"id":"x 0.1.0","dependencies":[],"deps":[]}]}}'
  exit 0
fi
cat <<'JSON'
{"workspace_members":["app 0.1.0","cli 0.1.0"],"packages":[{"id":"app 0.1.0","name":"gitserious-app","version":"0.1.0","source":null,"publish":null},{"id":"cli 0.1.0","name":"gitserious","version":"0.1.0","source":null,"publish":null}],"resolve":{"nodes":[{"id":"app 0.1.0","dependencies":[],"deps":[]},{"id":"cli 0.1.0","dependencies":["app 0.1.0"],"deps":[{"pkg":"app 0.1.0"}]}]}}
JSON
EOF
chmod +x "$fake_bin/cargo"

cat >"$artifact_dir/release-manifest.json" <<'JSON'
{
  "release_tag": "v0.1.0",
  "release_mode": "publish",
  "source_commit": "0123456789abcdef0123456789abcdef01234567",
  "workspace_version": "0.1.0",
  "rust_toolchain": "1.96.0",
  "targets": [
    {"target": "x86_64-unknown-linux-gnu"},
    {"target": "x86_64-unknown-linux-musl"},
    {"target": "aarch64-unknown-linux-musl"},
    {"target": "x86_64-apple-darwin"},
    {"target": "aarch64-apple-darwin"},
    {"target": "x86_64-pc-windows-msvc"}
  ]
}
JSON
(
  cd "$artifact_dir"
  shasum -a 256 release-manifest.json >SHA256SUMS
)

env CARGO="$fake_bin/cargo" ARTIFACT_DIR="$artifact_dir" \
  GITHUB_STEP_SUMMARY="$summary_file" RELEASE_SOURCE_REF=refs/tags/v0.1.0 \
  bash "$writer" >/dev/null

# Literal backticks are part of the rendered Markdown contract.
# shellcheck disable=SC2016
for expected in \
  '# Release authorization state' \
  '| Classification | stable release |' \
  '| Requested ref | `refs/tags/v0.1.0` |' \
  '| Release branch | `release/0.1` |' \
  '| Release-branch head | `0123456789abcdef0123456789abcdef01234567` |' \
  '| Tag commit | `0123456789abcdef0123456789abcdef01234567` |' \
  '`aarch64-unknown-linux-musl`' \
  '`x86_64-pc-windows-msvc`' \
  '1. `gitserious-app` `0.1.0`' \
  '2. `gitserious` `0.1.0`'; do
  grep -F "$expected" "$summary_file" >/dev/null || {
    echo "Release summary omitted: ${expected}" >&2
    exit 1
  }
done

# Writes the manifest for `tag` and `mode`, and its checksum index.
write_manifest() {
  python3 - "$artifact_dir/release-manifest.json" "$1" "$2" <<'PY'
import json
import pathlib
import sys

path, tag, mode = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
manifest = json.loads(path.read_text(encoding="utf-8"))
manifest["release_tag"] = tag
manifest["release_mode"] = mode
path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
PY
  (
    cd "$artifact_dir"
    shasum -a 256 release-manifest.json >SHA256SUMS
  )
}

# Writes a fresh summary for `ref` and compares it with the expected one on stdin.
expect_summary() {
  local name="$1" ref="$2" digest
  digest="$(shasum -a 256 "$artifact_dir/release-manifest.json" | awk '{print $1}')"
  sed "s/@DIGEST@/${digest}/" >"$fixture_dir/expected.md"
  printf '%s\n' 'Earlier step output.' >"$summary_file"
  env CARGO="$fake_bin/cargo" ARTIFACT_DIR="$artifact_dir" \
    GITHUB_STEP_SUMMARY="$summary_file" RELEASE_SOURCE_REF="$ref" \
    bash "$writer" >"$fixture_dir/out"
  diff -u "$fixture_dir/expected.md" "$summary_file" >&2 || {
    echo "Release summary for ${name} differs from the expected one." >&2
    exit 1
  }
  grep -Fx "Wrote release authorization state to ${summary_file}." "$fixture_dir/out" >/dev/null || {
    echo "Release summary did not report where it wrote." >&2
    exit 1
  }
}

write_manifest v0.1.0 publish
expect_summary "a stable release" refs/tags/v0.1.0 <<'MD'
Earlier step output.
# Release authorization state

| Field | Value |
| --- | --- |
| Tag | `v0.1.0` |
| Mode | `publish` |
| Classification | stable release |
| Requested ref | `refs/tags/v0.1.0` |
| Release branch | `release/0.1` |
| Release-branch head | `0123456789abcdef0123456789abcdef01234567` |
| Tag commit | `0123456789abcdef0123456789abcdef01234567` |
| Workspace version | `0.1.0` |
| Rust toolchain | `1.96.0` |
| `release-manifest.json` SHA256 | `@DIGEST@` |

## Required native targets

- `x86_64-unknown-linux-gnu`
- `x86_64-unknown-linux-musl`
- `aarch64-unknown-linux-musl`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`
- `x86_64-pc-windows-msvc`

## Stable crate publication order

1. `gitserious-app` `0.1.0`
2. `gitserious` `0.1.0`

> The checksum index was verified before this summary was written. Protected publication jobs consume this exact run's assembled bundle.
MD

write_manifest v0.1.0-rc2 publish
expect_summary "a release candidate" refs/tags/v0.1.0-rc2 <<'MD'
Earlier step output.
# Release authorization state

| Field | Value |
| --- | --- |
| Tag | `v0.1.0-rc2` |
| Mode | `publish` |
| Classification | release candidate |
| Requested ref | `refs/tags/v0.1.0-rc2` |
| Release branch | `release/0.1` |
| Release-branch head | `0123456789abcdef0123456789abcdef01234567` |
| Tag commit | `0123456789abcdef0123456789abcdef01234567` |
| Workspace version | `0.1.0` |
| Rust toolchain | `1.96.0` |
| `release-manifest.json` SHA256 | `@DIGEST@` |

## Required native targets

- `x86_64-unknown-linux-gnu`
- `x86_64-unknown-linux-musl`
- `aarch64-unknown-linux-musl`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`
- `x86_64-pc-windows-msvc`

## Stable crate publication order

1. `gitserious-app` `0.1.0`
2. `gitserious` `0.1.0`

> The checksum index was verified before this summary was written. Protected publication jobs consume this exact run's assembled bundle.
MD

write_manifest dry-run dry-run
expect_summary "a dry run" refs/heads/dev <<'MD'
Earlier step output.
# Release authorization state

| Field | Value |
| --- | --- |
| Tag | `dry-run` |
| Mode | `dry-run` |
| Classification | dry run |
| Requested ref | `refs/heads/dev` |
| Release branch | `dev` |
| Release-branch head | `0123456789abcdef0123456789abcdef01234567` |
| Tag commit | `not applicable` |
| Workspace version | `0.1.0` |
| Rust toolchain | `1.96.0` |
| `release-manifest.json` SHA256 | `@DIGEST@` |

## Required native targets

- `x86_64-unknown-linux-gnu`
- `x86_64-unknown-linux-musl`
- `aarch64-unknown-linux-musl`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`
- `x86_64-pc-windows-msvc`

## Stable crate publication order

1. `gitserious-app` `0.1.0`
2. `gitserious` `0.1.0`

> The checksum index was verified before this summary was written. Protected publication jobs consume this exact run's assembled bundle.
MD

expect_rejected() {
  local name="$1" message="$2"
  shift 2
  if env CARGO="$fake_bin/cargo" ARTIFACT_DIR="$artifact_dir" \
    GITHUB_STEP_SUMMARY="$summary_file" RELEASE_SOURCE_REF=refs/tags/v0.1.0 \
    "$@" bash "$writer" >/dev/null 2>"$fixture_dir/error"; then
    echo "Release summary accepted ${name}." >&2
    exit 1
  fi
  grep -Fx -- "$message" "$fixture_dir/error" >/dev/null || {
    echo "Release summary refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  }
}

write_manifest v0.1.0 publish
for required in SHA256SUMS release-manifest.json; do
  mv "$artifact_dir/$required" "$fixture_dir/$required"
  expect_rejected "a bundle without ${required}" \
    "${artifact_dir}/${required} is required for the release summary."
  mv "$fixture_dir/$required" "$artifact_dir/$required"
done

mkdir -p "$fixture_dir/no-python"
ln -s "$(command -v bash)" "$fixture_dir/no-python/bash"
ln -s "$(command -v dirname)" "$fixture_dir/no-python/dirname"
expect_rejected "no Python" "python3 is required to render the release summary." \
  PATH="$fixture_dir/no-python"

expect_rejected "a workspace with nothing to publish" \
  "No publishable workspace packages found for the release summary." FIXTURE_UNPUBLISHABLE=1

write_manifest v0.1 publish
expect_rejected "an unsupported tag" "unsupported release tag in manifest: v0.1"
write_manifest v0.1.0-rc0 publish
expect_rejected "a zeroth release candidate" "unsupported release tag in manifest: v0.1.0-rc0"

write_manifest v0.1.0 publish
printf '%s\n' corrupt >>"$artifact_dir/release-manifest.json"
printf '%s\n' 'Earlier step output.' >"$summary_file"
if env CARGO="$fake_bin/cargo" ARTIFACT_DIR="$artifact_dir" \
  GITHUB_STEP_SUMMARY="$summary_file" RELEASE_SOURCE_REF=refs/tags/v0.1.0 \
  bash "$writer" >/dev/null 2>&1; then
  echo "Release summary accepted a corrupted checksum index." >&2
  exit 1
fi
[[ "$(cat "$summary_file")" == 'Earlier step output.' ]] || {
  echo "Release summary wrote a summary for a corrupted checksum index." >&2
  exit 1
}

echo "Release authorization summary fixtures passed."
