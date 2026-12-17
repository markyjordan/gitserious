#!/usr/bin/env bash
set -euo pipefail

setup_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bash "$setup_dir/setup-rust-toolchain.sh"
# Setup runs in a child process; select tools again in this process.
# shellcheck source=scripts/setup/rust-toolchain.sh
source "$setup_dir/rust-toolchain.sh"
require_pinned_toolchain
cd "$GITSERIOUS_TOOLCHAIN_ROOT"
"$CARGO" fetch --locked
