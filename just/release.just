set working-directory := '..'
set windows-shell := ["sh", "-cu"]

# Checks release readiness, then runs the release quality gate.
readiness:
    bash scripts/release/check-release.sh
