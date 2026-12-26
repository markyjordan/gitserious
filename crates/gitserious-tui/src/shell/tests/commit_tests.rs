use super::*;

#[test]
fn full_git_result_scrolls_and_keeps_navigation_modal() -> Result<(), Box<dyn std::error::Error>> {
    use std::fmt::Write as _;

    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), Vec::new());
    root.execute(Action::Select(Section::Commit), of(&services));
    for index in 0..100 {
        writeln!(root.commit.notice_mut(), "Git diagnostic {index}")?;
    }
    root.handle_event(key(KeyCode::Char('o')), of(&services));
    root.handle_event(key(KeyCode::PageDown), of(&services));
    root.handle_event(key(KeyCode::Tab), of(&services));
    assert_eq!(root.section, Section::Commit);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("Git diagnostic 10"));
    root.handle_event(key(KeyCode::Esc), of(&services));
    assert!(root.overlay.is_none());
    Ok(())
}
#[test]
fn opening_commit_with_nothing_staged_lands_on_the_page_ready_to_author() {
    let services = Services;
    let mut opened = new_root(InitialPage::Commit, of(&services), Vec::new());
    let visited = on_commit_page(&services);

    assert_eq!(opened.section, Section::Commit);
    assert!(!opened.commit.editing());
    assert_eq!(commit_page(&opened), commit_page(&visited));
    assert_eq!(opened.commit.blocker(), None);
    assert_eq!(
        opened.handle_event(key(KeyCode::Enter), of(&services)),
        None
    );
    assert!(opened.commit.editing());
    assert!(opened.commit.notice().is_empty());
}

#[test]
fn opening_commit_with_changes_staged_opens_the_type_picker()
-> Result<(), Box<dyn std::error::Error>> {
    let mut opened = new_root(InitialPage::Commit, of(&Ready), Vec::new());

    assert_eq!(opened.section, Section::Commit);
    assert!(opened.commit.editing());
    let text = rendered(&draw(&mut opened)?);
    assert!(text.contains("enter select"), "{text}");
    assert!(!text.contains("enter choose"), "{text}");
    Ok(())
}

#[test]
fn enter_on_a_blocked_commit_page_keeps_the_blocker_as_the_message()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Unavailable;
    let mut opened = new_root(InitialPage::Commit, of(&workspace), Vec::new());
    let before = rendered(&draw(&mut opened)?);
    assert!(before.contains("Start commit unavailable"), "{before}");

    for code in [KeyCode::Enter, KeyCode::Char('c')] {
        assert_eq!(opened.handle_event(key(code), of(&workspace)), None);
        assert!(!opened.commit.editing());
        assert!(opened.commit.notice().is_empty());
        assert_eq!(opened.commit.blocker(), Some("repository unavailable"));
        let after = rendered(&draw(&mut opened)?);
        assert_eq!(after, before);
        assert!(!after.contains("[o] result"), "{after}");
    }
    Ok(())
}

#[test]
fn a_submit_git_would_refuse_keeps_the_review_open_with_the_reason()
-> Result<(), Box<dyn std::error::Error>> {
    for refusal in [
        SubmitError::Operation(GitOperation::Merge),
        SubmitError::NothingStaged,
        SubmitError::Conflicts(vec!["src/net/retry.rs".into()]),
    ] {
        let mut root = on_commit_page(&Ready);
        assert_eq!(
            approve_a_commit(&mut root),
            Some(Action::Commit(CommitRequest::Submit))
        );
        root.commit
            .conclude_submission(&Services, Err(refusal.clone()));

        assert!(root.commit.editing(), "{refusal:?}");
        assert!(!root.commit.has_pending_review(), "{refusal:?}");
        assert!(root.commit.notice().is_empty(), "{refusal:?}");
        let text = rendered(&draw(&mut root)?);
        assert!(text.contains("feat: open the commit page"), "{text}");
        assert!(text.contains("reviewed decision"), "{text}");
        assert!(text.contains("Nothing is staged."), "{text}");
        assert!(text.contains("enter commit"), "{text}");
        assert_eq!(
            root.handle_event(key(KeyCode::Enter), of(&Ready)),
            Some(Action::Commit(CommitRequest::Submit)),
            "{refusal:?}"
        );
    }
    Ok(())
}

