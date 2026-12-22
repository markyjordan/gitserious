#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/shared/test-lib.sh
source "$test_dir/../../shared/test-lib.sh"

run_bash_fixtures "$test_dir" \
  test-install.sh \
  test-release-simulation.sh \
  test-release-workflow-contract.sh

echo "Release script fixtures passed."
