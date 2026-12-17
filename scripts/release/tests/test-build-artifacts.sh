#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
builder="$script_dir/build-artifacts.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
repo="$fixture_dir/repo"
binary_dir="$repo/native"
mkdir -p "$fake_bin" "$repo" "$binary_dir"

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
    # One workspace crate per version in FIXTURE_VERSIONS.
    members="" packages="" index=0
    for version in ${FIXTURE_VERSIONS:-0.1.0}; do
      index=$((index + 1))
      members+="${members:+,}\"crate$index $version\""
      packages+="${packages:+,}{\"id\":\"crate$index $version\",\"version\":\"$version\",\"source\":null}"
    done
    printf '{"workspace_members":[%s],"packages":[%s]}\n' "$members" "$packages"
    ;;
  package)
    printf '%s\n' Cargo.toml Cargo.lock src/main.rs
    ;;
  *) exit 2 ;;
esac
EOF
chmod +x "$fake_bin/cargo"

printf '%s\n' '[workspace]' >"$repo/Cargo.toml"
: >"$repo/Cargo.lock"
printf '%s\n' '[toolchain]' 'channel = "1.96.0"' >"$repo/rust-toolchain.toml"
printf '%s\n' '# Changelog' '' '## [0.1.0] - TBD' '' '- Fixture release.' >"$repo/CHANGELOG.md"
git -C "$repo" init -q -b main
git -C "$repo" config user.name Fixture
git -C "$repo" config user.email fixture@example.invalid
git -C "$repo" add .
git -C "$repo" commit -qm "fixture source"

targets=(
  x86_64-unknown-linux-gnu.tar.gz
  x86_64-unknown-linux-musl.tar.gz
  aarch64-unknown-linux-musl.tar.gz
  x86_64-apple-darwin.tar.gz
  aarch64-apple-darwin.tar.gz
  x86_64-pc-windows-msvc.zip
)
for target in "${targets[@]}"; do
  archive="gitserious-${target}"
  printf '%s\n' "$archive" >"$binary_dir/$archive"
  (
    cd "$binary_dir"
    shasum -a 256 "$archive" >"${archive}.sha256"
  )
done

(
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=dry-run RELEASE_MODE=dry-run \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null
)

artifact_dir="$repo/target/release-artifacts"
for artifact in CHANGELOG.md install.sh package-files.txt release-notes.md \
  release-manifest.json SHA256SUMS gitserious-0.1.0-source.tar.gz; do
  [[ -f "$artifact_dir/$artifact" ]] || {
    echo "Missing release artifact: ${artifact}" >&2
    exit 1
  }
done
for target in "${targets[@]}"; do
  [[ -f "$artifact_dir/gitserious-0.1.0-${target}" ]] || exit 1
  [[ -f "$artifact_dir/gitserious-0.1.0-${target}.sha256" ]] || exit 1
done

cmp -s "$artifact_dir/install.sh" "$script_dir/install.sh" || {
  echo "Bundled install.sh does not match scripts/release/install.sh." >&2
  exit 1
}
[[ "$(jq -r '.release_tag' "$artifact_dir/release-manifest.json")" == dry-run ]] || exit 1
[[ "$(jq -r '.workspace_version' "$artifact_dir/release-manifest.json")" == 0.1.0 ]] || exit 1
[[ "$(jq -r '.rust_toolchain' "$artifact_dir/release-manifest.json")" == 1.96.0 ]] || exit 1
[[ "$(jq -r '.targets | length' "$artifact_dir/release-manifest.json")" == 6 ]] || exit 1
[[ "$(jq -r '.source_commit' "$artifact_dir/release-manifest.json")" == "$(git -C "$repo" rev-parse HEAD)" ]] || exit 1
(
  cd "$artifact_dir"
  shasum -a 256 -c SHA256SUMS >/dev/null
)

(
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=v0.1.0-rc1 RELEASE_MODE=publish \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null
)
for target in "${targets[@]}"; do
  [[ -f "$artifact_dir/gitserious-0.1.0-rc1-${target}" ]] || exit 1
  [[ -f "$artifact_dir/gitserious-0.1.0-rc1-${target}.sha256" ]] || exit 1
done
[[ -f "$artifact_dir/gitserious-0.1.0-rc1-source.tar.gz" ]] || exit 1
[[ ! -e "$artifact_dir/gitserious-0.1.0-source.tar.gz" ]] || exit 1
[[ "$(jq -r '.targets[0].filename' "$artifact_dir/release-manifest.json")" == \
  gitserious-0.1.0-rc1-x86_64-unknown-linux-gnu.tar.gz ]] || exit 1
[[ "$(jq -r '.source_archive.filename' "$artifact_dir/release-manifest.json")" == \
  gitserious-0.1.0-rc1-source.tar.gz ]] || exit 1

printf '%s\n' corrupt >>"$binary_dir/gitserious-x86_64-unknown-linux-gnu.tar.gz"
if (
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=dry-run RELEASE_MODE=dry-run \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null 2>&1
); then
  echo "Bundle assembler accepted checksum corruption." >&2
  exit 1
fi
printf '%s\n' gitserious-x86_64-unknown-linux-gnu.tar.gz \
  >"$binary_dir/gitserious-x86_64-unknown-linux-gnu.tar.gz"
