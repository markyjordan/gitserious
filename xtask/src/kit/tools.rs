//! Command-line tools a task needs, and whether this machine has them.

use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::str::FromStr;

use super::cmd::Cmd;

/// A `major.minor.patch` release, as tools print it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version(pub u64, pub u64, pub u64);

impl FromStr for Version {
    type Err = ();

    /// Reads exactly `major.minor.patch`, with nothing before or after.
    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.split('.').map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(());
            }
            part.parse().map_err(|_| ())
        });
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(major), Some(minor), Some(patch), None) => Ok(Self(major?, minor?, patch?)),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The releases of a tool that will do.
#[derive(Clone, Copy, Debug)]
pub enum Release {
    Any,
    AtLeast(Version),
    /// Only this one, for a tool whose findings change between releases.
    Exactly(Version),
}

/// A tool a task runs.
pub struct Tool {
    pub name: &'static str,
    pub release: Release,
}

/// Runs `tool --version` and returns what it printed, or why the tool will not do.
pub fn require(runner: &dyn Cmd, tool: &Tool) -> Result<String, String> {
    let output = match runner.run(tool.name, &[OsStr::new("--version")]) {
        Ok(output) if output.success => output,
        Ok(output) => {
            return Err(format!(
                "{} --version failed: {}",
                tool.name,
                output.stderr.trim()
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!(
                "missing {}; install it and add it to PATH",
                tool.name
            ));
        }
        Err(error) => return Err(format!("cannot run {}: {error}", tool.name)),
    };
    let reported = output.stdout.lines().next().unwrap_or_default().trim();
    if let Release::Any = tool.release {
        return Ok(reported.to_owned());
    }
    let Some(version) = reported
        .split_whitespace()
        .find_map(|word| word.trim_start_matches('v').parse::<Version>().ok())
    else {
        return Err(format!(
            "cannot read a version from {} --version: {reported}",
            tool.name
        ));
    };
    let name = tool.name;
    match tool.release {
        Release::AtLeast(minimum) if version < minimum => Err(format!(
            "{name} {version} is older than {minimum}; install {name} {minimum} or newer"
        )),
        Release::Exactly(pinned) if version != pinned => Err(format!(
            "{name} {version} is not the pinned {pinned}; install {name} {pinned}"
        )),
        _ => Ok(reported.to_owned()),
    }
}

/// The file `name` resolves to on `PATH`, without running it.
pub fn on_path(name: &OsStr) -> Option<std::path::PathBuf> {
    let mut file = name.to_owned();
    file.push(std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file())
}

/// Runs `tool` with `args` on this terminal once [`require`] accepts it.
pub fn run(runner: &dyn Cmd, tool: &Tool, args: &[&OsStr]) -> Result<(), String> {
    require(runner, tool)?;
    super::cmd::succeed(runner, tool.name, args)
}

#[cfg(test)]
mod tests {
    use crate::kit::cmd::{Fake, Output};

    use super::*;

    fn prints(stdout: &str) -> Fake {
        Fake::new(vec![(
            "just",
            Output {
                success: true,
                stdout: stdout.to_owned(),
                stderr: String::new(),
            },
        )])
    }

    const JUST: Tool = Tool {
        name: "just",
        release: Release::AtLeast(Version(1, 33, 0)),
    };

    #[test]
    fn versions_are_exactly_three_numbers() {
        assert_eq!("1.33.0".parse(), Ok(Version(1, 33, 0)));
        for text in [
            "1.33", "1.33.0.1", "1.33.x", "v1.33.0", "1..0", " 1.33.0", "stable",
        ] {
            assert_eq!(text.parse::<Version>(), Err(()), "{text}");
        }
    }

    #[test]
    fn a_tool_at_or_above_its_minimum_is_reported() {
        assert_eq!(
            require(&prints("just 1.33.0\n"), &JUST),
            Ok("just 1.33.0".to_owned())
        );
        assert_eq!(
            require(&prints("just 1.40.2\n"), &JUST),
            Ok("just 1.40.2".to_owned())
        );
    }

    #[test]
    fn a_tool_below_its_minimum_names_the_release_to_install() {
        assert_eq!(
            require(&prints("just 1.32.9\n"), &JUST),
            Err("just 1.32.9 is older than 1.33.0; install just 1.33.0 or newer".to_owned())
        );
    }

    #[test]
    fn a_pinned_tool_must_be_exactly_its_release() {
        let zizmor = Tool {
            name: "just",
            release: Release::Exactly(Version(1, 30, 0)),
        };
        assert_eq!(
            require(&prints("just 1.30.0\n"), &zizmor),
            Ok("just 1.30.0".to_owned())
        );
        assert_eq!(
            require(&prints("just 1.31.1\n"), &zizmor),
            Err("just 1.31.1 is not the pinned 1.30.0; install just 1.30.0".to_owned())
        );
    }

    #[test]
    fn a_missing_tool_says_to_install_it() {
        assert_eq!(
            require(&Fake::new(Vec::new()), &JUST),
            Err("missing just; install it and add it to PATH".to_owned())
        );
    }

    #[test]
    fn a_tool_without_a_minimum_needs_only_to_run() {
        let git = Tool {
            name: "just",
            release: Release::Any,
        };
        assert_eq!(
            require(&prints("anything\n"), &git),
            Ok("anything".to_owned())
        );
    }
}
