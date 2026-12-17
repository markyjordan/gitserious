//! Publishing a verified release bundle: a release candidate as an immutable GitHub
//! prerelease, a stable release to crates.io and then as an immutable GitHub release.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use super::verify::{self, regex};
use crate::kit::archive;
use crate::kit::cmd::{self, Cmd};

static CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+-rc[1-9][0-9]*$"));
static STABLE: LazyLock<Regex> = LazyLock::new(|| regex(r"^v[0-9]+\.[0-9]+\.[0-9]+$"));

/// How many times, and how long apart, to look for a just-published crate in the index.
const INDEX_TRIES: usize = 30;
const INDEX_WAIT: Duration = Duration::from_secs(10);

/// Crates to publish and their versions, in the order to publish them.
pub type Packages = Vec<(String, String)>;

/// A publication, as the workflow step gives it.
pub struct Publication<'a> {
    pub tag: &'a str,
    pub mode: &'a str,
    pub artifact_dir: &'a Path,
    /// The source repository, as `owner/name`, or empty.
    pub repository: &'a str,
    pub has_gh_token: bool,
    pub has_gh: bool,
}

/// What a stable publication needs besides a candidate's.
pub struct Crates<'a> {
    pub has_registry_token: bool,
    pub has_curl: bool,
    /// The folder Cargo runs in, under whose `target/package` it packages crates.
    pub folder: &'a Path,
}

/// The steps a publication hands off: verifying the bundle, waiting between looks at the
/// index, and saying what it does as it goes.
pub struct Steps<'a> {
    pub verify: &'a mut dyn FnMut() -> Result<(), String>,
    pub wait: &'a mut dyn FnMut(Duration),
    pub say: &'a mut dyn FnMut(String),
}

/// Checks the mode, refusing an unknown one. Returns whether it publishes.
fn publishes(mode: &str) -> Result<bool, String> {
    match mode {
        "dry-run" => Ok(false),
        "publish" => Ok(true),
        _ => Err(format!(
            "RELEASE_MODE must be dry-run or publish; got {mode}."
        )),
    }
}

/// Checks the bundle's checksum index, then has it verified, then checks no release
/// exists yet for the tag.
fn check_bundle(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    steps: &mut Steps<'_>,
) -> Result<(), String> {
    verify::check_index(publication.artifact_dir)?;
    (steps.verify)()?;
    let viewed = runner
        .run(
            "gh",
            &[
                "release",
                "view",
                publication.tag,
                "--repo",
                publication.repository,
            ]
            .map(OsStr::new),
        )
        .map_err(|error| format!("cannot run gh: {error}"))?;
    if viewed.success {
        return Err(format!(
            "GitHub release {} already exists and will not be updated.",
            publication.tag
        ));
    }
    Ok(())
}

/// Creates the GitHub release from every file in the bundle, in name order.
fn create_release(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    prerelease: bool,
) -> Result<(), String> {
    let dir = publication.artifact_dir;
    let mut names: Vec<OsString> = std::fs::read_dir(dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .collect();
    names.sort();
    let assets: Vec<OsString> = names
        .iter()
        .map(|name| dir.join(name).into_os_string())
        .collect();
    let notes = dir.join("release-notes.md");
    let mut args: Vec<&OsStr> = vec![
        OsStr::new("release"),
        OsStr::new("create"),
        OsStr::new(publication.tag),
    ];
    args.extend(assets.iter().map(OsString::as_os_str));
    args.extend(["--repo", publication.repository, "--verify-tag"].map(OsStr::new));
    if prerelease {
        args.push(OsStr::new("--prerelease"));
    }
    args.extend([
        OsStr::new("--title"),
        OsStr::new(publication.tag),
        OsStr::new("--notes-file"),
        notes.as_os_str(),
    ]);
    cmd::succeed(runner, "gh", &args)
}

/// Publishes a release candidate as an immutable GitHub prerelease.
pub fn candidate(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    steps: &mut Steps<'_>,
) -> Result<String, String> {
    let tag = publication.tag;
    if !CANDIDATE.is_match(tag) {
        return Err(format!(
            "Release candidate tags must look like vX.Y.Z-rcN; got {tag}."
        ));
    }
    if !publishes(publication.mode)? {
        return Ok(format!(
            "Dry-run mode selected; prerelease publishing is skipped for {tag}."
        ));
    }
    if !publication.has_gh_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required for prerelease publication.".to_owned());
    }
    if publication.repository.is_empty() {
        return Err("GITHUB_REPOSITORY is required for prerelease publication.".to_owned());
    }
    if !publication.has_gh {
        return Err("gh is required to publish the GitHub prerelease.".to_owned());
    }
    if !publication.artifact_dir.join("SHA256SUMS").is_file() {
        return Err("Release artifact checksums are required.".to_owned());
    }
    if !publication.artifact_dir.join("release-notes.md").is_file() {
        return Err("Release notes are required.".to_owned());
    }
    check_bundle(runner, publication, steps)?;
    create_release(runner, publication, true)?;
    Ok(format!("Published release candidate {tag}."))
}

