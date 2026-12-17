#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
updater="$script_dir/update-homebrew-tap.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
tap_repo="$fixture_dir/tap"
tap_origin="$fixture_dir/tap-origin.git"
assets="$fixture_dir/assets"
manifest="$assets/release-manifest.json"
gh_log="$fixture_dir/gh.log"
mkdir -p "$fake_bin" "$tap_repo" "$assets"
: >"$gh_log"

cat >"$fake_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'gh %s\n' "$*" >>"${GH_LOG:?GH_LOG is required}"
previous=""
for argument in "$@"; do
  [[ "$previous" != --body-file ]] || cp "$argument" "$GH_LOG.body"
  previous="$argument"
done
if [[ "${1:-}" == pr && "${2:-}" == list ]]; then
  printf '%s\n' "${PR_NUMBER:-}"
fi
EOF
chmod +x "$fake_bin/gh"

# Literal backticks are part of the README row.
# shellcheck disable=SC2016
registry_row='| `gitserious` | Semantic Git policy CLI for humans and agents | source | Candidate only | install |'

# Makes a fresh tap checkout and remote whose main holds a README with `row`.
reset_tap() {
  rm -rf "$tap_repo" "$tap_origin"
  mkdir -p "$tap_repo"
  printf '%s\n' '# Homebrew Tap' '' '## Tap Registry Table' '' \
    '| Formula | Description | Source | Status | Install |' \
    '| --- | --- | --- | --- | --- |' "$1" >"$tap_repo/README.md"
  git -C "$tap_repo" init -q -b main
  git -C "$tap_repo" config user.name Fixture
  git -C "$tap_repo" config user.email fixture@example.invalid
  git -C "$tap_repo" add README.md
  git -C "$tap_repo" commit -qm "tap main"
  git -C "$fixture_dir" init -q --bare "$tap_origin"
  git -C "$tap_repo" remote add origin "$tap_origin"
  git -C "$tap_repo" push -q -u origin main
}
reset_tap "$registry_row"

targets=(
  x86_64-unknown-linux-gnu.tar.gz
  x86_64-unknown-linux-musl.tar.gz
  aarch64-unknown-linux-musl.tar.gz
  x86_64-apple-darwin.tar.gz
  aarch64-apple-darwin.tar.gz
  x86_64-pc-windows-msvc.zip
)
for target in "${targets[@]}"; do
  printf '%s\n' "$target" >"$assets/gitserious-0.1.0-${target}"
done

python3 - "$assets" "$manifest" <<'PY'
import hashlib
import json
import pathlib
import sys

assets = pathlib.Path(sys.argv[1])
manifest = {
    "release_tag": "v0.1.0",
    "workspace_version": "0.1.0",
    "source_commit": "a" * 40,
    "targets": [],
}
for path in sorted(assets.glob("gitserious-*")):
    target, extension = path.name.removeprefix("gitserious-0.1.0-").rsplit(".", 1)
    if path.name.endswith(".tar.gz"):
        target = path.name.removeprefix("gitserious-0.1.0-").removesuffix(".tar.gz")
    else:
        target = path.name.removeprefix("gitserious-0.1.0-").removesuffix(".zip")
    manifest["targets"].append({
        "target": target,
        "filename": path.name,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    })
pathlib.Path(sys.argv[2]).write_text(json.dumps(manifest), encoding="utf-8")
PY

run_updater() {
  env PATH="$fake_bin:$PATH" GH_TOKEN=fixture GH_LOG="$gh_log" \
    RELEASE_TAG=v0.1.0 SOURCE_REPOSITORY=markyjordan/gitserious \
    TAP_REPOSITORY=markyjordan/homebrew-tap MANIFEST_FILE="$manifest" \
    ASSET_DIR="$assets" TAP_DIR="$tap_repo" "$@" bash "$updater" >/dev/null
}

run_updater
git -C "$tap_origin" show-ref --verify --quiet \
  refs/heads/automation/gitserious-v0.1.0