(
  cd "$binary_dir"
  shasum -a 256 gitserious-x86_64-unknown-linux-gnu.tar.gz \
    >gitserious-x86_64-unknown-linux-gnu.tar.gz.sha256
)

mkdir -p "$binary_dir/duplicate"
cp "$binary_dir/gitserious-x86_64-apple-darwin.tar.gz" \
  "$binary_dir/duplicate/gitserious-x86_64-apple-darwin.tar.gz"
if (
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=dry-run RELEASE_MODE=dry-run \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null 2>&1
); then
  echo "Bundle assembler accepted a duplicate target archive." >&2
  exit 1
fi
rm -f "$binary_dir/duplicate/gitserious-x86_64-apple-darwin.tar.gz"
rm -f "$binary_dir/gitserious-x86_64-pc-windows-msvc.zip"
if (
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=dry-run RELEASE_MODE=dry-run \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null 2>&1
); then
  echo "Bundle assembler accepted a missing target archive." >&2
  exit 1
fi

if (
  cd "$repo"
  env PATH="$fake_bin:$PATH" RELEASE_TAG=dry-run RELEASE_MODE=publish \
    BINARY_ARTIFACT_DIR="$binary_dir" bash "$builder" >/dev/null 2>&1
); then
  echo "Bundle assembler accepted publish mode for tag=dry-run." >&2
  exit 1
fi

# A fresh folder of the six native archives and their checksums.
reset_binaries() {
  rm -rf "$binary_dir"
  mkdir -p "$binary_dir"
  local target archive
  for target in "${targets[@]}"; do
    archive="gitserious-${target}"
    printf '%s\n' "$archive" >"$binary_dir/$archive"
    (cd "$binary_dir" && shasum -a 256 "$archive" >"${archive}.sha256")
  done
}

# Assembles a v0.1.0-rc1 bundle with the given environment changes and requires a
# refusal naming message. FIXTURE_PATH=<dir> replaces PATH entirely.
expect_rejected() {
  local name="$1" message="$2" path="$fake_bin:$PATH" argument
  shift 2
  for argument in "$@"; do
    [[ "$argument" != FIXTURE_PATH=* ]] || path="${argument#FIXTURE_PATH=}"
  done
  if (cd "$repo" && env PATH="$path" RELEASE_TAG=v0.1.0-rc1 RELEASE_MODE=publish \
    BINARY_ARTIFACT_DIR="$binary_dir" "$@" bash "$builder" >/dev/null 2>"$fixture_dir/error"); then
    echo "Bundle assembler accepted ${name}." >&2
    exit 1
  fi
  grep -F -- "$message" "$fixture_dir/error" >/dev/null || {
    echo "Bundle assembler refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  }
}

reset_binaries
expect_rejected "an unknown mode" "RELEASE_MODE must be dry-run or publish; got publish-now." \
  RELEASE_MODE=publish-now
expect_rejected "a malformed tag" "RELEASE_TAG must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got v1." \
  RELEASE_TAG=v1
for file in CHANGELOG.md Cargo.toml Cargo.lock rust-toolchain.toml; do
  mv "$repo/$file" "$fixture_dir/$file.kept"
  expect_rejected "a checkout without ${file}" "${file} is required to assemble release artifacts."
  mv "$fixture_dir/$file.kept" "$repo/$file"
done
# Only this folder is on PATH, so no Python is found.
no_python="$fixture_dir/no-python"
mkdir -p "$no_python"
for tool in bash dirname env; do
  ln -s "$(command -v "$tool")" "$no_python/$tool"
done
expect_rejected "a machine without Python" "Python is required to assemble release artifacts." \
  FIXTURE_PATH="$no_python" PYTHON=
expect_rejected "two workspace versions" "expected one workspace version, got: ['0.1.0', '0.2.0']" \
  FIXTURE_VERSIONS="0.1.0 0.2.0"
expect_rejected "a tag for another version" \
  "Tag version 0.2.0 does not match workspace version 0.1.0." RELEASE_TAG=v0.2.0
rm "$binary_dir/gitserious-x86_64-apple-darwin.tar.gz.sha256"
expect_rejected "an archive without its checksum" \
  "Expected exactly one gitserious-x86_64-apple-darwin.tar.gz.sha256 below $binary_dir; found 0."
reset_binaries
printf '%s\n' 'not a checksum' >"$binary_dir/gitserious-x86_64-unknown-linux-gnu.tar.gz.sha256"
expect_rejected "a malformed checksum record" \
  "invalid checksum record in $binary_dir/gitserious-x86_64-unknown-linux-gnu.tar.gz.sha256"
reset_binaries
cp "$repo/CHANGELOG.md" "$fixture_dir/CHANGELOG.kept"
printf '%s\n' '# Changelog' '' '## [0.0.9] - 2026-07-01' >"$repo/CHANGELOG.md"
expect_rejected "a changelog without the version's notes" \
  "CHANGELOG.md does not contain release notes for 0.1.0."
cp "$fixture_dir/CHANGELOG.kept" "$repo/CHANGELOG.md"

echo "Release bundle fixtures passed."
