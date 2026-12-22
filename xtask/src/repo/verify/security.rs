//! Supply-chain security checks (`cargo xtask verify security`).

use std::ffi::OsStr;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::Cmd;

use super::cli::Security;
use super::zizmor::{self, Online};

pub(super) fn run(
    cargo: &Cargo<'_>,
    runner: &dyn Cmd,
    check: Security,
    online: Online,
) -> Result<(), String> {
    match check {
        Security::Audit => {
            if !runner
                .run(
                    cargo.program(),
                    &[OsStr::new("audit"), OsStr::new("--version")],
                )
                .is_ok_and(|output| output.success)
            {
                return Err("missing cargo-audit; install the version pinned in \
                     dependency-security.yml and add it to PATH"
                    .to_owned());
            }
            cargo.audit()
        }
        Security::Zizmor => zizmor::run(runner, online),
    }
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn ok() -> Output {
        Output {
            success: true,
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    fn failing() -> Output {
        Output {
            success: false,
            ..ok()
        }
    }

    #[test]
    fn the_audit_needs_cargo_audit() {
        let present = Fake::new(vec![("cargo", ok())]);
        let missing = Fake::new(vec![("cargo", failing())]);

        assert_eq!(
            run(
                &Cargo::new(&present, "cargo"),
                &present,
                Security::Audit,
                Online::NoToken
            ),
            Ok(())
        );
        assert_eq!(
            present.calls(),
            ["cargo audit --version", "cargo audit --file Cargo.lock"]
        );
        assert_eq!(
            run(
                &Cargo::new(&missing, "cargo"),
                &missing,
                Security::Audit,
                Online::NoToken
            ),
            Err(
                "missing cargo-audit; install the version pinned in dependency-security.yml \
                 and add it to PATH"
                    .to_owned()
            )
        );
        assert_eq!(missing.calls(), ["cargo audit --version"]);
    }
}
