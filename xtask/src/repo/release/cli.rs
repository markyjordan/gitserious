//! `cargo xtask release` CLI definitions.

use clap::Subcommand;

#[derive(Clone, Copy, Debug, Subcommand)]
pub enum Task {
    /// Accept or refuse a release request: `RELEASE_TAG`, `RELEASE_MODE`, `EVENT_NAME`, `RELEASE_REF`.
    Request,
    /// Accept or refuse a request to cut `release/X.Y`: `VERSION_FAMILY`, `BASE_REF`,
    /// `DEFAULT_BRANCH`, `EVENT_NAME`, `REQUEST_REF`.
    PrepareRequest,
    /// Cut `release/VERSION_FAMILY` from `BASE_REF` on GitHub.
    Prepare,
    /// Check the checkout can be released: `RELEASE_TAG` or `RELEASE_REF`, `RELEASE_MODE`.
    Readiness,
    /// Check readiness, then run the release gate.
    Check,
    /// Print each publishable crate and its version, in the order to publish them.
    ListPublishable,
    /// Build and archive gitserious for `TARGET` as `ARCHIVE_FORMAT` in `OUTPUT_DIR`.
    Binary,
    /// Assemble the release bundle for `RELEASE_TAG` from `BINARY_ARTIFACT_DIR` into
    /// `ARTIFACT_DIR`.
    Bundle,
    /// Verify the release bundle in `ARTIFACT_DIR` for `RELEASE_TAG` and `RELEASE_MODE`.
    VerifyBundle,
    /// Append the bundle's authorization state to `GITHUB_STEP_SUMMARY`, for
    /// `RELEASE_SOURCE_REF`.
    Summary,
    /// Publish the bundle for release candidate `RELEASE_TAG` as a GitHub prerelease in
    /// `GITHUB_REPOSITORY`.
    PublishCandidate,
    /// Publish the bundle for stable `RELEASE_TAG` to crates.io, then as a GitHub release in
    /// `GITHUB_REPOSITORY`.
    PublishStable,
    /// Check stable `RELEASE_TAG`'s GitHub Release (`RELEASE_METADATA_FILE`) is the one
    /// `MANIFEST_FILE` was built for, at `TAG_COMMIT` in `SOURCE_REPOSITORY`.
    HomebrewRelease,
    /// Open or update the tap pull request for stable `RELEASE_TAG` in the `TAP_DIR`
    /// checkout, from `MANIFEST_FILE` and the assets in `ASSET_DIR`.
    HomebrewTap,
}
