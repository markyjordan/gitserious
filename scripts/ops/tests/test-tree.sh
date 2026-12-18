#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fixture_dir="$(mktemp -d)"
trap 'rm -rf "$fixture_dir"' EXIT

# tree.sh lists from the folder two above it, so a copy lists this fake repository.
root="$fixture_dir/repo"
mkdir -p "$root/scripts/ops"
cp "$script_dir/tree.sh" "$root/scripts/ops/tree.sh"
for path in docs/eng/a.md docs/product/b.md apps/eng/c.md src/main.rs crates/ui/src/view.rs \
  .env .git/HEAD .git/refs/heads/dev .idea/workspace.xml .github/workflows/ci.yml \
  target/debug/gitserious node_modules/m/index.js build/out.txt; do
  mkdir -p "$(dirname "$root/$path")"
  touch "$root/$path"
done

output="$fixture_dir/output"
error="$fixture_dir/error"
calls="$fixture_dir/calls"

# The script runs with only these programs, so a case picks eza, tree, or find.
tools="$fixture_dir/tools"
eza_bin="$fixture_dir/eza-bin"
tree_bin="$fixture_dir/tree-bin"
mkdir -p "$tools" "$eza_bin" "$tree_bin"
for tool in awk bash cat dirname find sort; do
  ln -s "$(command -v "$tool")" "$tools/$tool"
done
for fake in eza tree; do
  cat >"$fixture_dir/$fake-bin/$fake" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "${0##*/} $*" >>"${CALLS:?}"
[[ -z "${FAKE_LISTING:-}" ]] || cat "$FAKE_LISTING"
EOF
  chmod +x "$fixture_dir/$fake-bin/$fake"
done

fail() {
  echo "$1" >&2
  exit 1
}

run_tree() {
  : >"$calls"
  (
    cd "$fixture_dir"
    env -i HOME="$fixture_dir" CALLS="$calls" "$@"
  ) >"$output" 2>"$error"
}

# Runs `tree.sh ARGS` with PROGRAMS first on PATH, after any NAME=VALUE settings.
tree_with() {
  local programs="$1"
  shift
  local settings=()
  while [[ "${1:-}" == *=* ]]; do
    settings+=("$1")
    shift
  done
  run_tree PATH="${programs}${programs:+:}$tools" ${settings[@]+"${settings[@]}"} \
    bash "$root/scripts/ops/tree.sh" "$@"
}

expect_call() {
  local expected="$1"
  shift
  tree_with "$eza_bin:$tree_bin" "$@" || fail "Expected tree $* to pass: $(cat "$error")"
  [[ "$(cat "$calls")" == "$expected" ]] ||
    fail "tree $*: expected ${expected}, got $(cat "$calls")"
}

expect_refusal() {
  local expected="$1"
  shift
  if tree_with "$eza_bin" "$@"; then
    fail "Expected tree $* to fail"
  fi
  [[ "$(cat "$error")" == "$expected" ]] ||
    fail "tree $*: expected ${expected}, got $(cat "$error")"
  [[ ! -s "$calls" && ! -s "$output" ]] || fail "tree $* listed something while failing"
}

# The backticks are the usage text's own.
# shellcheck disable=SC2016
usage='usage:
  `tree.sh [-a] [--no-ignore] [path]`
  `tree.sh -h | --help`

options:
  -a            Show hidden files and directories (dotfiles)
  --no-ignore   Disable all ignore globs for this run

examples:
  `just ops tree`
  `just ops tree -a`
  `just ops tree --no-ignore`
  `just ops tree docs/eng`
  `just ops tree -a docs/eng`
  `TREE_NO_IGNORE=1 just tree apps`'

for flag in -h --help; do
  tree_with "$eza_bin" "$flag" || fail "Expected tree ${flag} to pass"
  [[ "$(cat "$output")" == "$usage" && ! -s "$calls" ]] || fail "tree ${flag} printed no usage"
done

hidden='.git|.gradle|.idea'
generated='node_modules|target|build|dist|coverage|out|debug'

