//! `cargo xtask check`: checks that change nothing in the repository. Each runs from the
//! workspace root and stops at its first failure.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::{self, Cmd};
use crate::kit::man::{self, Lint};

use super::build;
use super::policy::{Component, Gate, Os};

/// What every Rust check runs with.
pub struct Checkout<'a> {
    pub runner: &'a dyn Cmd,
    /// The pinned toolchain's Cargo.
    pub cargo: Cargo<'a>,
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
        Component::Fmt => cargo.fmt_check(),
        Component::Lint => cargo.clippy(),
        Component::Test => cargo.test(checkout.target),
        Component::Package => cargo.package(),
    }
}

/// Checks that the workspace builds for every target and feature, that every source is
/// compiled, that crates depend only as the architecture allows, and on Linux that nothing is
/// dead and the man pages lint clean.
fn rust(checkout: &Checkout<'_>) -> Result<(), String> {
    let runner = checkout.runner;
    checkout.cargo.metadata()?;
    let messages = checkout.cargo.check_messages()?;
    if checkout.os.checks_sources() {
        let file = tempfile::NamedTempFile::new()
            .and_then(|file| std::fs::write(file.path(), &messages).map(|()| file))
            .map_err(|error| format!("cannot save Cargo's messages: {error}"))?;
        let script = Path::new("scripts/ci/check-compiled-sources.sh");
        cmd::succeed(
            runner,
            "bash",
            &[script.as_os_str(), file.path().as_os_str()],
        )?;
        cmd::succeed(
            runner,
            "python3",
            &[OsStr::new("scripts/ci/check-crate-dependencies.py")],
        )?;
    } else {
        println!("Skipping the compiled-sources and crate-dependency checks on Windows.");
    }
    if checkout.os.checks_dead_code_and_man() {
        cmd::succeed(
            runner,
            "bash",
            &[OsStr::new("scripts/ci/check-dead-code.sh")],
        )?;
        println!("{}", man(runner, checkout.ci)?);
    } else {
        println!("Skipping the dead-code and man-page checks; they run on the Linux leg.");
    }
    Ok(())
}

