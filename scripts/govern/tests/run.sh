#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

fixtures=(
  test-strict-workflows.sh
  test-prerequisite-errors.sh
  test-maintainer-registry.sh
  test-maintainer-signatures.sh
  test-report-trusted-automation-status.sh
  test-require-job-results.sh
  test-trusted-automation-review.sh
  test-validate-ref-policy.sh
)

for fixture in "${fixtures[@]}"; do
  bash "$test_dir/$fixture"
done

python3 "$test_dir/test-reconcile-trusted-automation-review.py"

echo "Governance script fixtures passed."
