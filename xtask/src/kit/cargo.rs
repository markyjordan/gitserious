//! Cargo commands on the workspace that holds this crate.

use std::path::{Path, PathBuf};

/// The workspace root: the folder above this crate's own.
pub fn workspace_root() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask.parent().unwrap_or(xtask).to_path_buf()
}
