#!/usr/bin/env bash
set -euo pipefail

# shellcheck source=scripts/shared/rust-toolchain.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/shared/rust-toolchain.sh"
require_pinned_toolchain

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

if [[ ! -f Cargo.lock ]]; then
  echo "Cargo.lock is required for locked CI dependency resolution." >&2
  exit 1
fi

run_check() {
  local messages
  "$CARGO" metadata --locked --no-deps --format-version 1 >/dev/null
  messages="$(mktemp)"
  "$CARGO" check --locked --workspace --all-targets --all-features \
    --message-format=json-render-diagnostics >"$messages"
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
      # Unix-only modules such as platform/xdg.rs never compile here, and
      # crate metadata is the same on every leg.
      echo "Skipping the compiled-sources and crate-dependency checks on Windows."
      ;;
    *)
      bash scripts/ci/check-compiled-sources.sh "$messages"
      CARGO="$CARGO" python3 scripts/ci/check-crate-dependencies.py
      ;;
  esac
  rm -f "$messages"
  case "$(uname -s)" in
    Linux)
      CARGO="$CARGO" bash scripts/ci/check-dead-code.sh
      "$CARGO" xtask check man
      ;;
    # The scan rebuilds the workspace several times, and the man pages are
    # the same on every leg; one leg is enough.
    *) echo "Skipping the dead-code and man-page checks; they run on the Linux leg." ;;
  esac
}

run_fmt() {
  "$CARGO" fmt --all --check
}

run_lint() {
  "$CARGO" clippy --locked --workspace --all-targets --all-features -- -D warnings
}

run_test() {
  "$CARGO" test --locked --workspace --all-targets --all-features ${TARGET:+--target "$TARGET"}
  "$CARGO" test --locked --workspace --doc ${TARGET:+--target "$TARGET"}
}

run_release() {
  "$CARGO" build --locked --workspace --all-targets --all-features --release
  "$CARGO" package --locked --workspace --list
}

component="${1:-}"
case "$component" in
  check) run_check ;;
  fmt) run_fmt ;;
  lint) run_lint ;;
  test) run_test ;;
  release) run_release ;;
  *)
    echo "Usage: $0 <check|fmt|lint|test|release>" >&2
    exit 2
    ;;
esac
