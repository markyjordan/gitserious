//! gitserious's shell completions, from the same command line `gitserious` parses.

use std::io;
use std::path::{Path, PathBuf};

use crate::kit::completions;

/// Writes a completion script for each shell into `out`, returning their paths.
pub fn build(out: &Path) -> io::Result<Vec<PathBuf>> {
    completions::write(&gitserious_cli::command(), "gitserious", out)
}
