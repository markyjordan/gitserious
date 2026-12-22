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

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    #[test]
    fn required_tools_pass_when_versions_meet_policy() {
        let runner = Fake::new(vec![
            ("git", says("git version 2.47.1\n")),
            ("just", says("just 1.59.0\n")),
        ]);

        assert_eq!(
            check(&runner),
            vec![
                Ok("git version 2.47.1".to_owned()),
                Ok("just 1.59.0".to_owned()),
            ]
        );
    }
}
