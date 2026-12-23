use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::kit::archive;
use crate::kit::cmd::{self, Cmd, Exit, Output};

use super::{Crates, Packages, Publication, Steps, candidate, stable};

/// A change to a publication request, to its bundle, or to a request and its crates.
type Change = dyn Fn(&mut Publication<'_>);
type Break = dyn Fn(&Path) -> io::Result<()>;
type ChangeBoth = dyn Fn(&mut Publication<'_>, &mut Crates<'_>);

/// gh, curl, and Cargo against a crates.io where a published crate is indexed at once,
/// unless a test says otherwise, recording each call.
struct CratesIo {
    folder: PathBuf,
    indexed: RefCell<BTreeSet<String>>,
    never_indexed: bool,
    writes_crate: bool,
    registry_checksum: String,
    release_exists: bool,
    calls: RefCell<Vec<String>>,
}

impl CratesIo {
    fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            indexed: RefCell::default(),
            never_indexed: false,
            writes_crate: true,
            registry_checksum: archive_digest(b"package-content"),
            release_exists: false,
            calls: RefCell::default(),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn answer(&self, program: &str, args: &[&OsStr]) -> Output {
        let line = cmd::command_line(program, args);
        self.calls.borrow_mut().push(line.clone());
        let words: Vec<&str> = line.split(' ').collect();
        let package = words
            .iter()
            .position(|word| *word == "-p")
            .and_then(|at| words.get(at + 1))
            .copied()
            .unwrap_or_default();
        let (success, stdout) = match words.as_slice() {
            ["cargo", "info", spec] => {
                let name = spec.split('@').next().unwrap_or_default();
                (self.indexed.borrow().contains(name), String::new())
            }
            ["cargo", "publish", rest @ ..] if !rest.contains(&"--dry-run") => {
                if !self.never_indexed {
                    self.indexed.borrow_mut().insert(package.to_owned());
                }
                (true, String::new())
            }
            ["cargo", "package", ..] => {
                if self.writes_crate {
                    let dir = self.folder.join("target/package");
                    let written = std::fs::create_dir_all(&dir).and_then(|()| {
                        std::fs::write(
                            dir.join(format!("{package}-0.1.0.crate")),
                            "package-content",
                        )
                    });
                    (written.is_ok(), String::new())
                } else {
                    (true, String::new())
                }
            }
            ["curl", ..] => (
                true,
                format!(
                    "{{\"version\":{{\"checksum\":\"{}\"}}}}",
                    self.registry_checksum
                ),
            ),
            ["gh", "release", "view", ..] => (self.release_exists, String::new()),
            _ => (true, String::new()),
        };
        Output {
            success,
            stdout,
            stderr: String::new(),
        }
    }
}

impl Cmd for CratesIo {
    fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        Ok(self.answer(program, args))
    }

    fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit> {
        Ok(Exit {
            code: Some(i32::from(!self.answer(program, args).success)),
        })
    }

    fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        Ok(self.answer(program, args))
    }
}

fn archive_digest(bytes: &[u8]) -> String {
    use std::fmt::Write;

    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// A bundle of release notes and one artifact, with its checksum index.
fn bundle(tag: &str) -> io::Result<(tempfile::TempDir, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let artifacts = folder.path().join("artifacts");
    std::fs::create_dir(&artifacts)?;
    std::fs::write(artifacts.join("release-notes.md"), "## [0.1.0]\n")?;
    let artifact = format!("{tag}-gitserious");
    std::fs::write(artifacts.join(&artifact), "artifact\n")?;
    let sums: String = ["release-notes.md", artifact.as_str()]
        .iter()
        .map(|name| {
            Ok(format!(
                "{}  {name}\n",
                archive::sha256_file(&artifacts.join(name))?
            ))
        })
        .collect::<io::Result<Vec<_>>>()?
        .concat();
    std::fs::write(artifacts.join("SHA256SUMS"), sums)?;
    Ok((folder, artifacts))
}

fn publication<'a>(tag: &'a str, artifacts: &'a Path) -> Publication<'a> {
    Publication {
        tag,
        mode: "publish",
        artifact_dir: artifacts,
        repository: "markyjordan/gitserious",
        has_gh_token: true,
        has_gh: true,
    }
}

/// What a publication did besides its calls: what it said and how long it waited.
#[derive(Default)]
struct Seen {
    said: RefCell<Vec<String>>,
    waited: Cell<Duration>,
}

fn candidate_of(
    runner: &CratesIo,
    request: &Publication<'_>,
    seen: &Seen,
    verdict: &Result<(), String>,
) -> Result<String, String> {
    candidate(
        runner,
        request,
        &mut Steps {
            verify: &mut || {
                runner.calls.borrow_mut().push("verify-bundle".to_owned());
                verdict.clone()
            },
            wait: &mut |duration| seen.waited.set(seen.waited.get() + duration),
            say: &mut |line| seen.said.borrow_mut().push(line),
        },
    )
}

fn stable_of(
    runner: &CratesIo,
    request: &Publication<'_>,
    crates: &Crates<'_>,
    seen: &Seen,
    verdict: &Result<(), String>,
    packages: &Packages,
) -> Result<String, String> {
    stable(
        runner,
        request,
        crates,
        &mut Steps {
            verify: &mut || {
                runner.calls.borrow_mut().push("verify-bundle".to_owned());
                verdict.clone()
            },
            wait: &mut |duration| seen.waited.set(seen.waited.get() + duration),
            say: &mut |line| seen.said.borrow_mut().push(line),
        },
        &mut || Ok("cargo".to_owned()),
        &mut |_| Ok(packages.clone()),
    )
}

fn two_crates() -> Packages {
    vec![
        ("gitserious-app".to_owned(), "0.1.0".to_owned()),
        ("gitserious".to_owned(), "0.1.0".to_owned()),
    ]
}

fn crates_in(folder: &Path) -> Crates<'_> {
    Crates {
        has_registry_token: true,
        has_curl: true,
        folder,
    }
}

