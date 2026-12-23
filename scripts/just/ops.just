set working-directory := '../..'
set windows-shell := ["sh", "-cu"]
set positional-arguments

# Publishes the install count badge to the status branch.
downloads:
    cargo xtask ops downloads

# Archives a topic branch or pull request. Run `just ops archive-topic -h` for options.
archive-topic *args:
    cargo xtask ops archive-topic "$@"
