//! The release bundle: every target archive renamed for the release, the source archive,
//! notes, installer, package list, manifest, and SHA256SUMS over them all.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::TARGETS;
use super::tag::Tag;
use crate::kit::archive;
use crate::kit::cmd::Cmd;
use crate::kit::rust;

/// What to assemble, as the workflow step gives it.
pub struct Bundle<'a> {
    /// `dry-run`, `vX.Y.Z`, or `vX.Y.Z-rcN`.
    pub tag: &'a str,
    /// `dry-run` or `publish`.
    pub mode: &'a str,
    /// The folder the native jobs' archives were downloaded below.
    pub binary_dir: &'a Path,
    pub artifact_dir: &'a Path,
    /// The time to record, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub created_at: &'a str,
}

/// The manifest, its fields in the order the release contract lists them.
#[derive(Serialize)]
struct Manifest<'a> {
    release_tag: &'a str,
    release_mode: &'a str,
    source_commit: String,
    workspace_version: String,
    rust_toolchain: &'a str,
    created_at: &'a str,
    targets: Vec<TargetRecord>,
    source_archive: SourceRecord,
}

#[derive(Serialize)]
struct TargetRecord {
    target: &'static str,
    filename: String,
    sha256: String,
}

#[derive(Serialize)]
struct SourceRecord {
    filename: String,
    sha256: String,
}

