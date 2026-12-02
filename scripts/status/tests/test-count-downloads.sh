#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
counter="$script_dir/count-downloads.py"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

releases="$fixture_dir/releases.json"
crate="$fixture_dir/crate.json"
output="$fixture_dir/output"

write_crate() {
  printf '{"crate":{"name":"%s","downloads":%s},"versions":[]}\n' "$1" "$2" >"$crate"
}

# One release holding one asset, so each name's effect on the total is isolated.
write_single_asset() {
  printf '[[{"tag_name":"v0","assets":[{"name":"%s","download_count":%s}]}]]\n' \
    "$1" "$2" >"$releases"
}

run_counter() {
  env -i PATH="$PATH" python3 "$counter" "$@" >"$output" 2>"$fixture_dir/error"
}

expect_message() {
  local name="$1" expected="$2" actual
  if ! run_counter "$releases" "$crate"; then
    cat "$fixture_dir/error" >&2
    echo "Expected counter to pass: ${name}" >&2
    exit 1
  fi
  actual="$(cat "$output")"
  local badge
  badge="{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"${expected}\""
  badge+=',"labelColor":"b13b89","color":"ffffff"}'
  if [[ "$actual" != "$badge" ]]; then
    echo "Counter case ${name}: expected ${badge}, got ${actual}" >&2
    exit 1
  fi
}

expect_fail() {
  local name="$1"
  shift
  if run_counter "$@"; then
    echo "Expected counter to fail: ${name}" >&2
    exit 1
  fi
  if [[ -s "$output" ]]; then
    echo "Counter printed a badge while failing: ${name}" >&2
    exit 1
  fi
}

write_crate gitserious 0
for asset in \
  gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz \
  gitserious-0.2.0-x86_64-apple-darwin.tar.gz \
  gitserious-0.2.0-aarch64-apple-darwin.tar.gz \
  gitserious-0.2.0-x86_64-pc-windows-msvc.zip \
  gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz \
  gitserious-0.1.0-rc12-x86_64-pc-windows-msvc.zip \
  gitserious-10.20.30-aarch64-unknown-linux-musl.tar.gz; do
  write_single_asset "$asset" 7
  expect_message "binary archive ${asset}" 7
done

for asset in \
  gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256 \
  gitserious-0.2.0-x86_64-pc-windows-msvc.zip.sha256 \
  gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz.sha256 \
  SHA256SUMS \
  install.sh \
  release-manifest.json \
  release-notes.md \
  CHANGELOG.md \
  package-files.txt \
  gitserious-0.2.0-source.tar.gz \
  gitserious-0.1.0-rc1-source.tar.gz \
  gitserious-v0.2.0-tar.gz \
  gitserious-0.2.0-x86_64-apple-darwin.tar.gz.bak \
  other-0.2.0-x86_64-apple-darwin.tar.gz; do
  write_single_asset "$asset" 7
  expect_message "excluded asset ${asset}" 0
done

# Two pages as `gh api --paginate --slurp` returns them; every excluded asset
# carries 1000 downloads, so counting any of them lifts the total past 999.
cat >"$releases" <<'JSON'
[
  [
    {
      "tag_name": "v0.2.0",
      "assets": [
        {"name": "gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz", "download_count": 10},
        {"name": "gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256", "download_count": 1000},
        {"name": "gitserious-0.2.0-x86_64-apple-darwin.tar.gz", "download_count": 20},
        {"name": "gitserious-0.2.0-x86_64-apple-darwin.tar.gz.sha256", "download_count": 1000},
        {"name": "gitserious-0.2.0-aarch64-apple-darwin.tar.gz", "download_count": 30},
        {"name": "gitserious-0.2.0-aarch64-apple-darwin.tar.gz.sha256", "download_count": 1000},
        {"name": "gitserious-0.2.0-x86_64-pc-windows-msvc.zip", "download_count": 40},
        {"name": "gitserious-0.2.0-x86_64-pc-windows-msvc.zip.sha256", "download_count": 1000},
        {"name": "SHA256SUMS", "download_count": 1000},
        {"name": "install.sh", "download_count": 1000},
        {"name": "release-manifest.json", "download_count": 1000},
        {"name": "release-notes.md", "download_count": 1000},
        {"name": "CHANGELOG.md", "download_count": 1000},
        {"name": "package-files.txt", "download_count": 1000},
        {"name": "gitserious-0.2.0-source.tar.gz", "download_count": 1000}
      ]
    }
  ],
  [
    {
      "tag_name": "v0.1.0-rc1",
      "assets": [
        {"name": "gitserious-0.1.0-rc1-x86_64-unknown-linux-gnu.tar.gz", "download_count": 1},
        {"name": "gitserious-0.1.0-rc1-x86_64-apple-darwin.tar.gz", "download_count": 2},
        {"name": "gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz", "download_count": 3},
        {"name": "gitserious-0.1.0-rc1-x86_64-pc-windows-msvc.zip", "download_count": 4},
        {"name": "gitserious-0.1.0-rc1-source.tar.gz", "download_count": 1000}
      ]
    },
    {"tag_name": "v0.0.9", "assets": []}
  ]
]
JSON
write_crate gitserious 200
expect_message "archives across pages and releases plus the crate" 310

printf '[]\n' >"$releases"
write_crate gitserious 5
expect_message "no release pages" 5
printf '[[]]\n' >"$releases"
expect_message "no releases" 5

for case in \
  0:0 999:999 1000:1k 1049:1k 1050:1.1k 1234:1.2k 9949:9.9k 9950:10k \
  12345:12k 999499:999k 999500:1M 3400000:3.4M 1000000000:1G; do
  write_crate gitserious "${case%%:*}"
  expect_message "format ${case%%:*}" "${case#*:}"
done

write_crate gitserious 5
printf '[[]]\n' >"$releases"
expect_fail "no arguments"
expect_fail "missing releases file" "$fixture_dir/absent.json" "$crate"
expect_fail "missing crate file" "$releases" "$fixture_dir/absent.json"
expect_fail "extra argument" "$releases" "$crate" "$crate"

for body in \
  '' \
  '[[{"tag_name":"v0","assets":[' \
  '{"message":"Bad credentials","status":"401"}' \
  '[{"tag_name":"v0","assets":[]}]' \
  '[["v0"]]' \
  '[[{"tag_name":"v0"}]]' \
  '[[{"tag_name":"v0","assets":{}}]]' \
  '[[{"tag_name":"v0","assets":["x"]}]]' \
  '[[{"tag_name":"v0","assets":[{"download_count":1}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh"}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh","download_count":null}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh","download_count":"3"}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh","download_count":-1}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh","download_count":1.5}]}]]' \
  '[[{"tag_name":"v0","assets":[{"name":"install.sh","download_count":true}]}]]'; do
  printf '%s\n' "$body" >"$releases"
  expect_fail "malformed releases ${body:-<empty>}" "$releases" "$crate"
done

printf '[[]]\n' >"$releases"
for body in \
  '' \
  '{"errors":[{"detail":"Not Found"}]}' \
  '{"crate":{"name":"gitserious-core","downloads":5}}' \
  '{"crate":{"name":"gitserious"}}' \
  '{"crate":{"name":"gitserious","downloads":"5"}}' \
  '{"crate":{"name":"gitserious","downloads":-5}}' \
  '[{"crate":{"name":"gitserious","downloads":5}}]'; do
  printf '%s\n' "$body" >"$crate"
  expect_fail "malformed crate ${body:-<empty>}" "$releases" "$crate"
done

echo "Download counter fixtures passed."
