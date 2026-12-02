#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

fixtures=(
  test-count-downloads.sh
  test-publish-downloads.sh
)

for fixture in "${fixtures[@]}"; do
  bash "$test_dir/$fixture"
done

echo "Status script fixtures passed."
