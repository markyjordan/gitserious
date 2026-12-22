//! Gate orchestration for `cargo xtask verify`.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::Cmd;

use crate::repo::policy::{Component, Gate, Os};

/// What every Rust check runs with.
pub(super) struct Checkout<'a> {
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
pub(super) fn gate(checkout: &Checkout<'_>, gate: Gate) -> Result<(), String> {
    gate.components()
        .iter()
        .try_for_each(|component| run(checkout, *component))
}

pub(super) fn run(checkout: &Checkout<'_>, component: Component) -> Result<(), String> {
    match component {
        Component::Rust => super::rust::run(checkout),
        Component::Drift => {
            super::drift::run(checkout.runner, checkout.root, checkout.os, checkout.ci)
        }
        Component::Fmt => super::fmt::run(checkout),
        Component::Lint => super::clippy::run(checkout),
        Component::Test => super::test::run(checkout),
        Component::Package => super::package::run(checkout),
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

    fn says(stdout: &str) -> Output {
        Output {
            stdout: stdout.to_owned(),
            ..ok()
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
            root: Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap_or(Path::new(".")),
            os,
            ci: true,
            target,
        }
    }

    /// What `cargo metadata` prints for a workspace with no members.
    const METADATA: &str = r#"{"packages":[],"workspace_members":[],"resolve":null,"workspace_root":"/r","target_directory":"/r/target","version":1}"#;

    const RUST: [&str; 4] = [
        "cargo metadata --locked --no-deps --format-version 1",
        "cargo check --locked --workspace --all-targets --all-features",
        "cargo metadata --locked --no-deps --format-version 1",
        "git ls-files -- crates/*.rs xtask/*.rs",
    ];
    /// The completions drift parses, each under its file name, as the temporary folder varies.
    const DRIFT: [&str; 3] = [
        "bash -n gitserious.bash",
        "zsh -n _gitserious",
        "fish --no-execute gitserious.fish",
    ];

    /// Each call with any completion script named by its file name alone.
    fn without_folders(runner: &Fake) -> Vec<String> {
        runner
            .calls()
            .into_iter()
            .map(|call| {
                call.split(' ')
                    .map(|word| {
                        Path::new(word)
                            .file_name()
                            .and_then(|name| name.to_str())
                            .filter(|name| name.contains("gitserious"))
                            .unwrap_or(word)
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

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
        let runner = Fake::new(vec![
            ("cargo", says(METADATA)),
            ("git", ok()),
            ("bash", ok()),
        ]);

        assert_eq!(gate(&checkout(&runner, Os::Other, None), Gate::Dev), Ok(()));
        assert_eq!(
            without_folders(&runner),
            [&RUST[..], &DRIFT, &FMT_LINT_TEST].concat()
        );
    }

    #[test]
    fn the_main_and_release_gates_also_build_and_package_for_release() {
        for target in [Gate::Main, Gate::Release] {
            let runner = Fake::new(vec![
                ("cargo", says(METADATA)),
                ("git", ok()),
                ("bash", ok()),
            ]);

            assert_eq!(gate(&checkout(&runner, Os::Other, None), target), Ok(()));
            assert_eq!(
                without_folders(&runner),
                [&RUST[..], &DRIFT, &FMT_LINT_TEST, &PACKAGE].concat(),
                "{target:?}"
            );
        }
    }

    #[test]
    fn a_gate_stops_at_its_first_failure_and_names_the_command() {
        let runner = Fake::new(vec![
            ("cargo", says(METADATA)),
            (
                "git",
                Output {
                    stderr: "fatal: not a git repository\n".to_owned(),
                    ..failing()
                },
            ),
        ]);

        assert_eq!(
            gate(&checkout(&runner, Os::Other, None), Gate::Dev),
            Err(
                "`git ls-files -- crates/*.rs xtask/*.rs` failed: fatal: not a git repository"
                    .to_owned()
            )
        );
        assert_eq!(runner.calls(), RUST);
    }

    #[test]
    fn linux_also_scans_for_dead_code_before_the_man_pages() {
        let runner = Fake::new(vec![("cargo", says(METADATA)), ("git", ok())]);

        let result = run(&checkout(&runner, Os::Linux, None), Component::Rust);
        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.starts_with("cannot narrow gitserious-tui")),
            "{result:?}"
        );
        assert_eq!(
            runner.calls(),
            [
                &RUST[..],
                &["git ls-files -z --cached --others --exclude-standard"],
            ]
            .concat()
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
            runner.calls(),
            [
                "cargo test --locked --workspace --all-targets --all-features \
                 --target x86_64-unknown-linux-musl",
                "cargo test --locked --workspace --doc --target x86_64-unknown-linux-musl",
            ]
        );
    }
}
