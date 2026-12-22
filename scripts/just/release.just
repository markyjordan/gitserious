set working-directory := '../..'
set windows-shell := ["sh", "-cu"]

# Checks release readiness, then runs the release quality gate.
check:
    cargo xtask release check

# Checks release readiness alone: the shipped files, and for $RELEASE_TAG its branch, version, and notes.
readiness:
    cargo xtask release readiness

# Prints each publishable crate and its version, in the order to publish them.
list-publishable:
    cargo xtask release list-publishable

# Verifies the release bundle in $ARTIFACT_DIR (target/release-artifacts) for $RELEASE_TAG and $RELEASE_MODE.
verify-bundle:
    cargo xtask release verify-bundle