#[test]
fn a_missing_repository_blocks_the_commit_page_and_leaves_the_other_pages_open() {
    let workspace = Unavailable;
    let mut opened = new_root(InitialPage::Commit, of(&workspace), Vec::new());
    let mut visited = new_root(InitialPage::Home, of(&workspace), Vec::new());
    visited.execute(Action::Select(Section::Commit), of(&workspace));

    assert_eq!(opened.commit.blocker(), Some("repository unavailable"));
    assert!(opened.commit.snapshot().is_none());
    assert_eq!(commit_page(&opened), commit_page(&visited));
    assert_eq!(opened.handle_event(key(KeyCode::Tab), of(&workspace)), None);
    assert_eq!(opened.section, Section::Config);
    assert_eq!(
        opened.handle_event(key(KeyCode::Char('q')), of(&workspace)),
        Some(Action::Quit)
    );
}

#[test]
fn cancelling_authoring_returns_to_commit_without_writing() {
    let mut root = on_commit_page(&Ready);
    let notice = root.commit.notice().to_owned();

    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    assert!(root.commit.editing());
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Ready)), None);

    assert_eq!(root.section, Section::Commit);
    assert!(!root.commit.editing());
    assert!(!root.commit.has_pending_review());
    assert_eq!(root.commit.notice(), notice);
}

#[test]
fn a_created_commit_returns_to_commit_and_a_rejected_one_keeps_the_review()
-> Result<(), Box<dyn std::error::Error>> {
    let created = CommitOutput::new(b"created\n".to_vec(), b"hook note\n".to_vec());
    let mut root = on_commit_page(&Ready);

    assert_eq!(
        approve_a_commit(&mut root),
        Some(Action::Commit(CommitRequest::Submit))
    );
    root.commit.conclude_submission(&Ready, Ok(created));

    assert_eq!(root.section, Section::Commit);
    assert!(!root.commit.editing());
    assert!(!root.commit.has_pending_review());
    assert!(root.commit.notice().contains("Commit created."));
    assert!(root.commit.notice().contains("created"));
    assert!(root.commit.notice().contains("hook note"));

    approve_a_commit(&mut root);
    root.commit
        .conclude_submission(&Ready, Err(SubmitError::Failed("hook rejected".into())));

    assert_eq!(root.section, Section::Commit);
    assert!(!root.commit.editing());
    assert!(root.commit.has_pending_review());
    assert!(
        root.commit
            .notice()
            .contains("The reviewed message is retained.")
    );
    assert!(root.commit.notice().contains("hook rejected"));
    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("feat: open the commit page"));
    assert_eq!(
        root.handle_event(key(KeyCode::Enter), of(&Ready)),
        Some(Action::Commit(CommitRequest::Submit))
    );
    Ok(())
}

#[test]
fn a_created_commit_names_itself_on_the_page() -> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    approve_a_commit(&mut root);
    let created = CommitOutput::new(
        b"[main 1a2b3c4] feat: open the commit page\n".to_vec(),
        Vec::new(),
    )
    .with_created(CreatedCommit {
        abbreviated_oid: "1a2b3c4".into(),
        summary: "feat: open the commit page".into(),
    });
    root.commit.conclude_submission(&Services, Ok(created));

    assert!(!root.commit.editing());
    let text = rendered(&draw(&mut root)?);
    assert!(
        text.contains("Committed 1a2b3c4 feat: open the commit page"),
        "{text}"
    );
    assert!(text.contains("o result"), "{text}");
    assert!(!text.contains("enter start commit"), "{text}");
    assert!(!text.contains("Start commit unavailable"), "{text}");
    assert!(!text.contains("Commit created."), "{text}");
    Ok(())
}

