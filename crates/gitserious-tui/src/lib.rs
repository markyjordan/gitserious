//! Ratatui-backed terminal interaction adapters for gitserious.

#![allow(clippy::missing_errors_doc)]
#![allow(
    clippy::format_push_string,
    clippy::needless_pass_by_value,
    clippy::ref_option,
    clippy::semicolon_if_nothing_returned,
    clippy::too_many_lines,
    clippy::unnecessary_semicolon,
    clippy::unused_self
)]

mod adapter;
#[cfg(test)]
mod boundary_tests;
mod clipboard;
mod clock;
mod commit;
mod config;
mod help;
mod home;
mod host;
mod root;
mod runtime;
mod shared;
mod theme;
mod ui;

pub use adapter::RatatuiInteractiveUi;
pub use root::{Capabilities, InitialPage};
