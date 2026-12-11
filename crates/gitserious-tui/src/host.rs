//! What the session takes from the machine it runs on, read once when it starts.

use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct HostContext {
    /// The user's home directory, which screens shorten to `~`.
    pub(crate) home: Option<PathBuf>,
}

impl HostContext {
    pub(crate) fn system() -> Self {
        Self {
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|home| home.is_absolute()),
        }
    }
}
