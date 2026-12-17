//! `cargo xtask <stage> <task>`, as clap reads it.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

use super::check::{Automation, Checkout, Online, Security};
use super::policy::{self, Component, Gate, Os};
use super::{build, check, ops, release, setup};
use crate::kit::cargo::{Cargo, workspace_root};
use crate::kit::cmd::{Exit, System};
use crate::kit::generated;

/// Build and check the gitserious repository.
#[derive(Debug, Parser)]
#[command(name = "xtask", bin_name = "cargo xtask")]
struct Xtask {
    #[command(subcommand)]
    stage: Stage,
}

#[derive(Debug, Subcommand)]
enum Stage {
    /// Check that this machine can work on the repository.
    #[command(subcommand)]
    Setup(Setup),
    /// Make files from the repository, and change nothing outside their folder.
    #[command(subcommand)]
    Build(Build),
    /// Check the repository, and change nothing in it.
    #[command(subcommand)]
    Check(Check),
    /// Prepare, check, and make a release, one workflow step at a time.
    #[command(subcommand)]
    Release(release::Task),
    /// Operate the repository: its download count, topic archives, and tree.
    #[command(subcommand)]
    Ops(ops::Task),
}

#[derive(Debug, Subcommand)]
enum Setup {
    /// Check for the pinned Rust toolchain with clippy and rustfmt, and the other tools.
    Doctor,
}

