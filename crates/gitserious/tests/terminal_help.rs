#![cfg(unix)]

mod support;
#[path = "support/terminal.rs"]
mod terminal;

use std::error::Error;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use support::{Home, stdout};
use terminal::{Session, Streams};

fn pager(directory: &std::path::Path, exit: u8) -> Result<std::path::PathBuf, Box<dyn Error>> {
    let path = directory.join("pager");
    fs::write(
        &path,
        format!("#!/bin/sh\ncat >\"$PAGER_CAPTURE\"\nprintf 'pager-was-run\\n'\nexit {exit}\n"),
    )?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

#[test]
fn terminal_fixture_observes_input_resize_and_exit() -> Result<(), Box<dyn Error>> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "stty -echo; stty size; read answer; stty size"]);
    let mut session = Session::spawn(&command, Streams::Terminal)?;
    session.wait_for(|screen| screen.contents().contains("40 120"))?;
    session.resize(45, 100)?;
    session.send(b"\n")?;
    assert!(session.finish()?.success());
    assert!(String::from_utf8_lossy(session.transcript()).contains("45 100"));
    Ok(())
}

#[test]
fn terminal_fixture_times_out_and_reaps_an_unfinished_child() -> Result<(), Box<dyn Error>> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "printf ready; exec cat"]);
    let mut session = Session::spawn(&command, Streams::Terminal)?;
    session.wait_for(|screen| screen.contents().contains("ready"))?;
    let error = session
        .wait_for_within(Duration::from_millis(100), |screen| {
            screen.contents().contains("never emitted")
        })
        .err()
        .ok_or("a running child without the requested output must time out")?;
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(!session.terminate()?.success());
    Ok(())
}

#[test]
fn terminal_deadline_applies_even_when_output_is_already_queued() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let completed = temp.path().join("producer-complete");
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            "printf ready; head -c 1048576 /dev/zero; : >\"$PRODUCER_COMPLETE\"",
        ])
        .env("PRODUCER_COMPLETE", &completed);
    let mut session = Session::spawn(&command, Streams::Terminal)?;
    session.wait_for(|screen| screen.contents().contains("ready"))?;
    let producer_deadline = Instant::now() + Duration::from_secs(5);
    while !completed.exists() {
        if Instant::now() >= producer_deadline {
            return Err("terminal output producer did not complete".into());
        }
        std::thread::yield_now();
    }
    assert!(
        session.transcript().len() < 1_048_576,
        "the producer output must still be queued"
    );
    let error = session
        .wait_for_within(Duration::ZERO, |_| false)
        .err()
        .ok_or("an expired deadline accepted queued output")?;
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let _ = session.terminate()?;
    Ok(())
}

#[test]
fn either_redirected_stream_prints_help_without_paging_or_starting_the_tui()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    let capture = temp.path().join("pager-output");
    let output = temp.path().join("stdout");
    for arguments in [
        ["-h"].as_slice(),
        ["--help"].as_slice(),
        ["help", "commit"].as_slice(),
    ] {
        for streams in [Streams::InputRedirected, Streams::OutputRedirected(&output)] {
            let mut command = home.command(temp.path());
            command
                .args(arguments)
                .env("PAGER", pager(temp.path(), 0)?)
                .env("PAGER_CAPTURE", &capture);
            let redirected_output = matches!(streams, Streams::OutputRedirected(_));
            let mut session = Session::spawn(&command, streams)?;
            assert!(session.finish()?.success());
            assert!(
                !capture.exists(),
                "a mixed-stream invocation started the pager"
            );
            let actual = if redirected_output {
                fs::read_to_string(&output)?
            } else {
                String::from_utf8(session.transcript().to_vec())?.replace("\r\n", "\n")
            };
            assert_eq!(actual, stdout(&home.run(temp.path(), arguments)?));
            assert!(
                !actual.contains("\x1b[?1049h"),
                "a mixed-stream invocation entered the TUI"
            );
        }
    }
    Ok(())
}

#[test]
fn terminal_help_flags_print_without_paging_or_starting_the_tui() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    let capture = temp.path().join("pager-output");
    for arguments in [["-h"].as_slice(), ["--help"].as_slice()] {
        let mut command = home.command(temp.path());
        command
            .args(arguments)
            .env("PAGER", pager(temp.path(), 0)?)
            .env("PAGER_CAPTURE", &capture);
        let mut session = Session::spawn(&command, Streams::Terminal)?;
        assert!(session.finish()?.success());
        assert!(!capture.exists(), "{arguments:?} started the pager");
        let transcript = String::from_utf8(session.transcript().to_vec())?.replace("\r\n", "\n");
        assert_eq!(transcript, stdout(&home.run(temp.path(), arguments)?));
        assert!(
            !transcript.contains("\x1b[?1049h"),
            "{arguments:?} entered the TUI"
        );
    }
    Ok(())
}

