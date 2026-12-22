#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/shared/test-lib.sh
source "$test_dir/../../shared/test-lib.sh"

run_bash_fixtures "$test_dir" \
  test-just-modules.sh \
  test-rust-setup-workflows.sh \
  test-setup-rust-toolchain.sh \
  test-rust-toolchain.sh

echo "Setup script fixtures passed."