/// Builds every man page into a temporary folder and lints each one. Passes with a summary when
/// every page is clean, or with the reason when no linter is installed outside CI. Fails with
/// the findings otherwise, and in CI when there is nothing to lint with, so the check can never
/// pass without checking.
pub fn man(runner: &dyn Cmd, ci: bool) -> Result<String, String> {
    let folder = tempfile::tempdir().map_err(|error| format!("cannot make a folder: {error}"))?;
    let written = build::man::build(folder.path())
        .map_err(|error| format!("cannot write the man pages: {error}"))?;
    let mut findings = String::new();
    for path in &written {
        match man::lint(runner, path) {
            Ok(Lint::Clean) => {}
            Ok(Lint::Findings(found)) => findings.push_str(&found),
            Ok(Lint::Skipped(reason)) if ci => {
                return Err(format!("{reason}, and CI must lint the man pages"));
            }
            Ok(Lint::Skipped(reason)) => {
                return Ok(format!("Skipped linting the man pages: {reason}."));
            }
            Err(error) => return Err(format!("cannot lint {}: {error}", path.display())),
        }
    }
    if findings.is_empty() {
        Ok(format!("All {} man pages lint clean.", written.len()))
    } else {
        Err(findings)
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

    fn checkout<'a>(runner: &'a Fake, os: Os, target: Option<&'a OsStr>) -> Checkout<'a> {
        Checkout {
            runner,
            cargo: Cargo::new(runner, "cargo"),
            os,
            ci: true,
            target,
        }
    }

    /// Each call, with the temporary file of Cargo's messages as `MESSAGES`.
    fn calls(runner: &Fake) -> Vec<String> {
        runner
            .calls()
            .into_iter()
            .map(
                |call| match call.strip_prefix("bash scripts/ci/check-compiled-sources.sh ") {
                    Some(_) => "bash scripts/ci/check-compiled-sources.sh MESSAGES".to_owned(),
                    None => call,
                },
            )
            .collect()
    }

    const RUST: [&str; 4] = [
        "cargo metadata --locked --no-deps --format-version 1",
        "cargo check --locked --workspace --all-targets --all-features \
         --message-format=json-render-diagnostics",
        "bash scripts/ci/check-compiled-sources.sh MESSAGES",
        "python3 scripts/ci/check-crate-dependencies.py",
    ];
    const FMT_LINT_TEST: [&str; 4] = [
        "cargo fmt --all --check",
        "cargo clippy --locked --workspace --all-targets --all-features -- -D warnings",
        "cargo test --locked --workspace --all-targets --all-features",
        "cargo test --locked --workspace --doc",
    ];
    const PACKAGE: [&str; 2] = [
        "cargo build --locked --workspace --all-targets --all-features --release",
        "cargo package --locked --workspace --list",
    ];

    #[test]
    fn the_dev_gate_runs_rust_fmt_lint_and_test_in_order() {
        let runner = Fake::new(vec![("cargo", ok()), ("bash", ok()), ("python3", ok())]);

        assert_eq!(gate(&checkout(&runner, Os::Other, None), Gate::Dev), Ok(()));
        assert_eq!(calls(&runner), [RUST, FMT_LINT_TEST].concat());
    }

    #[test]
    fn the_main_and_release_gates_also_build_and_package_for_release() {
        for target in [Gate::Main, Gate::Release] {
            let runner = Fake::new(vec![("cargo", ok()), ("bash", ok()), ("python3", ok())]);

            assert_eq!(gate(&checkout(&runner, Os::Other, None), target), Ok(()));
            assert_eq!(
                calls(&runner),
                [&RUST[..], &FMT_LINT_TEST, &PACKAGE].concat(),
                "{target:?}"
            );
        }
    }

    #[test]
    fn a_gate_stops_at_its_first_failure_and_names_the_command() {
        let runner = Fake::new(vec![
            ("cargo", ok()),
            ("bash", ok()),
            ("python3", failing()),
        ]);

        assert_eq!(
            gate(&checkout(&runner, Os::Other, None), Gate::Dev),
            Err("`python3 scripts/ci/check-crate-dependencies.py` exited with 1".to_owned())
        );
        assert_eq!(calls(&runner), RUST);
    }

    #[test]
    fn windows_skips_the_source_and_dependency_scripts() {
        let runner = Fake::new(vec![("cargo", ok())]);

        assert_eq!(
            run(&checkout(&runner, Os::Windows, None), Component::Rust),
            Ok(())
        );
        assert_eq!(calls(&runner), RUST[..2]);
    }

    #[test]
    fn linux_also_scans_for_dead_code_and_lints_the_man_pages() {
        let runner = Fake::new(vec![
            ("cargo", ok()),
            ("bash", ok()),
            ("python3", ok()),
            ("mandoc", ok()),
        ]);

        assert_eq!(
            run(&checkout(&runner, Os::Linux, None), Component::Rust),
            Ok(())
        );
        let calls = calls(&runner);
        assert_eq!(calls[..4], RUST);
        assert_eq!(calls[4], "bash scripts/ci/check-dead-code.sh");
        assert_eq!(calls.len(), 10, "{calls:?}");
        assert!(
            calls[5..].iter().all(|call| call.starts_with("mandoc ")),
            "{calls:?}"
        );
    }

    #[test]
    fn tests_build_for_the_target_when_given() {
        let runner = Fake::new(vec![("cargo", ok())]);
        let target = OsStr::new("x86_64-unknown-linux-musl");

        assert_eq!(
            run(&checkout(&runner, Os::Other, Some(target)), Component::Test),
            Ok(())
        );
        assert_eq!(
            calls(&runner),
            [
                "cargo test --locked --workspace --all-targets --all-features \
                 --target x86_64-unknown-linux-musl",
                "cargo test --locked --workspace --doc --target x86_64-unknown-linux-musl",
            ]
        );
    }

    fn mandoc(success: bool, stderr: &str) -> Fake {
        Fake::new(vec![(
            "mandoc",
            Output {
                success,
                stdout: String::new(),
                stderr: stderr.to_owned(),
            },
        )])
    }

    #[test]
    fn every_built_page_is_linted() {
        let runner = mandoc(true, "");

        assert_eq!(
            man(&runner, true),
            Ok("All 5 man pages lint clean.".to_owned())
        );
        assert_eq!(runner.calls().len(), 5);
        assert!(
            runner
                .calls()
                .iter()
                .all(|call| call.starts_with("mandoc -Tlint -Wstyle ") && call.ends_with(".1")),
            "{:?}",
            runner.calls()
        );
    }

    #[test]
    fn any_finding_fails_the_check_and_is_reported() {
        let runner = mandoc(false, "mandoc: gitserious.1:2:1: WARNING: missing date\n");

        assert_eq!(
            man(&runner, false),
            Err("mandoc: gitserious.1:2:1: WARNING: missing date\n".repeat(5))
        );
    }

    #[test]
    fn without_a_linter_the_check_passes_locally_and_fails_in_ci() {
        let runner = Fake::new(Vec::new());

        assert_eq!(
            man(&runner, false),
            Ok("Skipped linting the man pages: neither mandoc nor groff is installed.".to_owned())
        );
        assert_eq!(
            man(&runner, true),
            Err("neither mandoc nor groff is installed, and CI must lint the man pages".to_owned())
        );
    }
}