#[test]
fn a_failed_review_survives_navigation_refresh_and_cancelling_new_authoring()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = rejected_review_with(&Ready);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let text = rendered(&terminal);
    assert!(text.contains("Commit failed: hook rejected"), "{text}");
    assert!(
        text.contains("c start new commit  enter resume review  o result"),
        "{text}"
    );

    for expected in [
        Section::Config,
        Section::Help,
        Section::Home,
        Section::Commit,
    ] {
        assert_eq!(root.handle_event(key(KeyCode::Tab), of(&Ready)), None);
        assert_eq!(root.section, expected);
        assert!(root.commit.has_pending_review());
    }
    assert_eq!(root.handle_event(key(KeyCode::Char('r')), of(&Ready)), None);
    assert!(root.commit.has_pending_review());
    assert_eq!(root.handle_event(key(KeyCode::Char('c')), of(&Ready)), None);
    assert!(root.commit.editing());
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Ready)), None);
    assert!(!root.commit.editing());
    assert!(root.commit.has_pending_review());
    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    assert!(root.commit.editing());
    assert!(!root.commit.has_pending_review());
    Ok(())
}

#[test]
fn repeated_rejections_remain_resumable_until_a_successful_retry() {
    let mut root = on_commit_page(&Ready);
    approve_a_commit(&mut root);
    for rejection in ["first hook rejection", "second hook rejection"] {
        root.commit
            .conclude_submission(&Ready, Err(SubmitError::Failed(rejection.into())));
        assert!(root.commit.has_pending_review());
        assert!(root.commit.notice().contains(rejection));
        assert!(!root.commit.notice().contains("Commit created."));
        assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
        assert_eq!(
            root.handle_event(key(KeyCode::Enter), of(&Ready)),
            Some(Action::Commit(CommitRequest::Submit))
        );
    }

    root.commit.conclude_submission(
        &Ready,
        Ok(CommitOutput::new(b"retry created\n".to_vec(), Vec::new())),
    );
    assert!(!root.commit.has_pending_review());
    assert_eq!(root.commit.notice(), "Commit created.\nretry created");
    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    assert!(root.commit.editing());
}

fn assert_ground_gap(terminal: &Terminal<TestBackend>) {
    let text = rendered(terminal);
    let buffer = terminal.backend().buffer();
    for column in 0..buffer.area.width {
        let cell = &buffer[(column, 2)];
        assert_eq!(
            cell.symbol(),
            " ",
            "the spacing row under the header is blank\n{text}"
        );
        assert_eq!(
            cell.bg,
            theme().ground,
            "the spacing row under the header is ground\n{text}"
        );
    }
    assert!(
        !text
            .lines()
            .any(|row| row.chars().all(|symbol| symbol == '─')),
        "no full-width rule\n{text}"
    );
    assert!(!text.contains("ctrl+g change"), "{text}");
}

#[test]
fn every_authoring_stage_starts_inside_the_full_body_panel()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = editing("retry sooner");
    let terminal = draw(&mut root)?;
    assert_ground_gap(&terminal);
    let text = rendered(&terminal);
    let rows: Vec<_> = text.lines().collect();
    assert!(
        rows[4].starts_with("   conventional feat ")
            && rows[4].ends_with("branch main (no commits yet)   "),
        "{text}"
    );
    assert_eq!(rows[5], format!(" {} ", "▁".repeat(98)), "{text}");
    assert!(rows[6].trim().is_empty(), "{text}");
    assert_eq!(row_of(&text, "feat: retry sooner"), Some(7), "{text}");
    assert_eq!(rows[24], format!(" {} ", "▔".repeat(98)), "{text}");
    assert_eq!(
        row_of(&text, "to go"),
        Some(25),
        "the composer's status row sits on row 25 inside the panel\n{text}"
    );

    assert_eq!(root.handle_event(key(KeyCode::Down), of(&Ready)), None);
    assert_eq!(root.handle_event(key(KeyCode::Char('@')), of(&Ready)), None);
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    assert!(text.contains("Type to filter files"), "{text}");
    assert_ground_gap(&terminal);

    let mut root = editing("retry sooner");
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Ready)), None);
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    assert!(text.contains("Discard this draft"), "{text}");
    assert_ground_gap(&terminal);

    let mut root = on_commit_page(&Ready);
    review_a_commit(&mut root);
    assert_ground_gap(&draw(&mut root)?);
    Ok(())
}

