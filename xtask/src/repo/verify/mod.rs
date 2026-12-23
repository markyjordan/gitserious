//! `cargo xtask verify`: checks that change nothing in the repository. Each runs from the
//! workspace root and stops at its first failure.

pub mod cli;
mod clippy;
mod fmt;
pub mod gate;
mod package;
mod rust;
mod test;

use std::ffi::OsStr;
use std::path::Path;
use std::process::ExitCode;

use clap::ValueEnum;
use clap_complete::Shell;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::{self, Cmd, System};
use crate::kit::completions::{self, Parsed};
use crate::kit::generated;
use crate::kit::man::{self, Lint};
use crate::kit::rust::{self as kit_rust, compiled_sources, crate_layers, dead_code, unused_pub};
use crate::kit::tools;

pub use cli::{Automation, Security, Task};
pub use gate::{Checkout, gate, run};

use crate::repo::build;
use crate::repo::policy::{self, Component, Os};

/// Runs the verify task the command line names, from the workspace root.
pub fn dispatch(root: &Path, cargo: Option<&OsStr>, task: Task) -> ExitCode {
    let component = |component| move |checkout: &Checkout<'_>| run(checkout, component);
    match task {
        Task::Gate { gate: target } => with_rust(root, cargo, |checkout| gate(checkout, target)),
        Task::Rust => with_rust(root, cargo, component(Component::Rust)),
        Task::Fmt => with_rust(root, cargo, component(Component::Fmt)),
        Task::Lint => with_rust(root, cargo, component(Component::Lint)),
        Task::Test => with_rust(root, cargo, component(Component::Test)),
        Task::Package => with_rust(root, cargo, component(Component::Package)),
        Task::Completions => outcome(
            completions(&System, std::env::var_os("CI").is_some())
                .map(|summary| println!("{summary}")),
        ),
        Task::Drift => outcome(drift(
            &System,
            root,
            Os::current(),
            std::env::var_os("CI").is_some(),
        )),
        Task::Brand => outcome(brand(root).map(|summary| println!("{summary}"))),
        Task::Deps => with_rust(root, cargo, |checkout| {
            println!("{}", deps(checkout.runner, checkout.cargo.program())?);
            Ok(())
        }),
        Task::CompiledSources => with_rust(root, cargo, |checkout| {
            println!(
                "{}",
                compiled_sources(checkout.runner, checkout.cargo.program())?
            );
            Ok(())
        }),
        Task::DeadCode => with_rust(root, cargo, |checkout| {
            println!("{}", dead_code(checkout.runner, checkout.cargo.program())?);
            Ok(())
        }),
        Task::UnusedPub => with_rust(root, cargo, |checkout| {
            let unused = unused_pub(checkout.runner, checkout.cargo.program())?;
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
                checks
                    .iter()
                    .try_for_each(|one| security(&checkout.cargo, checkout.runner, *one, online))
            })
        }
        Task::Automation { check } => {
            let checks =
                check.map_or_else(|| Automation::value_variants().to_vec(), |one| vec![one]);
            outcome(checks.iter().try_for_each(|one| automation(&System, *one)))
        }
        Task::Man => match man(&System, std::env::var_os("CI").is_some()) {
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

/// Checks every file the repository generates: the committed brand assets match the
/// wordmark, outside Windows the completions parse, and on Linux the man pages lint clean.
pub fn drift(runner: &dyn Cmd, root: &Path, os: Os, ci: bool) -> Result<(), String> {
    println!("{}", brand(root)?);
    // The scripts are the same everywhere, and on Windows `bash` can resolve to WSL's
    // launcher, which cannot read a Windows path.
    if os == Os::Windows {
        println!("Skipping the completions parse; it runs on the Unix legs.");
    } else {
        println!("{}", completions(runner, ci)?);
    }
    if os.checks_dead_code_and_man() {
        println!("{}", man(runner, ci)?);
    } else {
        println!("Skipping the man-page lint; it runs on the Linux leg.");
    }
    Ok(())
}

/// Checks that every workspace crate depends only on what the architecture allows.
pub fn deps(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let workspace = kit_rust::workspace(runner, cargo)?;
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

/// Checks that some build compiles every tracked Rust file under `crates/` and `xtask/`.
pub fn compiled_sources(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let workspace = kit_rust::workspace(runner, cargo)?;
    let mut args = vec![OsStr::new("ls-files"), OsStr::new("--")];
    args.extend(policy::SOURCES.map(OsStr::new));
    let listed = runner
        .run("git", &args)
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !listed.success {
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("git", &args),
            listed.stderr.trim()
        ));
    }
    let tracked: Vec<String> = listed.stdout.lines().map(str::to_owned).collect();
    let offenders = compiled_sources::offenders(&workspace.packages, &workspace.root, &tracked)
        .map_err(|error| format!("cannot read the sources: {error}"))?;
    if offenders.is_empty() {
        return Ok("Every Rust source under crates/ and xtask/ is compiled.".to_owned());
    }
    Err(offenders
        .iter()
        .map(|(path, reason)| {
            format!("{path} is left out of the build ({reason}); compile it or delete it")
        })
        .collect::<Vec<_>>()
        .join("\nerror: "))
}

/// The files `git` sees in the working tree: tracked, and untracked but not ignored.
fn working_tree(runner: &dyn Cmd) -> Result<Vec<String>, String> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ]
    .map(OsStr::new);
    let listed = runner
        .run("git", &args)
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !listed.success {
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("git", &args),
            listed.stderr.trim()
        ));
    }
    Ok(listed
        .stdout
        .split('\0')
        .filter(|path| !path.is_empty() && Path::new(path).is_file())
        .map(str::to_owned)
        .collect())
}