# eza draws the tree when installed, with the ignores and hidden files each option asks for.
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ."
expect_call "eza --tree ." --no-ignore
expect_call "eza --tree --all ." -a --no-ignore
expect_call "eza --tree ." TREE_NO_IGNORE=1
expect_call "eza --tree ." TREE_NO_IGNORE=true
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ." TREE_NO_IGNORE=yes
expect_call "eza --tree --ignore-glob *.md ." 'TREE_IGNORE_GLOB=*.md'
expect_call "eza --tree --all --ignore-glob *.md ." 'TREE_IGNORE_GLOB=*.md' -a
expect_call "eza --tree ." 'TREE_IGNORE_GLOB=*.md' --no-ignore

# A path is a folder from the root, else the one folder whose name or end it is,
# with any wrapping quotes dropped.
expect_call "eza --tree --ignore-glob ${hidden}|${generated} docs/eng" docs/eng
expect_call "eza --tree --ignore-glob ${hidden}|${generated} src/main.rs" src/main.rs
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ./docs/product" product
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ./crates/ui/src" ui/src
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ./docs/product" '"product"'
expect_call "eza --tree --ignore-glob ${hidden}|${generated} ./docs/product" "'product'"

# With -a, eza lists hidden files and the script hides what .git, .gradle, and .idea hold.
printf '%s\n' . \
  $'├── \e[1;34m.git\e[0m' '│   ├── HEAD' '│   └── refs' '│       └── heads' \
  '├── .github' '│   └── workflows' '│       └── ci.yml' \
  $'├── \e[1;34m.idea\e[0m' '│   └── workspace.xml' \
  '└── src' '    └── main.rs' >"$fixture_dir/listing"
tree_with "$eza_bin" FAKE_LISTING="$fixture_dir/listing" -a || fail "Expected tree -a to pass"
[[ "$(cat "$calls")" == "eza --tree --all --color=always --ignore-glob ${generated} ." ]] ||
  fail "tree -a: unexpected eza call $(cat "$calls")"
[[ "$(cat "$output")" == "$(printf '%s\n' . \
  $'├── \e[1;34m.git\e[0m' \
  '├── .github' '│   └── workflows' '│       └── ci.yml' \
  $'├── \e[1;34m.idea\e[0m' \
  '└── src' '    └── main.rs')" ]] ||
  fail "tree -a did not collapse .git and .idea: $(cat "$output")"

# Without eza, tree draws it, and -a shows what .git and .idea hold.
tree_with "$tree_bin" || fail "Expected tree without eza to pass"
[[ "$(cat "$calls")" == "tree -I ${hidden}|${generated} ." ]] ||
  fail "Unexpected tree call $(cat "$calls")"
tree_with "$tree_bin" -a || fail "Expected tree -a without eza to pass"
[[ "$(cat "$calls")" == "tree -a -I ${generated} ." ]] ||
  fail "Unexpected tree -a call $(cat "$calls")"

# Without either, find lists each path.
tree_with "" docs || fail "Expected tree with find to pass"
[[ "$(sort "$output")" == $'docs\ndocs/eng\ndocs/eng/a.md\ndocs/product\ndocs/product/b.md' ]] ||
  fail "Unexpected find listing: $(cat "$output")"
tree_with "" -a . || fail "Expected tree -a with find to pass"
[[ "$(sort "$output")" == "$(printf '%s\n' . ./.env ./.git ./.github ./.github/workflows \
  ./.github/workflows/ci.yml ./.idea ./apps ./apps/eng ./apps/eng/c.md ./crates ./crates/ui ./crates/ui/src ./crates/ui/src/view.rs ./docs ./docs/eng \
  ./docs/eng/a.md ./docs/product ./docs/product/b.md ./scripts ./scripts/ops \
  ./scripts/ops/tree.sh ./src ./src/main.rs | sort)" ]] ||
  fail "Unexpected find -a listing: $(cat "$output")"

expect_refusal "error: unknown flag \`-x\`
${usage}" -x
expect_refusal "error: expected one path argument, got \`docs\` and \`src\`
help: use a single slash-delimited path, for example: \`just ops tree docs/product\`" docs src
expect_refusal "error: no such path \`missing\`" missing
# The ambiguity exits only the command substitution that found it, so the
# script goes on to say the path does not exist.
expect_refusal "error: ambiguous path \`eng\`
help: choose one of these matches:
 - ./apps/eng
 - ./docs/eng
error: no such path \`eng\`" eng

echo "Tree fixtures passed."
