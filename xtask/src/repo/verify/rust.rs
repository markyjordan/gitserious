//! Workspace Rust check (`cargo xtask verify rust`).

use super::gate::Checkout;

/// Checks that crates depend only as the architecture allows, that the workspace builds for
/// every target and feature, and that some build compiles every source; on Linux also that
/// nothing is dead.
pub(super) fn run(checkout: &Checkout<'_>) -> Result<(), String> {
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