# shellcheck disable=SC2016
grep -Fx '| `gitserious` | Semantic Git policy CLI for humans and agents | source | Stable [v0.1.0](https://github.com/markyjordan/gitserious/releases/tag/v0.1.0) available | install |' \
  "$tap_repo/README.md" >/dev/null || {
  echo "Tap updater did not mark the registry row stable." >&2
  exit 1
}
[[ "$(git --git-dir="$tap_origin" log -1 --format='%an <%ae> %s' automation/gitserious-v0.1.0)" == \
  'gitserious release automation <41898282+github-actions[bot]@users.noreply.github.com> gitserious v0.1.0' ]] || {
  echo "Tap updater did not commit as release automation." >&2
  exit 1
}
[[ "$(git --git-dir="$tap_origin" diff --name-only main automation/gitserious-v0.1.0)" == \
  $'Formula/gitserious.rb\nREADME.md' ]] || {
  echo "Tap updater changed more than the formula and README." >&2
  exit 1
}
digest_of() {
  shasum -a 256 "$assets/gitserious-0.1.0-$1" | awk '{print $1}'
}
# Literal backticks are part of the pull request body.
# shellcheck disable=SC2016
{
  printf '%s\n' 'Updates `gitserious` to [v0.1.0](https://github.com/markyjordan/gitserious/releases/tag/v0.1.0).' ''
  printf 'Source commit: `%s`\n\n' "$(printf 'a%.0s' {1..40})"
  printf '%s\n' '| Target | Asset | SHA256 |' '| --- | --- | --- |'
  printf '| `aarch64-apple-darwin` | `gitserious-0.1.0-aarch64-apple-darwin.tar.gz` | `%s` |\n' \
    "$(digest_of aarch64-apple-darwin.tar.gz)"
  printf '| `x86_64-unknown-linux-gnu` | `gitserious-0.1.0-x86_64-unknown-linux-gnu.tar.gz` | `%s` |\n' \
    "$(digest_of x86_64-unknown-linux-gnu.tar.gz)"
  printf '%s\n' '' 'Verification:' '' '```sh' \
    'gh release download v0.1.0 --repo markyjordan/gitserious' \
    'shasum -a 256 -c SHA256SUMS' \
    'gh attestation verify release-manifest.json --repo markyjordan/gitserious' \
    'brew install markyjordan/tap/gitserious' \
    'brew test markyjordan/tap/gitserious' '```'
} >"$fixture_dir/expected-body.md"
diff -u "$fixture_dir/expected-body.md" "$gh_log.body" >&2 || {
  echo "Tap updater wrote a different pull request body." >&2
  exit 1
}
grep -Fx "gh pr create --repo markyjordan/homebrew-tap --base main --head automation/gitserious-v0.1.0 --title gitserious v0.1.0 --body-file $(sed -n 's/.*--body-file //p' "$gh_log" | tail -1)" \
  "$gh_log" >/dev/null || {
  echo "Tap updater did not open the pull request against the tap's main." >&2
  exit 1
}
if git -C "$tap_origin" show-ref --verify --quiet refs/heads/main \
  && git --git-dir="$tap_origin" show main:Formula/gitserious.rb >/dev/null 2>&1; then
  echo "Tap updater wrote the formula directly to main." >&2
  exit 1
fi
grep -F 'gh pr create' "$gh_log" >/dev/null
if grep -F 'x86_64-apple-darwin' "$tap_repo/Formula/gitserious.rb" >/dev/null; then
  echo "Tap updater published the Intel macOS asset." >&2
  exit 1
fi

: >"$gh_log"
run_updater PR_NUMBER=7
grep -F 'gh pr edit 7' "$gh_log" >/dev/null
if grep -F 'gh pr create' "$gh_log" >/dev/null; then
  echo "Tap updater opened a duplicate pull request." >&2
  exit 1
fi

python3 - "$tap_repo/Formula/gitserious.rb" <<'PY'
import pathlib
import re
import sys

