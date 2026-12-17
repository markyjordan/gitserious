//! The Rust toolchain a project pins, and whether rustup has installed it.

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use super::cmd::Cmd;

/// The programs the pinned toolchain must hold: Cargo and rustc, and the clippy and rustfmt
/// components.
pub const PROGRAMS: [&str; 7] = [
    "cargo",
    "rustc",
    "rustdoc",
    "cargo-clippy",
    "clippy-driver",
    "cargo-fmt",
    "rustfmt",
];

/// A pinned toolchain that rustup has installed with every program in [`PROGRAMS`].
#[derive(Debug, Eq, PartialEq)]
pub struct Toolchain {
    /// The Cargo to run: the `CARGO` override, else the toolchain's own.
    pub cargo: String,
    /// The folder holding the toolchain's programs.
    pub bin: PathBuf,
}

/// The `channel` in the `[toolchain]` table of a `rust-toolchain.toml`.
pub fn channel(rust_toolchain_toml: &str) -> Result<String, String> {
    let table: toml::Table = rust_toolchain_toml
        .parse()
        .map_err(|error| format!("cannot read rust-toolchain.toml: {error}"))?;
    table
        .get("toolchain")
        .and_then(|toolchain| toolchain.get("channel"))
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "rust-toolchain.toml names no [toolchain] channel".to_owned())
}

/// Checks that rustup has installed `pin` with clippy and rustfmt, and that `cargo_override`,
/// the `CARGO` variable when set, names one executable reporting `pin`.
pub fn require(
    runner: &dyn Cmd,
    pin: &str,
    cargo_override: Option<&OsStr>,
) -> Result<Toolchain, String> {
    let install = format!("rustup toolchain install {pin} --component clippy --component rustfmt");
    let cargo_override = cargo_override.map(executable).transpose()?;
    let args: [&OsStr; 4] = ["which", "--toolchain", pin, "rustc"].map(OsStr::new);
    let rustc = match runner.run("rustup", &args) {
        Ok(output) if output.success => PathBuf::from(output.stdout.trim()),
        Ok(_) => return Err(format!("install the pinned toolchain with {install}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err("install rustup and add it to PATH".to_owned());
        }
        Err(error) => return Err(format!("cannot run rustup: {error}")),
    };
    let bin = rustc.parent().unwrap_or(Path::new("")).to_path_buf();
    if let Some(missing) = PROGRAMS
        .iter()
        .find(|program| !bin.join(format!("{program}{EXE_SUFFIX}")).is_file())
    {
        return Err(format!("missing pinned {missing}; run {install}"));
    }
    let cargo = match cargo_override {
        Some(cargo) => cargo,
        None => utf8(&bin.join(format!("cargo{EXE_SUFFIX}")))?,
    };
    let reported = runner
        .run(&cargo, &[OsStr::new("--version")])
        .map_err(|error| format!("cannot run {cargo}: {error}"))?
        .stdout;
    let reported = reported.trim();
    let expected = format!("cargo {pin}");
    if reported != expected && !reported.starts_with(&format!("{expected} ")) {
        return Err(format!(
            "expected {expected}, got '{reported}' from {cargo}"
        ));
    }
    Ok(Toolchain { cargo, bin })
}

/// `name` as one executable file: a path to one, or a program on `PATH`.
fn executable(name: &OsStr) -> Result<String, String> {
    let name = Path::new(name);
    let found = if name.components().count() > 1 {
        name.is_file().then(|| name.to_path_buf())
    } else {
        let mut file = name.as_os_str().to_owned();
        file.push(EXE_SUFFIX);
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|folder| folder.join(&file))
                .find(|candidate| candidate.is_file())
        })
    };
    found
        .ok_or_else(|| "CARGO must name one executable".to_owned())
        .and_then(|path| utf8(&path))
}

