//! Running other programs, behind a trait so tests can stand in for them.

use std::ffi::OsStr;
use std::io;
use std::process::Command;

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
}

/// Programs that answer as a test says, recording each call.
#[cfg(test)]
pub struct Fake {
    answers: Vec<(String, Output)>,
    calls: std::cell::RefCell<Vec<String>>,
}

#[cfg(test)]
impl Fake {
    /// Each program in `answers` reports its output; any other program is not installed.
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

    fn answer(&self, program: &str, args: &[&OsStr]) -> io::Result<Output> {
        self.calls.borrow_mut().push(
            std::iter::once(program.into())
                .chain(args.iter().map(|arg| arg.to_string_lossy()))
                .collect::<Vec<_>>()
                .join(" "),
        );
        self.answers
            .iter()
            .find(|(name, _)| name == program)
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
}
