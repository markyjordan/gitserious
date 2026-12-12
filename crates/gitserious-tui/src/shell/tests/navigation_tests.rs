use super::*;

#[test]
fn every_root_footer_is_one_row_with_the_nav_bar_hint() -> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    for (width, height) in [(87, 40), (MINIMUM_WIDTH, MINIMUM_HEIGHT)] {
        let mut root = new_root(InitialPage::Config, of(&services), Vec::new());
        let mut terminal = Terminal::new(TestBackend::new(width, height))?;
        for section in Section::ALL {
            root.execute(Action::Select(section), of(&services));
            if section == Section::Config {
                root.handle_event(key(KeyCode::Char('2')), of(&services));
            }
            terminal.draw(|frame| root.render(frame))?;
            let buffer = terminal.backend().buffer();
            for x in [0, 1, width - 2, width - 1] {
                assert_eq!(buffer[(x, height - 2)].symbol(), " ", "{section:?}");
                assert_eq!(buffer[(x, height - 2)].bg, theme().ground, "{section:?}");
            }
            let footer = footer(&terminal);
            // The Library status line drops its trailing hints when crowded.
            if section != Section::Config || width == 87 {
                assert!(
                    footer
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .windows(3)
                        .any(|words| words == ["tab", "nav", "bar"]),
                    "{section:?}: {footer}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn every_page_body_uses_band_while_header_and_footer_stay_on_ground()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(
        InitialPage::Home,
        of(&services),
        vec![numbered(None, 20), numbered(Some("config"), 10)],
    );
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    for section in Section::ALL {
        root.execute(Action::Select(section), of(&services));
        terminal.draw(|frame| root.render(frame))?;
        let buffer = terminal.backend().buffer();
        for x in 2..98 {
            assert_eq!(
                buffer[(x, 1)].bg,
                theme().ground,
                "{section:?} header ({x}, 1)"
            );
            assert_eq!(
                buffer[(x, 28)].bg,
                theme().ground,
                "{section:?} footer ({x}, 28)"
            );
            for y in 3..27 {
                let bg = buffer[(x, y)].bg;
                assert!(
                    bg == theme().band || bg == theme().cursor,
                    "{section:?} body ({x}, {y}) had unexpected bg {bg:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn root_wrap_palette_is_modal_and_help_scrolls_with_resize()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(
        InitialPage::Home,
        of(&services),
        vec![numbered(None, 100), numbered(Some("config"), 1)],
    );
    root.handle_event(key(KeyCode::BackTab), of(&services));
    assert_eq!(root.section, Section::Help);
    root.handle_event(key(KeyCode::Down), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-CONFIG(1)"));
    root.handle_event(key(KeyCode::Tab), of(&services));
    assert_eq!(root.section, Section::Home, "tab wraps from Help to Home");
    root.handle_event(key(KeyCode::Char('/')), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("┌ Search ─"));
    root.handle_event(Event::Paste("open commit".into()), of(&services));
    root.handle_event(key(KeyCode::Tab), of(&services));
    assert_eq!(root.section, Section::Home);
    root.handle_event(key(KeyCode::Enter), of(&services));
    assert_eq!(root.section, Section::Commit);
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("Staged  0"));
    assert!(rendered(&terminal).contains("worktree "));
    terminal.backend_mut().resize(40, 10);
    terminal.resize(Rect::new(0, 0, 40, 10))?;
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("Terminal too small"));
    Ok(())
}

#[test]
fn the_palette_lists_open_commands_then_the_pages_own_then_quit() {
    let uninitialized = new_root(InitialPage::Home, of(&Services), Vec::new());
    assert_eq!(palette(&uninitialized), listing(&["Initialize gitserious"]));

    let workspace = HomeWorkspace::new(ProjectOverview::NoRepository {
        directory: fresh_root().as_path().to_path_buf(),
    });
    let no_repository = new_root(InitialPage::Home, of(&workspace), Vec::new());
    assert_eq!(palette(&no_repository), listing(&["Initialize gitserious"]));

    let workspace = HomeWorkspace::new(ProjectOverview::Initialized {
        root: fresh_root(),
        default: gitserious_core::built_in_taxonomies()[0].id().clone(),
        version: Some(TaxonomyVersion::V1),
        policy_untracked: false,
    });
    let initialized = new_root(InitialPage::Home, of(&workspace), Vec::new());
    assert_eq!(palette(&initialized), listing(&[]));

    let help = new_root(
        InitialPage::Help { command: None },
        of(&Services),
        Vec::new(),
    );
    assert_eq!(palette(&help), listing(&[]));
}

#[test]
fn the_commit_palette_follows_the_blocker_the_last_result_and_the_pending_review() {
    let missing = new_root(InitialPage::Commit, of(&Unavailable), Vec::new());
    assert_eq!(palette(&missing), listing(&["Refresh repository"]));
    let unstaged = new_root(InitialPage::Commit, of(&Services), Vec::new());
    assert_eq!(
        palette(&unstaged),
        listing(&["Refresh repository", "Start commit"])
    );

    let mut ready = on_commit_page(&Ready);
    assert_eq!(
        palette(&ready),
        listing(&["Refresh repository", "Start commit"])
    );
    approve_a_commit(&mut ready);
    let created = CommitOutput::new(b"created\n".to_vec(), Vec::new());
    ready.commit.conclude_submission(&Ready, Ok(created));
    assert_eq!(
        palette(&ready),
        listing(&["Refresh repository", "View last Git result", "Start commit"])
    );

    assert_eq!(
        palette(&rejected_review_with(&Ready)),
        listing(&[
            "Refresh repository",
            "View last Git result",
            "Start commit",
            "Resume review"
        ])
    );
    let mut blocked = rejected_review_with(&Ready);
    blocked.execute(Action::Commit(CommitRequest::Refresh), of(&Unavailable));
    assert_eq!(
        palette(&blocked),
        listing(&["Refresh repository", "Resume review"])
    );
}

#[test]
fn each_palette_command_does_what_its_label_says() -> Result<(), Box<dyn std::error::Error>> {
    let mut root = rejected_review_with(&Ready);
    assert_eq!(run(&mut root, &Ready, "Start commit"), None);
    assert!(root.commit.editing());
    assert!(root.commit.has_pending_review());
    root.handle_event(key(KeyCode::Esc), of(&Ready));
    assert_eq!(run(&mut root, &Ready, "Resume review"), None);
    assert!(root.commit.editing());
    assert!(!root.commit.has_pending_review());

    let mut root = rejected_review_with(&Ready);

    assert_eq!(run(&mut root, &Ready, "View last Git result"), None);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let text = rendered(&terminal);
    assert!(text.contains("Commit failed: hook rejected"), "{text}");
    assert!(text.contains("pgup/pgdn"), "{text}");
    root.handle_event(key(KeyCode::Esc), of(&Ready));

    assert_eq!(run(&mut root, &Ready, "Refresh repository"), None);
    assert!(!palette(&root).contains(&"View last Git result".to_owned()));
    assert!(root.commit.has_pending_review());

    for section in [
        Section::Home,
        Section::Help,
        Section::Config,
        Section::Commit,
    ] {
        assert_eq!(
            run(&mut root, &Ready, &format!("Open {}", section.label())),
            None
        );
        assert_eq!(root.section, section);
    }

    root.execute(Action::Select(Section::Commit), of(&Ready));
    assert_eq!(run(&mut root, &Ready, "Quit"), None);
    assert_eq!(
        root.handle_event(key(KeyCode::Char('y')), of(&Ready)),
        Some(Action::Quit)
    );

    let mut home = new_root(InitialPage::Home, of(&Services), Vec::new());
    assert_eq!(run(&mut home, &Services, "Initialize gitserious"), None);
    assert_eq!(home.section, Section::Home);
    assert!(home.home.editing());
    Ok(())
}

#[test]
fn ctrl_c_and_esc_reach_quit_from_every_page() {
    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    for section in Section::ALL {
        let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
        root.execute(Action::Select(section), of(&Services));
        assert_eq!(
            root.handle_event(control_c.clone(), of(&Services)),
            Some(Action::Quit),
            "{section:?}"
        );

        root.execute(Action::Select(section), of(&Services));
        let escaped = root.handle_event(key(KeyCode::Esc), of(&Services));
        if section == Section::Home {
            assert_eq!(escaped, Some(Action::Quit));
        } else {
            assert_eq!(escaped, None, "{section:?}");
            assert_eq!(root.section, Section::Home, "{section:?}");
        }

        let mut pending = rejected_review_on(section);
        assert_eq!(
            pending.handle_event(control_c.clone(), of(&Services)),
            None,
            "{section:?}"
        );
        assert_eq!(
            pending.handle_event(key(KeyCode::Char('y')), of(&Services)),
            Some(Action::Quit),
            "{section:?}"
        );
    }
}

#[test]
fn quit_confirmation_footer_shows_only_the_dialogs_choices()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = rejected_review_on(Section::Config);
    root.handle_event(key(KeyCode::Char('q')), of(&services));
    assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    assert!(rendered(&terminal).contains("Discard unapplied changes and quit?"));
    let buffer = terminal.backend().buffer();
    let footer = (0..100)
        .map(|x| buffer[(x, 28)].symbol())
        .collect::<String>();
    assert_eq!(footer.trim_end(), "  y discard and quit  enter/esc/n stay");
    assert_eq!(
        root.handle_event(key(KeyCode::Char('n')), of(&services)),
        None
    );
    assert!(root.overlay.is_none());
    Ok(())
}

#[test]
fn tab_and_shift_tab_switch_sections_in_one_press_and_arrows_never_do()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), Vec::new());
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let original = root.tabs;
    let header: String = (0..100)
        .map(|x| terminal.backend().buffer()[(x, original.area(Section::Home).y)].symbol())
        .collect();
    assert!(
        header
            .trim_start()
            .starts_with("Home  Commit  Config  Help ")
    );
    assert!(
        header
            .trim_end()
            .ends_with(concat!("  gitserious ", env!("CARGO_PKG_VERSION")))
    );

    for expected in [
        Section::Commit,
        Section::Config,
        Section::Help,
        Section::Home,
    ] {
        root.handle_event(key(KeyCode::Tab), of(&services));
        assert_eq!(root.section, expected, "one tab moves one section");
        terminal.draw(|frame| root.render(frame))?;
        let active = root.tabs.area(expected);
        let cell = terminal.backend().buffer()[(active.x, active.y)].clone();
        assert_eq!(cell.fg, theme().text);
        assert!(
            cell.modifier
                .contains(Modifier::UNDERLINED | Modifier::BOLD)
        );
        let text = rendered(&terminal);
        assert!(!text.contains("tab back"), "no separate nav bar step");
        assert!(text.contains("tab nav bar"), "{expected:?}");
    }
    for expected in [
        Section::Help,
        Section::Config,
        Section::Commit,
        Section::Home,
    ] {
        root.handle_event(key(KeyCode::BackTab), of(&services));
        assert_eq!(
            root.section, expected,
            "one shift+tab moves back one section"
        );
    }
    for code in [KeyCode::Left, KeyCode::Right] {
        root.handle_event(key(code), of(&services));
        assert_eq!(root.section, Section::Home, "arrows never switch sections");
    }

    terminal.backend_mut().resize(MINIMUM_WIDTH, MINIMUM_HEIGHT);
    terminal.resize(Rect::new(0, 0, MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(root.tabs, original, "tabs stay left-aligned");
    let help = root.tabs.area(Section::Help);
    root.handle_event(click(help), of(&services));
    assert_eq!(root.section, Section::Help);
    Ok(())
}

#[test]
fn a_pending_review_requires_confirmation_before_quitting() {
    let mut root = rejected_review_with(&Services);

    assert_eq!(
        root.handle_event(key(KeyCode::Char('q')), of(&Services)),
        None
    );
    assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
    assert_eq!(
        root.handle_event(key(KeyCode::Char('n')), of(&Services)),
        None
    );
    assert!(root.overlay.is_none());
    assert!(root.commit.has_pending_review());
    assert_eq!(root.section, Section::Commit);

    root.handle_event(key(KeyCode::Char('q')), of(&Services));
    assert_eq!(
        root.handle_event(key(KeyCode::Char('y')), of(&Services)),
        Some(Action::Quit)
    );
}

#[test]
fn key_releases_change_nothing_on_any_page_or_overlay() -> Result<(), Box<dyn std::error::Error>> {
    let release = |code| {
        Event::Key(KeyEvent::new_with_kind(
            code,
            KeyModifiers::NONE,
            KeyEventKind::Release,
        ))
    };
    let codes = [
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Char('q'),
        KeyCode::Char('/'),
        KeyCode::Char('c'),
    ];
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    for section in Section::ALL {
        let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
        root.execute(Action::Select(section), of(&Services));
        for open in [false, true] {
            if open {
                root.handle_event(key(KeyCode::Char('/')), of(&Services));
            }
            terminal.draw(|frame| root.render(frame))?;
            let before = rendered(&terminal);
            for code in codes {
                assert_eq!(
                    root.handle_event(release(code), of(&Services)),
                    None,
                    "{section:?} {code:?}"
                );
            }
            assert_eq!(root.section, section);
            terminal.draw(|frame| root.render(frame))?;
            assert_eq!(rendered(&terminal), before, "{section:?} palette {open}");
        }
    }

    let mut root = new_root(InitialPage::Commit, of(&Services), Vec::new());
    root.commit.notice_mut().push_str("hook rejected");
    root.handle_event(key(KeyCode::Char('o')), of(&Services));
    for code in codes {
        assert_eq!(root.handle_event(release(code), of(&Services)), None);
        assert!(root.commit.modal(), "{code:?}");
    }
    Ok(())
}

#[test]
fn a_too_small_terminal_quits_on_q_esc_and_ctrl_c_and_ignores_other_input()
-> Result<(), Box<dyn std::error::Error>> {
    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    for section in Section::ALL {
        for (width, height) in [(MINIMUM_WIDTH - 1, 40), (87, MINIMUM_HEIGHT - 1)] {
            let fresh = || {
                let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
                root.execute(Action::Select(section), of(&Services));
                root
            };
            let mut root = fresh();
            let mut terminal = Terminal::new(TestBackend::new(width, height))?;
            terminal.draw(|frame| root.render(frame))?;
            assert!(
                rendered(&terminal).contains("Resize or press esc/q to quit"),
                "{section:?} {width}x{height}"
            );
            for event in [
                key(KeyCode::Tab),
                key(KeyCode::BackTab),
                key(KeyCode::Enter),
                key(KeyCode::Char('/')),
                key(KeyCode::Char('r')),
                key(KeyCode::Char('c')),
                click(Rect::new(1, 0, 1, 1)),
                click(Rect::new(8, 0, 1, 1)),
                click(Rect::new(15, 0, 1, 1)),
            ] {
                let shown = format!("{event:?}");
                assert_eq!(
                    root.handle_event(event, of(&Services)),
                    None,
                    "{section:?} {shown}"
                );
                assert_eq!(root.section, section, "{shown}");
                assert!(root.overlay.is_none(), "{shown}");
                assert!(!root.home.editing(), "{shown}");
            }
            for event in [
                key(KeyCode::Char('q')),
                key(KeyCode::Esc),
                control_c.clone(),
            ] {
                let mut root = fresh();
                terminal.draw(|frame| root.render(frame))?;
                assert_eq!(
                    root.handle_event(event.clone(), of(&Services)),
                    Some(Action::Quit),
                    "{section:?} {event:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn ctrl_c_waits_while_the_git_result_or_a_hidden_config_edit_is_open()
-> Result<(), Box<dyn std::error::Error>> {
    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    let mut root = new_root(InitialPage::Commit, of(&Services), Vec::new());
    root.commit.notice_mut().push_str("hook rejected");
    root.handle_event(key(KeyCode::Char('o')), of(&Services));
    assert!(root.commit.modal());
    assert_eq!(root.handle_event(control_c.clone(), of(&Services)), None);
    assert!(root.commit.modal());
    root.handle_event(key(KeyCode::Esc), of(&Services));
    assert!(!root.commit.modal());
    assert_eq!(
        root.handle_event(control_c.clone(), of(&Services)),
        Some(Action::Quit)
    );

    let mut config = new_root(InitialPage::Config, of(&Services), Vec::new());
    for event in new_taxonomy_keys() {
        config.handle_event(event, of(&Services));
    }
    let mut small = Terminal::new(TestBackend::new(MINIMUM_WIDTH - 1, 40))?;
    small.draw(|frame| config.render(frame))?;
    assert_eq!(config.handle_event(control_c, of(&Services)), None);
    assert!(config.config.modal());
    assert_eq!(config.section, Section::Config);
    Ok(())
}

#[test]
fn an_open_palette_takes_every_key_and_ignores_clicks() -> Result<(), Box<dyn std::error::Error>> {
    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    for section in [Section::Home, Section::Commit, Section::Help] {
        let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
        root.execute(Action::Select(section), of(&Services));
        let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
        terminal.draw(|frame| root.render(frame))?;
        let (x, y) = position(&terminal, "Config").ok_or("no Config tab")?;
        root.handle_event(key(KeyCode::Char('/')), of(&Services));
        for event in [
            key(KeyCode::Char('q')),
            key(KeyCode::Tab),
            key(KeyCode::BackTab),
            click(Rect::new(x, y, 1, 1)),
            control_c.clone(),
        ] {
            let shown = format!("{event:?}");
            assert_eq!(
                root.handle_event(event, of(&Services)),
                None,
                "{section:?} {shown}"
            );
            assert_eq!(root.section, section, "{shown}");
            assert!(matches!(root.overlay, Some(Overlay::Palette(_))), "{shown}");
        }
        terminal.draw(|frame| root.render(frame))?;
        let search = rendered(&terminal);
        assert!(search.contains("/ q "), "{section:?}: q joins the query");
        assert!(!search.contains("/ qc"), "{section:?}: ctrl+c does not");
        assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Services)), None);
        assert!(root.overlay.is_none());
        assert_eq!(root.section, section);
    }
    Ok(())
}

#[test]
fn every_initial_page_draws_what_selecting_it_draws() -> Result<(), Box<dyn std::error::Error>> {
    let help = pages(3);
    for (start, section) in [
        (InitialPage::Home, Section::Home),
        (InitialPage::Commit, Section::Commit),
        (InitialPage::Config, Section::Config),
        (InitialPage::Help { command: None }, Section::Help),
    ] {
        let from = if section == Section::Home {
            InitialPage::Commit
        } else {
            InitialPage::Home
        };
        let mut opened = new_root(start, of(&Services), help.clone());
        let mut visited = new_root(from, of(&Services), help.clone());
        visited.execute(Action::Select(section), of(&Services));
        assert_eq!(opened.section, section);
        let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
        terminal.draw(|frame| opened.render(frame))?;
        let opened_frame = terminal.backend().buffer().clone();
        terminal.draw(|frame| visited.render(frame))?;
        assert_eq!(&opened_frame, terminal.backend().buffer(), "{section:?}");
    }
    Ok(())
}

/// What `event` does to the root `open` builds, drawn at 100x30, or too small: the action
/// it hands back, the page it leaves open, and whether the root's palette opened.
fn outcome(
    open: &dyn Fn() -> Root,
    workspace: &(impl CommitWorkspace + ConfigurationWorkspace + ProjectWorkspace),
    too_small: bool,
    event: Event,
) -> Result<(Option<Action>, Section, bool), Box<dyn std::error::Error>> {
    let mut root = open();
    let width = if too_small { MINIMUM_WIDTH - 1 } else { 100 };
    Terminal::new(TestBackend::new(width, 30))?.draw(|frame| root.render(frame))?;
    let action = root.handle_event(event, of(workspace));
    let palette = matches!(root.overlay, Some(Overlay::Palette(_)));
    Ok((action, root.section, palette))
}

const BROWSE: InputMode = InputMode::Browse {
    keeps_esc: false,
    keeps_slash: false,
};

fn control_c() -> Event {
    modified(KeyCode::Char('c'), KeyModifiers::CONTROL)
}

/// A click on `section`'s tab in the header.
fn tab_click(section: Section) -> Event {
    let x = match section {
        Section::Home => 3,
        Section::Commit => 9,
        Section::Config => 17,
        Section::Help => 25,
    };
    click(Rect::new(x, 1, 4, 1))
}

#[test]
fn home_leaves_the_root_its_keys_and_its_open_editor_keeps_esc()
-> Result<(), Box<dyn std::error::Error>> {
    let browsing = || new_root(InitialPage::Home, of(&Services), Vec::new());
    let editing = || {
        let mut root = browsing();
        root.handle_event(key(KeyCode::Enter), of(&Services));
        root
    };
    assert_eq!(browsing().home.input_mode(), BROWSE);
    assert_eq!(
        editing().home.input_mode(),
        InputMode::Browse {
            keeps_esc: true,
            keeps_slash: false
        }
    );
    for open in [&browsing as &dyn Fn() -> Root, &editing] {
        let press = |event| outcome(open, &Services, false, event);
        assert_eq!(press(key(KeyCode::Tab))?, (None, Section::Commit, false));
        assert_eq!(press(key(KeyCode::BackTab))?, (None, Section::Help, false));
        assert_eq!(
            press(key(KeyCode::Char('q')))?,
            (Some(Action::Quit), Section::Home, false)
        );
        assert_eq!(press(key(KeyCode::Char('/')))?, (None, Section::Home, true));
        assert_eq!(
            press(control_c())?,
            (Some(Action::Quit), Section::Home, false)
        );
    }
    assert_eq!(
        outcome(&browsing, &Services, false, key(KeyCode::Esc))?,
        (Some(Action::Quit), Section::Home, false)
    );
    let mut root = editing();
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Services)), None);
    assert_eq!(root.section, Section::Home);
    assert!(!root.home.editing(), "esc closed the editor");
    Ok(())
}

#[test]
fn help_keeps_slash_while_reading_esc_while_searching_and_every_key_while_typing()
-> Result<(), Box<dyn std::error::Error>> {
    let sidebar = || {
        new_root(
            InitialPage::Help { command: None },
            of(&Services),
            pages(40),
        )
    };
    let reading = || {
        let mut root = sidebar();
        root.handle_event(key(KeyCode::Right), of(&Services));
        root
    };
    let typing = || {
        let mut root = reading();
        root.handle_event(key(KeyCode::Char('/')), of(&Services));
        root
    };
    let searched = || {
        let mut root = typing();
        let _ = draw(&mut root);
        for code in [
            KeyCode::Char('l'),
            KeyCode::Char('i'),
            KeyCode::Char('n'),
            KeyCode::Char('e'),
            KeyCode::Enter,
        ] {
            root.handle_event(key(code), of(&Services));
        }
        root
    };
    let reading_mode = InputMode::Browse {
        keeps_esc: false,
        keeps_slash: true,
    };
    assert_eq!(sidebar().help.input_mode(), BROWSE);
    assert_eq!(reading().help.input_mode(), reading_mode);
    assert_eq!(typing().help.input_mode(), InputMode::Captured);
    assert_eq!(
        searched().help.input_mode(),
        InputMode::Browse {
            keeps_esc: true,
            keeps_slash: true
        }
    );

    let press = |open: &dyn Fn() -> Root, event| outcome(open, &Services, false, event);
    let quit = (Some(Action::Quit), Section::Help, false);
    let stay = (None, Section::Help, false);
    assert_eq!(
        press(&sidebar, key(KeyCode::Esc))?,
        (None, Section::Home, false)
    );
    assert_eq!(
        press(&sidebar, key(KeyCode::Char('/')))?,
        (None, Section::Help, true)
    );
    assert_eq!(press(&sidebar, key(KeyCode::Char('q')))?, quit);

    assert_eq!(press(&reading, key(KeyCode::Char('/')))?, stay);
    assert_eq!(
        press(&reading, key(KeyCode::Esc))?,
        (None, Section::Home, false)
    );
    assert_eq!(
        press(&reading, key(KeyCode::Tab))?,
        (None, Section::Home, false)
    );
    assert_eq!(press(&reading, key(KeyCode::Char('q')))?, quit);

    for code in [
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Char('/'),
    ] {
        assert_eq!(press(&typing, key(code))?, stay, "{code:?} joins the query");
    }
    assert_eq!(press(&typing, control_c())?, quit);
    assert_eq!(
        press(&typing, tab_click(Section::Config))?,
        (None, Section::Config, false)
    );
    assert_eq!(
        outcome(&typing, &Services, true, key(KeyCode::Char('q')))?,
        quit
    );

    let mut root = searched();
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Services)), None);
    assert_eq!(root.section, Section::Help);
    assert_eq!(
        root.help.input_mode(),
        reading_mode,
        "esc closed the search"
    );
    assert_eq!(press(&searched, key(KeyCode::Char('/')))?, stay);
    assert_eq!(
        press(&searched, key(KeyCode::Tab))?,
        (None, Section::Home, false)
    );
    assert_eq!(press(&searched, key(KeyCode::Char('q')))?, quit);
    Ok(())
}

