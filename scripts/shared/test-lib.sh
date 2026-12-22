#!/usr/bin/env bash
# Shared shell fixture runner helpers. Source from scripts/<stage>/tests/run.sh.

run_bash_fixtures() {
  local test_dir="$1"
  shift
  local fixture
  for fixture in "$@"; do
    bash "$test_dir/$fixture"
  done
}