#[test]
fn a_candidate_is_verified_then_published_as_a_prerelease_of_every_bundle_file() -> io::Result<()> {
    let (folder, artifacts) = bundle("v0.1.0-rc1")?;
    let runner = CratesIo::new(folder.path());
    let dry_run = Publication {
        mode: "dry-run",
        ..publication("v0.1.0-rc1", &artifacts)
    };
    assert_eq!(
        candidate_of(&runner, &dry_run, &Seen::default(), &Ok(())),
        Ok("Dry-run mode selected; prerelease publishing is skipped for v0.1.0-rc1.".to_owned())
    );
    assert!(runner.calls().is_empty());

    assert_eq!(
        candidate_of(
            &runner,
            &publication("v0.1.0-rc1", &artifacts),
            &Seen::default(),
            &Ok(())
        ),
        Ok("Published release candidate v0.1.0-rc1.".to_owned())
    );
    let path = |name: &str| artifacts.join(name).display().to_string();
    assert_eq!(
        runner.calls(),
        [
            "verify-bundle".to_owned(),
            "gh release view v0.1.0-rc1 --repo markyjordan/gitserious".to_owned(),
            format!(
                "gh release create v0.1.0-rc1 {} {} {} --repo markyjordan/gitserious --verify-tag --prerelease \
                 --title v0.1.0-rc1 --notes-file {}",
                path("SHA256SUMS"),
                path("release-notes.md"),
                path("v0.1.0-rc1-gitserious"),
                path("release-notes.md")
            ),
        ]
    );
    Ok(())
}

