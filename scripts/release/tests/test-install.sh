#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
installer="$script_dir/install.sh"

# Users pipe the installer to sh, so every case runs under each POSIX shell
# found here and never under bash. On Ubuntu sh is dash; macOS ships dash and
# ksh beside its bash-backed sh.
if [[ -z "${INSTALLER_SHELL:-}" ]]; then
  for shell in sh dash ksh; do
    shell_path="$(command -v "$shell")" || continue
    INSTALLER_SHELL="$shell_path" bash "${BASH_SOURCE[0]}"
  done
  exit 0
fi

fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

fake_bin="$fixture_dir/bin"
releases="$fixture_dir/releases"
curl_log="$fixture_dir/curl.log"
output="$fixture_dir/output"
mkdir -p "$fake_bin" "$releases"

cat >"$fake_bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'curl %s\n' "$*" >>"${CURL_LOG:?CURL_LOG is required}"
releases_url=https://github.com/markyjordan/gitserious/releases
out="" write_out="" url=""
while (($#)); do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -w) write_out="$2"; shift 2 ;;
    --proto) shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
if [[ "$url" == "${releases_url}/latest" ]]; then
  [[ -n "${FAKE_LATEST_TAG:-}" ]] || { printf '%s' "$releases_url"; exit 0; }
  [[ "$write_out" == '%{url_effective}' ]] && printf '%s' "${releases_url}/tag/${FAKE_LATEST_TAG}"
  exit 0
fi
file="${FAKE_RELEASES:?}/${url#"${releases_url}"/download/}"
[[ -f "$file" ]] || exit 22
cp "$file" "$out"
EOF

cat >"$fake_bin/uname" <<'EOF'
#!/usr/bin/env bash
case "$1" in
  -s) printf '%s\n' "${FAKE_UNAME_S:?}" ;;
  -m) printf '%s\n' "${FAKE_UNAME_M:?}" ;;
esac
EOF

cat >"$fake_bin/sysctl" <<'EOF'
#!/usr/bin/env bash
[[ -n "${FAKE_ROSETTA:-}" ]] || exit 1
printf '%s\n' "$FAKE_ROSETTA"
EOF

