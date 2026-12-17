#!/usr/bin/env bash
# Cargo for the release simulation: answers as a three-crate workspace would, builds
# stand-in binaries, and keeps which crates are published in $SIMULATION_STATE.
set -euo pipefail
printf 'cargo %s\n' "$*" >>"${SIMULATION_LOG:?}"
state="${SIMULATION_STATE:?}"

flag_value() {
  local flag="$1"
  shift
  while (($#)); do
    if [[ "$1" == "$flag" ]]; then
      printf '%s\n' "$2"
      return
    fi
    shift
  done
}

case "${1:-}" in
  --version)
    printf 'cargo %s\n' "${FIXTURE_RUST_PIN:?}"
    ;;
  metadata)
    cat <<'JSON'
{"workspace_members":["core 0.1.0","app 0.1.0","cli 0.1.0"],"packages":[{"id":"core 0.1.0","name":"gitserious-core","version":"0.1.0","source":null,"publish":null},{"id":"app 0.1.0","name":"gitserious-app","version":"0.1.0","source":null,"publish":null},{"id":"cli 0.1.0","name":"gitserious","version":"0.1.0","source":null,"publish":null}],"resolve":{"nodes":[{"id":"core 0.1.0","dependencies":[],"deps":[]},{"id":"app 0.1.0","dependencies":["core 0.1.0"],"deps":[{"pkg":"core 0.1.0"}]},{"id":"cli 0.1.0","dependencies":["app 0.1.0","core 0.1.0"],"deps":[{"pkg":"app 0.1.0"},{"pkg":"core 0.1.0"}]}]}}
JSON
    ;;
  build)
    target="$(flag_value --target "$@")"
    suffix=""
    [[ "$target" != *windows* ]] || suffix=.exe
    mkdir -p "target/$target/release"
    printf '#!/bin/sh\necho "gitserious 0.1.0 (%s)"\n' "$target" >"target/$target/release/gitserious$suffix"
    chmod +x "target/$target/release/gitserious$suffix"
    ;;
  xtask)
    out="$(flag_value --out "$@")"
    case "$2 $3" in
      "build man")
        mkdir -p "$out/man1"
        printf '.TH GITSERIOUS 1\n' >"$out/man1/gitserious.1"
        printf '.TH GITSERIOUS-COMMIT 1\n' >"$out/man1/gitserious-commit.1"
        ;;
      "build completions")
        mkdir -p "$out"
        for script in gitserious.bash _gitserious gitserious.fish _gitserious.ps1; do
          printf '# %s completions\n' "$script" >"$out/$script"
        done
        ;;
      "check gate")
        ;;
      *) exit 2 ;;
    esac
    ;;
  package)
    package="$(flag_value -p "$@")"
    if [[ -z "$package" ]]; then
      printf '%s\n' Cargo.toml Cargo.lock README.md src/lib.rs
    else
      # The same bytes publish recorded, as a crate packaged twice is identical.
      mkdir -p target/package
      printf 'crate %s 0.1.0\n' "$package" >"target/package/${package}-0.1.0.crate"
    fi
    ;;
  info)
    grep -Fx "${2%@*}" "$state/indexed" >/dev/null 2>&1
    ;;
  publish)
    package="$(flag_value -p "$@")"
    if [[ " $* " != *" --dry-run "* ]]; then
      printf '%s\n' "$package" >>"$state/indexed"
      printf 'crate %s 0.1.0\n' "$package" | shasum -a 256 | awk '{print $1}' \
        >"$state/checksum-$package"
    fi
    ;;
  *)
    exit 2
    ;;
esac
