set working-directory := '../..'
set windows-shell := ["sh", "-cu"]
set positional-arguments

# Publishes the install count badge to the status branch.
downloads:
    cargo xtask ops downloads

# Archives a topic branch or pull request. Run `just ops archive-topic -h` for options.
archive-topic *args:
    cargo xtask ops archive-topic "$@"

# Reruns a CI workflow run cancelled only by runner acquisition timeouts. Run `just ops rerun-queued-ci -h` for options.
rerun-queued-ci *args:
    cargo xtask ops rerun-queued-ci "$@"
