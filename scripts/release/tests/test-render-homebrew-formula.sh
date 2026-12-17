#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
renderer="$script_dir/render-homebrew-formula.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

manifest="$fixture_dir/release-manifest.json"
formula="$fixture_dir/gitserious.rb"
cat >"$manifest" <<'JSON'
{
  "release_tag": "v0.1.0",
  "workspace_version": "0.1.0",
  "targets": [
    {"target":"x86_64-unknown-linux-gnu","filename":"gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz","sha256":"1111111111111111111111111111111111111111111111111111111111111111"},
    {"target":"x86_64-unknown-linux-musl","filename":"gitserious-0.1.0-x86_64-unknown-linux-musl.tar.gz","sha256":"5555555555555555555555555555555555555555555555555555555555555555"},
    {"target":"aarch64-unknown-linux-musl","filename":"gitserious-0.1.0-aarch64-unknown-linux-musl.tar.gz","sha256":"6666666666666666666666666666666666666666666666666666666666666666"},
    {"target":"x86_64-apple-darwin","filename":"gitserious-0.1.0-x86_64-apple-darwin.tar.gz","sha256":"2222222222222222222222222222222222222222222222222222222222222222"},
    {"target":"aarch64-apple-darwin","filename":"gitserious-0.1.0-aarch64-apple-darwin.tar.gz","sha256":"3333333333333333333333333333333333333333333333333333333333333333"},
    {"target":"x86_64-pc-windows-msvc","filename":"gitserious-0.1.0-x86_64-pc-windows-msvc.zip","sha256":"4444444444444444444444444444444444444444444444444444444444444444"}
  ]
}
JSON

bash "$renderer" "$manifest" "$formula" >/dev/null
grep -F 'version "0.1.0"' "$formula" >/dev/null
grep -F 'license any_of: ["MIT", "Apache-2.0"]' "$formula" >/dev/null
grep -F 'releases/download/v0.1.0/gitserious-0.1.0-aarch64-apple-darwin.tar.gz' "$formula" >/dev/null
grep -F 'releases/download/v0.1.0/gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz' "$formula" >/dev/null
grep -F 'depends_on arch: :arm64' "$formula" >/dev/null
grep -F 'system bin/"gitserious"' "$formula" >/dev/null
grep -F 'man1.install Dir["man/man1/*.1"]' "$formula" >/dev/null
grep -F 'bash_completion.install "completions/gitserious.bash" => "gitserious"' "$formula" >/dev/null
grep -F 'zsh_completion.install "completions/_gitserious"' "$formula" >/dev/null
grep -F 'fish_completion.install "completions/gitserious.fish"' "$formula" >/dev/null
if grep -F 'windows' "$formula" >/dev/null; then
  echo "Rendered Homebrew formula exposed the Windows-only asset." >&2
  exit 1
fi
if grep -F 'x86_64-apple-darwin' "$formula" >/dev/null; then
  echo "Rendered Homebrew formula exposed the Intel macOS asset." >&2
  exit 1
fi
if grep -F 'linux-musl' "$formula" >/dev/null; then
  echo "Rendered Homebrew formula exposed a musl Linux asset." >&2
  exit 1
fi

cat >"$fixture_dir/expected.rb" <<'RUBY'
class Gitserious < Formula
  desc "Semantic Git policy CLI for humans and agents"
  homepage "https://github.com/markyjordan/gitserious"
  version "0.1.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    depends_on arch: :arm64

    on_arm do
      url "https://github.com/markyjordan/gitserious/releases/download/v0.1.0/gitserious-0.1.0-aarch64-apple-darwin.tar.gz"
      sha256 "3333333333333333333333333333333333333333333333333333333333333333"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/markyjordan/gitserious/releases/download/v0.1.0/gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "1111111111111111111111111111111111111111111111111111111111111111"
    end
  end

  def install
    bin.install "gitserious"
    man1.install Dir["man/man1/*.1"]
    bash_completion.install "completions/gitserious.bash" => "gitserious"
    zsh_completion.install "completions/_gitserious"
    fish_completion.install "completions/gitserious.fish"
  end

  test do
    system bin/"gitserious"
  end
end
RUBY
diff -u "$fixture_dir/expected.rb" "$formula" >&2 || {
  echo "Rendered Homebrew formula differs from the expected formula." >&2
  exit 1
}

