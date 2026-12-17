//! One target's release archive: gitserious built for it and run once, with the README,
//! licences, completions, and on Unix the man pages.

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::archive;
use crate::kit::cmd::{self, Cmd};

/// The files every archive ships beside the binary.
const SHIPPED: [&str; 3] = ["README.md", "LICENSE-MIT", "LICENSE-APACHE-2.0"];

/// What to build, as the workflow's matrix gives it.
pub struct Binary<'a> {
    pub target: &'a str,
    /// `tar.gz` or `zip`.
    pub format: &'a str,
    pub output_dir: &'a Path,
}

/// Builds `binary.target` in the checkout `root` and writes its archive and the archive's
/// `.sha256` to the output folder.
pub fn build(
    runner: &dyn Cmd,
    root: &Path,
    binary: &Binary<'_>,
    cargo: &mut dyn FnMut() -> Result<String, String>,
) -> Result<String, String> {
    let Binary {
        target,
        format,
        output_dir,
    } = *binary;
    if !matches!(format, "tar.gz" | "zip") {
        return Err(format!(
            "ARCHIVE_FORMAT must be tar.gz or zip; got {format}."
        ));
    }
    let windows = target.contains("-windows-");
    if windows && format != "zip" {
        return Err("Windows targets must use zip archives.".to_owned());
    }
    if !windows && format == "zip" {
        return Err("Only Windows targets may use zip archives.".to_owned());
    }
    if let Some(missing) = SHIPPED.iter().find(|file| !root.join(file).is_file()) {
        return Err(format!("{missing} is required in release archives."));
    }

    let cargo = cargo()?;
    let arguments = [
        "build",
        "--locked",
        "--package",
        "gitserious",
        "--bin",
        "gitserious",
        "--release",
        "--target",
        target,
    ];
    cmd::succeed(runner, &cargo, &arguments.map(OsStr::new))?;
    let suffix = if windows { ".exe" } else { "" };
    let relative = format!("target/{target}/release/gitserious{suffix}");
    let built = root.join(&relative);
    if !built.is_file() {
        return Err(format!("Expected release binary at {relative}."));
    }
    make_executable(&built)?;
    let program = built
        .to_str()
        .ok_or_else(|| format!("{} is not UTF-8", built.display()))?;
    match runner.run(program, &[]) {
        Ok(output) if output.success => {}
        Ok(output) => {
            return Err(format!(
                "{relative} failed when run: {}",
                output.stderr.trim()
            ));
        }
        Err(error) => return Err(format!("cannot run {relative}: {error}")),
    }

    let stage = tempfile::tempdir().map_err(|error| format!("cannot make a folder: {error}"))?;
    let staged = |name: &str| stage.path().join(name);
    let copy = |from: &Path, to: &Path| {
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|error| format!("cannot stage {}: {error}", from.display()))
    };
    copy(&built, &staged(&format!("gitserious{suffix}")))?;
    for file in SHIPPED {
        copy(&root.join(file), &staged(file))?;
    }
    // Windows has no man, so only the Unix archives carry the man pages.
    if !windows {
        generate(runner, &cargo, "man", &staged("man"))?;
    }
    generate(runner, &cargo, "completions", &staged("completions"))?;

    std::fs::create_dir_all(output_dir)
        .map_err(|error| format!("cannot make {}: {error}", output_dir.display()))?;
    let name = format!("gitserious-{target}.{format}");
    let path = output_dir.join(&name);
    let written = if windows {
        archive::write_zip(stage.path(), &path, &["gitserious.exe"])
    } else {
        archive::write_tar_gz(stage.path(), &path, &["gitserious"])
    };
    written.map_err(|error| format!("cannot write {name}: {error}"))?;
    let digest =
        archive::sha256_file(&path).map_err(|error| format!("cannot read {name}: {error}"))?;
    std::fs::write(
        output_dir.join(format!("{name}.sha256")),
        format!("{digest}  {name}\n"),
    )
    .map_err(|error| format!("cannot write {name}.sha256: {error}"))?;
    Ok(format!("Built and exercised {name}."))
}