#[test]
fn the_editor_fits_the_minimum_height_at_100_columns() -> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    for (height, too_small) in [(MINIMUM_HEIGHT, false), (MINIMUM_HEIGHT - 1, true)] {
        let mut terminal = Terminal::new(TestBackend::new(100, height))?;
        terminal.draw(|frame| root.render(frame))?;
        let text = rendered(&terminal);
        assert_eq!(text.contains("Terminal too small"), too_small, "{text}");
        assert_eq!(text.contains("feat"), !too_small, "{text}");
        assert_ground_gap(&terminal);
    }
    Ok(())
}

/// A root on Commit with the editor open on a feat draft whose description is `subject`.
fn editing(subject: &str) -> Root {
    let mut root = on_commit_page(&Ready);
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(format!(": {subject}")),
    ] {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
    }
    root
}

#[test]
fn enter_opens_the_editor_one_ground_row_under_the_nav_bar_with_the_select_badge()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    assert!(root.commit.editing());

    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    let rows: Vec<_> = text.lines().collect();
    assert!(rows[1].contains("Home  Commit  Config  Help"), "{text}");
    assert_ground_gap(&terminal);
    assert!(rows[3].trim().is_empty(), "{text}");
    assert_eq!(terminal.backend().buffer()[(2, 3)].bg, theme().band);
    assert!(rows[4].trim_start().starts_with("conventional"), "{text}");
    assert_eq!(rows[24], format!(" {} ", "▔".repeat(98)), "{text}");
    assert!(rows[25].trim().is_empty(), "{text}");
    assert!(!text.contains("2 staged"), "{text}");
    assert!(!text.contains("nothing staged"), "{text}");
    assert!(!text.contains("enter choose"), "{text}");
    assert!(!text.contains("Commit / "), "no breadcrumb takeover");
    assert!(
        text.contains("feat"),
        "the type picker sits in the page body"
    );

    let footer = footer(&terminal);
    assert!(
        footer.starts_with(
            "  SELECT   ←/→ taxonomy  ↑/↓ move  ctrl+g stage  enter select  esc back  "
        ),
        "{footer}"
    );
    assert!(footer.trim_end().ends_with("tab nav bar"), "{footer}");
    assert!(!footer.contains("q quit"), "q reaches the editor");
    let buffer = terminal.backend().buffer();
    let (x, y) = position(&terminal, " SELECT ").ok_or("missing badge")?;
    for column in x..x + 8 {
        let cell = &buffer[(column, y)];
        assert_eq!(cell.fg, theme().ground);
        assert_eq!(cell.bg, theme().text);
        assert!(cell.modifier.contains(Modifier::BOLD));
    }
    let footer_row = 28;
    let x = footer.find("enter select").ok_or("missing footer hint")?;
    let x = u16::try_from(footer[..x].chars().count())?;
    assert!(buffer[(x, footer_row)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(x, footer_row)].fg, theme().text);
    assert_eq!(buffer[(x + 6, footer_row)].fg, theme().dim);
    assert_eq!(buffer[(x + 6, footer_row)].bg, theme().ground);
    Ok(())
}

#[test]
fn the_picker_footer_says_select_and_the_composer_footer_says_edit()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    let control_t = Event::Key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    for (event, badge) in [
        (key(KeyCode::Enter), "  SELECT   ←/→ taxonomy  "),
        (key(KeyCode::Enter), "  EDIT   ctrl+s review  ctrl+t type  "),
        (control_t, "  SELECT   ←/→ taxonomy  "),
    ] {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
        let footer = footer(&draw(&mut root)?);
        assert!(footer.starts_with(badge), "{footer}");
    }
    Ok(())
}

