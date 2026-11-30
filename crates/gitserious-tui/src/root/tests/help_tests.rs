use super::*;

#[test]
fn question_mark_does_not_open_help_but_the_help_tab_still_works() {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    root.handle_event(key(KeyCode::Char('?')), of(&services), &[]);
    assert_eq!(root.section, Section::Home);
    assert!(root.overlay.is_none());
    root.handle_event(key(KeyCode::BackTab), of(&services), &[]);
    assert_eq!(root.section, Section::Help);
}

/// An overview with a summary, a usage line, and one command.
fn overview(detail: &str) -> HelpPage {
    HelpPage {
        topic: None,
        sections: vec![
            HelpSection {
                heading: "NAME".into(),
                body: HelpBody::Paragraphs(vec![
                    "gitserious - Structured commits that keep what the diff leaves out".into(),
                ]),
            },
            HelpSection {
                heading: "USAGE".into(),
                body: HelpBody::Lines(vec!["gitserious [COMMAND]".into()]),
            },
            HelpSection {
                heading: "COMMANDS".into(),
                body: HelpBody::Entries(vec![HelpEntry {
                    term: "commit".into(),
                    detail: detail.into(),
                }]),
            },
        ],
    }
}

#[test]
fn the_overview_opens_on_its_help_and_bolds_only_headings_and_names()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = vec![overview("Author a commit")];
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH + 20, 18))?;
    terminal.draw(|frame| root.render(frame, &help))?;

    let text = rendered(&terminal);
    assert!(!text.contains("┌ Help"), "{text}");
    assert!(!text.contains("gitserious help:"), "{text}");
    let (x, y) = position(&terminal, "gitserious help").ok_or("missing top line")?;
    assert_eq!(y, 2, "one blank row under the header");
    let buffer = terminal.backend().buffer();
    assert_eq!(
        buffer[(x - 2, y)].symbol(),
        "│",
        "one column right of the rule"
    );
    assert_eq!(buffer[(x - 1, y)].symbol(), " ");
    assert_eq!(buffer[(x, y)].fg, theme().dim);
    assert_eq!(position(&terminal, "NAME"), Some((x, y + 2)));
    assert_eq!(
        position(&terminal, "gitserious - Structured"),
        Some((x + 4, y + 3))
    );
    for needle in ["NAME", "USAGE", "COMMANDS", "commit "] {
        let (x, y) = position(&terminal, needle).ok_or(needle)?;
        assert!(buffer[(x, y)].modifier.contains(Modifier::BOLD), "{needle}");
        assert_eq!(buffer[(x, y)].fg, theme().text, "{needle}");
    }
    for (needle, color) in [
        ("gitserious - Structured", theme().text),
        ("gitserious [COMMAND]", theme().text),
        ("Author", theme().dim),
    ] {
        let (x, y) = position(&terminal, needle).ok_or(needle)?;
        assert!(
            !buffer[(x, y)].modifier.contains(Modifier::BOLD),
            "{needle}"
        );
        assert_eq!(buffer[(x, y)].fg, color, "{needle}");
    }
    Ok(())
}

#[test]
fn command_pages_open_with_their_help_command_and_no_prompt()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(1);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    for (digit, command) in [
        ('1', None),
        ('2', Some("init")),
        ('3', Some("config")),
        ('4', Some("commit")),
    ] {
        root.handle_event(key(KeyCode::Char(digit)), of(&services), &help);
        terminal.draw(|frame| root.render(frame, &help))?;
        let text = rendered(&terminal);
        assert!(!text.contains("$ "), "{text}");
        let header = command.map_or_else(
            || "gitserious help".to_owned(),
            |command| format!("gitserious help: {command}"),
        );
        assert_eq!(top(&terminal).as_deref(), Some(header.as_str()), "{text}");
        let (x, y) = position(&terminal, &header).ok_or("missing header")?;
        assert_eq!(position(&terminal, "LINES"), Some((x, y + 2)), "{text}");
        assert_eq!(
            position(&terminal, "line 1"),
            Some((x + 4, y + 3)),
            "{text}"
        );
        let buffer = terminal.backend().buffer();
        let columns = match command {
            Some(_) => vec![(x, theme().dim), (x + 17, theme().text)],
            None => vec![(x, theme().dim), (x + 14, theme().dim)],
        };
        for (column, color) in columns {
            assert_eq!(buffer[(column, y)].fg, color, "{header} at {column}");
            assert!(!buffer[(column, y)].modifier.contains(Modifier::BOLD));
        }
    }
    Ok(())
}

