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
    let cargo = &checkout.cargo;
    match component {
        Component::Rust => rust(checkout),
        Component::Drift => super::drift(checkout.runner, checkout.root, checkout.os, checkout.ci),
        Component::Fmt => cargo.fmt_check(),
        Component::Lint => cargo.clippy(),
        Component::Test => cargo.test(checkout.target),
        Component::Package => cargo.package(),
    }
}

/// Checks that crates depend only as the architecture allows, that the workspace builds for
/// every target and feature, and that some build compiles every source; on Linux also that
/// nothing is dead.
fn rust(checkout: &Checkout<'_>) -> Result<(), String> {
    let cargo = checkout.cargo.program();
    println!("{}", super::deps(checkout.runner, cargo)?);
    checkout.cargo.check()?;
    println!("{}", super::compiled_sources(checkout.runner, cargo)?);
    if checkout.os.checks_dead_code_and_man() {
        println!("{}", super::dead_code(checkout.runner, cargo)?);
    } else {
        println!("Skipping the dead-code check; it runs on the Linux leg.");
    }
    Ok(())
}