#[test]
fn the_type_picker_fits_the_page_at_minimum_width_and_100x30()
-> Result<(), Box<dyn std::error::Error>> {
    for (width, height) in [(MINIMUM_WIDTH, 24), (100, 30)] {
        let mut root = on_commit_page(&Ready);
        assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
        let mut terminal = Terminal::new(TestBackend::new(width, height))?;
        terminal.draw(|frame| root.render(frame))?;
        let text = rendered(&terminal);
        let rows: Vec<_> = text.lines().collect();
        assert!(rows[3].trim_end().is_empty(), "{text}");
        assert!(rows[4].trim_start().starts_with("conventional"), "{text}");
        assert_eq!(
            rows[5],
            format!(" {} ", "⎽".repeat(usize::from(width.saturating_sub(2)))),
            "{text}"
        );
        assert!(rows[6].trim_end().is_empty(), "{text}");
        assert_eq!(terminal.backend().buffer()[(3, 3)].bg, theme().band);
        assert!(!text.contains("(scope): description"), "{text}");
        let visible = if height == 24 {
            &[
                "feat", "fix", "refactor", "perf", "test", "docs", "chore", "build", "ci", "style",
            ][..]
        } else {
            &[
                "feat", "fix", "refactor", "perf", "test", "docs", "chore", "build", "ci", "style",
                "revert",
            ][..]
        };
        for (offset, kind) in visible.iter().enumerate() {
            assert!(
                rows[7 + offset].trim_start().starts_with(kind),
                "{kind} at {width}x{height}\n{text}"
            );
        }
        let detail = rows
            .iter()
            .position(|row| row.contains("An addition or expansion of capability."))
            .ok_or("missing description")?;
        assert!(detail <= usize::from(last_body_row(height)), "{text}");
        assert!(!text.contains("Typing filters"), "{text}");
        assert!(!text.contains("tab taxonomy"), "{text}");
    }
    Ok(())
}

#[test]
fn a_conditional_card_fits_its_footer_on_one_row_at_minimum_width_dropping_the_arrows_first()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = editing("retry sooner");
    for _ in 0..3 {
        assert_eq!(root.handle_event(key(KeyCode::Down), of(&Ready)), None);
    }
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, 24))?;
    terminal.draw(|frame| root.render(frame))?;
    let text = rendered(&terminal);
    let footer = footer(&terminal);
    assert_eq!(
        footer.trim_end(),
        format!(
            "  EDIT   ctrl+s review  ctrl+t type  ctrl+g stage  esc back{}tab nav bar",
            " ".repeat(9)
        ),
        "{text}"
    );
    assert!(
        text.lines().any(|row| row.contains("constraints")),
        "{text}"
    );
    Ok(())
}

#[test]
fn review_draws_the_message_without_provenance_and_approves_it_with_provenance()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    review_a_commit(&mut root);
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    let rows: Vec<_> = text.lines().collect();
    assert_ground_gap(&terminal);
    assert!(
        rows[4].starts_with("   conventional feat ")
            && rows[4].ends_with("branch main (no commits yet)   "),
        "{text}"
    );
    assert_eq!(rows[5], format!(" {} ", "▁".repeat(98)), "{text}");
    assert!(rows[6].trim().is_empty(), "{text}");
    assert!(
        rows[7].starts_with("   feat: open the commit page"),
        "{text}"
    );
    assert!(!text.contains("Gitserious-"), "{text}");
    assert_eq!(rows[24], format!(" {} ", "▔".repeat(98)), "{text}");
    assert!(
        rows[25].starts_with("   2 staged ") && rows[25].ends_with(" enter commit   "),
        "{text}"
    );
    let buffer = terminal.backend().buffer();
    for y in 3..27 {
        for x in 1..99 {
            assert_ne!(buffer[(x, y)].bg, theme().cursor, "no reversed commit bar");
        }
    }
    let footer = footer(&terminal);
    assert!(
        footer.starts_with("  EDIT   enter commit  ctrl+g stage  esc keep editing  ↑/↓ scroll  "),
        "{footer}"
    );
    assert!(!footer.contains("cancel"), "{footer}");

    assert_eq!(
        root.handle_event(key(KeyCode::Enter), of(&Ready)),
        Some(Action::Commit(CommitRequest::Submit))
    );
    let message = root
        .commit
        .approved()
        .ok_or("missing approved commit")?
        .reviewed_message()
        .as_str();
    assert!(
        message.contains("\nGitserious-Taxonomy: conventional-v1\n"),
        "{message}"
    );
    assert!(
        message.contains("\nGitserious-Schema: sha256:"),
        "{message}"
    );
    Ok(())
}

