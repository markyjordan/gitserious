//! Gate targets, components, and host OS rules.

/// The branch a merge targets, which decides the checks it needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub enum Gate {
    Dev,
    Main,
    Release,
}

/// One part of a gate, each also its own `cargo xtask verify` task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Component {
    Rust,
    Drift,
    Fmt,
    Lint,
    Test,
    Package,
}

impl Gate {
    /// The components to run, in order. Main and release also build and package for release.
    pub fn components(self) -> &'static [Component] {
        use Component::{Drift, Fmt, Lint, Package, Rust, Test};
        match self {
            Self::Dev => &[Rust, Drift, Fmt, Lint, Test],
            Self::Main | Self::Release => &[Rust, Drift, Fmt, Lint, Test, Package],
        }
    }
}

/// The operating system, which decides the checks that run here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Os {
    Linux,
    Windows,
    Other,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Other
        }
    }

    /// The dead-code scan rebuilds the workspace several times, and the man pages are the same
    /// everywhere, so one OS is enough for both.
    pub fn checks_dead_code_and_man(self) -> bool {
        self == Self::Linux
    }
}