#[test]
fn commit_leaves_its_editor_every_key_but_tab_and_its_popup_every_event()
-> Result<(), Box<dyn std::error::Error>> {
    let browsing = || on_commit_page(&Ready);
    let editing = || {
        let mut root = browsing();
        root.handle_event(key(KeyCode::Enter), of(&Ready));
        root
    };
    let reading_result = || {
        let mut root = browsing();
        root.commit.notice_mut().push_str("hook rejected");
        root.handle_event(key(KeyCode::Char('o')), of(&Ready));
        root
    };
    assert_eq!(browsing().commit.input_mode(), BROWSE);
    assert_eq!(editing().commit.input_mode(), InputMode::EditorAllowTabs);
    assert_eq!(reading_result().commit.input_mode(), InputMode::Exclusive);

    let press = |open: &dyn Fn() -> Root, event| outcome(open, &Ready, false, event);
    let stay = (None, Section::Commit, false);
    assert_eq!(
        press(&browsing, key(KeyCode::Esc))?,
        (None, Section::Home, false)
    );
    assert_eq!(
        press(&browsing, key(KeyCode::Char('/')))?,
        (None, Section::Commit, true)
    );
    assert_eq!(
        press(&browsing, key(KeyCode::Char('q')))?,
        (Some(Action::Quit), Section::Commit, false)
    );

    for code in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Char('/')] {
        assert_eq!(press(&editing, key(code))?, stay, "{code:?}");
    }
    assert_eq!(
        press(&editing, key(KeyCode::Tab))?,
        (None, Section::Config, false)
    );
    assert_eq!(
        press(&editing, key(KeyCode::BackTab))?,
        (None, Section::Home, false)
    );
    assert_eq!(
        press(&editing, control_c())?,
        (Some(Action::Quit), Section::Commit, false)
    );
    let mut root = editing();
    root.handle_event(key(KeyCode::Char('q')), of(&Ready));
    assert!(root.commit.editing(), "q stayed in the editor");

    for too_small in [false, true] {
        for event in [
            key(KeyCode::Tab),
            key(KeyCode::Char('q')),
            key(KeyCode::Char('/')),
            control_c(),
            tab_click(Section::Help),
        ] {
            let shown = format!("{event:?} too small {too_small}");
            assert_eq!(
                outcome(&reading_result, &Ready, too_small, event)?,
                stay,
                "{shown}"
            );
        }
        let mut root = reading_result();
        let width = if too_small { MINIMUM_WIDTH - 1 } else { 100 };
        Terminal::new(TestBackend::new(width, 30))?.draw(|frame| root.render(frame))?;
        root.handle_event(key(KeyCode::Esc), of(&Ready));
        assert!(
            !root.commit.modal(),
            "esc closed the popup, too small {too_small}"
        );
    }
    Ok(())
}