path = pathlib.Path(sys.argv[1])
formula = path.read_text(encoding="utf-8")
formula = re.sub(r'sha256 "[0-9a-f]{64}"', 'sha256 "' + "f" * 64 + '"', formula, count=1)
path.write_text(formula, encoding="utf-8")
PY
git -C "$tap_repo" add Formula/gitserious.rb
git -C "$tap_repo" commit -qm "conflicting digest"
git -C "$tap_repo" push -q origin HEAD:refs/heads/automation/gitserious-v0.1.0
expect_rejected() {
  local name="$1" message="$2"
  shift 2
  : >"$gh_log"
  if run_updater "$@" 2>"$fixture_dir/error"; then
    echo "Tap updater accepted ${name}." >&2
    exit 1
  fi
  grep -Fx -- "$message" "$fixture_dir/error" >/dev/null || {
    echo "Tap updater refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  }
  if grep -E 'gh pr (create|edit)' "$gh_log" >/dev/null; then
    echo "Tap updater opened a pull request despite ${name}." >&2
    exit 1
  fi
}

expect_rejected "a different published digest on its branch" \
  "Existing automation/gitserious-v0.1.0 declares 0.1.0 with different published digests." \
  PR_NUMBER=7

reset_tap "$registry_row"
expect_rejected "a release candidate" \
  "Homebrew handoff requires a stable vX.Y.Z tag; got v0.1.0-rc1." RELEASE_TAG=v0.1.0-rc1
expect_rejected "a tap folder that is not a checkout" \
  "TAP_DIR must be a Git checkout: ${assets}." TAP_DIR="$assets"
expect_rejected "a missing manifest" \
  "Release manifest not found: ${assets}/missing.json." MANIFEST_FILE="$assets/missing.json"
expect_rejected "no GitHub token" "GH_TOKEN or GITHUB_TOKEN is required for the tap handoff." \
  GH_TOKEN= GITHUB_TOKEN=

mkdir -p "$fixture_dir/no-gh" "$fixture_dir/no-python"
ln -s "$(command -v bash)" "$fixture_dir/no-gh/bash"
ln -s "$(command -v bash)" "$fixture_dir/no-python/bash"
ln -s "$fake_bin/gh" "$fixture_dir/no-python/gh"
expect_rejected "no GitHub CLI" "gh is required to open or update the tap pull request." \
  PATH="$fixture_dir/no-gh"
expect_rejected "no Python" "Python is required for the tap handoff." \
  PATH="$fixture_dir/no-python"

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

edit_manifest 'pass'
expect_rejected "a manifest for another stable tag" \
  "release manifest tag does not match the requested handoff" RELEASE_TAG=v0.2.0
edit_manifest 'manifest["source_commit"] = "a" * 39'
expect_rejected "an abbreviated source commit" "release manifest source commit is invalid"
edit_manifest 'manifest["targets"].pop()'
expect_rejected "a manifest with five targets" \
  "manifest is missing required targets: ['x86_64-unknown-linux-musl']"
edit_manifest 'manifest["targets"][1]["sha256"] = "0" * 64'
expect_rejected "an asset whose digest changed" \
  "published asset checksum mismatch: gitserious-0.1.0-aarch64-unknown-linux-musl.tar.gz"
cp "$fixture_dir/valid.json" "$manifest"
mv "$assets/gitserious-0.1.0-x86_64-pc-windows-msvc.zip" "$fixture_dir/"
expect_rejected "a missing asset" \
  "missing published asset: gitserious-0.1.0-x86_64-pc-windows-msvc.zip"
mv "$fixture_dir/gitserious-0.1.0-x86_64-pc-windows-msvc.zip" "$assets/"

# A manifest whose workspace version is not its tag's is refused by the formula renderer,
# before the handoff's own check of the same rule.
python3 - "$fixture_dir/valid.json" "$manifest" <<'PY'
import json
import pathlib
import sys

manifest = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
manifest["workspace_version"] = "0.1.1"
pathlib.Path(sys.argv[2]).write_text(json.dumps(manifest), encoding="utf-8")
PY
expect_rejected "a workspace version unlike the tag" \
  "manifest workspace version does not match its stable tag"
cp "$fixture_dir/valid.json" "$manifest"

# Literal backticks are part of the README row.
# shellcheck disable=SC2016
reset_tap '| `gitserious` | Semantic Git policy CLI | source | install |'
expect_rejected "a registry row with four cells" "unexpected gitserious tap registry row"
# Literal backticks are part of the README row.
# shellcheck disable=SC2016
reset_tap '| `other` | Another formula | source | Stable | install |'
expect_rejected "a registry without gitserious" "README tap registry has no gitserious row"

# A branch left by an earlier version is replaced, not refused.
reset_tap "$registry_row"
git -C "$tap_repo" switch -q -c automation/gitserious-v0.1.0
mkdir -p "$tap_repo/Formula"
printf '%s\n' 'class Gitserious < Formula' '  version "0.0.9"' \
  "  sha256 \"$(printf 'e%.0s' {1..64})\"" 'end' >"$tap_repo/Formula/gitserious.rb"
git -C "$tap_repo" add Formula/gitserious.rb
git -C "$tap_repo" commit -qm "older formula"
git -C "$tap_repo" push -q origin automation/gitserious-v0.1.0
git -C "$tap_repo" switch -q main
run_updater
grep -F 'version "0.1.0"' "$tap_repo/Formula/gitserious.rb" >/dev/null || {
  echo "Tap updater kept an older version's formula on its branch." >&2
  exit 1
}

# Main already holding this release's formula is the end state; holding other digests
# for the same version is refused.
git -C "$tap_repo" switch -q main
git -C "$tap_repo" checkout -q automation/gitserious-v0.1.0 -- Formula/gitserious.rb
git -C "$tap_repo" commit -qm "merged formula"
git -C "$tap_repo" push -q origin main
: >"$gh_log"
env PATH="$fake_bin:$PATH" GH_TOKEN=fixture GH_LOG="$gh_log" \
  RELEASE_TAG=v0.1.0 SOURCE_REPOSITORY=markyjordan/gitserious \
  TAP_REPOSITORY=markyjordan/homebrew-tap MANIFEST_FILE="$manifest" \
  ASSET_DIR="$assets" TAP_DIR="$tap_repo" bash "$updater" >"$fixture_dir/out"
grep -Fx 'Tap main already contains v0.1.0 with the published digests.' "$fixture_dir/out" >/dev/null || {
  echo "Tap updater did not see main already holds the release." >&2
  exit 1
}
if [[ -s "$gh_log" ]]; then
  echo "Tap updater touched pull requests for a release main already holds." >&2
  exit 1
fi

git -C "$tap_repo" switch -q main
python3 - "$tap_repo/Formula/gitserious.rb" <<'PY'
import pathlib
import re
import sys

path = pathlib.Path(sys.argv[1])
formula = path.read_text(encoding="utf-8")
path.write_text(re.sub(r'sha256 "[0-9a-f]{64}"', 'sha256 "' + "f" * 64 + '"', formula, count=1), encoding="utf-8")
PY
git -C "$tap_repo" commit -qam "conflicting formula on main"
git -C "$tap_repo" push -q origin main
expect_rejected "main declaring the version with other digests" \
  "Tap main already declares 0.1.0 with different published digests."

echo "Homebrew tap handoff fixtures passed."
