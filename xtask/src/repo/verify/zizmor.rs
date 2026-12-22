//! GitHub Actions workflow security audit (`cargo xtask verify security zizmor`).

use std::ffi::OsStr;

use crate::kit::cmd::Cmd;
use crate::kit::tools;

use crate::repo::policy;

/// How zizmor reaches GitHub.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Online {
    /// Online audits run with the token in `GH_TOKEN` or `GITHUB_TOKEN`.
    WithToken,
    /// No token is set; online audits cannot run.
    NoToken,
    /// Online audits are skipped on request, so the result is partial.
    Offline,
}

pub(super) fn run(runner: &dyn Cmd, online: Online) -> Result<(), String> {
    let mut args = [
        "--pedantic",
        "--min-confidence",
        "medium",
        "--min-severity",
        "medium",
        "--collect",
        "all",
    ]
    .map(OsStr::new)
    .to_vec();
    match online {
        Online::WithToken => eprintln!("zizmor: authenticated ONLINE audit"),
        Online::NoToken => {
            return Err(
                "an online zizmor audit needs GH_TOKEN or GITHUB_TOKEN; pass \
                 --offline only for partial verification"
                    .to_owned(),
            );
        }
        Online::Offline => {
            eprintln!("zizmor: OFFLINE / PARTIAL; online audits are excluded");
            args.push(OsStr::new("--offline"));
        }
    }
    args.extend(["--config", ".github/zizmor.yml", "."].map(OsStr::new));
    tools::run(runner, &policy::ZIZMOR, &args)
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
    fn zizmor_runs_online_with_a_token_and_offline_only_on_request() {
        let zizmor = || Fake::new(vec![("zizmor", says("zizmor 1.30.0\n"))]);
        let audit = "zizmor --pedantic --min-confidence medium --min-severity medium \
                     --collect all";

        let runner = zizmor();
        assert_eq!(run(&runner, Online::WithToken), Ok(()));
        assert_eq!(
            runner.calls(),
            [
                "zizmor --version".to_owned(),
                format!("{audit} --config .github/zizmor.yml ."),
            ]
        );

        let runner = zizmor();
        assert_eq!(run(&runner, Online::Offline), Ok(()));
        assert_eq!(
            runner.calls()[1],
            format!("{audit} --offline --config .github/zizmor.yml .")
        );

        let runner = zizmor();
        assert!(run(&runner, Online::NoToken).is_err());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn zizmor_must_be_the_release_ci_pins() {
        let runner = Fake::new(vec![("zizmor", says("zizmor 1.31.1\n"))]);

        assert_eq!(
            run(&runner, Online::Offline),
            Err("zizmor 1.31.1 is not the pinned 1.30.0; install zizmor 1.30.0".to_owned())
        );
    }
}