/// Runs `cargo xtask build <what> --out <out>`, as the checkout's own xtask makes them.
fn generate(runner: &dyn Cmd, cargo: &str, what: &str, out: &Path) -> Result<(), String> {
    let args = [
        OsStr::new("xtask"),
        OsStr::new("build"),
        OsStr::new(what),
        OsStr::new("--out"),
        out.as_os_str(),
    ];
    match runner.run(cargo, &args) {
        Ok(output) if output.success => Ok(()),
        Ok(output) => Err(format!("cannot build the {what}: {}", output.stderr.trim())),
        Err(error) => Err(format!("cannot run {cargo}: {error}")),
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path)
            .map_err(|error| error.to_string())?
            .permissions();
        permissions.set_mode(permissions.mode() | 0o111);
        std::fs::set_permissions(path, permissions).map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::kit::archive::Kind;
    use crate::kit::cmd::{Fake, Output};

    fn says(success: bool) -> Output {
        Output {
            success,
            stdout: String::new(),
            stderr: if success {
                String::new()
            } else {
                "boom".to_owned()
            },
        }
    }

    /// A checkout holding the shipped files and, unless `built` is false, the binary Cargo
    /// would have built for `target`.
    fn checkout(target: &str, built: bool) -> io::Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for file in SHIPPED {
            std::fs::write(root.path().join(file), file)?;
        }
        if built {
            let suffix = if target.contains("-windows-") {
                ".exe"
            } else {
                ""
            };
            let folder = root.path().join(format!("target/{target}/release"));
            std::fs::create_dir_all(&folder)?;
            std::fs::write(folder.join(format!("gitserious{suffix}")), "binary")?;
        }
        Ok(root)
    }

    fn build_of(runner: &Fake, root: &Path, target: &str, format: &str) -> Result<String, String> {
        build(
            runner,
            root,
            &Binary {
                target,
                format,
                output_dir: &root.join("out"),
            },
            &mut || Ok("cargo".to_owned()),
        )
    }

    /// Cargo answering every call, and the built binary answering `binary_runs`.
    fn runner(root: &Path, target: &str, binary_runs: bool) -> Fake {
        let suffix = if target.contains("-windows-") {
            ".exe"
        } else {
            ""
        };
        let binary = root.join(format!("target/{target}/release/gitserious{suffix}"));
        Fake::new(vec![
            ("cargo", says(true)),
            (binary.to_str().unwrap_or_default(), says(binary_runs)),
        ])
    }

    #[test]
    fn a_unix_archive_holds_the_binary_and_shipped_files() -> io::Result<()> {
        let target = "x86_64-unknown-linux-gnu";
        let root = checkout(target, true)?;
        let runner = runner(root.path(), target, true);

        assert_eq!(
            build_of(&runner, root.path(), target, "tar.gz"),
            Ok(format!("Built and exercised gitserious-{target}.tar.gz."))
        );
        let archive_path = root.path().join(format!("out/gitserious-{target}.tar.gz"));
        let members = archive::read_tar_gz(&archive_path)?;
        let names: Vec<_> = members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "LICENSE-APACHE-2.0",
                "LICENSE-MIT",
                "README.md",
                "gitserious"
            ]
        );
        assert!(members.iter().all(|member| member.kind == Kind::File));
        #[cfg(unix)]
        assert_eq!(members[3].mode & 0o111, 0o111);
        let digest = archive::sha256_file(&archive_path)?;
        assert_eq!(
            std::fs::read_to_string(
                root.path()
                    .join(format!("out/gitserious-{target}.tar.gz.sha256"))
            )?,
            format!("{digest}  gitserious-{target}.tar.gz\n")
        );
        let calls = runner.calls();
        assert_eq!(
            calls[0],
            format!(
                "cargo build --locked --package gitserious --bin gitserious --release --target {target}"
            )
        );
        assert!(
            calls[2].starts_with("cargo xtask build man --out ")
                && calls[2].ends_with(&format!("{}man", std::path::MAIN_SEPARATOR)),
            "{calls:?}"
        );
        assert!(
            calls[3].starts_with("cargo xtask build completions --out "),
            "{calls:?}"
        );
        Ok(())
    }

    #[test]
    fn a_windows_archive_is_a_zip_without_man_pages() -> io::Result<()> {
        let target = "x86_64-pc-windows-msvc";
        let root = checkout(target, true)?;
        let runner = runner(root.path(), target, true);

        assert_eq!(
            build_of(&runner, root.path(), target, "zip"),
            Ok(format!("Built and exercised gitserious-{target}.zip."))
        );
        let members = archive::read_zip(&root.path().join(format!("out/gitserious-{target}.zip")))?;
        let names: Vec<_> = members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "LICENSE-APACHE-2.0",
                "LICENSE-MIT",
                "README.md",
                "gitserious.exe"
            ]
        );
        assert_eq!(members[3].mode & 0o777, 0o755);
        assert!(!runner.calls().iter().any(|call| call.contains("build man")));
        Ok(())
    }

    #[test]
    fn bad_requests_build_nothing() -> io::Result<()> {
        let cases = [
            (
                "x86_64-unknown-linux-gnu",
                "7z",
                "ARCHIVE_FORMAT must be tar.gz or zip; got 7z.",
            ),
            (
                "x86_64-pc-windows-msvc",
                "tar.gz",
                "Windows targets must use zip archives.",
            ),
            (
                "x86_64-unknown-linux-gnu",
                "zip",
                "Only Windows targets may use zip archives.",
            ),
        ];
        for (target, format, message) in cases {
            let root = checkout(target, true)?;
            let runner = runner(root.path(), target, true);
            assert_eq!(
                build_of(&runner, root.path(), target, format),
                Err(message.to_owned())
            );
            assert!(runner.calls().is_empty());
        }
        for file in SHIPPED {
            let root = checkout("x86_64-unknown-linux-gnu", true)?;
            std::fs::remove_file(root.path().join(file))?;
            let runner = runner(root.path(), "x86_64-unknown-linux-gnu", true);
            assert_eq!(
                build_of(&runner, root.path(), "x86_64-unknown-linux-gnu", "tar.gz"),
                Err(format!("{file} is required in release archives."))
            );
            assert!(runner.calls().is_empty());
        }
        Ok(())
    }

    #[test]
    fn a_build_must_leave_a_binary_that_runs() -> io::Result<()> {
        let target = "x86_64-unknown-linux-gnu";
        let missing = checkout(target, false)?;
        assert_eq!(
            build_of(
                &runner(missing.path(), target, true),
                missing.path(),
                target,
                "tar.gz"
            ),
            Err(format!(
                "Expected release binary at target/{target}/release/gitserious."
            ))
        );
        let failing = checkout(target, true)?;
        assert_eq!(
            build_of(
                &runner(failing.path(), target, false),
                failing.path(),
                target,
                "tar.gz"
            ),
            Err(format!(
                "target/{target}/release/gitserious failed when run: boom"
            ))
        );
        assert!(!failing.path().join("out").exists());
        Ok(())
    }
}