/// A Library that holds the custom taxonomy `team`, which can be removed.
struct Team;

fn team_library() -> Result<LibraryDraft, Box<dyn std::error::Error>> {
    let feat = gitserious_core::CommitTypeDefinition::new(
        Some(gitserious_core::SchemaVersion::new(1)?),
        gitserious_core::CommitTypeId::new("feat")?,
        "A feat change.",
        Vec::new(),
    )?;
    let team = gitserious_core::Taxonomy::new(
        gitserious_core::TaxonomyId::new("team")?,
        Some(TaxonomyVersion::new(1)?),
        gitserious_core::Description::new("Team taxonomy")?,
        None,
        vec![feat],
    )?;
    let conventional = gitserious_core::TaxonomyId::new("conventional")?;
    Ok(LibraryDraft::from_configuration(GlobalConfiguration::new(
        1,
        conventional.clone(),
        vec![conventional],
        vec![team.into()],
    )?))
}

impl ConfigurationWorkspace for Team {
    fn load_library(&self) -> Result<LibraryDraft, String> {
        team_library().map_err(|error| error.to_string())
    }
    fn save_library(&self, library: &LibraryDraft) -> Result<LibraryDraft, String> {
        Services.save_library(library)
    }
    fn load_project(&self) -> Result<ProjectSnapshot, String> {
        Services.load_project()
    }
    fn library_taxonomies(&self) -> Result<Vec<gitserious_core::Taxonomy>, String> {
        Services.library_taxonomies()
    }
    fn library_path(&self) -> std::path::PathBuf {
        Services.library_path()
    }
}