#[test]
fn terminal_help_command_opens_the_tui_without_paging() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    let capture = temp.path().join("pager-output");
    for arguments in [["help"].as_slice(), ["help", "commit"].as_slice()] {
        let mut command = home.command(temp.path());
        command
            .args(arguments)
            .env("PAGER", pager(temp.path(), 0)?)
            .env("PAGER_CAPTURE", &capture);
        let mut session = Session::spawn(&command, Streams::Terminal)?;
        session.wait_for(|screen| {
            screen.alternate_screen()
                && screen
                    .contents()
                    .contains(concat!("gitserious ", env!("CARGO_PKG_VERSION")))
        })?;
        assert!(!capture.exists());
        session.send(b"q")?;
        assert!(session.finish()?.success());
        assert!(!session.screen().alternate_screen());
    }
    Ok(())
}

#[test]
fn opting_out_of_the_tui_prints_help_on_a_terminal() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    for arguments in [
        ["help", "init"].as_slice(),
        [].as_slice(),
        ["-h"].as_slice(),
        ["-V"].as_slice(),
    ] {
        let mut command = home.command(temp.path());
        command.args(arguments).env("GITSERIOUS_NO_TUI", "1");
        let mut session = Session::spawn(&command, Streams::Terminal)?;
        assert!(session.finish()?.success(), "{arguments:?}");
        let transcript = String::from_utf8(session.transcript().to_vec())?.replace("\r\n", "\n");
        let printed = home
            .command(temp.path())
            .args(arguments)
            .env("COLUMNS", "100")
            .output()?;
        assert_eq!(transcript, stdout(&printed), "{arguments:?}");
        assert!(
            !transcript.contains("\x1b[?1049h"),
            "{arguments:?} entered the TUI"
        );
    }
    Ok(())
}

#[test]
fn opting_out_of_the_tui_refuses_commit_and_config_on_a_terminal() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    for (command, error) in [
        ("commit", "error: commit requires an interactive terminal\n"),
        (
            "config",
            "error: configuration editing requires an interactive terminal\n",
        ),
    ] {
        let mut process = home.command(temp.path());
        process.arg(command).env("GITSERIOUS_NO_TUI", "1");
        let mut session = Session::spawn(&process, Streams::Terminal)?;
        assert_eq!(session.finish()?.exit_code(), 1, "{command}");
        let transcript = String::from_utf8(session.transcript().to_vec())?.replace("\r\n", "\n");
        assert_eq!(transcript, error);
    }
    Ok(())
}

#[test]
fn an_empty_or_zero_opt_out_still_opens_the_tui() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    for value in ["", "0"] {
        let mut command = home.command(temp.path());
        command
            .args(["help", "init"])
            .env("GITSERIOUS_NO_TUI", value);
        let mut session = Session::spawn(&command, Streams::Terminal)?;
        session.wait_for(|screen| {
            screen.alternate_screen() && screen.contents().contains("gitserious-init - ")
        })?;
        session.send(b"q")?;
        assert!(session.finish()?.success(), "{value:?}");
    }
    Ok(())
}