/// Publishes a stable release: each crate to crates.io in dependency order, checking each
/// indexed crate is the one packaged here, then the immutable GitHub release.
/// `cargo` gives the pinned Cargo, and `packages` the crates it would publish, in order.
pub fn stable(
    runner: &dyn Cmd,
    publication: &Publication<'_>,
    crates: &Crates<'_>,
    steps: &mut Steps<'_>,
    cargo: &mut dyn FnMut() -> Result<String, String>,
    packages: &mut dyn FnMut(&str) -> Result<Packages, String>,
) -> Result<String, String> {
    let tag = publication.tag;
    if !STABLE.is_match(tag) {
        return Err(format!(
            "Stable release tags must look like vX.Y.Z; got {tag}."
        ));
    }
    if !publishes(publication.mode)? {
        return Ok(format!(
            "Dry-run mode selected; stable publishing is skipped for {tag}."
        ));
    }
    if !crates.has_registry_token {
        return Err("CARGO_REGISTRY_TOKEN is required for publication.".to_owned());
    }
    if !publication.has_gh_token {
        return Err("GH_TOKEN or GITHUB_TOKEN is required for publication.".to_owned());
    }
    if publication.repository.is_empty() {
        return Err("GITHUB_REPOSITORY is required for publication.".to_owned());
    }
    if !publication.has_gh {
        return Err("gh is required to publish the GitHub release.".to_owned());
    }
    if !crates.has_curl {
        return Err("curl is required to verify indexed crate identity.".to_owned());
    }
    if !publication.artifact_dir.join("SHA256SUMS").is_file() {
        return Err("Release artifact checksums are required.".to_owned());
    }
    check_bundle(runner, publication, steps)?;
    let cargo = cargo()?;
    let packages = packages(&cargo)?;
    if packages.is_empty() {
        return Err("No publishable workspace packages found.".to_owned());
    }
    let registry = Registry {
        runner,
        cargo: &cargo,
        folder: crates.folder,
    };
    for (package, version) in &packages {
        if registry.indexed(package, version) {
            (steps.say)(registry.verify_indexed(package, version)?);
            (steps.say)(format!(
                "{package} {version} is already indexed and identical; skipping upload."
            ));
            continue;
        }
        (steps.say)(format!("Dry-running {package} {version}."));
        registry.publish(package, true)?;
        (steps.say)(format!("Publishing {package} {version}."));
        registry.publish(package, false)?;
        registry.wait_for(package, version, steps.wait)?;
        (steps.say)(registry.verify_indexed(package, version)?);
    }
    create_release(runner, publication, false)?;
    Ok(format!("Published stable release {tag}."))
}

/// crates.io, through the pinned Cargo and curl.
struct Registry<'a> {
    runner: &'a dyn Cmd,
    cargo: &'a str,
    folder: &'a Path,
}

