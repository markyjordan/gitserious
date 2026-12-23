set working-directory := '../..'
set windows-shell := ["sh", "-cu"]
set positional-arguments

# Prints the tree under PATH, or the repository root. Run `just tools tree -h` for options.
tree *args:
    @cargo xtask tools tree "$@"
