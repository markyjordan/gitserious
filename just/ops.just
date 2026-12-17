set working-directory := '..'
set windows-shell := ["sh", "-cu"]
set positional-arguments
# Prints the tree under PATH, or the repository root. Run `just ops tree -h` for options.
tree *args:
    @bash scripts/ops/tree.sh "$@"
