set working-directory := '../..'
set windows-shell := ["sh", "-cu"]

# Installs the pinned toolchain and fetches dependencies; a new checkout runs the script directly.
bootstrap:
    bash scripts/setup/bootstrap.sh

# Checks for the pinned toolchain with clippy and rustfmt, git, and just.
doctor:
    cargo xtask setup doctor
