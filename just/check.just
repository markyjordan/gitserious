set working-directory := '..'
set windows-shell := ["sh", "-cu"]
set positional-arguments
# Runs everything a merge into TARGET (dev, main, or release) requires of Rust.
gate target='dev':
    bash "scripts/ci/check-merge-into-$1.sh"

# Runs locked Cargo metadata and cargo check for every target and feature.
rust:
    bash scripts/ci/run-quality.sh check

# Checks formatting.
fmt:
    bash scripts/ci/run-quality.sh fmt

# Runs Clippy with warnings denied.
lint:
    bash scripts/ci/run-quality.sh lint

# Runs the workspace tests and doctests.
test:
    bash scripts/ci/run-quality.sh test

# Lints the man pages with mandoc, else groff.
man:
    cargo xtask check man

# Runs every shell and Python fixture suite under scripts/.
fixtures:
    bash scripts/setup/tests/run.sh
    bash scripts/govern/tests/run.sh
    bash scripts/ci/tests/run.sh
    bash scripts/release/tests/run.sh
    bash scripts/status/tests/run.sh
    bash scripts/archive/test-build-topic-archive.sh
