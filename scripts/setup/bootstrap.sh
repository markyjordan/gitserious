#!/usr/bin/env bash
set -euo pipefail

# Module recipes under scripts/just/ need set working-directory, new in just 1.33.0.
require_just() {
  local reported version
  reported="$(just --version 2>/dev/null)" || {
    echo "error: install just 1.33.0 or newer and add it to PATH" >&2
    return 1
  }
  version="${reported#just }"
  version="${version%% *}"
  if ! awk -v version="$version" 'BEGIN {
    exit !(split(version, part, ".") == 3 && (part[1] > 1 || (part[1] == 1 && part[2] >= 33)))
  }'; then
    echo "error: just $version is older than 1.33.0; install just 1.33.0 or newer" >&2
    return 1
  fi
}

require_just
setup_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bash "$setup_dir/setup-rust-toolchain.sh"
# Setup runs in a child process; select tools again in this process.
# shellcheck source=scripts/shared/rust-toolchain.sh
source "$setup_dir/../shared/rust-toolchain.sh"
require_pinned_toolchain
cd "$GITSERIOUS_TOOLCHAIN_ROOT"
"$CARGO" fetch --locked
