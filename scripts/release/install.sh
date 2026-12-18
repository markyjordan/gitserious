#!/bin/sh
# Install the latest gitserious release:
#
#   curl -fsSL https://github.com/markyjordan/gitserious/releases/latest/download/install.sh | sh
#
# Environment:
#   GITSERIOUS_VERSION         install this tag (vX.Y.Z or vX.Y.Z-rcN) instead of the latest
#   GITSERIOUS_INSTALL_DIR     install into this directory (default: ~/.local/bin)
#   GITSERIOUS_NO_MODIFY_PATH  set to 1 to leave shell startup files alone
#
# Every statement lives in a function and only the last line runs, so a
# download cut short by the network executes nothing. The script sticks to
# POSIX sh, so functions share globals instead of declaring locals.

set -eu

repository="markyjordan/gitserious"
releases_url="https://github.com/${repository}/releases"

spinner_pid=""
tmp_dir=""
step_result=""

target=""
platform=""
tag=""
version=""
asset=""
install_dir=""
installed_path=""
path_line=""
modified_rc=""

style() {
  if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    printf '\033[%sm%s\033[0m' "$1" "$2"
  else
    printf '%s' "$2"
  fi
}

start_spinner() {
  [ -t 1 ] || return 0
  (
    while :; do
      for frame in ⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏; do
        printf '\r%s %s' "$(style 36 "$frame")" "$1"
        # Fractional sleep is not POSIX, though every supported platform has it.
        sleep 0.08 2>/dev/null || sleep 1
      done
    done
  ) &
  spinner_pid=$!
}

stop_spinner() {
  [ -n "$spinner_pid" ] || return 0
  kill "$spinner_pid" 2>/dev/null || true
  wait "$spinner_pid" 2>/dev/null || true
  spinner_pid=""
  printf '\r\033[K'
}

die() {
  stop_spinner
  printf '%s %s\n' "$(style 31 ✗)" "$1" >&2
  exit 1
}

step() {
  step_message="$1"
  shift
  step_result=""
  start_spinner "$step_message"
  "$@"
  stop_spinner
  printf '%s %s\n' "$(style 32 ✓)" "$step_result"
}

cleanup() {
  stop_spinner
  [ -z "$tmp_dir" ] || rm -rf "$tmp_dir"
}

unsupported() {
  die "$1 is not supported by this installer. Download a release archive from ${releases_url}"
}

detect_platform() {
  os="$(uname -s)"
  arch="$(uname -m)"

  case "$os" in
    Darwin)
      case "$arch" in
        arm64 | aarch64) target=aarch64-apple-darwin platform=darwin_arm64 ;;
        x86_64)
          # A shell under Rosetta reports x86_64 on Apple Silicon. sysctl lives
          # in /usr/sbin, which a minimal PATH can omit.
          sysctl=sysctl
          command -v sysctl >/dev/null || sysctl=/usr/sbin/sysctl
          if [ "$("$sysctl" -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
            target=aarch64-apple-darwin platform=darwin_arm64
          else
            target=x86_64-apple-darwin platform=darwin_amd64
          fi
          ;;
        *) unsupported "macOS on ${arch}" ;;
      esac
      ;;
    Linux)
      case "$arch" in
        x86_64 | amd64)
          if ldd --version 2>&1 | grep -qi musl; then
            target=x86_64-unknown-linux-musl platform=linux_amd64_musl
          else
            target=x86_64-unknown-linux-gnu platform=linux_amd64
          fi
          ;;
        # The static musl binary runs on glibc as well, so arm64 needs no libc
        # check.
        aarch64 | arm64) target=aarch64-unknown-linux-musl platform=linux_arm64 ;;
        *) unsupported "Linux on ${arch}" ;;
      esac
      ;;
    MINGW* | MSYS* | CYGWIN* | Windows_NT) unsupported "Windows" ;;
    *) unsupported "$os" ;;
  esac

  for tool in curl tar mktemp; do
    command -v "$tool" >/dev/null || die "${tool} is required to install gitserious."
  done
  command -v sha256sum >/dev/null || command -v shasum >/dev/null ||
    die "sha256sum or shasum is required to verify the download."

  step_result="Platform detected: ${platform}"
}

valid_tag() {
  # grep matches line by line, so a value with a newline must not reach it.
  case "$1" in
    *'
'*) return 1 ;;
  esac
  printf '%s\n' "$1" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(-rc[1-9][0-9]*)?$'
}

