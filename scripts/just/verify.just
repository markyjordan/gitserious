set working-directory := '../..'
set windows-shell := ["sh", "-cu"]
set positional-arguments

# Runs everything a merge into TARGET (dev, main, or release) requires of Rust.
gate target='dev':
    cargo xtask verify gate "$1"

# Checks that every target builds, every source compiles, and crates depend as allowed.
rust:
    cargo xtask verify rust

# Checks formatting.
fmt:
    cargo xtask verify fmt

# Runs Clippy with warnings denied.
lint:
    cargo xtask verify lint

# Runs the workspace tests and doctests.
test:
    cargo xtask verify test

# Builds for release and lists each package's files.
package:
    cargo xtask verify package

# Audits the dependencies and workflows. Pass audit or zizmor for one, and --offline to skip online audits.
security *args:
    cargo xtask verify security "$@"

# Lints the workflows and scripts and runs their fixtures. Pass a name for one check.
automation *args:
    cargo xtask verify automation "$@"

# Checks that the brand assets match the TUI Home wordmark.
brand:
    cargo xtask verify brand

# Writes the completions into a temporary folder and parses each with its shell.
completions:
    cargo xtask verify completions

# Checks every generated file: brand assets, completions, and on Linux the man pages.
drift:
    cargo xtask verify drift

# Lints the man pages with mandoc, else groff.
man:
    cargo xtask verify man

# Runs every shell and Python fixture suite under scripts/.
fixtures:
    bash scripts/setup/tests/run.sh
    bash scripts/govern/tests/run.sh
    bash scripts/release/tests/run.sh
