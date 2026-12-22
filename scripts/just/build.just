set working-directory := '../..'
set windows-shell := ["sh", "-cu"]
set positional-arguments
# Builds every workspace member with the pinned toolchain.
bin:
    cargo xtask build bin

# Runs gitserious with ARGS, built with the pinned toolchain.
run *args:
    cargo xtask build run -- "$@"

# Draws the brand assets under assets/brand from the TUI Home wordmark.
brand:
    cargo xtask build brand

# Writes a completion script per shell to target/completions, or to DIR with `--out DIR`.
completions *args:
    cargo xtask build completions "$@"

# Writes the man pages to target/man/man1, or below DIR with `--out DIR`.
man *args:
    cargo xtask build man "$@"