resolve_version() {
  if [ -n "${GITSERIOUS_VERSION:-}" ]; then
    tag="v${GITSERIOUS_VERSION#v}"
    valid_tag "$tag" || die "GITSERIOUS_VERSION must look like v0.1.0 or v0.1.0-rc1; got ${GITSERIOUS_VERSION}."
    version="${tag#v}"
    step_result="Requested version: ${version}"
    return
  fi

  latest_url="$(curl -fsSLI --proto '=https' --tlsv1.2 -o /dev/null -w '%{url_effective}' \
    "${releases_url}/latest")" || die "Could not query ${releases_url}/latest."
  tag="${latest_url##*/}"
  valid_tag "$tag" || die "No published gitserious release was found at ${releases_url}."
  version="${tag#v}"
  step_result="Latest available version: ${version}"
}

valid_sha256() {
  case "$1" in
    "" | *[!0-9a-f]*) return 1 ;;
  esac
  [ "${#1}" -eq 64 ]
}

sha256_of() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

download() {
  curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1"
}

download_release() {
  asset="gitserious-${version}-${target}.tar.gz"
  asset_url="${releases_url}/download/${tag}/${asset}"

  download "$asset_url" "$tmp_dir/$asset" || die "Could not download ${asset_url}."
  download "${asset_url}.sha256" "$tmp_dir/${asset}.sha256" ||
    die "Could not download ${asset_url}.sha256."

  expected="" name=""
  read -r expected name <"$tmp_dir/${asset}.sha256" || true
  if [ "$name" != "$asset" ] || ! valid_sha256 "$expected"; then
    die "${asset}.sha256 does not describe ${asset}."
  fi
  actual="$(sha256_of "$tmp_dir/$asset")"
  [ "$actual" = "$expected" ] ||
    die "Checksum mismatch for ${asset}: expected ${expected}, got ${actual}."

  step_result="Download complete and checksum verified."
}

install_binary() {
  extract_dir="$tmp_dir/extract"
  mkdir -p "$extract_dir"
  tar -xzf "$tmp_dir/$asset" -C "$extract_dir" gitserious ||
    die "${asset} does not contain a gitserious binary."

  install_dir="${GITSERIOUS_INSTALL_DIR:-${HOME:?HOME is required}/.local/bin}"
  mkdir -p "$install_dir" || die "Could not create ${install_dir}."
  installed_path="${install_dir%/}/gitserious"

  # Stage beside the destination so the final mv is an atomic rename.
  staged="${install_dir%/}/.gitserious.install.$$"
  install -m 0755 "$extract_dir/gitserious" "$staged" || die "Could not write to ${install_dir}."
  mv -f "$staged" "$installed_path" || {
    rm -f "$staged"
    die "Could not replace ${installed_path}."
  }

  reported="$("$installed_path" --version 2>&1)" ||
    die "${installed_path} did not run: ${reported}"
  step_result="Installed ${reported} to ${installed_path}"
}

append_once() {
  if [ -f "$1" ] && grep -Fqx "$2" "$1"; then
    return
  fi
  mkdir -p "$(dirname "$1")"
  printf '\n# gitserious\n%s\n' "$2" >>"$1"
  modified_rc="${modified_rc:+${modified_rc}, }$1"
}

configure_shell() {
  if [ "${GITSERIOUS_NO_MODIFY_PATH:-}" = 1 ]; then
    step_result="Left shell configuration unchanged (GITSERIOUS_NO_MODIFY_PATH=1)."
    return
  fi

  case ":${PATH}:" in
    *":${install_dir%/}:"*)
      step_result="${install_dir%/} is already on PATH."
      return
      ;;
  esac

  path_line="export PATH=\"${install_dir%/}:\$PATH\""
  case "$(basename "${SHELL:-sh}")" in
    zsh) append_once "${ZDOTDIR:-$HOME}/.zshrc" "$path_line" ;;
    bash)
      append_once "$HOME/.bashrc" "$path_line"
      # macOS Terminal starts bash as a login shell, which skips .bashrc.
      [ "$(uname -s)" != Darwin ] || append_once "$HOME/.bash_profile" "$path_line"
      ;;
    fish)
      path_line="fish_add_path \"${install_dir%/}\""
      append_once "$HOME/.config/fish/conf.d/gitserious.fish" "$path_line"
      ;;
    *) append_once "$HOME/.profile" "$path_line" ;;
  esac

  if [ -n "$modified_rc" ]; then
    step_result="Added ${install_dir%/} to PATH in ${modified_rc}"
  else
    step_result="PATH already configured for ${install_dir%/}."
  fi
}

main() {
  trap cleanup EXIT
  trap 'exit 130' INT TERM
  tmp_dir="$(mktemp -d)"

  step "Detecting system environment..." detect_platform
  step "Querying release repository..." resolve_version
  step "Downloading release package..." download_release
  step "Extracting binary from archive..." install_binary
  step "Configuring shell environment..." configure_shell

  printf '\n%s\n' "$(style 1 "gitserious ${version} is installed.")"
  if [ -n "$modified_rc" ]; then
    printf 'Restart your shell, or run: %s\n' "$path_line"
  fi
}

main "$@"