#[test]
fn tab_reaches_the_nav_bar_and_returning_to_commit_keeps_the_draft()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = editing("keep this subject");
    for expected in [
        Section::Config,
        Section::Help,
        Section::Home,
        Section::Commit,
    ] {
        assert_eq!(root.handle_event(key(KeyCode::Tab), of(&Ready)), None);
        assert_eq!(root.section, expected);
        assert!(root.commit.editing());
    }
    assert!(rendered(&draw(&mut root)?).contains("keep this subject"));

    let mut terminal = draw(&mut root)?;
    root.handle_event(click(root.tabs.area(Section::Help)), of(&Ready));
    assert_eq!(root.section, Section::Help);
    root.handle_event(
        Event::Key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)),
        of(&Ready),
    );
    assert_eq!(root.section, Section::Config);
    root.execute(Action::Select(Section::Commit), of(&Ready));
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("keep this subject"));
    Ok(())
}

#[test]
fn keys_the_root_claims_elsewhere_reach_the_editor() -> Result<(), Box<dyn std::error::Error>> {
    let mut root = editing("a");
    for code in [KeyCode::Char('/'), KeyCode::Char('q'), KeyCode::Char('r')] {
        assert_eq!(root.handle_event(key(code), of(&Ready)), None);
    }
    assert!(root.overlay.is_none());
    assert_eq!(root.section, Section::Commit);
    assert!(rendered(&draw(&mut root)?).contains("a/qr"));

    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Ready)), None);
    assert_eq!(root.section, Section::Commit, "esc stays with the editor");
    assert!(root.commit.editing());
    assert!(rendered(&draw(&mut root)?).contains("Discard Message"));
    Ok(())
}

#[test]
fn ctrl_g_leaves_for_the_tree_and_returns_to_the_same_field_and_cursor()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = editing("retry sooner");
    for event in [
        key(KeyCode::Down),
        Event::Paste("abcd".into()),
        key(KeyCode::Left),
        key(KeyCode::Left),
        control_g(),
    ] {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
    }
    assert!(!root.commit.editing());
    assert!(!root.commit.modal(), "the tree is the page, not a popup");
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    for row in ["Staged  2", "Unstaged  1", "M README.md"] {
        assert!(text.contains(row), "{row}\n{text}");
    }
    assert!(shows_staging(&terminal), "{text}");
    assert!(!text.contains("EDIT"), "{text}");

    root.handle_event(key(KeyCode::Char('x')), of(&Ready));
    assert_eq!(root.handle_event(control_g(), of(&Ready)), None);
    assert!(root.commit.editing());
    root.handle_event(key(KeyCode::Char('X')), of(&Ready));
    let text = rendered(&draw(&mut root)?);
    let row = row_of(&text, "abXcd").ok_or_else(|| format!("missing abXcd\n{text}"))?;
    assert!(
        text.lines()
            .nth(row - 1)
            .is_some_and(|above| above.contains("intent:")),
        "{text}"
    );
    assert!(text.contains("feat: retry sooner "), "{text}");

    root.handle_event(key(KeyCode::Char('@')), of(&Ready));
    assert!(
        !root
            .commit
            .footer_state()
            .page_hints
            .contains(&Hint::new("ctrl+g", "stage"))
    );
    root.handle_event(control_g(), of(&Ready));
    assert!(
        root.commit.editing(),
        "ctrl+g is not offered over the citation list"
    );
    Ok(())
}

