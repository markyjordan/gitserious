//! `cargo xtask verify`: checks that change nothing in the repository. Each runs from the
//! workspace root and stops at its first failure.

pub mod cli;
mod clippy;
mod compiled_sources;
mod crate_layers;
mod dead_code;
mod drift;
mod fmt;
mod gate;
mod package;
mod rust;
mod scripts;
mod security;
mod test;
mod unused_pub;
mod zizmor;

use std::ffi::OsStr;
use std::path::Path;
use std::process::ExitCode;

use clap::ValueEnum;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::System;

pub use cli::Task;

use cli::{Automation, Security};
use gate::Checkout;
use zizmor::Online;

use crate::repo::policy::{self, Component, Os};

/// Runs the verify task the command line names, from the workspace root.
pub fn dispatch(root: &Path, cargo: Option<&OsStr>, task: Task) -> ExitCode {
    let component = |component| move |checkout: &Checkout<'_>| gate::run(checkout, component);
    match task {
        Task::Gate { gate: target } => {
            with_rust(root, cargo, |checkout| gate::gate(checkout, target))
        }
        Task::Rust => with_rust(root, cargo, component(Component::Rust)),
        Task::Fmt => with_rust(root, cargo, component(Component::Fmt)),
        Task::Lint => with_rust(root, cargo, component(Component::Lint)),
        Task::Test => with_rust(root, cargo, component(Component::Test)),
        Task::Package => with_rust(root, cargo, component(Component::Package)),
        Task::Completions => outcome(
            drift::completions(&System, std::env::var_os("CI").is_some())
                .map(|summary| println!("{summary}")),
        ),
        Task::Drift => outcome(drift::run(
            &System,
            root,
            Os::current(),
            std::env::var_os("CI").is_some(),
        )),
        Task::Brand => outcome(drift::brand(root).map(|summary| println!("{summary}"))),
        Task::Deps => with_rust(root, cargo, |checkout| {
            println!(
                "{}",
                crate_layers::run(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Task::CompiledSources => with_rust(root, cargo, |checkout| {
            println!(
                "{}",
                compiled_sources::run(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Task::DeadCode => with_rust(root, cargo, |checkout| {
            println!(
                "{}",
                dead_code::run(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Task::UnusedPub => with_rust(root, cargo, |checkout| {
            let unused = unused_pub::run(checkout.runner, checkout.cargo.program())?;
            if !unused.is_empty() {
                println!("{unused}");
            }
            Ok(())
        }),
        Task::Security { check, offline } => {
            let online = if offline {
                Online::Offline
            } else if ["GH_TOKEN", "GITHUB_TOKEN"]
                .iter()
                .any(|name| std::env::var_os(name).is_some_and(|token| !token.is_empty()))
            {
                Online::WithToken
            } else {
                Online::NoToken
            };
            let checks = check.map_or(vec![Security::Audit, Security::Zizmor], |one| vec![one]);
            with_rust(root, cargo, |checkout| {
                checks.iter().try_for_each(|one| {
                    security::run(&checkout.cargo, checkout.runner, *one, online)
                })
            })
        }
        Task::Automation { check } => {
            let checks =
                check.map_or_else(|| Automation::value_variants().to_vec(), |one| vec![one]);
            outcome(
                checks
                    .iter()
                    .try_for_each(|one| scripts::run(&System, *one)),
            )
        }
        Task::Man => match drift::man(&System, std::env::var_os("CI").is_some()) {
            Ok(summary) => {
                println!("{summary}");
                ExitCode::SUCCESS
            }
            Err(findings) => {
                eprint!("{findings}");
                if !findings.ends_with('\n') {
                    eprintln!();
                }
                ExitCode::FAILURE
            }
        },
    }
}

/// Runs `task` with the pinned toolchain's Cargo.
fn with_rust(
    root: &Path,
    cargo_override: Option<&OsStr>,
    task: impl FnOnce(&Checkout<'_>) -> Result<(), String>,
) -> ExitCode {
    let toolchain = match policy::toolchain(&System, root, cargo_override) {
        Ok(toolchain) => toolchain,
        Err(problem) => {
            eprintln!("error: {problem}");
            return ExitCode::FAILURE;
        }
    };
    let target = std::env::var_os("TARGET").filter(|target| !target.is_empty());
    let checkout = Checkout {
        runner: &System,
        cargo: Cargo::new(&System, &toolchain.cargo),
        root,
        os: Os::current(),
        ci: std::env::var_os("CI").is_some(),
        target: target.as_deref(),
    };
    outcome(task(&checkout))
}

fn outcome(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::FAILURE
        }
    }
}