/// Drives the pseudo-terminal directly, because a hangup needs every handle on its master
/// closed and `Session` keeps one in its reader thread until the child exits.
#[test]
fn a_terminal_hangup_ends_the_tui_even_when_sighup_is_ignored() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let home = Home::new()?;
    let command = home.command(temp.path());
    let mut builder = CommandBuilder::new("/bin/sh");
    builder.args(["-c", "trap '' HUP; exec \"$@\" help", "terminal-test"]);
    builder.arg(command.get_program());
    builder.cwd(temp.path());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => builder.env(name, value),
            None => builder.env_remove(name),
        }
    }
    builder.env("TERM", "xterm-256color");
    let pair = native_pty_system().openpty(PtySize {
        rows: 40,
        cols: 120,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let mut reader = pair.master.try_clone_reader()?;
    let mut child = pair.slave.spawn_command(builder)?;
    drop(pair.slave);
    let (sender, drawn) = mpsc::channel();
    let watcher = thread::spawn(move || {
        let mut parser = vt100::Parser::new(40, 120, 0);
        let mut buffer = [0; 8192];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            parser.process(&buffer[..count]);
            if parser.screen().contents().contains("q quit") {
                let _ = sender.send(());
                return;
            }
        }
    });
    if drawn.recv_timeout(Duration::from_secs(15)).is_err() {
        child.kill()?;
        return Err("Help never drew".into());
    }
    let _ = watcher.join();
    drop(pair.master);

    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > deadline {
            child.kill()?;
            return Err("gitserious kept running after its terminal hung up".into());
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(status.signal().is_some(), "{status:?}");
    Ok(())
}

fn active_page(screen: &vt100::Screen, page: &str) -> bool {
    let Some((y, row)) = screen
        .rows(0, screen.size().1)
        .enumerate()
        .find(|(_, row)| row.contains("gitserious "))
    else {
        return false;
    };
    row.find(page)
        .and_then(|column| u16::try_from(column).ok())
        .zip(u16::try_from(y).ok())
        .and_then(|(column, y)| screen.cell(y, column))
        .is_some_and(|cell| cell.bold() && cell.underline())
}

fn record(session: &Session, name: &str) -> io::Result<()> {
    if let Some(directory) = std::env::var_os("GITSERIOUS_TERMINAL_RECEIPTS") {
        let directory = std::path::PathBuf::from(directory);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join(format!("{name}.txt")), session.contents())?;
        fs::write(directory.join(format!("{name}.ansi")), session.transcript())?;
    }
    Ok(())
}

fn initialized_repository() -> Result<(tempfile::TempDir, Home), Box<dyn Error>> {
    let repository = support::repository()?;
    let home = Home::new()?;
    home.init(repository.path())?;
    fs::write(repository.path().join("staged-file"), "reviewed later\n")?;
    support::git(repository.path(), &["add", "staged-file"])?;
    Ok((repository, home))
}

fn quit(session: &mut Session) -> Result<(), Box<dyn Error>> {
    session.send(b"q")?;
    assert!(session.finish()?.success());
    assert!(!session.screen().alternate_screen());
    assert!(!session.screen().hide_cursor());
    assert!(session.modes_restored(), "terminal modes were not restored");
    Ok(())
}

#[test]
fn executable_commands_select_the_initial_page_without_authoring_or_git_writes()
-> Result<(), Box<dyn Error>> {
    let (repository, home) = initialized_repository()?;
    let before = support::git(repository.path(), &["status", "--porcelain=v1"])?.stdout;
    for (arguments, page, content) in [
        (Vec::<&str>::new(), "Home", "Go to Commit"),
        (vec!["commit"], "Commit", "enter select"),
        (vec!["config"], "Config", "1 Project"),
        (vec!["help"], "Help", "gitserious - Structured commits"),
        (vec!["help", "commit"], "Help", "gitserious-commit - "),
        (vec!["help", "help"], "Help", "gitserious-help - "),
    ] {
        let mut command = home.command(repository.path());
        command.args(&arguments);
        let mut session = Session::spawn(&command, Streams::Terminal)?;
        session
            .wait_for(|screen| active_page(screen, page) && screen.contents().contains(content))?;
        for other in ["Home", "Commit", "Config", "Help"] {
            assert_eq!(active_page(session.screen(), other), other == page);
        }
        record(&session, &[&["initial"][..], &arguments].concat().join("-"))?;
        if page == "Commit" {
            session.send(b"\x1b")?;
            session.wait_for(|screen| {
                screen.contents().contains("Staged  1") && screen.contents().contains("r refresh")
            })?;
            assert!(!session.contents().contains("enter start commit"));
        }
        quit(&mut session)?;
        assert_eq!(
            support::git(repository.path(), &["status", "--porcelain=v1"])?.stdout,
            before
        );
        assert!(!support::head_exists(repository.path())?);
    }
    Ok(())
}

#[test]
fn executable_commit_entry_opens_the_type_picker_over_the_page_navigation_shows()
-> Result<(), Box<dyn Error>> {
    let (repository, home) = initialized_repository()?;
    let mut command = home.command(repository.path());
    command.arg("commit");
    let mut direct = Session::spawn(&command, Streams::Terminal)?;
    direct.wait_for(|screen| {
        active_page(screen, "Commit") && screen.contents().contains("enter select")
    })?;
    record(&direct, "commit-direct-picker")?;
    direct.send(b"\x1b")?;
    direct.wait_for(|screen| {
        active_page(screen, "Commit")
            && screen.contents().contains("Staged  1")
            && screen.contents().contains("r refresh")
    })?;
    let expected = direct.contents();
    record(&direct, "commit-direct")?;
    quit(&mut direct)?;

    let mut navigated = Session::spawn(&home.command(repository.path()), Streams::Terminal)?;
    navigated.wait_for(|screen| {
        active_page(screen, "Home") && screen.contents().contains("Go to Commit")
    })?;
    navigated.send(b"\t")?;
    navigated.wait_for(|screen| {
        active_page(screen, "Commit")
            && screen.contents().contains("Staged  1")
            && screen.contents().contains("r refresh")
    })?;
    for contract in ["Staged  1", "staged-file", "Unstaged  0"] {
        assert!(expected.contains(contract), "direct entry lacks {contract}");
        assert!(
            navigated.contents().contains(contract),
            "navigation lacks {contract}"
        );
    }
    assert!(!expected.contains("enter start commit"));
    assert!(!navigated.contents().contains("enter start commit"));
    record(&navigated, "commit-navigated")?;
    quit(&mut navigated)?;
    Ok(())
}

