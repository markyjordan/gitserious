//! `cargo xtask build` CLI definitions.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::Subcommand;

use crate::kit::cargo::workspace_root;

#[derive(Debug, Subcommand)]
pub enum Task {
    /// Build every workspace member with the pinned toolchain.
    Bin,
    /// Run gitserious, built with the pinned toolchain, on this terminal.
    Run {
        /// Arguments for gitserious.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Draw the brand assets under assets/brand from the TUI Home wordmark.
    Brand,
    /// Write a shell completion script for bash, zsh, fish, and PowerShell.
    Completions {
        /// The folder that gets one script per shell.
        #[arg(long, value_name = "DIR", default_value_os_t = target("completions"))]
        out: PathBuf,
    },
    /// Write gitserious's man pages, one for each page `gitserious help` shows.
    Man {
        /// The folder that gets `man1/`, as a MANPATH entry does.
        #[arg(long, value_name = "DIR", default_value_os_t = target("man"))]
        out: PathBuf,
    },
}

impl Task {
    /// Resolves caller-relative output paths before entering the workspace root.
    pub fn resolve_paths(&mut self) -> Result<(), String> {
        if let Self::Man { out } | Self::Completions { out } = self {
            *out = std::path::absolute(&*out)
                .map_err(|error| format!("cannot resolve {}: {error}", out.display()))?;
        }
        Ok(())
    }
}

/// `name` in the workspace's `target` folder, wherever `cargo xtask` runs from.
fn target(name: &str) -> PathBuf {
    workspace_root().join("target").join(name)
}
