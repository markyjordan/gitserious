//! `cargo xtask release`: the steps of making a release, one per workflow job. Each reads
//! the environment its workflow step sets, as the release scripts did.

pub mod binary;
pub mod bundle;
pub mod homebrew;
pub mod prepare;
pub mod publish;
pub mod readiness;
pub mod request;
pub mod summary;
pub mod tag;
pub mod verify;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;
use clap::Subcommand;

use crate::kit::cmd::{self, Cmd};
use crate::kit::{github, rust, tools};

/// The targets every release ships, in the order the bundle and manifest list them.
pub const TARGETS: [&str; 6] = [
    "x86_64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

#[derive(Clone, Copy, Debug, Subcommand)]
pub enum Task {
    /// Accept or refuse a release request: `RELEASE_TAG`, `RELEASE_MODE`, `EVENT_NAME`, `RELEASE_REF`.
    Request,
    /// Accept or refuse a request to cut `release/X.Y`: `VERSION_FAMILY`, `BASE_REF`,
    /// `DEFAULT_BRANCH`, `EVENT_NAME`, `REQUEST_REF`.
    PrepareRequest,
    /// Cut `release/VERSION_FAMILY` from `BASE_REF` on GitHub.
    Prepare,
    /// Check the checkout can be released: `RELEASE_TAG` or `RELEASE_REF`, `RELEASE_MODE`.
    Readiness,
    /// Check readiness, then run the release gate.
    Check,
    /// Print each publishable crate and its version, in the order to publish them.
    ListPublishable,
    /// Build and archive gitserious for `TARGET` as `ARCHIVE_FORMAT` in `OUTPUT_DIR`.
    Binary,
    /// Assemble the release bundle for `RELEASE_TAG` from `BINARY_ARTIFACT_DIR` into
    /// `ARTIFACT_DIR`.
    Bundle,
    /// Verify the release bundle in `ARTIFACT_DIR` for `RELEASE_TAG` and `RELEASE_MODE`.
    VerifyBundle,
    /// Append the bundle's authorization state to `GITHUB_STEP_SUMMARY`, for
    /// `RELEASE_SOURCE_REF`.
    Summary,
    /// Publish the bundle for release candidate `RELEASE_TAG` as a GitHub prerelease in
    /// `GITHUB_REPOSITORY`.
    PublishCandidate,
    /// Publish the bundle for stable `RELEASE_TAG` to crates.io, then as a GitHub release in
    /// `GITHUB_REPOSITORY`.
    PublishStable,
    /// Check stable `RELEASE_TAG`'s GitHub Release (`RELEASE_METADATA_FILE`) is the one
    /// `MANIFEST_FILE` was built for, at `TAG_COMMIT` in `SOURCE_REPOSITORY`.
    HomebrewRelease,
    /// Open or update the tap pull request for stable `RELEASE_TAG` in the `TAP_DIR`
    /// checkout, from `MANIFEST_FILE` and the assets in `ASSET_DIR`.
    HomebrewTap,
}

/// The first of `names` set to something, else empty.
fn env(names: &[&str]) -> String {
    names
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

fn required(name: &str) -> Result<String, String> {
    Some(env(&[name]))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{name} is required"))
}

fn or(value: String, default: &str) -> String {
    if value.is_empty() {
        default.to_owned()
    } else {
        value
    }
}

/// The file the step's outputs go to, if the step has one.
fn outputs_file() -> Option<PathBuf> {
    std::env::var_os("GITHUB_OUTPUT")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn accept(accepted: &request::Accepted) -> Result<(), String> {
    github::write_outputs(outputs_file().as_deref(), &accepted.outputs)
        .map_err(|error| format!("cannot write the step outputs: {error}"))?;
    println!("{}", accepted.message);
    Ok(())
}

/// Runs `task` from the workspace root `root`. `cargo` gives the pinned toolchain's Cargo.
pub fn run(
    runner: &dyn Cmd,
    root: &Path,
    task: Task,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    match task {
        Task::Request => accept(&request::release(&request::Release {
            event: &env(&["EVENT_NAME", "GITHUB_EVENT_NAME"]),
            git_ref: &env(&["RELEASE_REF", "GITHUB_REF"]),
            tag: &required("RELEASE_TAG")?,
            mode: &or(env(&["RELEASE_MODE"]), "dry-run"),
        })?),
        Task::PrepareRequest => accept(&request::preparation(&request::Preparation {
            event: &env(&["EVENT_NAME", "GITHUB_EVENT_NAME"]),
            git_ref: &env(&["REQUEST_REF", "GITHUB_REF"]),
            default_branch: &required("DEFAULT_BRANCH")?,
            family: &required("VERSION_FAMILY")?,
            base_ref: &or(env(&["BASE_REF"]), "main"),
        })?),
        Task::Prepare => {
            let created = prepare::prepare(
                runner,
                &prepare::Preparation {
                    family: &required("VERSION_FAMILY")?,
                    base_ref: &or(env(&["BASE_REF"]), "main"),
                    repository: &required("GITHUB_REPOSITORY")?,
                    actor: &or(env(&["GITHUB_ACTOR"]), "unknown"),
                    has_token: !env(&["GH_TOKEN", "GITHUB_TOKEN"]).is_empty(),
                    has_gh: tools::on_path(OsStr::new("gh")).is_some(),
                },
            )?;
            println!("{created}");
            Ok(())
        }
        Task::Readiness => readiness(runner, root, &readiness_request(), cargo),
        Task::Check => check(runner, root, &readiness_request(), cargo),
        Task::Binary => build_binary(runner, root, cargo),
        Task::Bundle => assemble_bundle(runner, root, cargo),
        Task::VerifyBundle => verify_bundle(runner, root),
        Task::ListPublishable => {
            for (name, version) in publishable(runner, &cargo()?)? {
                println!("{name}\t{version}");
            }
            Ok(())
        }
        Task::Summary => {
            let written = summary::write(
                &summary::Summary {
                    artifact_dir: &artifact_dir(),
                    source_ref: &required("RELEASE_SOURCE_REF")?,
                    file: &PathBuf::from(required("GITHUB_STEP_SUMMARY")?),
                },
                &mut || publishable(runner, &cargo()?),
            )?;
            println!("{written}");
            Ok(())
        }
        Task::PublishCandidate | Task::PublishStable => publish(runner, root, task, cargo),
        Task::HomebrewRelease => {
            let validated = homebrew::validate(&homebrew::Identity {
                tag: &required("RELEASE_TAG")?,
                repository: &required("SOURCE_REPOSITORY")?,
                manifest: &PathBuf::from(required("MANIFEST_FILE")?),
                metadata: &PathBuf::from(required("RELEASE_METADATA_FILE")?),
                tag_commit: &required("TAG_COMMIT")?,
            })?;
            println!("{validated}");
            Ok(())
        }
        Task::HomebrewTap => {
            let handed_off = homebrew::handoff(
                runner,
                &homebrew::Handoff {
                    tag: &required("RELEASE_TAG")?,
                    source_repository: &or(env(&["SOURCE_REPOSITORY"]), "markyjordan/gitserious"),
                    tap_repository: &or(env(&["TAP_REPOSITORY"]), "markyjordan/homebrew-tap"),
                    manifest: &PathBuf::from(required("MANIFEST_FILE")?),
                    asset_dir: &PathBuf::from(required("ASSET_DIR")?),
                    tap_dir: &PathBuf::from(required("TAP_DIR")?),
                    has_token: !env(&["GH_TOKEN", "GITHUB_TOKEN"]).is_empty(),
                    has_gh: tools::on_path(OsStr::new("gh")).is_some(),
                },
            )?;
            println!("{handed_off}");
            Ok(())
        }
    }
}

/// The bundle folder, `ARTIFACT_DIR`, as given.
fn artifact_dir() -> PathBuf {
    PathBuf::from(or(env(&["ARTIFACT_DIR"]), "target/release-artifacts"))
}

/// Each crate `cargo` would publish and its version, in the order to publish them.
fn publishable(runner: &dyn Cmd, cargo: &str) -> Result<Vec<(String, String)>, String> {
    let args = ["metadata", "--locked", "--format-version", "1"].map(OsStr::new);
    let output = runner
        .read(cargo, &args)
        .map_err(|error| format!("cannot run {cargo}: {error}"))?;
    if !output.success {
        return Err(format!("`{cargo} metadata` failed"));
    }
    let metadata = MetadataCommand::parse(&output.stdout)
        .map_err(|error| format!("cannot read cargo metadata: {error}"))?;
    rust::publishable::order(&metadata)
}

/// Publishes the bundle for `RELEASE_TAG` in `RELEASE_MODE`, verifying it as
/// `verify-bundle` does first.
fn publish(
    runner: &dyn Cmd,
    root: &Path,
    task: Task,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let artifact_dir = artifact_dir();
    let publication = publish::Publication {
        tag: &required("RELEASE_TAG")?,
        mode: &or(env(&["RELEASE_MODE"]), "dry-run"),
        artifact_dir: &artifact_dir,
        repository: &env(&["GITHUB_REPOSITORY"]),
        has_gh_token: !env(&["GH_TOKEN", "GITHUB_TOKEN"]).is_empty(),
        has_gh: tools::on_path(OsStr::new("gh")).is_some(),
    };
    let mut steps = publish::Steps {
        verify: &mut || verify_bundle(runner, root),
        wait: &mut std::thread::sleep,
        say: &mut |line| println!("{line}"),
    };
    let published = if matches!(task, Task::PublishCandidate) {
        publish::candidate(runner, &publication, &mut steps)?
    } else {
        let crates = publish::Crates {
            has_registry_token: !env(&["CARGO_REGISTRY_TOKEN"]).is_empty(),
            has_curl: tools::on_path(OsStr::new("curl")).is_some(),
            folder: Path::new(""),
        };
        publish::stable(
            runner,
            &publication,
            &crates,
            &mut steps,
            cargo,
            &mut |program| publishable(runner, program),
        )?
    };
    println!("{published}");
    Ok(())
}

/// Builds and archives one target, from `TARGET`, `ARCHIVE_FORMAT`, and `OUTPUT_DIR`.
fn build_binary(
    runner: &dyn Cmd,
    root: &Path,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let output_dir = PathBuf::from(or(env(&["OUTPUT_DIR"]), "target/release-binaries"));
    let built = binary::build(
        runner,
        root,
        &binary::Binary {
            target: &required("TARGET")?,
            format: &or(env(&["ARCHIVE_FORMAT"]), "tar.gz"),
            output_dir: &output_dir,
        },
        cargo,
    )?;
    println!("{built}");
    Ok(())
}

/// Assembles the bundle, from `RELEASE_TAG`, `RELEASE_MODE`, `BINARY_ARTIFACT_DIR`, and
/// `ARTIFACT_DIR`, recording the current time.
fn assemble_bundle(
    runner: &dyn Cmd,
    root: &Path,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let format =
        time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
    let created_at = time::OffsetDateTime::now_utc()
        .format(format)
        .map_err(|error| error.to_string())?;
    let artifact_dir = artifact_dir();
    let assembled = bundle::assemble(
        runner,
        root,
        &bundle::Bundle {
            tag: &required("RELEASE_TAG")?,
            mode: &or(env(&["RELEASE_MODE"]), "dry-run"),
            binary_dir: &PathBuf::from(or(
                env(&["BINARY_ARTIFACT_DIR"]),
                "target/release-binaries",
            )),
            artifact_dir: &artifact_dir,
            created_at: &created_at,
        },
        cargo,
    )?;
    println!("{assembled}");
    Ok(())
}

/// Verifies the bundle, from `RELEASE_TAG`, `RELEASE_MODE`, `ARTIFACT_DIR`, and
/// `RELEASE_SOURCE_COMMIT`, else the checked-out commit.
fn verify_bundle(runner: &dyn Cmd, root: &Path) -> Result<(), String> {
    let tag = required("RELEASE_TAG")?;
    let mode = or(env(&["RELEASE_MODE"]), "dry-run");
    let artifact_dir = artifact_dir();
    verify::check_request(&tag, &mode, &artifact_dir)?;
    let mut source_commit = env(&["RELEASE_SOURCE_COMMIT"]);
    if source_commit.is_empty() {
        source_commit = match runner.run("git", &["rev-parse", "HEAD^{commit}"].map(OsStr::new)) {
            Ok(output) if output.success => output.stdout.trim().to_owned(),
            _ => return Err("cannot resolve the checked-out commit".to_owned()),
        };
    }
    let verified = verify::verify(&verify::Verification {
        tag: &tag,
        mode: &mode,
        artifact_dir: &artifact_dir,
        source_commit: &source_commit,
        installer: &root.join("scripts/release/install.sh"),
    })?;
    github::write_outputs(outputs_file().as_deref(), &verified.outputs)
        .map_err(|error| format!("cannot write the step outputs: {error}"))?;
    println!("{}", verified.message);
    Ok(())
}

/// What readiness checks, from `RELEASE_MODE`, `RELEASE_TAG`, and `RELEASE_REF` or
/// `GITHUB_REF_NAME`.
fn readiness_request() -> (String, String, String) {
    (
        or(env(&["RELEASE_MODE"]), "dry-run"),
        env(&["RELEASE_TAG"]),
        env(&["RELEASE_REF", "GITHUB_REF_NAME"]),
    )
}

/// Checks the checkout can be released, printing what it validated for a tag.
fn readiness(
    runner: &dyn Cmd,
    root: &Path,
    (mode, tag, release_ref): &(String, String, String),
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    let request = readiness::Readiness {
        mode,
        tag,
        release_ref,
    };
    if let Some(validated) = readiness::check(runner, root, &request, cargo)? {
        println!("{validated}");
    }
    Ok(())
}

/// Checks readiness, then runs the release gate as its own command, as the release
/// workflow's job runs it, and only when the checkout is ready.
fn check(
    runner: &dyn Cmd,
    root: &Path,
    request: &(String, String, String),
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<(), String> {
    readiness(runner, root, request, cargo)?;
    let program = cargo()?;
    cmd::succeed(
        runner,
        &program,
        &["xtask", "check", "gate", "release"].map(OsStr::new),
    )
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn untagged(release_ref: &str) -> (String, String, String) {
        ("dry-run".to_owned(), String::new(), release_ref.to_owned())
    }

    fn checkout() -> std::io::Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
            "CHANGELOG.md",
            "LICENSE-MIT",
            "LICENSE-APACHE-2.0",
        ] {
            std::fs::write(root.path().join(file), file)?;
        }
        Ok(root)
    }

    fn cargo_answers() -> Fake {
        Fake::new(vec![(
            "cargo",
            Output {
                success: true,
                stdout: String::new(),
                stderr: String::new(),
            },
        )])
    }

    #[test]
    fn check_runs_the_release_gate_once_the_checkout_is_ready() -> std::io::Result<()> {
        let root = checkout()?;
        let runner = cargo_answers();

        assert_eq!(
            check(&runner, root.path(), &untagged("main"), &mut || Ok(
                "cargo".to_owned()
            )),
            Ok(())
        );
        assert_eq!(runner.calls(), ["cargo xtask check gate release"]);
        Ok(())
    }

    #[test]
    fn check_runs_no_gate_for_a_checkout_that_is_not_ready() -> std::io::Result<()> {
        let root = checkout()?;
        let runner = cargo_answers();

        assert_eq!(
            check(&runner, root.path(), &untagged("marky/topic"), &mut || Ok(
                "cargo".to_owned()
            )),
            Err("Unsupported release ref: marky/topic".to_owned())
        );
        std::fs::remove_file(root.path().join("LICENSE-MIT"))?;
        assert_eq!(
            check(&runner, root.path(), &untagged("main"), &mut || Ok(
                "cargo".to_owned()
            )),
            Err("LICENSE-MIT is required for release readiness.".to_owned())
        );
        assert!(runner.calls().is_empty(), "{:?}", runner.calls());
        Ok(())
    }
}