#[test]
fn help_keeps_a_wrapped_description_under_its_column() -> Result<(), Box<dyn std::error::Error>> {
    const DESCRIPTION: &str = "Author and create a durable commit from the staged index";
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = vec![overview(DESCRIPTION)];
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(66, 18))?;
    terminal.draw(|frame| root.render(frame, &help))?;

    let text = rendered(&terminal);
    let (left, _) = position(&terminal, "COMMANDS").ok_or("missing heading")?;
    let rows: Vec<String> = text
        .lines()
        .map(|row| row.chars().skip(usize::from(left)).collect())
        .collect();
    let (column, y) = position(&terminal, "Author").ok_or("missing description")?;
    let continuation = &rows[usize::from(y) + 1];
    assert_eq!(
        continuation.len() - continuation.trim_start().len(),
        usize::from(column - left),
        "{text}"
    );
    assert_eq!(
        format!(
            "{} {}",
            rows[usize::from(y)].trim_end(),
            continuation.trim()
        ),
        format!("    commit    {DESCRIPTION}"),
        "{text}"
    );
    Ok(())
}

#[test]
fn pages_wrap_to_eighty_columns_on_a_wider_terminal() -> Result<(), Box<dyn std::error::Error>> {
    const PROSE: &str = "Structured commits keep what the diff leaves out: the intent behind a \
        change, the decision it settled, and the constraints a later reader must not break.";
    let services = Services;
    let help = vec![HelpPage {
        topic: None,
        sections: vec![HelpSection {
            heading: "DESCRIPTION".into(),
            body: HelpBody::Paragraphs(vec![PROSE.into()]),
        }],
    }];
    for (width, widest) in [(MINIMUM_WIDTH, 50), (160, 80)] {
        let mut root = Root::new(InitialPage::Home, of(&services), &[]);
        root.handle_event(key(KeyCode::BackTab), of(&services), &help);
        let mut terminal = Terminal::new(TestBackend::new(width, 18))?;
        terminal.draw(|frame| root.render(frame, &help))?;

        let text = rendered(&terminal);
        let (left, _) = position(&terminal, "DESCRIPTION").ok_or("missing heading")?;
        let (_, top) = position(&terminal, "Structured").ok_or("missing prose")?;
        let rows: Vec<String> = text
            .lines()
            .skip(usize::from(top))
            .map(|row| row.chars().skip(usize::from(left)).collect::<String>())
            .map(|row| row.trim_end().to_owned())
            .take_while(|row| !row.is_empty())
            .collect();
        let prose: Vec<&str> = rows.iter().map(|row| row.trim_start()).collect();
        assert_eq!(prose.join(" "), PROSE, "{text}");
        assert!(rows.iter().all(|row| row.len() <= widest), "{text}");
        assert!(
            rows.iter().any(|row| row.len() > widest - 10),
            "uses the room: {text}"
        );
    }
    Ok(())
}

#[test]
fn help_lists_its_pages_beside_a_rule_and_highlights_the_chosen_one()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(1);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame, &help))?;

    let text = rendered(&terminal);
    for (index, label) in ["1  Overview", "2  Init", "3  Config", "4  Commit"]
        .into_iter()
        .enumerate()
    {
        let y = 2 + u16::try_from(index)?;
        assert_eq!(position(&terminal, label), Some((1, y)), "{text}");
    }
    // The widest label and one column on each side.
    let rule = 1 + 11 + 1;
    let fifth: String = text
        .lines()
        .nth(6)
        .unwrap_or_default()
        .chars()
        .take(rule)
        .collect();
    assert_eq!(fifth.trim(), "", "no fifth page: {text}");
    let rule = u16::try_from(rule)?;
    let buffer = terminal.backend().buffer();
    for y in 1..MINIMUM_HEIGHT - FOOTER_HEIGHT {
        assert_eq!(buffer[(rule, y)].symbol(), "│", "row {y}");
        assert_eq!(buffer[(rule, y)].fg, theme().dim, "row {y}");
    }
    assert_eq!(position(&terminal, "gitserious help"), Some((rule + 2, 2)));

    for x in 0..rule {
        let cell = &buffer[(x, 2)];
        assert_eq!((cell.fg, cell.bg), (theme().ground, theme().text), "{x}");
        assert!(cell.modifier.contains(Modifier::BOLD), "{x}");
    }
    let (x, y) = position(&terminal, "2  Init").ok_or("missing Init")?;
    assert_eq!(
        (buffer[(x, y)].fg, buffer[(x, y)].bg),
        (theme().dim, theme().ground)
    );
    assert!(
        footer(&terminal).starts_with(" → read  ↑↓ pages  1-4 jump "),
        "{}",
        footer(&terminal)
    );
    Ok(())
}

