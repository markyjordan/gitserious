#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"

if [[ -d "$root/just" ]]; then
  echo "Expected root just/ directory to be retired in favor of scripts/just/" >&2
  exit 1
fi

modules=()
while IFS= read -r line; do
  if [[ "$line" =~ ^mod[[:space:]]+([A-Za-z0-9_-]+)[[:space:]]+\'([^\']+)\'$ ]]; then
    name="${BASH_REMATCH[1]}"
    rel_path="${BASH_REMATCH[2]}"
    if [[ "$rel_path" != scripts/just/*.just ]]; then
      echo "Expected module '$name' under scripts/just/, got '$rel_path'" >&2
      exit 1
    fi
    full_path="$root/$rel_path"
    if [[ ! -f "$full_path" ]]; then
      echo "Declared just module is missing: $rel_path" >&2
      exit 1
    fi
    grep -Fxq "set working-directory := '../..'" "$full_path" || {
      echo "Expected working-directory := '../..' in $rel_path" >&2
      exit 1
    }
    grep -Fxq 'set windows-shell := ["sh", "-cu"]' "$full_path" || {
      echo "Expected windows-shell setting in $rel_path" >&2
      exit 1
    }
    modules+=("$name")
  fi
done <"$root/justfile"

if ((${#modules[@]} == 0)); then
  echo "Expected at least one mod declaration in justfile" >&2
  exit 1
fi

command -v just >/dev/null || {
  echo "just is required to smoke-test justfile modules" >&2
  exit 1
}

listing="$(just --justfile "$root/justfile" --list --list-submodules)"
for name in "${modules[@]}"; do
  grep -Eq "^[[:space:]]+${name}:$" <<<"$listing" || {
    echo "Expected just --list --list-submodules to list module '$name'" >&2
    exit 1
  }
done

echo "Just module smoke fixtures passed."
