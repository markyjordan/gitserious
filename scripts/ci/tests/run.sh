#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

fixtures=(
  test-zizmor-runner.sh
  test-check-compiled-sources.sh
  test-check-dead-code.sh
  test-check-crate-dependencies.sh
  test-run-quality.sh
  test-run-rust-quality.sh
)

for fixture in "${fixtures[@]}"; do
  bash "$test_dir/$fixture"
done

echo "CI script fixtures passed."
