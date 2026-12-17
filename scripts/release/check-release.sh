#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readiness_validator="${READINESS_VALIDATOR:-$script_dir/validate-release-readiness.sh}"

"$readiness_validator"

if [[ -n "${QUALITY_RUNNER:-}" ]]; then
  "$QUALITY_RUNNER" gate release
else
  cargo xtask check gate release
fi
