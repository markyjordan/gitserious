//! What the session takes from the machine it runs on, read once when it starts.

use std::path::PathBuf;

use super::clock::{Clock, SystemClock};

pub(crate) struct HostContext {
    /// The user's home directory, which screens shorten to `~`.
    pub(crate) home: Option<PathBuf>,
    pub(crate) clock: Box<dyn Clock>,
}

impl HostContext {
    pub(crate) fn system() -> Self {
        Self {
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|home| home.is_absolute()),
            clock: Box::new(SystemClock),
        }
    }
}

/// A host with no home directory, whose clock stands still.
#[cfg(test)]
impl Default for HostContext {
    fn default() -> Self {
        Self {
            home: None,
            clock: Box::new(super::clock::FakeClock::default()),
        }
    }
}
