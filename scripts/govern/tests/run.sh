#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/shared/test-lib.sh
source "$test_dir/../../shared/test-lib.sh"

run_bash_fixtures "$test_dir" \
  test-strict-workflows.sh \
  test-maintainer-registry.sh \
  test-maintainer-signatures.sh \
  test-report-trusted-automation-status.sh \
  test-require-job-results.sh \
  test-trusted-automation-review.sh \
  test-validate-ref-policy.sh

python3 "$test_dir/test-reconcile-trusted-automation-review.py"

echo "Governance script fixtures passed."