#[test]
fn pages_focus_arrows_digits_and_clicks_choose_the_page_without_scrolling()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(page_scroll(&terminal), Some(0));

    for code in [KeyCode::Right, KeyCode::Down, KeyCode::Down, KeyCode::Left] {
        root.handle_event(key(code), of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;
    let scrolled = rendered(&terminal);
    assert_eq!(page_scroll(&terminal), Some(2), "reading scrolled the page");
    root.handle_event(key(KeyCode::Up), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(
        rendered(&terminal),
        scrolled,
        "up on the first page scrolls nothing"
    );

    root.handle_event(key(KeyCode::Down), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(top(&terminal).as_deref(), Some("gitserious help: init"));
    root.handle_event(key(KeyCode::Up), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(
        page_scroll(&terminal),
        Some(0),
        "a new page starts at its top"
    );

    root.handle_event(key(KeyCode::Char('3')), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(top(&terminal).as_deref(), Some("gitserious help: config"));
    root.handle_event(key(KeyCode::Char('5')), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(top(&terminal).as_deref(), Some("gitserious help: config"));

    root.handle_event(key(KeyCode::Right), of(&services), &help);
    let (x, y) = position(&terminal, "4  Commit").ok_or("missing Commit")?;
    root.handle_event(click(Rect::new(x, y, 1, 1)), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(top(&terminal).as_deref(), Some("gitserious help: commit"));
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);
    root.handle_event(key(KeyCode::Down), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(
        top(&terminal).as_deref(),
        Some("gitserious help: commit"),
        "the last page stays chosen"
    );
    Ok(())
}

#[test]
fn reading_focus_scrolls_by_line_and_by_screen() -> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let mut press = |code| -> Result<Option<usize>, Box<dyn std::error::Error>> {
        root.handle_event(key(code), of(&services), &help);
        terminal.draw(|frame| root.render(frame, &help))?;
        Ok(page_scroll(&terminal))
    };

    assert_eq!(press(KeyCode::Right)?, Some(0), "reading starts at the top");
    assert_eq!(press(KeyCode::Down)?, Some(1));
    // 30 rows less the header, the row under it, and the footer.
    assert_eq!(press(KeyCode::PageDown)?, Some(1 + 27));
    assert_eq!(press(KeyCode::PageUp)?, Some(1));
    assert_eq!(press(KeyCode::Up)?, Some(0));
    assert_eq!(press(KeyCode::Up)?, Some(0), "the top stops scrolling");

    let buffer = terminal.backend().buffer();
    let (x, y) = position(&terminal, "1  Overview").ok_or("missing Overview")?;
    assert_eq!(
        (buffer[(x, y)].fg, buffer[(x, y)].bg),
        (theme().text, theme().ground)
    );
    assert!(
        buffer[(x, y)]
            .modifier
            .contains(Modifier::BOLD | Modifier::UNDERLINED)
    );
    assert_eq!(buffer[(x - 1, y)].bg, theme().ground, "no highlight bar");
    let (x, y) = position(&terminal, "2  Init").ok_or("missing Init")?;
    assert_eq!(buffer[(x, y)].fg, theme().dim);
    assert!(
        footer(&terminal).starts_with(" ↑↓ scroll  pgup/pgdn screen  ← pages "),
        "{}",
        footer(&terminal)
    );

    root.handle_event(key(KeyCode::Left), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    root.handle_event(key(KeyCode::Enter), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(footer(&terminal).contains("↑↓ scroll"), "enter reads too");
    Ok(())
}

#[test]
fn help_reads_to_its_last_line_and_keeps_the_way_back_at_the_minimum_size()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(40);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(!rendered(&terminal).contains("line 40"));
    let (left, _) = position(&terminal, "line 1").ok_or("missing first line")?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));

    root.handle_event(key(KeyCode::Right), of(&services), &help);
    for _ in 0..2 {
        root.handle_event(key(KeyCode::PageDown), of(&services), &help);
        terminal.draw(|frame| root.render(frame, &help))?;
    }
    let last = MINIMUM_HEIGHT - FOOTER_HEIGHT - 1;
    assert_eq!(position(&terminal, "line 40"), Some((left, last)));
    let hints = footer(&terminal);
    assert!(hints.contains("↑↓ scroll  ← pages"), "{hints}");
    assert!(hints.contains("tab nav bar  / commands  q quit"), "{hints}");

    root.handle_event(key(KeyCode::Up), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(position(&terminal, "line 39"), Some((left, last)));
    Ok(())
}

#[test]
fn a_help_entry_opens_help_in_the_sidebar_on_its_command_page()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let help = pages(1);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    for (command, label, top_line) in [
        (Some("config"), "3  Config", "gitserious help: config"),
        (None, "1  Overview", "gitserious help"),
        (Some("help"), "1  Overview", "gitserious help"),
    ] {
        let entry = InitialPage::Help {
            command: command.map(str::to_owned),
        };
        let mut root = Root::new(entry, of(&services), &help);
        terminal.draw(|frame| root.render(frame, &help))?;

        assert_eq!(root.section, Section::Help, "{command:?}");
        assert_eq!(top(&terminal).as_deref(), Some(top_line), "{command:?}");
        let (x, y) = position(&terminal, label).ok_or(label)?;
        assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);
        assert!(
            footer(&terminal).starts_with(" → read  ↑↓ pages  1-4 jump "),
            "{}",
            footer(&terminal)
        );
        root.handle_event(key(KeyCode::Esc), of(&services), &help);
        assert_eq!(root.section, Section::Home, "esc goes Home");
        assert_eq!(
            root.handle_event(key(KeyCode::Char('q')), of(&services), &help),
            Some(Action::Quit)
        );
    }
    Ok(())
}

#[test]
fn returning_to_help_starts_in_the_sidebar_on_the_page_left_last()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(1);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    root.handle_event(key(KeyCode::Char('3')), of(&services), &help);
    root.handle_event(key(KeyCode::Right), of(&services), &help);
    root.handle_event(key(KeyCode::Esc), of(&services), &help);
    assert_eq!(
        root.section,
        Section::Home,
        "esc still goes Home while reading"
    );

    let palette = [KeyCode::Char('/')]
        .into_iter()
        .map(key)
        .chain([Event::Paste("open help".into()), key(KeyCode::Enter)]);
    for event in palette {
        root.handle_event(event, of(&services), &help);
    }
    assert_eq!(root.section, Section::Help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(top(&terminal).as_deref(), Some("gitserious help: config"));
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    let (x, y) = position(&terminal, "3  Config").ok_or("missing Config")?;
    assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);

    root.handle_event(key(KeyCode::Right), of(&services), &help);
    root.handle_event(key(KeyCode::Tab), of(&services), &help);
    assert_eq!(
        root.section,
        Section::Home,
        "tab still leaves while reading"
    );
    root.handle_event(click(root.tabs.area(Section::Help)), of(&services), &help);
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    root.handle_event(key(KeyCode::Right), of(&services), &help);
    assert_eq!(
        root.handle_event(key(KeyCode::Char('q')), of(&services), &help),
        Some(Action::Quit)
    );
    Ok(())
}

fn mouse(kind: MouseEventKind, (column, row): (u16, u16)) -> Event {
    Event::Mouse(event::MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// The reversed text on each row that has some.
fn highlighted(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| &buffer[(x, y)])
                .filter(|cell| cell.modifier.contains(Modifier::REVERSED))
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        })
        .filter(|row| !row.is_empty())
        .collect()
}

#[test]
fn dragging_across_the_page_selects_its_text_but_not_the_rail()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;

    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 2, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (0, y + 1)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 3, y + 2)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 3, y + 2)),
    ] {
        root.handle_event(event, of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;

    assert_eq!(highlighted(&terminal), ["ne 1", "    line 2", "    line"]);
    assert!(
        footer(&terminal).starts_with(" ↑↓ scroll "),
        "pressing the page reads it: {}",
        footer(&terminal)
    );
    Ok(())
}

#[test]
fn a_press_without_a_drag_selects_nothing_and_clears_the_selection()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        of(&services),
        &help,
    );
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(highlighted(&terminal).is_empty(), "a press alone");
    root.handle_event(
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        of(&services),
        &help,
    );
    terminal.draw(|frame| root.render(frame, &help))?;
    assert_eq!(highlighted(&terminal), ["line 1"]);

    for event in [
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 1, y + 3)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 1, y + 3)),
    ] {
        root.handle_event(event, of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(highlighted(&terminal).is_empty(), "a press on the page");

    let rail = position(&terminal, "1  Overview").ok_or("missing rail")?;
    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Down(MouseButton::Left), rail),
        mouse(MouseEventKind::Up(MouseButton::Left), rail),
    ] {
        root.handle_event(event, of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(
        highlighted(&terminal).is_empty(),
        "a press on the open page's row"
    );
    Ok(())
}

#[test]
fn dragging_past_the_bottom_scrolls_and_keeps_selecting() -> Result<(), Box<dyn std::error::Error>>
{
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;

    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        of(&services),
        &help,
    );
    for _ in 0..3 {
        root.handle_event(
            mouse(
                MouseEventKind::Drag(MouseButton::Left),
                (x + 6, MINIMUM_HEIGHT - 1),
            ),
            of(&services),
            &help,
        );
        terminal.draw(|frame| root.render(frame, &help))?;
    }

    assert_eq!(page_scroll(&terminal), Some(3), "scrolled 3 lines");
    let rows = highlighted(&terminal);
    assert_eq!(rows.first().map(String::as_str), Some("line 1"));
    assert!(
        rows.iter().all(|row| row.trim_start().starts_with("line ")),
        "{rows:?}"
    );
    let last = rows.last().ok_or("nothing selected")?;
    assert!(
        rendered(&terminal)
            .lines()
            .nth(usize::from(MINIMUM_HEIGHT - FOOTER_HEIGHT - 1))
            .is_some_and(|row| row.contains(last.as_str())),
        "the selection reaches the last row of text: {rows:?}"
    );
    Ok(())
}

