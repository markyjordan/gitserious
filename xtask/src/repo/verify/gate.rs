//! Gate orchestration for `cargo xtask verify`.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::Cmd;

use crate::repo::policy::{Component, Gate, Os};

/// What every Rust check runs with.
pub struct Checkout<'a> {
    pub runner: &'a dyn Cmd,
    /// The pinned toolchain's Cargo.
    pub cargo: Cargo<'a>,
    /// The workspace root.
    pub root: &'a Path,
    pub os: Os,
    pub ci: bool,
    /// The target triple the tests build for, when not the host.
    pub target: Option<&'a OsStr>,
}

/// Runs each of the gate's components in order.
pub fn gate(checkout: &Checkout<'_>, gate: Gate) -> Result<(), String> {
    gate.components()
        .iter()
        .try_for_each(|component| run(checkout, *component))
}

pub fn run(checkout: &Checkout<'_>, component: Component) -> Result<(), String> {
    match component {
        Component::Rust => super::rust::run(checkout),
        Component::Drift => super::drift(checkout.runner, checkout.root, checkout.os, checkout.ci),
        Component::Fmt => super::fmt::run(checkout),
        Component::Lint => super::clippy::run(checkout),
        Component::Test => super::test::run(checkout),
        Component::Package => super::package::run(checkout),
    }
}
