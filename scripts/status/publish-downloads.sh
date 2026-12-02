#!/usr/bin/env bash
set -euo pipefail

: "${GH_TOKEN:?GH_TOKEN must hold a token that can push the status branch}"
: "${GITHUB_REPOSITORY:?GITHUB_REPOSITORY must name the OWNER/REPO to count}"

# A leaked GIT_DIR or GIT_WORK_TREE would point every command below at the
# caller's repository instead of the scratch clone.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
remote="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY}.git"
branch=status
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
status_dir="$work/status"

gh api --paginate --slurp "repos/${GITHUB_REPOSITORY}/releases?per_page=100" \
  >"$work/releases.json"
curl -fsS --proto '=https' --retry 3 \
  --user-agent "gitserious-status (https://github.com/${GITHUB_REPOSITORY})" \
  https://crates.io/api/v1/crates/gitserious >"$work/crate.json"
python3 "$script_dir/count-downloads.py" "$work/releases.json" "$work/crate.json" \
  >"$work/downloads.json"

# The helper reads GH_TOKEN when git asks, so the token never enters argv or
# a credential file.
# shellcheck disable=SC2016
token_helper='!f() { test "$1" = get && printf "username=x-access-token\npassword=%s\n" "$GH_TOKEN"; }; f'
status_git() {
  git -C "$status_dir" -c credential.helper= -c "credential.helper=$token_helper" "$@"
}

git init -q -b "$branch" "$status_dir"
if status_git ls-remote --exit-code --heads "$remote" "refs/heads/$branch" >/dev/null; then
  status_git fetch -q "$remote" "refs/heads/$branch"
  status_git reset -q --hard FETCH_HEAD
else
  ls_remote_status=$?
  # 2 means the remote answered without the branch; anything else is an error.
  [[ "$ls_remote_status" == 2 ]] || exit "$ls_remote_status"
  echo "Creating the $branch branch."
fi

cp "$work/downloads.json" "$status_dir/downloads.json"
status_git add downloads.json
message="$(python3 -c 'import json, sys; print(json.load(sys.stdin)["message"])' \
  <"$work/downloads.json")"
if status_git diff --cached --quiet; then
  echo "Downloads unchanged at ${message}; nothing to publish."
  exit 0
fi

status_git \
  -c user.name='github-actions[bot]' \
  -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
  commit -q -m "Update downloads to ${message}"
status_git push -q "$remote" "HEAD:refs/heads/$branch"
echo "Published downloads ${message} to ${branch}."