/// Assembles the bundle from the checkout `root` into `bundle.artifact_dir`, replacing it.
pub fn assemble(
    runner: &dyn Cmd,
    root: &Path,
    bundle: &Bundle<'_>,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<String, String> {
    let Bundle {
        tag,
        mode,
        binary_dir,
        artifact_dir,
        created_at,
    } = *bundle;
    if !matches!(mode, "dry-run" | "publish") {
        return Err(format!(
            "RELEASE_MODE must be dry-run or publish; got {mode}."
        ));
    }
    let parsed = if tag == "dry-run" {
        if mode != "dry-run" {
            return Err("The dry-run sentinel cannot be assembled in publish mode.".to_owned());
        }
        None
    } else {
        Some(Tag::parse(tag).ok_or_else(|| {
            format!("RELEASE_TAG must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got {tag}.")
        })?)
    };
    for file in [
        "CHANGELOG.md",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        if !root.join(file).is_file() {
            return Err(format!("{file} is required to assemble release artifacts."));
        }
    }

    let toolchain = &crate::repo::policy::pin(root)?;
    let cargo = cargo()?;
    let version = workspace_version(runner, &cargo)?;
    if let Some(parsed) = &parsed
        && parsed.version != version
    {
        return Err(format!(
            "Tag version {} does not match workspace version {version}.",
            parsed.version
        ));
    }
    let artifact_version = tag
        .strip_prefix('v')
        .filter(|_| parsed.is_some())
        .unwrap_or(&version);

    if artifact_dir.exists() {
        std::fs::remove_dir_all(artifact_dir)
            .map_err(|error| format!("cannot clear {}: {error}", artifact_dir.display()))?;
    }
    std::fs::create_dir_all(artifact_dir)
        .map_err(|error| format!("cannot make {}: {error}", artifact_dir.display()))?;
    let targets = copy_targets(binary_dir, artifact_dir, artifact_version)?;
    write_texts(runner, &cargo, root, artifact_dir, &version)?;
    let (source_name, source_commit, source_digest) =
        archive_source(runner, root, artifact_dir, artifact_version)?;

    let manifest = Manifest {
        release_tag: tag,
        release_mode: mode,
        source_commit,
        workspace_version: version,
        rust_toolchain: toolchain,
        created_at,
        targets,
        source_archive: SourceRecord {
            filename: source_name,
            sha256: source_digest,
        },
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    write(
        artifact_dir,
        "release-manifest.json",
        format!("{json}\n").as_bytes(),
    )?;
    write(artifact_dir, "SHA256SUMS", sums(artifact_dir)?.as_bytes())?;
    Ok(format!(
        "Assembled {mode} release bundle in {}.",
        artifact_dir.display()
    ))
}

fn write(artifact_dir: &Path, name: &str, contents: &[u8]) -> Result<(), String> {
    std::fs::write(artifact_dir.join(name), contents)
        .map_err(|error| format!("cannot write {name}: {error}"))
}

/// The one version every workspace crate has.
fn workspace_version(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let versions: BTreeSet<String> = rust::workspace(runner, cargo)?
        .packages
        .into_iter()
        .map(|package| package.version)
        .collect();
    if versions.len() != 1 {
        let listed: Vec<String> = versions
            .iter()
            .map(|version| format!("'{version}'"))
            .collect();
        return Err(format!(
            "expected one workspace version, got: [{}]",
            listed.join(", ")
        ));
    }
    Ok(versions.into_iter().next().unwrap_or_default())
}

/// Copies each target's checked archive into the bundle under its release name, with a
/// `.sha256` beside it, and returns the manifest's target records.
fn copy_targets(
    binary_dir: &Path,
    artifact_dir: &Path,
    artifact_version: &str,
) -> Result<Vec<TargetRecord>, String> {
    let mut targets = Vec::new();
    for target in TARGETS {
        let extension = if target.contains("-windows-") {
            "zip"
        } else {
            "tar.gz"
        };
        let input = format!("gitserious-{target}.{extension}");
        let public = format!("gitserious-{artifact_version}-{target}.{extension}");
        let archive_path = one_below(binary_dir, &input)?;
        let checksum_path = one_below(binary_dir, &format!("{input}.sha256"))?;
        let digest = checked_digest(&archive_path, &checksum_path, &input)?;
        std::fs::copy(&archive_path, artifact_dir.join(&public))
            .map_err(|error| format!("cannot copy {input}: {error}"))?;
        write(
            artifact_dir,
            &format!("{public}.sha256"),
            format!("{digest}  {public}\n").as_bytes(),
        )?;
        targets.push(TargetRecord {
            target,
            filename: public,
            sha256: digest,
        });
    }
    Ok(targets)
}

/// Writes the changelog, the installer, Cargo's package file list, and the release notes.
fn write_texts(
    runner: &dyn Cmd,
    cargo: &str,
    root: &Path,
    artifact_dir: &Path,
    version: &str,
) -> Result<(), String> {
    let changelog = std::fs::read_to_string(root.join("CHANGELOG.md"))
        .map_err(|error| format!("cannot read CHANGELOG.md: {error}"))?;
    write(artifact_dir, "CHANGELOG.md", changelog.as_bytes())?;
    let installer = std::fs::read(root.join("scripts/release/install.sh"))
        .map_err(|error| format!("cannot read scripts/release/install.sh: {error}"))?;
    write(artifact_dir, "install.sh", &installer)?;
    let package_list = ["package", "--locked", "--workspace", "--list"].map(OsStr::new);
    let listed = runner
        .read(cargo, &package_list)
        .map_err(|error| format!("cannot run {cargo}: {error}"))?;
    if !listed.success {
        return Err(format!("`{cargo} package --list` failed"));
    }
    write(artifact_dir, "package-files.txt", listed.stdout.as_bytes())?;
    let notes = release_notes(&changelog, version)
        .ok_or_else(|| format!("CHANGELOG.md does not contain release notes for {version}."))?;
    write(artifact_dir, "release-notes.md", notes.as_bytes())
}

/// Archives the checkout's HEAD as `gitserious-<version>-source.tar.gz`, returning its name,
/// the commit, and its digest.
fn archive_source(
    runner: &dyn Cmd,
    root: &Path,
    artifact_dir: &Path,
    artifact_version: &str,
) -> Result<(String, String, String), String> {
    let name = format!("gitserious-{artifact_version}-source.tar.gz");
    let prefix = format!("--prefix=gitserious-{artifact_version}/");
    let output = artifact_dir.join(&name);
    let arguments = [
        OsStr::new("-C"),
        root.as_os_str(),
        OsStr::new("archive"),
        OsStr::new("--format=tar.gz"),
        OsStr::new(&prefix),
        OsStr::new("-o"),
        output.as_os_str(),
        OsStr::new("HEAD"),
    ];
    match runner.run("git", &arguments) {
        Ok(result) if result.success => {}
        Ok(result) => {
            return Err(format!(
                "cannot archive the source: {}",
                result.stderr.trim()
            ));
        }
        Err(error) => return Err(format!("cannot run git: {error}")),
    }
    let commit = match runner.run(
        "git",
        &[
            OsStr::new("-C"),
            root.as_os_str(),
            OsStr::new("rev-parse"),
            OsStr::new("HEAD"),
        ],
    ) {
        Ok(result) if result.success => result.stdout.trim().to_owned(),
        Ok(result) => return Err(format!("cannot resolve HEAD: {}", result.stderr.trim())),
        Err(error) => return Err(format!("cannot run git: {error}")),
    };
    let digest =
        archive::sha256_file(&output).map_err(|error| format!("cannot read {name}: {error}"))?;
    Ok((name, commit, digest))
}

/// The one file named `name` anywhere below `folder`.
fn one_below(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(current) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.is_file() && path.file_name() == Some(OsStr::new(name)) {
                found.push(path);
            }
        }
    }
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!(
            "Expected exactly one {name} below {}; found {}.",
            folder.display(),
            found.len()
        )),
    }
}