impl ProjectWorkspace for Team {
    fn overview(&self) -> ProjectOverview {
        Services.overview()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Services.initialize(configuration)
    }
}

impl CommitWorkspace for Team {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        Services.repository_status()
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        Services.prepare_commit()
    }
    fn submit_commit(
        &self,
        authored: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        Services.submit_commit(authored)
    }
}

#[test]
fn config_browses_with_the_root_keys_takes_every_key_while_confirming_and_every_event_while_editing()
-> Result<(), Box<dyn std::error::Error>> {
    let home = || new_root(InitialPage::Config, of(&Team), Vec::new());
    let confirming = || {
        let mut root = home();
        let built_ins = gitserious_core::built_in_taxonomies().len();
        let keys = std::iter::once(KeyCode::Char('2'))
            .chain(std::iter::repeat_n(KeyCode::Down, built_ins))
            .chain([KeyCode::Char('d')]);
        for code in keys {
            root.handle_event(key(code), of(&Team));
        }
        root
    };
    let editing = || {
        let mut root = new_root(InitialPage::Config, of(&Services), Vec::new());
        for event in new_taxonomy_keys() {
            root.handle_event(event, of(&Services));
        }
        root
    };
    assert_eq!(
        home().config.input_mode(),
        InputMode::Browse {
            keeps_esc: false,
            keeps_slash: false
        }
    );
    assert_eq!(confirming().config.input_mode(), InputMode::Captured);
    assert_eq!(editing().config.input_mode(), InputMode::Exclusive);

    let press = |open: &dyn Fn() -> Root, event| outcome(open, &Team, false, event);
    let stay = (None, Section::Config, false);
    assert_eq!(
        press(&home, key(KeyCode::Tab))?,
        (None, Section::Help, false)
    );
    assert_eq!(
        press(&home, key(KeyCode::Esc))?,
        (None, Section::Home, false)
    );
    assert_eq!(
        press(&home, key(KeyCode::Char('q')))?,
        (Some(Action::Quit), Section::Config, false)
    );
    assert_eq!(
        press(&home, key(KeyCode::Char('/')))?,
        (None, Section::Config, true)
    );

    for code in [
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Char('q'),
        KeyCode::Char('/'),
    ] {
        assert_eq!(press(&confirming, key(code))?, stay, "{code:?}");
    }
    assert_eq!(
        press(&confirming, control_c())?,
        (Some(Action::Quit), Section::Config, false)
    );
    assert_eq!(
        press(&confirming, tab_click(Section::Help))?,
        (None, Section::Help, false)
    );
    assert_eq!(
        outcome(&confirming, &Team, true, key(KeyCode::Char('q')))?,
        (Some(Action::Quit), Section::Config, false)
    );

    for event in [
        key(KeyCode::Tab),
        key(KeyCode::Char('q')),
        key(KeyCode::Char('/')),
        control_c(),
        tab_click(Section::Help),
    ] {
        let shown = format!("{event:?}");
        assert_eq!(outcome(&editing, &Services, false, event)?, stay, "{shown}");
    }
    let mut root = editing();
    Terminal::new(TestBackend::new(MINIMUM_WIDTH - 1, 30))?.draw(|frame| root.render(frame))?;
    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Services)), None);
    assert!(root.config.modal(), "the hidden form took nothing");
    Ok(())
}