#[test]
fn ctrl_g_returns_to_the_picker_on_its_type_and_to_the_same_review()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = on_commit_page(&Ready);
    for event in [key(KeyCode::Enter), key(KeyCode::Down), control_g()] {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
    }
    assert!(!root.commit.editing());
    let terminal = draw(&mut root)?;
    assert!(shows_staging(&terminal), "{}", rendered(&terminal));
    root.handle_event(control_g(), of(&Ready));
    assert!(footer(&draw(&mut root)?).starts_with("  SELECT   ←/→ taxonomy  "));
    root.handle_event(key(KeyCode::Enter), of(&Ready));
    let text = rendered(&draw(&mut root)?);
    assert!(text.contains("fix(scope): description"), "{text}");

    let mut root = on_commit_page(&Ready);
    review_a_commit(&mut root);
    root.handle_event(control_g(), of(&Ready));
    assert!(!root.commit.editing());
    assert!(
        !root.commit.has_pending_review(),
        "a message kept for staging is not a failed review"
    );
    assert!(shows_staging(&draw(&mut root)?));
    root.handle_event(control_g(), of(&Ready));
    assert!(footer(&draw(&mut root)?).starts_with("  EDIT   enter commit  "));
    assert_eq!(
        root.handle_event(key(KeyCode::Enter), of(&Ready)),
        Some(Action::Commit(CommitRequest::Submit))
    );
    Ok(())
}

#[test]
fn a_rejected_review_waits_behind_a_message_kept_for_staging()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = rejected_review_with(&Ready);
    for event in [
        key(KeyCode::Char('c')),
        key(KeyCode::Enter),
        Event::Paste(": second try".into()),
        control_g(),
    ] {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
    }
    assert!(root.commit.has_pending_review());
    let page = draw(&mut root)?;
    let text = rendered(&page);
    assert!(shows_staging(&page), "{text}");
    assert!(text.contains("  o result  "), "{text}");
    let status = text.lines().nth(25).unwrap_or_default();
    assert!(
        status.starts_with("   Commit failed: hook rejected")
            && status.ends_with(" ctrl+g back to message   "),
        "the status row shows the notice in place of the path\n{text}"
    );
    assert_eq!(
        palette(&root),
        listing(&["Refresh repository", "View last Git result"])
    );

    assert_eq!(root.handle_event(key(KeyCode::Enter), of(&Ready)), None);
    assert!(!root.commit.editing(), "enter resumes nothing");
    root.handle_event(control_g(), of(&Ready));
    assert!(root.commit.editing());
    assert!(root.commit.has_pending_review());
    assert!(rendered(&draw(&mut root)?).contains("feat: second try"));
    Ok(())
}

#[test]
fn quitting_with_a_draft_asks_first_from_any_page() {
    let mut root = editing("unsaved");
    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(root.handle_event(control_c, of(&Ready)), None);
    assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
    root.handle_event(key(KeyCode::Char('n')), of(&Ready));
    assert!(root.commit.editing());

    root.handle_event(key(KeyCode::Tab), of(&Ready));
    root.handle_event(key(KeyCode::Tab), of(&Ready));
    assert_eq!(root.section, Section::Help);
    assert_eq!(root.handle_event(key(KeyCode::Char('q')), of(&Ready)), None);
    assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
    assert_eq!(
        root.handle_event(key(KeyCode::Char('y')), of(&Ready)),
        Some(Action::Quit)
    );
}

#[test]
fn approving_a_review_asks_the_session_loop_to_submit() {
    let mut root = rejected_review_with(&Ready);
    assert_eq!(root.session_event(key(KeyCode::Enter), of(&Ready)), None);
    let effect = root.session_event(key(KeyCode::Enter), of(&Ready));
    let approved = root.commit.approved().cloned();
    assert!(approved.is_some());
    assert_eq!(effect, approved.map(SessionEffect::SubmitCommit));
}