/// The archive's digest, once its `.sha256` names it and agrees with it.
fn checked_digest(archive_path: &Path, checksum_path: &Path, name: &str) -> Result<String, String> {
    let record = std::fs::read_to_string(checksum_path)
        .map_err(|error| format!("cannot read {}: {error}", checksum_path.display()))?;
    let record = record.trim();
    let recorded = record
        .split_once(' ')
        .filter(|(digest, rest)| {
            digest.len() == 64
                && digest
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                && rest.strip_prefix([' ', '*']) == Some(name)
        })
        .map(|(digest, _)| digest.to_owned())
        .ok_or_else(|| format!("invalid checksum record in {}", checksum_path.display()))?;
    let digest = archive::sha256_file(archive_path)
        .map_err(|error| format!("cannot read {name}: {error}"))?;
    if digest != recorded {
        return Err(format!("checksum mismatch for {name}"));
    }
    Ok(digest)
}

/// The changelog's section for `version`: from the first line starting `## [version]` up to,
/// not including, the next `## [` heading. None when no line starts with that heading.
fn release_notes(changelog: &str, version: &str) -> Option<String> {
    let heading = format!("## [{version}]");
    let mut lines = changelog
        .lines()
        .skip_while(|line| !line.starts_with(&heading));
    let first = lines.next()?;
    let mut notes = vec![first];
    notes.extend(lines.take_while(|line| !line.starts_with("## [")));
    let mut text = notes.join("\n");
    text.push('\n');
    Some(text)
}

