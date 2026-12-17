set working-directory := '..'
set windows-shell := ["sh", "-cu"]
set positional-arguments
# Runs everything a merge into TARGET (dev, main, or release) requires of Rust.
gate target='dev':
    cargo xtask check gate "$1"

# Checks that every target builds, every source compiles, and crates depend as allowed.
rust:
    cargo xtask check rust

# Checks formatting.
fmt:
    cargo xtask check fmt

# Runs Clippy with warnings denied.
lint:
    cargo xtask check lint

# Runs the workspace tests and doctests.
test:
    cargo xtask check test

# Builds for release and lists each package's files.
package:
    cargo xtask check package

# Audits the dependencies and workflows. Pass audit or zizmor for one, and --offline to skip online audits.
security *args:
    cargo xtask check security "$@"

# Lints the workflows and scripts and runs their fixtures. Pass a name for one check.
automation *args:
    cargo xtask check automation "$@"

# Checks that the brand assets match the TUI Home wordmark.
brand:
    cargo xtask check brand

# Writes the completions into a temporary folder and parses each with its shell.
completions:
    cargo xtask check completions

# Checks every generated file: brand assets, completions, and on Linux the man pages.
drift:
    cargo xtask check drift

# Lints the man pages with mandoc, else groff.
man:
    cargo xtask check man

# Runs every shell and Python fixture suite under scripts/.
fixtures:
    bash scripts/setup/tests/run.sh
    bash scripts/govern/tests/run.sh
    bash scripts/release/tests/run.sh
    bash scripts/status/tests/run.sh
    bash scripts/archive/test-build-topic-archive.sh
    bash scripts/ops/tests/test-tree.sh