/// A root on Config with the removal of `team` waiting on its confirmation.
fn confirming_removal(mut root: Root, workspace: &Team) -> Root {
    root.execute(Action::Select(Section::Config), of(workspace));
    let built_ins = gitserious_core::built_in_taxonomies().len();
    let keys = std::iter::once(KeyCode::Char('2'))
        .chain(std::iter::repeat_n(KeyCode::Down, built_ins))
        .chain([KeyCode::Char('d')]);
    for code in keys {
        root.handle_event(key(code), of(workspace));
    }
    root
}

/// Where the popup frame landed on `terminal`, from its top-left to its bottom-right corner.
fn popup_frame(terminal: &Terminal<TestBackend>) -> Option<Rect> {
    let (x, y) = position(terminal, "╔")?;
    let (right, bottom) = position(terminal, "╝")?;
    Some(Rect::new(x, y, right + 1 - x, bottom + 1 - y))
}

/// Whether every tab label in the nav bar is dimmed.
fn nav_bar_dimmed(terminal: &Terminal<TestBackend>) -> bool {
    let buffer = terminal.backend().buffer();
    let row = rendered(terminal)
        .lines()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    ["Home", "Commit", "Config", "Help"].iter().all(|label| {
        row.find(label).is_some_and(|x| {
            buffer[(u16::try_from(x).unwrap_or(u16::MAX), 1)]
                .modifier
                .contains(Modifier::DIM)
        })
    })
}