fn utf8(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is not UTF-8", path.display()))
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    /// A toolchain folder holding every program, and rustup reporting its rustc.
    fn installed() -> io::Result<tempfile::TempDir> {
        let folder = tempfile::tempdir()?;
        for program in PROGRAMS {
            std::fs::write(folder.path().join(format!("{program}{EXE_SUFFIX}")), "")?;
        }
        Ok(folder)
    }

    fn path(folder: &Path, program: &str) -> String {
        folder
            .join(format!("{program}{EXE_SUFFIX}"))
            .display()
            .to_string()
    }

    #[test]
    fn the_channel_comes_from_the_toolchain_table() {
        assert_eq!(
            channel("[toolchain]\nchannel = \"1.96.0\"\ncomponents = [\"clippy\"]\n"),
            Ok("1.96.0".to_owned())
        );
        assert_eq!(
            channel("channel = \"1.96.0\"\n"),
            Err("rust-toolchain.toml names no [toolchain] channel".to_owned())
        );
    }

    #[test]
    fn an_installed_pin_runs_its_own_cargo() -> io::Result<()> {
        let folder = installed()?;
        let cargo = path(folder.path(), "cargo");
        let runner = Fake::new(vec![
            (
                "rustup",
                says(&format!("{}\n", path(folder.path(), "rustc"))),
            ),
            (&cargo, says("cargo 9.8.7 (0123abc 2026-01-01)\n")),
        ]);

        assert_eq!(
            require(&runner, "9.8.7", None),
            Ok(Toolchain {
                cargo: cargo.clone(),
                bin: folder.path().to_path_buf(),
            })
        );
        assert_eq!(
            runner.calls(),
            vec![
                "rustup which --toolchain 9.8.7 rustc".to_owned(),
                format!("{cargo} --version"),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_pin_rustup_lacks_names_the_install_command() {
        let runner = Fake::new(vec![(
            "rustup",
            Output {
                success: false,
                stdout: String::new(),
                stderr: "error: toolchain '9.8.7' is not installed".to_owned(),
            },
        )]);

        assert_eq!(
            require(&runner, "9.8.7", None),
            Err(
                "install the pinned toolchain with rustup toolchain install 9.8.7 \
                 --component clippy --component rustfmt"
                    .to_owned()
            )
        );
    }

    #[test]
    fn without_rustup_nothing_else_runs() {
        let runner = Fake::new(Vec::new());

        assert_eq!(
            require(&runner, "9.8.7", None),
            Err("install rustup and add it to PATH".to_owned())
        );
        assert_eq!(runner.calls().len(), 1);
    }

    #[test]
    fn a_pin_without_a_component_names_the_missing_program() -> io::Result<()> {
        let folder = installed()?;
        std::fs::remove_file(folder.path().join(format!("clippy-driver{EXE_SUFFIX}")))?;
        let runner = Fake::new(vec![("rustup", says(&path(folder.path(), "rustc")))]);

        assert_eq!(
            require(&runner, "9.8.7", None),
            Err(
                "missing pinned clippy-driver; run rustup toolchain install 9.8.7 \
                 --component clippy --component rustfmt"
                    .to_owned()
            )
        );
        Ok(())
    }

    #[test]
    fn a_cargo_from_another_release_is_refused() -> io::Result<()> {
        let folder = installed()?;
        let override_cargo = folder.path().join("other-cargo");
        std::fs::write(&override_cargo, "")?;
        let other = override_cargo.display().to_string();
        let runner = Fake::new(vec![
            ("rustup", says(&path(folder.path(), "rustc"))),
            (&other, says("cargo 9.8.70 (0123abc 2026-01-01)\n")),
        ]);

        assert_eq!(
            require(&runner, "9.8.7", Some(override_cargo.as_os_str())),
            Err(format!(
                "expected cargo 9.8.7, got 'cargo 9.8.70 (0123abc 2026-01-01)' from {other}"
            ))
        );
        Ok(())
    }

    #[test]
    fn a_cargo_override_must_name_one_executable() {
        let runner = Fake::new(Vec::new());

        for name in ["cargo +nightly", "/no/such/cargo"] {
            assert_eq!(
                require(&runner, "9.8.7", Some(OsStr::new(name))),
                Err("CARGO must name one executable".to_owned()),
                "{name}"
            );
        }
        assert!(runner.calls().is_empty());
    }
}
