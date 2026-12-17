#!/usr/bin/env bash
# curl for the release simulation: answers crates.io's version lookup with the checksum
# the fake cargo recorded when it published the crate.
set -euo pipefail
printf 'curl %s\n' "$*" >>"${SIMULATION_LOG:?}"
url="${*: -1}"
package="$(printf '%s\n' "$url" | sed -E 's#.*/crates/([^/]+)/.*#\1#')"
checksum="$(cat "${SIMULATION_STATE:?}/checksum-$package")"
printf '{"version":{"checksum":"%s"}}\n' "$checksum"