#[test]
fn every_popup_takes_the_shared_frame_in_the_middle_and_dims_the_nav_bar()
-> Result<(), Box<dyn std::error::Error>> {
    let quit = || {
        let mut root = rejected_review_on(Section::Home);
        root.handle_event(key(KeyCode::Char('q')), of(&Services));
        assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
        root
    };
    let palette = || {
        let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
        root.handle_event(key(KeyCode::Char('/')), of(&Services));
        root
    };
    let result = || {
        let mut root = rejected_review_with(&Ready);
        run(&mut root, &Ready, "View last Git result");
        assert!(root.commit.modal());
        root
    };
    // The type picker and composer take keys against the rows the last frame laid out.
    let discard = || {
        let mut root = on_commit_page(&Ready);
        let _ = draw(&mut root);
        for event in [
            key(KeyCode::Enter),
            key(KeyCode::Enter),
            Event::Paste(": draft".into()),
            key(KeyCode::Esc),
        ] {
            root.handle_event(event, of(&Ready));
            let _ = draw(&mut root);
        }
        root
    };
    let removal = || confirming_removal(new_root(InitialPage::Home, of(&Team), Vec::new()), &Team);
    let popups: [(&str, &dyn Fn() -> Root, &str); 5] = [
        (
            "the quit prompt",
            &quit,
            "Discard unapplied changes and quit?",
        ),
        ("the palette", &palette, "Open Home"),
        ("Git's result", &result, "hook rejected"),
        (
            "the discard prompt",
            &discard,
            "Discard this draft and choose another type?",
        ),
        ("the remove prompt", &removal, "Delete taxonomy \"team\""),
    ];
    for (name, open, shows) in popups {
        let mut root = open();
        let terminal = draw(&mut root)?;
        let text = rendered(&terminal);
        assert!(text.contains(shows), "{name}\n{text}");
        let frame = popup_frame(&terminal).ok_or(name)?;
        let (left, right) = (frame.x, 100 - frame.right());
        let (above, below) = (frame.y, 30 - frame.bottom());
        assert!(
            left.abs_diff(right) <= 1,
            "{name} sits off center: {frame:?}"
        );
        assert!(
            above.abs_diff(below) <= 1,
            "{name} sits off center: {frame:?}"
        );
        let corner = &terminal.backend().buffer()[(frame.x, frame.y)];
        assert_eq!(corner.fg, theme().pending, "{name}");
        assert!(nav_bar_dimmed(&terminal), "{name}\n{text}");
    }
    let mut root = new_root(InitialPage::Home, of(&Services), Vec::new());
    let terminal = draw(&mut root)?;
    assert_eq!(popup_frame(&terminal), None);
    assert!(!nav_bar_dimmed(&terminal));
    Ok(())
}

