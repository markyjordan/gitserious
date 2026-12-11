//! What the session takes from the machine it runs on, read once when it starts.

use std::path::PathBuf;

use crate::shared::paths::home_directory;

#[derive(Default)]
pub(crate) struct HostContext {
    /// The user's home directory, which screens shorten to `~`.
    pub(crate) home: Option<PathBuf>,
}

impl HostContext {
    pub(crate) fn system() -> Self {
        Self {
            home: home_directory(),
        }
    }
}
