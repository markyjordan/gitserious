set working-directory := '../..'
set windows-shell := ["sh", "-cu"]

# Installs the evals environment with uv.
setup:
    make -C evals setup

# Lints the evals code.
lint:
    make -C evals lint

# Checks the evals code's formatting.
format-check:
    make -C evals format-check

# Runs the evals tests.
test:
    make -C evals test

# Runs the evals smoke test.
smoke:
    make -C evals smoke
