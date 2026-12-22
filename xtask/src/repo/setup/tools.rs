//! Required external tool checks for `cargo xtask setup`.

use crate::kit::cmd::Cmd;
use crate::kit::tools;

use crate::repo::policy;

pub(super) fn check(runner: &dyn Cmd) -> Vec<Result<String, String>> {
    policy::REQUIRED_TOOLS
        .iter()
        .map(|tool| tools::require(runner, tool))
        .collect()
}