/// `<digest>  <name>` for every file in `folder` but SHA256SUMS, by name.
fn sums(folder: &Path) -> Result<String, String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map_err(|error| format!("cannot list {}: {error}", folder.display()))?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "SHA256SUMS")
        .collect();
    names.sort();
    let mut lines = Vec::new();
    for name in names {
        let digest = archive::sha256_file(&folder.join(&name))
            .map_err(|error| format!("cannot read {name}: {error}"))?;
        lines.push(format!("{digest}  {name}"));
    }
    Ok(format!("{}\n", lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::kit::cmd::{Exit, Fake, Output, System};
    use crate::repo::release::verify;

    /// Git as installed, and every other program as `Fake` answers it.
    struct RealGit(Fake);

    impl Cmd for RealGit {
        fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
            if program == "git" {
                System.run(program, args)
            } else {
                self.0.run(program, args)
            }
        }

        fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit> {
            if program == "git" {
                System.stream(program, args)
            } else {
                self.0.stream(program, args)
            }
        }

        fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
            if program == "git" {
                System.read(program, args)
            } else {
                self.0.read(program, args)
            }
        }
    }

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    /// `cargo metadata` for one crate per version, and `cargo package --list`.
    fn cargo(versions: &[&str]) -> RealGit {
        let packages: Vec<String> = versions
            .iter()
            .enumerate()
            .map(|(index, version)| {
                format!(r#"{{"name":"c{index}","version":"{version}","id":"c{index}","source":null,"dependencies":[],"targets":[],"features":{{}},"manifest_path":"/r/c{index}/Cargo.toml"}}"#)
            })
            .collect();
        let members: Vec<String> = (0..versions.len())
            .map(|index| format!(r#""c{index}""#))
            .collect();
        let metadata = format!(
            r#"{{"packages":[{}],"workspace_members":[{}],"resolve":null,"workspace_root":"/r","target_directory":"/r/target","version":1}}"#,
            packages.join(","),
            members.join(",")
        );
        RealGit(Fake::new(vec![
            ("cargo metadata", says(&metadata)),
            (
                "cargo package",
                says("Cargo.toml\nCargo.lock\nsrc/main.rs\n"),
            ),
        ]))
    }

    const CHANGELOG: &str = "# Changelog\n\n## [0.1.0] - 2026-08-01\n\n- Fixture release.\n\n## [0.0.9] - 2026-07-01\n\n- Older.\n";

    /// A committed checkout and a folder of the six native archives with their checksums.
    fn checkout() -> io::Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("repo");
        std::fs::create_dir_all(root.join("scripts/release"))?;
        std::fs::write(root.join("Cargo.toml"), "[workspace]\n")?;
        std::fs::write(root.join("Cargo.lock"), "version = 4\n")?;
        std::fs::write(
            root.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.96.0\"\n",
        )?;
        std::fs::write(root.join("CHANGELOG.md"), CHANGELOG)?;
        std::fs::write(root.join("scripts/release/install.sh"), "#!/bin/sh\n")?;
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "commit",
                "-qm",
                "source",
            ],
        ] {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .status()?;
            if !status.success() {
                return Err(io::Error::other(format!("git {args:?} failed")));
            }
        }
        let binaries = folder.path().join("binaries");
        std::fs::create_dir(&binaries)?;
        for target in TARGETS {
            let extension = if target.contains("-windows-") {
                "zip"
            } else {
                "tar.gz"
            };
            write_native(&binaries, &format!("gitserious-{target}.{extension}"))?;
        }
        Ok((folder, root, binaries))
    }

    /// A real archive for the target `name` names, holding what a release ships, and its
    /// checksum.
    fn write_native(binaries: &Path, name: &str) -> io::Result<()> {
        let stage = tempfile::tempdir()?;
        let windows = name.ends_with("zip");
        let mut files = vec![
            "LICENSE-APACHE-2.0".to_owned(),
            "LICENSE-MIT".to_owned(),
            "README.md".to_owned(),
            "completions/gitserious.bash".to_owned(),
            "completions/_gitserious".to_owned(),
            "completions/gitserious.fish".to_owned(),
            "completions/_gitserious.ps1".to_owned(),
        ];
        if !windows {
            files.push("man/man1/gitserious.1".to_owned());
        }
        for file in &files {
            let path = stage.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap_or(stage.path()))?;
            std::fs::write(path, file)?;
        }
        let binary = stage.path().join(if windows {
            "gitserious.exe"
        } else {
            "gitserious"
        });
        std::fs::write(&binary, "binary")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755))?;
        }
        if windows {
            archive::write_zip(stage.path(), &binaries.join(name), &["gitserious.exe"])?;
        } else {
            archive::write_tar_gz(stage.path(), &binaries.join(name), &["gitserious"])?;
        }
        let digest = archive::sha256_file(&binaries.join(name))?;
        std::fs::write(
            binaries.join(format!("{name}.sha256")),
            format!("{digest}  {name}\n"),
        )
    }

    fn assemble_of(
        runner: &RealGit,
        root: &Path,
        binaries: &Path,
        artifacts: &Path,
        tag: &str,
        mode: &str,
    ) -> Result<String, String> {
        assemble(
            runner,
            root,
            &Bundle {
                tag,
                mode,
                binary_dir: binaries,
                artifact_dir: artifacts,
                created_at: "2026-08-04T00:00:00Z",
            },
            &mut || Ok("cargo".to_owned()),
        )
    }

    #[test]
    fn the_notes_are_the_version_section_alone() {
        assert_eq!(
            release_notes(CHANGELOG, "0.1.0").as_deref(),
            Some("## [0.1.0] - 2026-08-01\n\n- Fixture release.\n\n")
        );
        assert_eq!(
            release_notes(CHANGELOG, "0.0.9").as_deref(),
            Some("## [0.0.9] - 2026-07-01\n\n- Older.\n")
        );
        assert_eq!(release_notes(CHANGELOG, "0.2.0"), None);
    }

    #[test]
    fn an_assembled_bundle_is_one_the_verifier_accepts() -> io::Result<()> {
        let (folder, root, binaries) = checkout()?;
        let artifacts = folder.path().join("artifacts");
        let runner = cargo(&["0.1.0"]);

        assert_eq!(
            assemble_of(
                &runner,
                &root,
                &binaries,
                &artifacts,
                "v0.1.0-rc1",
                "publish"
            ),
            Ok(format!(
                "Assembled publish release bundle in {}.",
                artifacts.display()
            ))
        );
        let manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
            artifacts.join("release-manifest.json"),
        )?)
        .map_err(io::Error::other)?;
        assert_eq!(manifest["release_tag"], "v0.1.0-rc1");
        assert_eq!(manifest["rust_toolchain"], "1.96.0");
        assert_eq!(
            manifest["targets"][5]["filename"],
            "gitserious-0.1.0-rc1-x86_64-pc-windows-msvc.zip"
        );
        assert_eq!(
            std::fs::read_to_string(artifacts.join("release-notes.md"))?,
            "## [0.1.0] - 2026-08-01\n\n- Fixture release.\n\n"
        );
        let commit = manifest["source_commit"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let verified = verify::verify(&verify::Verification {
            tag: "v0.1.0-rc1",
            mode: "publish",
            artifact_dir: &artifacts,
            source_commit: &commit,
            installer: &root.join("scripts/release/install.sh"),
        });
        assert!(verified.is_ok(), "{verified:?}");
        Ok(())
    }

    #[test]
    fn a_dry_run_is_named_for_the_workspace_version() -> io::Result<()> {
        let (folder, root, binaries) = checkout()?;
        let artifacts = folder.path().join("artifacts");

        assemble_of(
            &cargo(&["0.1.0"]),
            &root,
            &binaries,
            &artifacts,
            "dry-run",
            "dry-run",
        )
        .map_err(io::Error::other)?;
        assert!(artifacts.join("gitserious-0.1.0-source.tar.gz").is_file());
        assert!(
            artifacts
                .join("gitserious-0.1.0-x86_64-apple-darwin.tar.gz.sha256")
                .is_file()
        );
        Ok(())
    }

    #[test]
    fn bad_requests_and_inputs_are_refused_by_name() -> io::Result<()> {
        let check = |tag: &str,
                     mode: &str,
                     versions: &[&str],
                     edit: &dyn Fn(&Path, &Path) -> io::Result<()>,
                     message: String|
         -> io::Result<()> {
            let (folder, root, binaries) = checkout()?;
            edit(&root, &binaries)?;
            let result = assemble_of(
                &cargo(versions),
                &root,
                &binaries,
                &folder.path().join("artifacts"),
                tag,
                mode,
            );
            assert!(
                result.as_ref().is_err_and(|error| *error == message),
                "{message}: {result:?}"
            );
            Ok(())
        };
        let nothing = |_: &Path, _: &Path| Ok(());
        check(
            "v0.1.0",
            "publish-now",
            &["0.1.0"],
            &nothing,
            "RELEASE_MODE must be dry-run or publish; got publish-now.".to_owned(),
        )?;
        check(
            "v1",
            "publish",
            &["0.1.0"],
            &nothing,
            "RELEASE_TAG must be dry-run, vX.Y.Z, or vX.Y.Z-rcN; got v1.".to_owned(),
        )?;
        check(
            "dry-run",
            "publish",
            &["0.1.0"],
            &nothing,
            "The dry-run sentinel cannot be assembled in publish mode.".to_owned(),
        )?;
        for file in [
            "CHANGELOG.md",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ] {
            check(
                "v0.1.0",
                "publish",
                &["0.1.0"],
                &|root: &Path, _: &Path| std::fs::remove_file(root.join(file)),
                format!("{file} is required to assemble release artifacts."),
            )?;
        }
        check(
            "v0.1.0",
            "publish",
            &["0.1.0", "0.2.0"],
            &nothing,
            "expected one workspace version, got: ['0.1.0', '0.2.0']".to_owned(),
        )?;
        check(
            "v0.2.0",
            "publish",
            &["0.1.0"],
            &nothing,
            "Tag version 0.2.0 does not match workspace version 0.1.0.".to_owned(),
        )?;
        Ok(())
    }

    /// A change to the folder of native archives.
    type Edit = dyn Fn(&Path) -> io::Result<()>;

    #[test]
    fn native_archives_must_be_single_and_checked() -> io::Result<()> {
        let cases: [(&str, &Edit, &str); 5] = [
            (
                "gitserious-x86_64-pc-windows-msvc.zip",
                &|binaries| {
                    std::fs::remove_file(binaries.join("gitserious-x86_64-pc-windows-msvc.zip"))
                },
                "Expected exactly one gitserious-x86_64-pc-windows-msvc.zip below {}; found 0.",
            ),
            (
                "gitserious-x86_64-apple-darwin.tar.gz",
                &|binaries| {
                    std::fs::create_dir(binaries.join("duplicate"))?;
                    std::fs::copy(
                        binaries.join("gitserious-x86_64-apple-darwin.tar.gz"),
                        binaries.join("duplicate/gitserious-x86_64-apple-darwin.tar.gz"),
                    )
                    .map(|_| ())
                },
                "Expected exactly one gitserious-x86_64-apple-darwin.tar.gz below {}; found 2.",
            ),
            (
                "gitserious-x86_64-apple-darwin.tar.gz.sha256",
                &|binaries| {
                    std::fs::remove_file(
                        binaries.join("gitserious-x86_64-apple-darwin.tar.gz.sha256"),
                    )
                },
                "Expected exactly one gitserious-x86_64-apple-darwin.tar.gz.sha256 below {}; found 0.",
            ),
            (
                "gitserious-x86_64-unknown-linux-gnu.tar.gz.sha256",
                &|binaries| {
                    std::fs::write(
                        binaries.join("gitserious-x86_64-unknown-linux-gnu.tar.gz.sha256"),
                        "not a checksum\n",
                    )
                },
                "invalid checksum record in {file}",
            ),
            (
                "gitserious-x86_64-unknown-linux-gnu.tar.gz",
                &|binaries| {
                    std::fs::write(
                        binaries.join("gitserious-x86_64-unknown-linux-gnu.tar.gz"),
                        "corrupt",
                    )
                },
                "checksum mismatch for gitserious-x86_64-unknown-linux-gnu.tar.gz",
            ),
        ];
        for (name, edit, message) in cases {
            let (folder, root, binaries) = checkout()?;
            edit(&binaries)?;
            let result = assemble_of(
                &cargo(&["0.1.0"]),
                &root,
                &binaries,
                &folder.path().join("artifacts"),
                "v0.1.0",
                "publish",
            );
            let message = message
                .replace("{file}", &binaries.join(name).display().to_string())
                .replace("{}", &binaries.display().to_string());
            assert_eq!(result, Err(message), "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_changelog_without_the_version_has_no_notes() -> io::Result<()> {
        let (folder, root, binaries) = checkout()?;
        std::fs::write(
            root.join("CHANGELOG.md"),
            "# Changelog\n\n## [0.0.9] - 2026-07-01\n",
        )?;

        assert_eq!(
            assemble_of(
                &cargo(&["0.1.0"]),
                &root,
                &binaries,
                &folder.path().join("artifacts"),
                "v0.1.0",
                "publish"
            ),
            Err("CHANGELOG.md does not contain release notes for 0.1.0.".to_owned())
        );
        Ok(())
    }
}
