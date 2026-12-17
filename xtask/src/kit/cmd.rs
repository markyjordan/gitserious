//! Running other programs, behind a trait so tests can stand in for them.

use std::ffi::OsStr;
use std::io;
use std::process::{Command, Stdio};

/// What a finished program reported.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// How a program that shared the terminal ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Exit {
    /// The exit code, or `None` when a signal ended the program.
    pub code: Option<i32>,
}

pub trait Cmd {
    /// Runs `program` with `args` and waits for it. An error of kind `NotFound` means the
    /// program is not installed.
    fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output>;

    /// Runs `program` with `args` on this process's stdin, stdout, and stderr, so its output
    /// shows as it happens and it can take input, and waits for it.
    fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit>;

    /// Runs `program` with `args` and keeps its stdout, while its stderr shows as it happens.
    /// The returned `stderr` is empty.
    fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output>;
}

/// Runs `program` with `args` on this terminal, and fails, naming the command, unless it
/// exits 0.
pub fn succeed(runner: &dyn Cmd, program: &str, args: &[&OsStr]) -> Result<(), String> {
    match runner.stream(program, args) {
        Ok(Exit { code: Some(0) }) => Ok(()),
        Ok(Exit { code: Some(code) }) => Err(format!(
            "`{}` exited with {code}",
            command_line(program, args)
        )),
        Ok(Exit { code: None }) => Err(format!(
            "`{}` was ended by a signal",
            command_line(program, args)
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(format!("missing {program}; install it and add it to PATH"))
        }
        Err(error) => Err(format!("cannot run {program}: {error}")),
    }
}

/// `program args...`, as a person would type it.
pub fn command_line(program: &str, args: &[&OsStr]) -> String {
    std::iter::once(program.into())
        .chain(args.iter().map(|arg| arg.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The programs installed on this machine.
pub struct System;

impl Cmd for System {
    fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        let output = Command::new(program).args(args).output()?;
        Ok(Output {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit> {
        let status = Command::new(program).args(args).status()?;
        Ok(Exit {
            code: status.code(),
        })
    }

    fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        let output = Command::new(program)
            .args(args)
            .stderr(Stdio::inherit())
            .output()?;
        Ok(Output {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::new(),
        })
    }
}

/// Programs that answer as a test says, recording each call.
#[cfg(test)]
pub struct Fake {
    answers: Vec<(String, Output)>,
    calls: std::cell::RefCell<Vec<String>>,
}

#[cfg(test)]
impl Fake {
    /// Each program or command-line prefix in `answers` reports its output; any other program
    /// is not installed.
    pub fn new(answers: Vec<(&str, Output)>) -> Self {
        Self {
            answers: answers
                .into_iter()
                .map(|(name, output)| (name.to_owned(), output))
                .collect(),
            calls: std::cell::RefCell::default(),
        }
    }

    /// Each call as `program args...`.
    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    /// The answer whose key is the longest whole-word prefix of the call, so `git` answers
    /// every git call unless `git rev-parse HEAD` names one more closely.
    fn answer(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        let line = command_line(program, args);
        self.calls.borrow_mut().push(line.clone());
        self.answers
            .iter()
            .filter(|(key, _)| {
                line.strip_prefix(key.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            })
            .max_by_key(|(key, _)| key.len())
            .map(|(_, output)| output.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, program))
    }
}

#[cfg(test)]
impl Cmd for Fake {
    fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        self.answer(program, args)
    }

    /// Exits 0 when the program's answer succeeds, and 1 otherwise.
    fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit> {
        let output = self.answer(program, args)?;
        Ok(Exit {
            code: Some(i32::from(!output.success)),
        })
    }

    fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        self.answer(program, args)
    }
}

/// Git as installed, quietly, and every other program as a [`Fake`] answers it.
#[cfg(test)]
pub struct RealGit(pub Fake);

#[cfg(test)]
impl Cmd for RealGit {
    fn run(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        if program == "git" {
            System.run(program, args)
        } else {
            self.0.run(program, args)
        }
    }

    /// Runs git with its output kept, so tests stay quiet.
    fn stream(&self, program: &str, args: &[&OsStr]) -> io::Result<Exit> {
        if program == "git" {
            let output = System.run(program, args)?;
            Ok(Exit {
                code: Some(i32::from(!output.success)),
            })
        } else {
            self.0.stream(program, args)
        }
    }

    fn read(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        if program == "git" {
            System.run(program, args)
        } else {
            self.0.read(program, args)
        }
    }
}