cat >"$fake_bin/ldd" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "${FAKE_LDD:-ldd (GNU libc) 2.39}"
EOF
chmod +x "$fake_bin"/*

sha256_of() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

publish_fixture_release() {
  local tag="$1" target staging asset
  for target in x86_64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
    x86_64-apple-darwin aarch64-apple-darwin; do
    staging="$fixture_dir/staging/${tag}/${target}"
    asset="gitserious-${tag#v}-${target}.tar.gz"
    mkdir -p "$staging" "$releases/$tag"
    printf '#!/bin/sh\necho "gitserious %s %s"\n' "${tag#v}" "$target" >"$staging/gitserious"
    chmod +x "$staging/gitserious"
    printf 'readme\n' >"$staging/README.md"
    tar -czf "$releases/$tag/$asset" -C "$staging" gitserious README.md
    printf '%s  %s\n' "$(sha256_of "$releases/$tag/$asset")" "$asset" >"$releases/$tag/${asset}.sha256"
  done
}

publish_fixture_release v0.2.0
publish_fixture_release v0.1.0-rc1

case_home=""
run_installer() {
  case_home="$fixture_dir/home-$1"
  shift
  rm -rf "$case_home"
  mkdir -p "$case_home"
  : >"$curl_log"
  env -i \
    HOME="$case_home" \
    PATH="$fake_bin:/usr/bin:/bin" \
    SHELL=/bin/zsh \
    CURL_LOG="$curl_log" \
    FAKE_RELEASES="$releases" \
    FAKE_LATEST_TAG=v0.2.0 \
    FAKE_UNAME_S=Linux \
    FAKE_UNAME_M=x86_64 \
    "$@" "$INSTALLER_SHELL" "$installer" >"$output" 2>&1
}

expect_pass() {
  local name="$1"
  shift
  if ! run_installer "$name" "$@"; then
    cat "$output" >&2
    echo "Expected installer case to pass: ${name}" >&2
    exit 1
  fi
}

expect_fail() {
  local name="$1"
  shift
  if run_installer "$name" "$@"; then
    cat "$output" >&2
    echo "Expected installer case to fail: ${name}" >&2
    exit 1
  fi
}

expect_output() {
  grep -Fq -- "$1" "$output" || {
    cat "$output" >&2
    echo "Expected installer output to contain: $1" >&2
    exit 1
  }
}

expect_installed() {
  local expected="$1"
  [[ -x "$case_home/.local/bin/gitserious" ]] || {
    echo "Expected an executable at ~/.local/bin/gitserious" >&2
    exit 1
  }
  [[ "$("$case_home/.local/bin/gitserious")" == "$expected" ]] || {
    echo "Expected the installed binary to report: ${expected}" >&2
    exit 1
  }
}

expect_nothing_installed() {
  [[ ! -e "$case_home/.local/bin/gitserious" ]] || {
    echo "Expected no installed binary" >&2
    exit 1
  }
}

expect_no_downloads() {
  ! grep -q -- '/download/' "$curl_log" || {
    cat "$curl_log" >&2
    echo "Expected no release downloads" >&2
    exit 1
  }
}

expect_pass linux
expect_output "✓ Platform detected: linux_amd64"
expect_output "✓ Latest available version: 0.2.0"
expect_output "✓ Download complete and checksum verified."
expect_output "✓ Installed gitserious 0.2.0 x86_64-unknown-linux-gnu to $case_home/.local/bin/gitserious"
expect_output "✓ Added $case_home/.local/bin to PATH in $case_home/.zshrc"
expect_installed "gitserious 0.2.0 x86_64-unknown-linux-gnu"
grep -Fqx "export PATH=\"$case_home/.local/bin:\$PATH\"" "$case_home/.zshrc"
if grep -q $'[\r\033]' "$output"; then
  echo "Expected no spinner or color bytes when stdout is not a terminal" >&2
  exit 1
fi

expect_pass linux-musl "FAKE_LDD=musl libc (x86_64)"
expect_output "✓ Platform detected: linux_amd64_musl"
expect_installed "gitserious 0.2.0 x86_64-unknown-linux-musl"

expect_pass linux-arm64 FAKE_UNAME_M=aarch64
expect_output "✓ Platform detected: linux_arm64"
expect_installed "gitserious 0.2.0 aarch64-unknown-linux-musl"

expect_pass darwin-arm64 FAKE_UNAME_S=Darwin FAKE_UNAME_M=arm64
expect_output "✓ Platform detected: darwin_arm64"
expect_installed "gitserious 0.2.0 aarch64-apple-darwin"

expect_pass darwin-intel FAKE_UNAME_S=Darwin FAKE_UNAME_M=x86_64
expect_output "✓ Platform detected: darwin_amd64"
expect_installed "gitserious 0.2.0 x86_64-apple-darwin"

expect_pass darwin-rosetta FAKE_UNAME_S=Darwin FAKE_UNAME_M=x86_64 FAKE_ROSETTA=1
expect_output "✓ Platform detected: darwin_arm64"
expect_installed "gitserious 0.2.0 aarch64-apple-darwin"

for unsupported in \
  "windows FAKE_UNAME_S=MINGW64_NT-10.0 FAKE_UNAME_M=x86_64" \
  "linux-riscv64 FAKE_UNAME_M=riscv64" \
  "freebsd FAKE_UNAME_S=FreeBSD"; do
  read -r -a fixture_case <<<"$unsupported"
  expect_fail "${fixture_case[@]}"
  expect_output "is not supported by this installer. Download a release archive from https://github.com/markyjordan/gitserious/releases"
  expect_no_downloads
  expect_nothing_installed
done

expect_fail no-release FAKE_LATEST_TAG=
expect_output "✗ No published gitserious release was found"
expect_nothing_installed

expect_pass pinned-rc GITSERIOUS_VERSION=0.1.0-rc1
expect_output "✓ Requested version: 0.1.0-rc1"
expect_installed "gitserious 0.1.0-rc1 x86_64-unknown-linux-gnu"
if grep -q -- '/latest' "$curl_log"; then
  echo "Expected a pinned version to skip the latest-release query" >&2
  exit 1
fi

expect_fail invalid-version GITSERIOUS_VERSION=latest
expect_output "GITSERIOUS_VERSION must look like v0.1.0 or v0.1.0-rc1; got latest."
expect_no_downloads

linux_sum="$releases/v0.2.0/gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256"
cp "$linux_sum" "$fixture_dir/linux.sha256"
printf '%064d  gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz\n' 0 >"$linux_sum"
expect_fail checksum-mismatch
expect_output "✗ Checksum mismatch for gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz"
expect_nothing_installed
printf '%s  gitserious-0.2.0-aarch64-apple-darwin.tar.gz\n' "$(cut -d' ' -f1 "$fixture_dir/linux.sha256")" >"$linux_sum"
expect_fail checksum-for-another-asset
expect_output "does not describe gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz"
expect_nothing_installed
cp "$fixture_dir/linux.sha256" "$linux_sum"

# A rerun replaces the binary and leaves the shell configuration alone.
expect_pass rerun
cp "$case_home/.zshrc" "$fixture_dir/zshrc.first"
printf '#!/bin/sh\necho stale\n' >"$case_home/.local/bin/gitserious"
: >"$curl_log"
env -i HOME="$case_home" PATH="$fake_bin:/usr/bin:/bin" SHELL=/bin/zsh CURL_LOG="$curl_log" \
  FAKE_RELEASES="$releases" FAKE_LATEST_TAG=v0.2.0 FAKE_UNAME_S=Linux FAKE_UNAME_M=x86_64 \
  "$INSTALLER_SHELL" "$installer" >"$output" 2>&1
cmp -s "$case_home/.zshrc" "$fixture_dir/zshrc.first"
expect_output "✓ PATH already configured for $case_home/.local/bin."
expect_installed "gitserious 0.2.0 x86_64-unknown-linux-gnu"
[[ "$(find "$case_home/.local/bin" -mindepth 1 | wc -l | tr -d ' ')" == 1 ]]

expect_pass no-modify-path GITSERIOUS_NO_MODIFY_PATH=1
expect_output "✓ Left shell configuration unchanged (GITSERIOUS_NO_MODIFY_PATH=1)."
[[ -z "$(find "$case_home" -maxdepth 1 -name '.*' -type f)" ]]

expect_pass already-on-path "PATH=$fixture_dir/home-already-on-path/.local/bin:$fake_bin:/usr/bin:/bin"
expect_output "✓ $case_home/.local/bin is already on PATH."
[[ -z "$(find "$case_home" -maxdepth 1 -name '.*' -type f)" ]]

expect_pass darwin-bash FAKE_UNAME_S=Darwin FAKE_UNAME_M=arm64 SHELL=/bin/bash
grep -Fqx "export PATH=\"$case_home/.local/bin:\$PATH\"" "$case_home/.bashrc"
grep -Fqx "export PATH=\"$case_home/.local/bin:\$PATH\"" "$case_home/.bash_profile"

expect_pass zdotdir "ZDOTDIR=$fixture_dir/home-zdotdir/.config/zsh"
grep -Fqx "export PATH=\"$case_home/.local/bin:\$PATH\"" "$case_home/.config/zsh/.zshrc"
[[ ! -e "$case_home/.zshrc" ]]

expect_pass fish SHELL=/usr/local/bin/fish
grep -Fqx "fish_add_path \"$case_home/.local/bin\"" "$case_home/.config/fish/conf.d/gitserious.fish"

expect_pass custom-dir "GITSERIOUS_INSTALL_DIR=$fixture_dir/custom-bin"
[[ -x "$fixture_dir/custom-bin/gitserious" ]]
expect_nothing_installed

# A download cut short at any line must run nothing.
main_line="$(grep -nx 'main "\$@"' "$installer" | cut -d: -f1)"
[[ "$main_line" == "$(wc -l <"$installer" | tr -d ' ')" ]] || {
  echo "Expected main \"\$@\" to be the installer's last line" >&2
  exit 1
}
for lines in $(seq 1 5 "$((main_line - 1))") "$((main_line - 1))"; do
  case_home="$fixture_dir/home-truncated"
  rm -rf "$case_home"
  mkdir -p "$case_home"
  : >"$curl_log"
  head -n "$lines" "$installer" |
    env -i HOME="$case_home" PATH="$fake_bin:/usr/bin:/bin" SHELL=/bin/zsh CURL_LOG="$curl_log" \
      FAKE_RELEASES="$releases" FAKE_LATEST_TAG=v0.2.0 FAKE_UNAME_S=Linux FAKE_UNAME_M=x86_64 \
      "$INSTALLER_SHELL" >/dev/null 2>&1 || true
  [[ ! -s "$curl_log" ]] || {
    echo "Installer truncated to ${lines} lines still ran curl" >&2
    exit 1
  }
  expect_nothing_installed
done

echo "Installer fixtures passed under ${INSTALLER_SHELL}."