/// The unused public items of the library crates policy names.
fn unused_pub_items(
    runner: &dyn Cmd,
    cargo: &str,
    files: &[String],
) -> Result<std::collections::BTreeSet<unused_pub::Unused>, String> {
    let root = std::env::current_dir()
        .map_err(|error| format!("cannot read the current folder: {error}"))?;
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target/unused-pub"), std::path::PathBuf::from);
    unused_pub::scan(
        runner,
        cargo,
        &root,
        files,
        &policy::UNUSED_PUB_CRATES,
        &target_dir,
    )
}

/// Lists each public item of the scanned library crates that no workspace target uses.
pub fn unused_pub(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let files = working_tree(runner)?;
    Ok(unused_pub_items(runner, cargo, &files)?
        .iter()
        .map(|(path, item)| format!("{path}\t{item}"))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Checks that crate sources neither suppress dead-code warnings nor hold public items no
/// target uses, except the entries policy accepts.
pub fn dead_code(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let files = working_tree(runner)?;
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
    found.extend(unused_pub_items(runner, cargo, &files)?);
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

/// Checks that the brand assets under `root` match the TUI Home wordmark.
pub fn brand(root: &Path) -> Result<String, String> {
    let assets = build::brand::assets(root)?;
    let stale = generated::stale(&assets);
    if stale.is_empty() {
        return Ok(format!(
            "The brand assets match the wordmark in {}.",
            build::brand::SOURCE
        ));
    }
    Err(stale
        .iter()
        .map(|path| {
            let shown: Vec<_> = path
                .strip_prefix(root)
                .unwrap_or(path)
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            format!("{} is stale; run cargo xtask build brand", shown.join("/"))
        })
        .collect::<Vec<_>>()
        .join("\nerror: "))
}

/// Writes the completions into a temporary folder and parses each with its shell. Passes with
/// a summary naming any shell that could not parse its script, except that CI must have bash.
pub fn completions(runner: &dyn Cmd, ci: bool) -> Result<String, String> {
    let folder = tempfile::tempdir().map_err(|error| format!("cannot make a folder: {error}"))?;
    let written = build::completions::build(folder.path())
        .map_err(|error| format!("cannot write the completions: {error}"))?;
    let mut findings = String::new();
    let mut skipped = Vec::new();
    for (shell, path) in completions::SHELLS.iter().zip(&written) {
        match completions::parse(runner, *shell, path)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))?
        {
            Parsed::Clean => {}
            Parsed::Findings(found) => findings.push_str(&found),
            Parsed::Skipped(reason) if ci && *shell == Shell::Bash => {
                return Err(format!("{reason}, and CI must parse the bash completions"));
            }
            Parsed::Skipped(reason) => skipped.push(format!("{shell}: {reason}")),
        }
    }
    if !findings.is_empty() {
        return Err(findings);
    }
    let parsed = written.len() - skipped.len();
    if skipped.is_empty() {
        Ok(format!("All {parsed} completion scripts parse."))
    } else {
        Ok(format!(
            "{parsed} of {} completion scripts parse; skipped {}.",
            written.len(),
            skipped.join(", ")
        ))
    }
}

/// How zizmor reaches GitHub.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Online {
    /// Online audits run with the token in `GH_TOKEN` or `GITHUB_TOKEN`.
    WithToken,
    /// No token is set; online audits cannot run.
    NoToken,
    /// Online audits are skipped on request, so the result is partial.
    Offline,
}

pub fn security(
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
        Security::Zizmor => {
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
    }
}

pub fn automation(runner: &dyn Cmd, check: Automation) -> Result<(), String> {
    let bash = |script: &str| cmd::succeed(runner, "bash", &[OsStr::new(script)]);
    match check {
        Automation::Actionlint => tools::run(runner, &policy::ACTIONLINT, &[]),
        Automation::Shellcheck => {
            let scripts = shell_scripts(Path::new("scripts"))
                .map_err(|error| format!("cannot list scripts/: {error}"))?;
            let args: Vec<&OsStr> = scripts.iter().map(|path| path.as_os_str()).collect();
            tools::run(runner, &policy::SHELLCHECK, &args)
        }
        Automation::ScriptFixtures => ["setup", "govern"]
            .iter()
            .try_for_each(|folder| bash(&format!("scripts/{folder}/tests/run.sh"))),
        Automation::ReleaseFixtures => bash("scripts/release/tests/run.sh"),
    }
}