#[test]
fn missing_repository_offers_initialization_and_still_allows_config_navigation()
-> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let home = Home::new()?;
    let mut command = home.command(directory.path());
    command.arg("commit");
    let mut session = Session::spawn(&command, Streams::Terminal)?;
    session.wait_for(|screen| {
        active_page(screen, "Commit")
            && screen
                .contents()
                .contains("enter initialize git and gitserious")
    })?;
    record(&session, "commit-no-repository")?;
    session.send(b"\t")?;
    session.wait_for(|screen| {
        active_page(screen, "Config") && screen.contents().contains("1 Project")
    })?;
    record(&session, "config-no-repository")?;
    quit(&mut session)?;
    assert!(!directory.path().join(".git").exists());
    assert!(!directory.path().join("gitserious.toml").exists());
    Ok(())
}

#[test]
fn commit_rereads_git_when_the_terminal_regains_focus() -> Result<(), Box<dyn Error>> {
    let (repository, home) = initialized_repository()?;
    let mut session = Session::spawn(&home.command(repository.path()), Streams::Terminal)?;
    session.wait_for(|screen| active_page(screen, "Home"))?;
    session.send(b"\t")?;
    session.wait_for(|screen| screen.contents().contains("Staged  1"))?;
    assert!(
        String::from_utf8_lossy(session.transcript()).contains("\x1b[?1004h"),
        "the runtime asks the terminal for focus reports"
    );

    fs::write(repository.path().join("second-file"), "staged elsewhere\n")?;
    support::git(repository.path(), &["add", "second-file"])?;
    // The terminal's focus-in report, as it sends one when the user switches back.
    session.send(b"\x1b[I")?;

    session.wait_for(|screen| screen.contents().contains("Staged  2"))?;
    record(&session, "commit-focus-refresh")?;
    quit(&mut session)?;
    assert!(
        String::from_utf8_lossy(session.transcript()).contains("\x1b[?1004l"),
        "quitting turns focus reports off"
    );
    Ok(())
}

#[test]
fn quitting_mid_draft_and_running_commit_again_offers_the_draft_back() -> Result<(), Box<dyn Error>>
{
    let (repository, home) = initialized_repository()?;
    let mut command = home.command(repository.path());
    command.arg("commit");
    let mut first = Session::spawn(&command, Streams::Terminal)?;
    first.wait_for(|screen| screen.contents().contains("enter select"))?;
    first.send(b"\r")?;
    first.wait_for(|screen| screen.contents().contains("ctrl+s review"))?;
    first.send(b": keep drafts across sessions")?;
    first.wait_for(|screen| screen.contents().contains("keep drafts across sessions"))?;
    // ctrl+c quits without asking, since the draft is kept.
    first.send(b"\x03")?;
    assert!(first.finish()?.success());

    let mut second = Session::spawn(&command, Streams::Terminal)?;
    second.wait_for(|screen| {
        screen.contents().contains("enter resume draft")
            && screen
                .contents()
                .contains("Saved draft: feat: keep drafts across sessions.")
    })?;
    second.send(b"\r")?;
    second.wait_for(|screen| {
        screen
            .contents()
            .contains("feat: keep drafts across sessions")
    })?;
    record(&second, "commit-draft-resumed")?;
    second.send(b"\x1b")?;
    // A key sent right after esc would arrive as alt and that key.
    second.wait_for(|screen| screen.contents().contains("Discard this draft"))?;
    second.send(b"y")?;
    second.wait_for(|screen| screen.contents().contains("enter select"))?;
    second.send(b"\x1b")?;
    second.wait_for(|screen| {
        screen.contents().contains("Staged  ") && screen.contents().contains("r refresh")
    })?;
    assert!(!second.contents().contains("enter start commit"));
    quit(&mut second)?;
    Ok(())
}