#[derive(Debug, Subcommand)]
enum Build {
    /// Build every workspace member with the pinned toolchain.
    Bin,
    /// Run gitserious, built with the pinned toolchain, on this terminal.
    Run {
        /// Arguments for gitserious.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Draw the brand assets under assets/brand from the TUI Home wordmark.
    Brand,
    /// Write a shell completion script for bash, zsh, fish, and PowerShell.
    Completions {
        /// The folder that gets one script per shell.
        #[arg(long, value_name = "DIR", default_value_os_t = target("completions"))]
        out: PathBuf,
    },
    /// Write gitserious's man pages, one for each page `gitserious help` shows.
    Man {
        /// The folder that gets `man1/`, as a MANPATH entry does.
        #[arg(long, value_name = "DIR", default_value_os_t = target("man"))]
        out: PathBuf,
    },
}

#[derive(Clone, Copy, Debug, Subcommand)]
enum Check {
    /// Run every Rust check a merge into BRANCH requires.
    Gate {
        #[arg(value_enum, default_value_t = Gate::Dev, value_name = "BRANCH")]
        gate: Gate,
    },
    /// Check that every target builds, every source compiles, and crates depend as allowed.
    Rust,
    /// Check the formatting.
    Fmt,
    /// Run Clippy with warnings denied.
    Lint,
    /// Run the tests and doctests, for $TARGET when set.
    Test,
    /// Build for release and list each package's files.
    Package,
    /// Build the man pages into a temporary folder and lint each with mandoc, else groff.
    Man,
    /// Check that the brand assets match the TUI Home wordmark.
    Brand,
    /// Write the completions into a temporary folder and parse each with its shell.
    Completions,
    /// Check every generated file: brand assets, completions, and on Linux the man pages.
    Drift,
    /// Check that each workspace crate depends only on what the architecture allows.
    Deps,
    /// Check that some build compiles every tracked Rust file.
    CompiledSources,
    /// Check that no crate source suppresses dead code or holds an unused public item.
    DeadCode,
    /// List each public item of the scanned library crates that no workspace target uses.
    UnusedPub,
    /// Audit the dependencies and workflows: both, or the one named.
    Security {
        #[arg(value_enum)]
        check: Option<Security>,
        /// Skip zizmor's online audits, which need `GH_TOKEN` or `GITHUB_TOKEN`.
        #[arg(long)]
        offline: bool,
    },
    /// Lint the workflows and scripts and run their fixtures: all, or the one named.
    Automation {
        #[arg(value_enum)]
        check: Option<Automation>,
    },
}

/// `name` in the workspace's `target` folder, wherever `cargo xtask` runs from.
fn target(name: &str) -> PathBuf {
    workspace_root().join("target").join(name)
}

/// Runs the task the command line names.
pub fn run() -> ExitCode {
    let root = workspace_root();
    let cargo = std::env::var_os("CARGO");
    let mut stage = Xtask::parse().stage;
    if let Stage::Build(Build::Man { out } | Build::Completions { out }) = &mut stage {
        match std::path::absolute(&*out) {
            Ok(absolute) => *out = absolute,
            Err(error) => return fail(&format!("cannot resolve {}: {error}", out.display())),
        }
    }
    // A release step works on the checkout it runs in, as the workflow's job checks it out;
    // every other task works on this crate's workspace.
    if let Stage::Release(task) = stage {
        let checkout = match std::env::current_dir() {
            Ok(checkout) => checkout,
            Err(error) => return fail(&format!("cannot read the current folder: {error}")),
        };
        // Checked once, however many steps of the task need Cargo.
        let mut checked: Option<Result<String, String>> = None;
        let mut pinned = || {
            checked
                .get_or_insert_with(|| {
                    policy::toolchain(&System, &checkout, cargo.as_deref())
                        .map(|toolchain| toolchain.cargo)
                })
                .clone()
        };
        return outcome(release::run(&System, &checkout, task, &mut pinned));
    }
    // An archive is of the checkout the job runs in, as a release step's is.
    if let Stage::Ops(task) = stage {
        return outcome(ops::run(&System, &root, task));
    }
    if let Err(error) = std::env::set_current_dir(&root) {
        return fail(&format!("cannot enter {}: {error}", root.display()));
    }
    match stage {
        Stage::Setup(Setup::Doctor) => {
            let mut code = ExitCode::SUCCESS;
            for line in setup::doctor(&System, &root, cargo.as_deref()) {
                match line {
                    Ok(found) => println!("ok: {found}"),
                    Err(problem) => {
                        eprintln!("error: {problem}");
                        code = ExitCode::FAILURE;
                    }
                }
            }
            code
        }
        Stage::Build(Build::Bin) => exit(build::bin(&System, &root, cargo.as_deref())),
        Stage::Build(Build::Run { args }) => {
            let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
            exit(build::run(&System, &root, cargo.as_deref(), &args))
        }
        Stage::Build(Build::Brand) => outcome(build::brand::assets(&root).and_then(|assets| {
            generated::write(&assets)
                .map_err(|error| format!("cannot write the brand assets: {error}"))?;
            for asset in &assets {
                println!("{}", asset.path.display());
            }
            Ok(())
        })),
        Stage::Build(Build::Completions { out }) => outcome(
            build::completions::build(&out)
                .map(|written| {
                    for path in written {
                        println!("{}", path.display());
                    }
                })
                .map_err(|error| {
                    format!("cannot write the completions to {}: {error}", out.display())
                }),
        ),
        Stage::Build(Build::Man { out }) => match build::man::build(&out) {
            Ok(written) => {
                for path in written {
                    println!("{}", path.display());
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!(
                    "error: cannot write the man pages to {}: {error}",
                    out.display()
                );
                ExitCode::FAILURE
            }
        },
        Stage::Check(task) => check(&root, cargo.as_deref(), task),
        Stage::Release(_) | Stage::Ops(_) => unreachable!("release and ops tasks return above"),
    }
}

/// Runs the check the command line names, from the workspace root.
fn check(root: &std::path::Path, cargo: Option<&OsStr>, task: Check) -> ExitCode {
    let component = |component| move |checkout: &Checkout<'_>| check::run(checkout, component);
    match task {
        Check::Gate { gate } => rust(root, cargo, |checkout| check::gate(checkout, gate)),
        Check::Rust => rust(root, cargo, component(Component::Rust)),
        Check::Fmt => rust(root, cargo, component(Component::Fmt)),
        Check::Lint => rust(root, cargo, component(Component::Lint)),
        Check::Test => rust(root, cargo, component(Component::Test)),
        Check::Package => rust(root, cargo, component(Component::Package)),
        Check::Completions => outcome(
            check::completions(&System, std::env::var_os("CI").is_some())
                .map(|summary| println!("{summary}")),
        ),
        Check::Drift => outcome(check::drift(
            &System,
            root,
            Os::current(),
            std::env::var_os("CI").is_some(),
        )),
        Check::Brand => outcome(check::brand(root).map(|summary| println!("{summary}"))),
        Check::Deps => rust(root, cargo, |checkout| {
            println!(
                "{}",
                check::deps(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Check::CompiledSources => rust(root, cargo, |checkout| {
            println!(
                "{}",
                check::compiled_sources(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Check::DeadCode => rust(root, cargo, |checkout| {
            println!(
                "{}",
                check::dead_code(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Check::UnusedPub => rust(root, cargo, |checkout| {
            let unused = check::unused_pub(checkout.runner, checkout.cargo.program())?;
            if !unused.is_empty() {
                println!("{unused}");
            }
            Ok(())
        }),
        Check::Security { check, offline } => {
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
            rust(root, cargo, |checkout| {
                checks.iter().try_for_each(|one| {
                    check::security(&checkout.cargo, checkout.runner, *one, online)
                })
            })
        }
        Check::Automation { check } => {
            let checks =
                check.map_or_else(|| Automation::value_variants().to_vec(), |one| vec![one]);
            outcome(
                checks
                    .iter()
                    .try_for_each(|one| check::automation(&System, *one)),
            )
        }
        Check::Man => match check::man(&System, std::env::var_os("CI").is_some()) {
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
fn rust(
    root: &std::path::Path,
    cargo_override: Option<&OsStr>,
    task: impl FnOnce(&Checkout<'_>) -> Result<(), String>,
) -> ExitCode {
    let toolchain = match policy::toolchain(&System, root, cargo_override) {
        Ok(toolchain) => toolchain,
        Err(problem) => return fail(&problem),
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
        Err(problem) => fail(&problem),
    }
}

fn fail(problem: &str) -> ExitCode {
    eprintln!("error: {problem}");
    ExitCode::FAILURE
}

/// The exit code a streamed program ended with, or failure when it could not start or a signal
/// ended it.
fn exit(result: Result<Exit, String>) -> ExitCode {
    match result {
        Ok(Exit { code: Some(code) }) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Ok(Exit { code: None }) => ExitCode::FAILURE,
        Err(problem) => fail(&problem),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        Xtask::command().debug_assert();
    }

    #[test]
    fn run_takes_its_arguments_with_or_without_a_separator() {
        for line in [
            ["cargo xtask", "build", "run", "--", "--version"].as_slice(),
            ["cargo xtask", "build", "run", "--version"].as_slice(),
        ] {
            assert!(
                matches!(
                    Xtask::parse_from(line).stage,
                    Stage::Build(Build::Run { args }) if args == [OsString::from("--version")]
                ),
                "{line:?}"
            );
        }
    }
}
