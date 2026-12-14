#!/usr/bin/env bash
set -euo pipefail
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
fixture="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$fixture"' EXIT
fake_bin="$fixture/bin"
mkdir -p "$fake_bin" "$fixture/repo"
script_dir="$root/scripts/release"
# shellcheck source=scripts/release/tests/toolchain-fixture.sh
source "$script_dir/tests/toolchain-fixture.sh"
cat >"$CARGO" <<'SH'
#!/usr/bin/env bash
if [[ "$1" == --version ]]; then echo "cargo $FIXTURE_RUST_PIN"; else printf '%s\n' "$*" >>"$CARGO_LOG"; fi
SH
chmod +x "$CARGO"
export CARGO_LOG="$fixture/cargo.log"
git -C "$fixture/repo" init -q
touch "$fixture/repo/Cargo.lock"

run_tests() {
  : >"$CARGO_LOG"
  (cd "$fixture/repo" && env "$@" bash "$root/scripts/ci/run-rust-quality.sh" test)
}

host_commands='test --locked --workspace --all-targets --all-features
test --locked --workspace --doc'

run_tests -u TARGET
[[ "$(cat "$CARGO_LOG")" == "$host_commands" ]] || {
  echo "test mode without TARGET ran: $(cat "$CARGO_LOG")" >&2
  exit 1
}

# A matrix row without a target exports TARGET as an empty string.
run_tests TARGET=
[[ "$(cat "$CARGO_LOG")" == "$host_commands" ]] || {
  echo "test mode with an empty TARGET ran: $(cat "$CARGO_LOG")" >&2
  exit 1
}

run_tests TARGET=x86_64-unknown-linux-musl
[[ "$(cat "$CARGO_LOG")" == "test --locked --workspace --all-targets --all-features --target x86_64-unknown-linux-musl
test --locked --workspace --doc --target x86_64-unknown-linux-musl" ]] || {
  echo "test mode did not forward TARGET: $(cat "$CARGO_LOG")" >&2
  exit 1
}

echo 'Rust test-mode target fixtures passed.'
