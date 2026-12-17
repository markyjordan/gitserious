#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
builder="$script_dir/build-release-binary.sh"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
repo="$fixture_dir/repo"
mkdir -p "$fake_bin" "$repo"
for file in README.md LICENSE-MIT LICENSE-APACHE-2.0; do
  printf '%s\n' "$file" >"$repo/$file"
done

# shellcheck source=scripts/release/tests/toolchain-fixture.sh
source "$script_dir/tests/toolchain-fixture.sh"

cat >"$fake_bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == --version ]]; then
  printf 'cargo %s\n' "$FIXTURE_RUST_PIN"
  exit 0
fi
if [[ "${1:-}" == xtask ]]; then
  case "$2 $3 $4" in
    "build man --out")
      mkdir -p "$5/man1"
      printf '.TH GITSERIOUS 1\n' >"$5/man1/gitserious.1"
      printf '.TH GITSERIOUS-INIT 1\n' >"$5/man1/gitserious-init.1"
      ;;
    "build completions --out")
      mkdir -p "$5"
      for script in gitserious.bash _gitserious gitserious.fish _gitserious.ps1; do
        printf '# %s\n' "$script" >"$5/$script"
      done
      ;;
    *) exit 2 ;;
  esac
  exit 0
fi
target=""
while (($#)); do
  if [[ "$1" == --target ]]; then
    target="$2"
    break
  fi
  shift
done
[[ -n "$target" ]] || exit 2
# A build that succeeds without writing the binary.
[[ -z "${FIXTURE_NO_BINARY:-}" ]] || exit 0
suffix=""
[[ "$target" == *-windows-* ]] && suffix=.exe
mkdir -p "target/${target}/release"
printf '%s\n' '#!/usr/bin/env bash' 'echo gitserious fixture' >"target/${target}/release/gitserious${suffix}"
chmod +x "target/${target}/release/gitserious${suffix}"
EOF
chmod +x "$fake_bin/cargo"

if (
  cd "$repo"
  env CARGO="$FIXTURE_RUST_TOOLS/rustc" TARGET=x86_64-unknown-linux-gnu \
    OUTPUT_DIR=rejected bash "$builder" >/dev/null 2>&1
); then
  echo 'Native builder accepted an invalid Cargo override.' >&2
  exit 1
fi
[[ ! -e "$repo/target" && ! -e "$repo/rejected" ]]

(
  cd "$repo"
  env CARGO="$fake_bin/cargo" TARGET=x86_64-unknown-linux-gnu \
    ARCHIVE_FORMAT=tar.gz OUTPUT_DIR=out bash "$builder" >/dev/null
  env CARGO="$fake_bin/cargo" TARGET=x86_64-pc-windows-msvc \
    ARCHIVE_FORMAT=zip OUTPUT_DIR=out bash "$builder" >/dev/null
)

for archive in \
  gitserious-x86_64-unknown-linux-gnu.tar.gz \
  gitserious-x86_64-pc-windows-msvc.zip; do
  [[ -f "$repo/out/$archive" && -f "$repo/out/${archive}.sha256" ]] || {
    echo "Missing native archive or checksum: ${archive}" >&2
    exit 1
  }
  (
    cd "$repo/out"
    shasum -a 256 -c "${archive}.sha256" >/dev/null
  )
done

tar -tzf "$repo/out/gitserious-x86_64-unknown-linux-gnu.tar.gz" | LC_ALL=C sort >"$fixture_dir/tar-files"
completions=$'completions/_gitserious\ncompletions/_gitserious.ps1\ncompletions/gitserious.bash\ncompletions/gitserious.fish'
expected_tar=$'LICENSE-APACHE-2.0\nLICENSE-MIT\nREADME.md\n'"$completions"$'\ngitserious\nman/man1/gitserious-init.1\nman/man1/gitserious.1'
[[ "$(cat "$fixture_dir/tar-files")" == "$expected_tar" ]] || {
  echo "Unix archive layout is incorrect." >&2
  exit 1
}

python3 - "$repo/out/gitserious-x86_64-pc-windows-msvc.zip" >"$fixture_dir/zip-files" <<'PY'
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as archive:
    print("\n".join(sorted(archive.namelist())))
PY
expected_zip=$'LICENSE-APACHE-2.0\nLICENSE-MIT\nREADME.md\n'"$completions"$'\ngitserious.exe'
[[ "$(cat "$fixture_dir/zip-files")" == "$expected_zip" ]] || {
  echo "Windows archive layout is incorrect." >&2
  exit 1
}

if (
  cd "$repo"
  env CARGO="$fake_bin/cargo" TARGET=x86_64-unknown-linux-gnu \
    ARCHIVE_FORMAT=zip OUTPUT_DIR=out bash "$builder" >/dev/null 2>&1
); then
  echo "Native builder accepted a zip archive for a non-Windows target." >&2
  exit 1
fi


# Builds the given target with the given environment changes and requires a refusal
# naming message. FIXTURE_PATH=<dir> replaces PATH entirely.
expect_rejected() {
  local name="$1" message="$2" path="$PATH" argument
  shift 2
  for argument in "$@"; do
    [[ "$argument" != FIXTURE_PATH=* ]] || path="${argument#FIXTURE_PATH=}"
  done
  if (cd "$repo" && env PATH="$path" CARGO="$fake_bin/cargo" TARGET=x86_64-unknown-linux-gnu \
    ARCHIVE_FORMAT=tar.gz OUTPUT_DIR=rejected "$@" bash "$builder" >/dev/null 2>"$fixture_dir/error"); then
    echo "Native builder accepted ${name}." >&2
    exit 1
  fi
  grep -F -- "$message" "$fixture_dir/error" >/dev/null || {
    echo "Native builder refused ${name} without saying: ${message}" >&2
    cat "$fixture_dir/error" >&2
    exit 1
  }
}

expect_rejected "an unknown archive format" "ARCHIVE_FORMAT must be tar.gz or zip; got 7z." \
  ARCHIVE_FORMAT=7z
expect_rejected "a Windows tarball" "Windows targets must use zip archives." \
  TARGET=x86_64-pc-windows-msvc ARCHIVE_FORMAT=tar.gz
for file in README.md LICENSE-MIT LICENSE-APACHE-2.0; do
  mv "$repo/$file" "$fixture_dir/$file.kept"
  expect_rejected "a checkout without ${file}" "${file} is required in release archives."
  mv "$fixture_dir/$file.kept" "$repo/$file"
done
# Only this folder is on PATH, so no Python is found.
no_python="$fixture_dir/no-python"
mkdir -p "$no_python"
for tool in bash dirname env; do
  ln -s "$(command -v "$tool")" "$no_python/$tool"
done
expect_rejected "a machine without Python" "Python is required to create portable release archives." \
  FIXTURE_PATH="$no_python" PYTHON=
rm -rf "$repo/target"
expect_rejected "a build that writes no binary" \
  "Expected release binary at target/x86_64-unknown-linux-gnu/release/gitserious." FIXTURE_NO_BINARY=1

echo "Native binary archive fixtures passed."