#[test]
fn the_quit_prompt_stacks_over_a_page_modal_and_hands_it_back()
-> Result<(), Box<dyn std::error::Error>> {
    let mut root = confirming_removal(rejected_review_with(&Team), &Team);
    let removal = "Delete taxonomy \"team\" from the Library?";
    assert!(rendered(&draw(&mut root)?).contains(removal));

    assert_eq!(root.handle_event(key(KeyCode::Char('/')), of(&Team)), None);
    assert_eq!(root.handle_event(key(KeyCode::Char('q')), of(&Team)), None);
    assert!(root.overlay.is_none(), "the page modal keeps / and q");

    assert_eq!(
        root.handle_event(
            modified(KeyCode::Char('c'), KeyModifiers::CONTROL),
            of(&Team)
        ),
        None
    );
    assert!(matches!(root.overlay, Some(Overlay::QuitConfirm)));
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    assert!(
        text.contains("Discard unapplied changes and quit?"),
        "{text}"
    );
    assert!(
        !text.contains(removal),
        "the quit prompt covers the remove prompt\n{text}"
    );
    assert!(footer(&terminal).contains("y discard and quit"));

    assert_eq!(root.handle_event(key(KeyCode::Esc), of(&Team)), None);
    assert!(root.overlay.is_none());
    let terminal = draw(&mut root)?;
    let text = rendered(&terminal);
    assert!(text.contains(removal), "the remove prompt is back\n{text}");
    assert!(footer(&terminal).contains("y remove"));
    assert_eq!(root.section, Section::Config);
    Ok(())
}
