#!/usr/bin/env bash
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

fixtures=(
  test-rust-setup-workflows.sh
  test-setup-rust-toolchain.sh
  test-rust-toolchain.sh
)

for fixture in "${fixtures[@]}"; do
  bash "$test_dir/$fixture"
done

echo "Setup script fixtures passed."