nested="$fixture_dir/nested/Formula/gitserious.rb"
FORMULA_OUTPUT="$nested" MANIFEST_FILE="$manifest" bash "$renderer" >"$fixture_dir/out"
cmp -s "$formula" "$nested" || {
  echo "Formula renderer ignored MANIFEST_FILE and FORMULA_OUTPUT." >&2
  exit 1
}
grep -Fx "Rendered ${nested} from ${manifest}." "$fixture_dir/out" >/dev/null || {
  echo "Formula renderer did not report what it rendered." >&2
  exit 1
}

cp "$manifest" "$fixture_dir/valid.json"

# Applies a Python statement to the manifest, as `manifest`, starting from the valid one.
edit_manifest() {
  python3 - "$fixture_dir/valid.json" "$manifest" "$1" <<'PY'
import json
import pathlib
import sys

manifest = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
exec(sys.argv[3])
pathlib.Path(sys.argv[2]).write_text(json.dumps(manifest), encoding="utf-8")
PY
}

expect_rejected() {
  local name="$1" message="$2"
  shift 2
  if env "$@" bash "$renderer" >/dev/null 2>"$fixture_dir/error"; then
    echo "Formula renderer accepted ${name}." >&2
    exit 1
  fi
  grep -Fx -- "$message" "$fixture_dir/error" >/dev/null || {
    echo "Formula renderer refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  }
}

# Refuses `edit` applied to the manifest with `message`.
expect_bad_manifest() {
  edit_manifest "$2"
  expect_rejected "$1" "$3" MANIFEST_FILE="$manifest" FORMULA_OUTPUT="$formula"
}

expect_rejected "no manifest" "A release manifest path is required." \
  FORMULA_OUTPUT="$formula"
expect_rejected "a manifest that does not exist" "A release manifest path is required." \
  MANIFEST_FILE="$fixture_dir/missing.json" FORMULA_OUTPUT="$formula"
expect_rejected "no output path" "A formula output path is required." \
  MANIFEST_FILE="$manifest"

mkdir -p "$fixture_dir/no-python"
ln -s "$(command -v dirname)" "$fixture_dir/no-python/dirname"
ln -s "$(command -v bash)" "$fixture_dir/no-python/bash"
expect_rejected "no Python" "Python is required to render the Homebrew formula." \
  PATH="$fixture_dir/no-python" MANIFEST_FILE="$manifest" FORMULA_OUTPUT="$formula"

expect_bad_manifest "a prerelease manifest" 'manifest["release_tag"] = "v0.1.0-rc1"' \
  "Homebrew formulas require a stable vX.Y.Z manifest; got 'v0.1.0-rc1'"
expect_bad_manifest "a manifest without a tag" 'del manifest["release_tag"]' \
  "Homebrew formulas require a stable vX.Y.Z manifest; got ''"
expect_bad_manifest "a workspace version unlike the tag" \
  'manifest["workspace_version"] = "0.1.1"' \
  "manifest workspace version does not match its stable tag"
expect_bad_manifest "a target listed twice" \
  'manifest["targets"].append(dict(manifest["targets"][0]))' \
  "duplicate target in manifest: x86_64-unknown-linux-gnu"
expect_bad_manifest "an unknown target" \
  'manifest["targets"][2]["target"] = "riscv64gc-unknown-linux-gnu"' \
  "unexpected target in manifest: riscv64gc-unknown-linux-gnu"
expect_bad_manifest "a target with another version's filename" \
  'manifest["targets"][4]["filename"] = "gitserious-0.0.9-aarch64-apple-darwin.tar.gz"' \
  "unexpected filename for aarch64-apple-darwin"
expect_bad_manifest "a Windows target archived as a tarball" \
  'manifest["targets"][5]["filename"] = "gitserious-0.1.0-x86_64-pc-windows-msvc.tar.gz"' \
  "unexpected filename for x86_64-pc-windows-msvc"
expect_bad_manifest "an uppercase digest" \
  'manifest["targets"][0]["sha256"] = "A" * 64' \
  "invalid SHA256 for x86_64-unknown-linux-gnu"
expect_bad_manifest "a short digest" \
  'manifest["targets"][3]["sha256"] = "2" * 63' \
  "invalid SHA256 for x86_64-apple-darwin"
expect_bad_manifest "a manifest missing two targets" \
  'manifest["targets"] = manifest["targets"][:4]' \
  "manifest is missing required targets: ['aarch64-apple-darwin', 'x86_64-pc-windows-msvc']"
expect_bad_manifest "a manifest without targets" 'del manifest["targets"]' \
  "manifest is missing required targets: ['aarch64-apple-darwin', 'aarch64-unknown-linux-musl', 'x86_64-apple-darwin', 'x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu', 'x86_64-unknown-linux-musl']"

echo "Homebrew formula rendering fixtures passed."
