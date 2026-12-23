//! Dead-code suppression and unused-pub check (`cargo xtask verify dead-code`).

use std::path::Path;

use crate::kit::cmd::Cmd;
use crate::kit::rust::dead_code;

use crate::repo::policy;

use super::unused_pub;

/// Checks that crate sources neither suppress dead-code warnings nor hold public items no
/// target uses, except the entries policy accepts.
pub(super) fn run(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let files = unused_pub::working_tree(runner)?;
    let sources: Vec<String> = files
        .iter()
        .filter(|path| {
            let parts: Vec<&str> = path.split('/').collect();
            parts.len() > 3 && parts[0] == "crates" && parts[2] == "src"
        })
        .cloned()
        .collect();
    let mut found = dead_code::suppressions(Path::new("."), &sources)
        .map_err(|error| format!("cannot read the sources: {error}"))?;
    found.extend(unused_pub::items(runner, cargo, &files)?);
    let errors = dead_code::compare(
        &found,
        policy::DEAD_CODE_ALLOWED,
        policy::DEAD_CODE_ALLOWLIST,
    );
    if errors.is_empty() {
        Ok(format!(
            "No dead-code suppressions or unused public items outside {}.",
            policy::DEAD_CODE_ALLOWLIST
        ))
    } else {
        Err(errors.join("\nerror: "))
    }
}
