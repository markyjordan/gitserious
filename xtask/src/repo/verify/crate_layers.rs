//! Workspace crate dependency layer check (`cargo xtask verify deps`).

use crate::kit::cmd::Cmd;
use crate::kit::rust::{self, crate_layers};

use crate::repo::policy;

/// Checks that every workspace crate depends only on what the architecture allows.
pub(super) fn run(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let workspace = rust::workspace(runner, cargo)?;
    let errors = crate_layers::check(&workspace.packages, &policy::CRATE_LAYERS, &workspace.root)
        .map_err(|error| format!("cannot read the sources: {error}"))?;
    if errors.is_empty() {
        Ok(format!(
            "Crate dependencies of {} workspace crates follow the architecture.",
            workspace.packages.len()
        ))
    } else {
        Err(errors.join("\nerror: "))
    }
}
