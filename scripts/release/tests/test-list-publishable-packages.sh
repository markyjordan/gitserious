#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
lister="$script_dir/list-publishable-packages.py"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

# Metadata for packages given as "id:name:version:source:publish:dependency,...".
# source is "-" for a path package or "crates.io" for a registry one. publish is "-"
# for unset, "none" for publish = false, or a registry name. Each dependency is an id.
# An id ending in "!" lists its dependencies only in "deps", as newer Cargo writes.
metadata() {
  python3 - "$@" >"$fixture_dir/metadata.json" <<'PY'
import json
import sys

members, packages, nodes = [], [], []
for spec in sys.argv[1:]:
    package_id, name, version, source, publish, dependencies = spec.split(":")
    deps_only = package_id.endswith("!")
    package_id = package_id.rstrip("!")
    if source == "-":
        members.append(package_id)
    packages.append({
        "id": package_id,
        "name": name,
        "version": version,
        "source": None if source == "-" else "registry+https://github.com/rust-lang/crates.io-index",
        "publish": None if publish == "-" else [] if publish == "none" else [publish],
    })
    dependencies = [item for item in dependencies.split(",") if item]
    nodes.append({
        "id": package_id,
        "dependencies": [] if deps_only else dependencies,
        "deps": [{"pkg": item} for item in dependencies],
    })
print(json.dumps({"workspace_members": members, "packages": packages, "resolve": {"nodes": nodes}}))
PY
}

expect_order() {
  local name="$1" expected="$2" actual
  actual="$(python3 "$lister" "$fixture_dir/metadata.json")"
  if [[ "$actual" != "$expected" ]]; then
    echo "Publishable packages came out wrong for ${name}." >&2
    printf 'Expected:\n%s\nActual:\n%s\n' "$expected" "$actual" >&2
    exit 1
  fi
}

metadata "cli:gitserious:0.1.0:-:-:app,core" "app:gitserious-app:0.1.0:-:-:core" \
  "core:gitserious-core:0.1.0:-:-:"
expect_order "a diamond" $'gitserious-core\t0.1.0\ngitserious-app\t0.1.0\ngitserious\t0.1.0'

metadata "z:zeta:0.2.0:-:-:" "a:alpha:0.2.0:-:-:" "m:mu:0.2.0:-:-:"
expect_order "unrelated crates" $'alpha\t0.2.0\nmu\t0.2.0\nzeta\t0.2.0'

metadata "cli!:gitserious:0.1.0:-:-:core" "core:gitserious-core:0.1.0:-:-:"
expect_order "an edge listed only in deps" $'gitserious-core\t0.1.0\ngitserious\t0.1.0'

metadata "cli:gitserious:0.1.0:-:-:xtask,serde" "xtask:xtask:0.1.0:-:none:" \
  "serde:serde:1.0.0:crates.io:-:" \
  "core:gitserious-core:0.1.0:-:crates-io:"
expect_order "unpublishable, registry, and registry-named crates" \
  $'gitserious\t0.1.0\ngitserious-core\t0.1.0'

metadata
expect_order "an empty workspace" ""

metadata "a:alpha:0.1.0:-:-:b" "b:beta:0.1.0:-:-:a"
if python3 "$lister" "$fixture_dir/metadata.json" >/dev/null 2>"$fixture_dir/error"; then
  echo "Publishable packages accepted a dependency cycle." >&2
  exit 1
fi
grep -Fx "dependency cycle in publishable workspace packages" "$fixture_dir/error" >/dev/null || {
  echo "A dependency cycle was rejected without naming it:" >&2
  cat "$fixture_dir/error" >&2
  exit 1
}

echo "Publishable package order fixtures passed."
