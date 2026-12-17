#!/usr/bin/env bash
# gh for the release simulation: records each call and remembers created releases in
# $SIMULATION_STATE, answering `release view` as GitHub would.
set -euo pipefail
printf 'gh %s\n' "$*" >>"${SIMULATION_LOG:?}"
state="${SIMULATION_STATE:?}"

# A body file is gone once the caller exits, so its text goes in the log.
arguments=("$@")
for index in "${!arguments[@]}"; do
  if [[ "${arguments[index]}" == --body-file ]]; then
    sed 's/^/  | /' "${arguments[index + 1]}" >>"$SIMULATION_LOG"
  fi
done

case "${1:-} ${2:-}" in
  "release view")
    [[ -f "$state/release-$3" ]] || exit 1
    if [[ " $* " == *" --json "* ]]; then
      cat "$state/release-$3"
    fi
    ;;
  "release create")
    tag="$3"
    prerelease=false
    [[ " $* " != *" --prerelease "* ]] || prerelease=true
    printf '{"tagName":"%s","isDraft":false,"isPrerelease":%s,"url":"https://github.com/%s/releases/tag/%s"}\n' \
      "$tag" "$prerelease" "${GITHUB_REPOSITORY:?}" "$tag" >"$state/release-$tag"
    ;;
  "api --method")
    branch="$(printf '%s\n' "$*" | sed -E 's#.*ref=refs/heads/([^ ]+).*#\1#')"
    : >"$state/branch-${branch//\//-}"
    ;;
  api*)
    branch="${2#*/git/ref/heads/}"
    [[ -f "$state/branch-${branch//\//-}" ]]
    ;;
  "pr list")
    ;;
  "pr create")
    ;;
  *)
    ;;
esac