#[test]
fn a_candidate_that_cannot_be_published_is_refused_before_any_release() -> io::Result<()> {
    let cases: [(&Change, &str); 7] = [
        (
            &|p| p.tag = "v0.1.0",
            "Release candidate tags must look like vX.Y.Z-rcN; got v0.1.0.",
        ),
        (
            &|p| p.tag = "v0.1.0-rc0",
            "Release candidate tags must look like vX.Y.Z-rcN; got v0.1.0-rc0.",
        ),
        (
            &|p| p.mode = "publish-now",
            "RELEASE_MODE must be dry-run or publish; got publish-now.",
        ),
        (
            &|p| p.has_gh_token = false,
            "GH_TOKEN or GITHUB_TOKEN is required for prerelease publication.",
        ),
        (
            &|p| p.repository = "",
            "GITHUB_REPOSITORY is required for prerelease publication.",
        ),
        (
            &|p| p.has_gh = false,
            "gh is required to publish the GitHub prerelease.",
        ),
        (
            &|_| {},
            "GitHub release v0.1.0-rc1 already exists and will not be updated.",
        ),
    ];
    for (change, message) in cases {
        let (folder, artifacts) = bundle("v0.1.0-rc1")?;
        let mut runner = CratesIo::new(folder.path());
        runner.release_exists = true;
        let mut request = publication("v0.1.0-rc1", &artifacts);
        change(&mut request);
        assert_eq!(
            candidate_of(&runner, &request, &Seen::default(), &Ok(())),
            Err(message.to_owned())
        );
        assert!(
            !runner
                .calls()
                .iter()
                .any(|call| call.starts_with("gh release create")),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn a_candidate_bundle_must_be_whole_and_verified() -> io::Result<()> {
    let cases: [(&Break, Result<(), String>, &str); 4] = [
        (
            &|dir| std::fs::remove_file(dir.join("SHA256SUMS")),
            Ok(()),
            "Release artifact checksums are required.",
        ),
        (
            &|dir| std::fs::remove_file(dir.join("release-notes.md")),
            Ok(()),
            "Release notes are required.",
        ),
        (
            &|dir| std::fs::write(dir.join("release-notes.md"), "tampered\n"),
            Ok(()),
            "SHA256SUMS digest mismatch for release-notes.md",
        ),
        (
            &|_| Ok(()),
            Err("bundle rejected".to_owned()),
            "bundle rejected",
        ),
    ];
    for (break_bundle, verdict, message) in cases {
        let (folder, artifacts) = bundle("v0.1.0-rc1")?;
        break_bundle(&artifacts)?;
        let runner = CratesIo::new(folder.path());
        assert_eq!(
            candidate_of(
                &runner,
                &publication("v0.1.0-rc1", &artifacts),
                &Seen::default(),
                &verdict
            ),
            Err(message.to_owned())
        );
        let verified = runner.calls().contains(&"verify-bundle".to_owned());
        assert_eq!(verified, message == "bundle rejected", "{message}");
        assert!(
            !runner
                .calls()
                .iter()
                .any(|call| call.starts_with("gh release")),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn a_stable_release_publishes_each_crate_in_order_then_the_release() -> io::Result<()> {
    let (folder, artifacts) = bundle("v0.1.0")?;
    let runner = CratesIo::new(folder.path());
    let seen = Seen::default();
    let dry_run = Publication {
        mode: "dry-run",
        ..publication("v0.1.0", &artifacts)
    };
    assert_eq!(
        stable_of(
            &runner,
            &dry_run,
            &crates_in(folder.path()),
            &seen,
            &Ok(()),
            &two_crates()
        ),
        Ok("Dry-run mode selected; stable publishing is skipped for v0.1.0.".to_owned())
    );
    assert!(runner.calls().is_empty());

    assert_eq!(
        stable_of(
            &runner,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &seen,
            &Ok(()),
            &two_crates()
        ),
        Ok("Published stable release v0.1.0.".to_owned())
    );
    let calls = runner.calls();
    let publishes: Vec<&str> = calls
        .iter()
        .filter(|call| call.starts_with("cargo publish"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        publishes,
        [
            "cargo publish --locked --dry-run -p gitserious-app",
            "cargo publish --locked -p gitserious-app",
            "cargo publish --locked --dry-run -p gitserious",
            "cargo publish --locked -p gitserious",
        ]
    );
    assert_eq!(calls[0], "verify-bundle");
    assert!(
        calls
            .last()
            .is_some_and(|call| call.starts_with("gh release create v0.1.0 ")
                && call.ends_with(&format!(
                    "--repo markyjordan/gitserious --verify-tag --title v0.1.0 --notes-file {}",
                    artifacts.join("release-notes.md").display()
                ))),
        "{calls:?}"
    );
    assert!(calls.contains(&"curl -fsSL --retry 5 --retry-all-errors https://crates.io/api/v1/crates/gitserious/0.1.0".to_owned()));
    assert_eq!(seen.waited.get(), Duration::ZERO);
    assert_eq!(
        *seen.said.borrow(),
        [
            "Dry-running gitserious-app 0.1.0.",
            "Publishing gitserious-app 0.1.0.",
            "Verified indexed identity for gitserious-app 0.1.0.",
            "Dry-running gitserious 0.1.0.",
            "Publishing gitserious 0.1.0.",
            "Verified indexed identity for gitserious 0.1.0.",
        ]
    );
    Ok(())
}

#[test]
fn a_crate_already_indexed_and_identical_is_not_uploaded_again() -> io::Result<()> {
    let (folder, artifacts) = bundle("v0.1.0")?;
    let runner = CratesIo::new(folder.path());
    runner
        .indexed
        .borrow_mut()
        .insert("gitserious-app".to_owned());
    let seen = Seen::default();

    assert!(
        stable_of(
            &runner,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &seen,
            &Ok(()),
            &two_crates()
        )
        .is_ok()
    );
    assert!(
        !runner
            .calls()
            .iter()
            .any(|call| call.ends_with("-p gitserious-app") && call.starts_with("cargo publish"))
    );
    assert_eq!(
        seen.said.borrow()[..2],
        [
            "Verified indexed identity for gitserious-app 0.1.0.".to_owned(),
            "gitserious-app 0.1.0 is already indexed and identical; skipping upload.".to_owned(),
        ]
    );
    Ok(())
}

#[test]
fn a_stable_release_that_cannot_be_published_is_refused_before_any_crate() -> io::Result<()> {
    let cases: [(&ChangeBoth, &str); 9] = [
        (
            &|p, _| p.tag = "v0.1.0-rc1",
            "Stable release tags must look like vX.Y.Z; got v0.1.0-rc1.",
        ),
        (
            &|p, _| p.mode = "publish-now",
            "RELEASE_MODE must be dry-run or publish; got publish-now.",
        ),
        (
            &|_, c| c.has_registry_token = false,
            "CARGO_REGISTRY_TOKEN is required for publication.",
        ),
        (
            &|p, _| p.has_gh_token = false,
            "GH_TOKEN or GITHUB_TOKEN is required for publication.",
        ),
        (
            &|p, _| p.repository = "",
            "GITHUB_REPOSITORY is required for publication.",
        ),
        (
            &|p, _| p.has_gh = false,
            "gh is required to publish the GitHub release.",
        ),
        (
            &|_, c| c.has_curl = false,
            "curl is required to verify indexed crate identity.",
        ),
        (
            &|p, _| p.artifact_dir = Path::new("missing"),
            "Release artifact checksums are required.",
        ),
        (
            &|_, _| {},
            "GitHub release v0.1.0 already exists and will not be updated.",
        ),
    ];
    for (change, message) in cases {
        let (folder, artifacts) = bundle("v0.1.0")?;
        let mut runner = CratesIo::new(folder.path());
        runner.release_exists = true;
        let mut request = publication("v0.1.0", &artifacts);
        let mut crates = crates_in(folder.path());
        change(&mut request, &mut crates);
        assert_eq!(
            stable_of(
                &runner,
                &request,
                &crates,
                &Seen::default(),
                &Ok(()),
                &two_crates()
            ),
            Err(message.to_owned())
        );
        assert!(
            !runner
                .calls()
                .iter()
                .any(|call| call.starts_with("cargo") || call.starts_with("gh release create")),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn a_stable_bundle_must_be_whole_and_verified_before_any_crate() -> io::Result<()> {
    for (tamper, verdict, message) in [
        (
            true,
            Ok(()),
            "SHA256SUMS digest mismatch for release-notes.md",
        ),
        (false, Err("bundle rejected".to_owned()), "bundle rejected"),
    ] {
        let (folder, artifacts) = bundle("v0.1.0")?;
        if tamper {
            std::fs::write(artifacts.join("release-notes.md"), "tampered\n")?;
        }
        let runner = CratesIo::new(folder.path());
        assert_eq!(
            stable_of(
                &runner,
                &publication("v0.1.0", &artifacts),
                &crates_in(folder.path()),
                &Seen::default(),
                &verdict,
                &two_crates()
            ),
            Err(message.to_owned())
        );
        assert!(
            !runner
                .calls()
                .iter()
                .any(|call| call.starts_with("cargo") || call.starts_with("gh")),
            "{message}"
        );
    }
    Ok(())
}

#[test]
fn a_crate_that_is_not_the_one_packaged_here_stops_the_release() -> io::Result<()> {
    let (folder, artifacts) = bundle("v0.1.0")?;
    let none = CratesIo::new(folder.path());
    assert_eq!(
        stable_of(
            &none,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &Seen::default(),
            &Ok(()),
            &Vec::new()
        ),
        Err("No publishable workspace packages found.".to_owned())
    );

    let mut unpackaged = CratesIo::new(folder.path());
    unpackaged.writes_crate = false;
    assert_eq!(
        stable_of(
            &unpackaged,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &Seen::default(),
            &Ok(()),
            &two_crates()
        ),
        Err("Expected packaged crate at target/package/gitserious-app-0.1.0.crate.".to_owned())
    );

    let mut other = CratesIo::new(folder.path());
    other.registry_checksum = "f".repeat(64);
    assert_eq!(
        stable_of(
            &other,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &Seen::default(),
            &Ok(()),
            &two_crates()
        ),
        Err(format!(
            "Indexed gitserious-app 0.1.0 does not match the local package archive.\nLocal checksum: {}\nRegistry checksum: {}",
            archive_digest(b"package-content"),
            "f".repeat(64)
        ))
    );
    for runner in [&unpackaged, &other] {
        assert!(
            !runner
                .calls()
                .iter()
                .any(|call| call.starts_with("gh release create"))
        );
    }
    Ok(())
}

#[test]
fn a_crate_that_never_reaches_the_index_is_waited_for_then_refused() -> io::Result<()> {
    let (folder, artifacts) = bundle("v0.1.0")?;
    let mut runner = CratesIo::new(folder.path());
    runner.never_indexed = true;
    let seen = Seen::default();

    assert_eq!(
        stable_of(
            &runner,
            &publication("v0.1.0", &artifacts),
            &crates_in(folder.path()),
            &seen,
            &Ok(()),
            &two_crates()
        ),
        Err("gitserious-app 0.1.0 did not appear in the crates.io index in time.".to_owned())
    );
    assert_eq!(seen.waited.get(), Duration::from_mins(5));
    assert!(
        !runner
            .calls()
            .contains(&"cargo publish --locked -p gitserious".to_owned())
    );
    Ok(())
}