/// Every `.sh` file under `folder`, sorted.
fn shell_scripts(folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(shell_scripts(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "sh") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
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
    use crate::repo::policy::Gate;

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
    fn drift_fails_when_the_wordmark_changes_without_its_assets() -> std::io::Result<()> {
        let workspace = crate::kit::cargo::workspace_root();
        let root = tempfile::tempdir()?;
        let source = root.path().join(build::brand::SOURCE);
        std::fs::create_dir_all(source.parent().unwrap_or(root.path()))?;
        let wordmark = std::fs::read_to_string(workspace.join(build::brand::SOURCE))?;
        std::fs::write(&source, wordmark.replacen('▀', "▄", 1))?;
        std::fs::create_dir_all(root.path().join("assets/brand"))?;
        for asset in ["logo.svg", "wordmark-dark.svg", "wordmark-light.svg"] {
            let path = Path::new("assets/brand").join(asset);
            std::fs::copy(workspace.join(&path), root.path().join(&path))?;
        }
        let runner = Fake::new(vec![("bash", ok())]);

        let result = drift(&runner, root.path(), Os::Other, true);
        assert!(
            result.as_ref().is_err_and(|error| error.starts_with(
                "assets/brand/wordmark-light.svg is stale; run cargo xtask build brand"
            )),
            "{result:?}"
        );
        Ok(())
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

    #[test]
    fn the_audit_needs_cargo_audit() {
        let present = Fake::new(vec![("cargo", ok())]);
        let missing = Fake::new(vec![("cargo", failing())]);

        assert_eq!(
            security(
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
            security(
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

    #[test]
    fn zizmor_runs_online_with_a_token_and_offline_only_on_request() {
        let zizmor = || Fake::new(vec![("zizmor", says("zizmor 1.30.0\n"))]);
        let audit = "zizmor --pedantic --min-confidence medium --min-severity medium \
                     --collect all";

        let runner = zizmor();
        let cargo = Cargo::new(&runner, "cargo");
        assert_eq!(
            security(&cargo, &runner, Security::Zizmor, Online::WithToken),
            Ok(())
        );
        assert_eq!(
            runner.calls(),
            [
                "zizmor --version".to_owned(),
                format!("{audit} --config .github/zizmor.yml ."),
            ]
        );

        let runner = zizmor();
        let cargo = Cargo::new(&runner, "cargo");
        assert_eq!(
            security(&cargo, &runner, Security::Zizmor, Online::Offline),
            Ok(())
        );
        assert_eq!(
            runner.calls()[1],
            format!("{audit} --offline --config .github/zizmor.yml .")
        );

        let runner = zizmor();
        let cargo = Cargo::new(&runner, "cargo");
        assert!(security(&cargo, &runner, Security::Zizmor, Online::NoToken).is_err());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn zizmor_must_be_the_release_ci_pins() {
        let runner = Fake::new(vec![("zizmor", says("zizmor 1.31.1\n"))]);
        let cargo = Cargo::new(&runner, "cargo");

        assert_eq!(
            security(&cargo, &runner, Security::Zizmor, Online::Offline),
            Err("zizmor 1.31.1 is not the pinned 1.30.0; install zizmor 1.30.0".to_owned())
        );
    }

    #[test]
    fn each_automation_check_runs_its_tool_or_suites() {
        let runner = Fake::new(vec![("actionlint", says("1.7.12\n")), ("bash", ok())]);

        for check in [
            Automation::Actionlint,
            Automation::ScriptFixtures,
            Automation::ReleaseFixtures,
        ] {
            assert_eq!(automation(&runner, check), Ok(()), "{check:?}");
        }
        assert_eq!(
            runner.calls(),
            [
                "actionlint --version",
                "actionlint",
                "bash scripts/setup/tests/run.sh",
                "bash scripts/govern/tests/run.sh",
                "bash scripts/release/tests/run.sh",
            ]
        );
    }

    #[test]
    fn shellcheck_reads_every_shell_script_in_order() -> std::io::Result<()> {
        let scripts = tempfile::tempdir()?;
        std::fs::create_dir(scripts.path().join("tests"))?;
        for file in ["b.sh", "a.sh", "notes.md", "tests/run.sh"] {
            std::fs::write(scripts.path().join(file), "")?;
        }

        let found: Vec<_> = shell_scripts(scripts.path())?
            .into_iter()
            .map(|path| path.strip_prefix(scripts.path()).map(Path::to_path_buf))
            .collect::<Result<_, _>>()
            .map_err(std::io::Error::other)?;
        assert_eq!(
            found,
            ["a.sh", "b.sh", "tests/run.sh"].map(std::path::PathBuf::from)
        );
        Ok(())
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