#[test]
fn choosing_another_page_clears_the_selection() -> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        key(KeyCode::Left),
        key(KeyCode::Down),
        key(KeyCode::Up),
    ] {
        root.handle_event(event, of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;

    assert_eq!(page_scroll(&terminal), Some(0));
    assert!(highlighted(&terminal).is_empty());
    Ok(())
}

#[test]
fn ctrl_c_copies_the_selected_text_and_quits_without_a_selection()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = Root::new(InitialPage::Home, of(&services), &[]);
    let help = pages(100);
    root.handle_event(key(KeyCode::BackTab), of(&services), &help);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame, &help))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    let control_c = || Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 2, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 3, y + 2)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 3, y + 2)),
    ] {
        root.handle_event(event, of(&services), &help);
    }
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(
        footer(&terminal).contains(" ctrl+c copy "),
        "{}",
        footer(&terminal)
    );

    let copied = Some(SessionRequest::Copy("ne 1\n    line 2\n    line".into()));
    assert_eq!(
        root.session_event(control_c(), of(&services), &help),
        copied
    );
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(
        footer(&terminal).contains(" ctrl+c copied "),
        "{}",
        footer(&terminal)
    );
    assert_eq!(highlighted(&terminal), ["ne 1", "    line 2", "    line"]);
    assert_eq!(
        root.session_event(control_c(), of(&services), &help),
        copied,
        "the selection stays to copy again"
    );

    let rail = position(&terminal, "1  Overview").ok_or("missing rail")?;
    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), rail),
        of(&services),
        &help,
    );
    terminal.draw(|frame| root.render(frame, &help))?;
    assert!(
        !footer(&terminal).contains("ctrl+c"),
        "{}",
        footer(&terminal)
    );
    assert_eq!(
        root.session_event(control_c(), of(&services), &help),
        Some(SessionRequest::Quit)
    );
    Ok(())
}