impl Registry<'_> {
    fn indexed(&self, package: &str, version: &str) -> bool {
        let spec = format!("{package}@{version}");
        self.runner
            .run(self.cargo, &["info", spec.as_str()].map(OsStr::new))
            .is_ok_and(|output| output.success)
    }

    fn publish(&self, package: &str, dry_run: bool) -> Result<(), String> {
        let mut args = vec!["publish", "--locked"];
        if dry_run {
            args.push("--dry-run");
        }
        args.extend(["-p", package]);
        cmd::succeed(
            self.runner,
            self.cargo,
            &args.iter().map(OsStr::new).collect::<Vec<_>>(),
        )
    }

    /// Waits for a just-published crate to appear in the index.
    fn wait_for(
        &self,
        package: &str,
        version: &str,
        wait: &mut dyn FnMut(Duration),
    ) -> Result<(), String> {
        for _ in 0..INDEX_TRIES {
            if self.indexed(package, version) {
                return Ok(());
            }
            wait(INDEX_WAIT);
        }
        Err(format!(
            "{package} {version} did not appear in the crates.io index in time."
        ))
    }

    /// Checks the indexed crate is byte for byte the one Cargo packages here.
    fn verify_indexed(&self, package: &str, version: &str) -> Result<String, String> {
        let args = ["package", "--locked", "--no-verify", "-p", package].map(OsStr::new);
        let packaged = self
            .runner
            .read(self.cargo, &args)
            .map_err(|error| format!("cannot run {}: {error}", self.cargo))?;
        if !packaged.success {
            return Err(format!("`{}` failed", cmd::command_line(self.cargo, &args)));
        }
        let crate_file = format!("target/package/{package}-{version}.crate");
        if !self.folder.join(&crate_file).is_file() {
            return Err(format!("Expected packaged crate at {crate_file}."));
        }
        let local = archive::sha256_file(&self.folder.join(&crate_file))
            .map_err(|error| format!("cannot read {crate_file}: {error}"))?;
        let url = format!("https://crates.io/api/v1/crates/{package}/{version}");
        let fetched = self
            .runner
            .read(
                "curl",
                &["-fsSL", "--retry", "5", "--retry-all-errors", url.as_str()].map(OsStr::new),
            )
            .map_err(|error| format!("cannot run curl: {error}"))?;
        if !fetched.success {
            return Err(format!("cannot fetch {url}"));
        }
        let registry = serde_json::from_str::<Value>(&fetched.stdout)
            .ok()
            .and_then(|record| {
                record
                    .pointer("/version/checksum")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        if registry.is_empty() || registry != local {
            let shown = if registry.is_empty() {
                "<missing>"
            } else {
                registry.as_str()
            };
            return Err(format!(
                "Indexed {package} {version} does not match the local package archive.\n\
                 Local checksum: {local}\nRegistry checksum: {shown}"
            ));
        }
        Ok(format!(
            "Verified indexed identity for {package} {version}."
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::io;
    use std::path::PathBuf;

    use super::*;
    use crate::kit::cmd::{Exit, Output};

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
    fn a_candidate_is_verified_then_published_as_a_prerelease_of_every_bundle_file()
    -> io::Result<()> {
        let (folder, artifacts) = bundle("v0.1.0-rc1")?;
        let runner = CratesIo::new(folder.path());
        let dry_run = Publication {
            mode: "dry-run",
            ..publication("v0.1.0-rc1", &artifacts)
        };
        assert_eq!(
            candidate_of(&runner, &dry_run, &Seen::default(), &Ok(())),
            Ok(
                "Dry-run mode selected; prerelease publishing is skipped for v0.1.0-rc1."
                    .to_owned()
            )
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
            !runner.calls().iter().any(
                |call| call.ends_with("-p gitserious-app") && call.starts_with("cargo publish")
            )
        );
        assert_eq!(
            seen.said.borrow()[..2],
            [
                "Verified indexed identity for gitserious-app 0.1.0.".to_owned(),
                "gitserious-app 0.1.0 is already indexed and identical; skipping upload."
                    .to_owned(),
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
}
