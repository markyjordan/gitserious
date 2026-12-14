use super::*;

#[test]
fn question_mark_does_not_open_help_but_the_help_tab_still_works() {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), Vec::new());
    root.handle_event(key(KeyCode::Char('?')), of(&services));
    assert_eq!(root.section, Section::Home);
    assert!(root.overlay.is_none());
    root.handle_event(key(KeyCode::BackTab), of(&services));
    assert_eq!(root.section, Section::Help);
}

/// An overview with a summary, a usage line, and one command.
fn overview(detail: &str) -> man::ManPage {
    man::ManPage {
        topic: None,
        frame: frame(None),
        sections: vec![
            man::Section {
                heading: "NAME".into(),
                body: man::Body::Paragraphs(vec![
                    "gitserious - Structured commits that keep what the diff leaves out".into(),
                ]),
            },
            man::Section {
                heading: "SYNOPSIS".into(),
                body: man::Body::Lines(vec!["gitserious [COMMAND]".into()]),
            },
            man::Section {
                heading: "COMMANDS".into(),
                body: man::Body::Tagged(vec![man::Entry {
                    term: "gitserious-commit(1)".into(),
                    detail: detail.into(),
                }]),
            },
        ],
    }
}

#[test]
fn the_overview_opens_at_its_header_and_bolds_only_headings_and_names()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(
        InitialPage::Home,
        of(&services),
        vec![overview("Author a commit")],
    );
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH + 20, 24))?;
    terminal.draw(|frame| root.render(frame))?;

    let text = rendered(&terminal);
    assert!(!text.contains("┌ Help"), "{text}");
    assert!(!text.contains("gitserious help"), "{text}");
    let (x, y) = position(&terminal, "GITSERIOUS(1)").ok_or("missing header")?;
    assert_eq!(y, 4, "the page starts one row below the top of the body");
    let buffer = terminal.backend().buffer();
    assert_eq!(
        buffer[(x - 3, y)].symbol(),
        "│",
        "two columns right of the rule"
    );
    assert_eq!(buffer[(x - 2, y)].symbol(), " ");
    assert_eq!(buffer[(x - 1, y)].symbol(), " ");
    assert_eq!(position(&terminal, "NAME"), Some((x, y + 2)));
    assert_eq!(
        position(&terminal, "gitserious - Structured"),
        Some((x + 4, y + 3))
    );
    for needle in ["NAME", "SYNOPSIS", "COMMANDS", "gitserious-commit(1)"] {
        let (x, y) = position(&terminal, needle).ok_or(needle)?;
        assert!(buffer[(x, y)].modifier.contains(Modifier::BOLD), "{needle}");
        assert_eq!(buffer[(x, y)].fg, theme().text, "{needle}");
    }
    for (needle, color) in [
        ("gitserious - Structured", theme().text),
        ("gitserious [COMMAND]", theme().text),
        ("Author", theme().text),
        ("GITSERIOUS(1)", theme().text),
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
fn help_pages_open_at_their_header_with_no_prompt() -> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(1));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    for (digit, command) in [
        ('1', None),
        ('2', Some("init")),
        ('3', Some("config")),
        ('4', Some("commit")),
    ] {
        root.handle_event(key(KeyCode::Char(digit)), of(&services));
        terminal.draw(|frame| root.render(frame))?;
        let text = rendered(&terminal);
        assert!(!text.contains("$ "), "{text}");
        let header = title(command);
        assert!(!text.contains("gitserious help"), "{text}");
        assert_eq!(top(&terminal).as_deref(), Some(header.as_str()), "{text}");
        let (x, y) = position(&terminal, &header).ok_or("missing header")?;
        assert_eq!(position(&terminal, "LINES"), Some((x, y + 2)), "{text}");
        assert_eq!(
            position(&terminal, "line 1"),
            Some((x + 4, y + 3)),
            "{text}"
        );
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(x, y)].fg, theme().text, "{header}");
        assert!(
            !buffer[(x, y)].modifier.contains(Modifier::BOLD),
            "{header}"
        );
    }
    Ok(())
}

#[test]
fn help_keeps_a_wrapped_description_indented_under_its_term()
-> Result<(), Box<dyn std::error::Error>> {
    const DESCRIPTION: &str = "Author and create a durable commit from the staged index.";
    let services = Services;
    let mut root = new_root(
        InitialPage::Home,
        of(&services),
        vec![overview(DESCRIPTION)],
    );
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;

    let text = rendered(&terminal);
    let (left, _) = position(&terminal, "COMMANDS").ok_or("missing heading")?;
    let (term, y) = position(&terminal, "gitserious-commit(1)").ok_or("missing term")?;
    assert_eq!(term, left + 4, "{text}");
    let details: Vec<String> = text
        .lines()
        .skip(usize::from(y) + 1)
        .map(|row| row.chars().skip(usize::from(left)).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .take_while(|row| !row.is_empty())
        .collect();
    assert!(details.len() > 1, "the description wraps: {text}");
    assert!(
        details
            .iter()
            .all(|row| row.starts_with("        ") && !row.starts_with("         ")),
        "{text}"
    );
    let words: Vec<&str> = details.iter().map(|row| row.trim()).collect();
    assert_eq!(words.join(" "), DESCRIPTION, "{text}");
    Ok(())
}

#[test]
fn pages_wrap_text_to_the_pager_width() -> Result<(), Box<dyn std::error::Error>> {
    const PROSE: &str = "Structured commits keep what the diff leaves out: the intent behind a \
        change, the decision it settled, and the constraints a later reader must not break.";
    let services = Services;
    let help = vec![man::ManPage {
        topic: None,
        frame: frame(None),
        sections: vec![man::Section {
            heading: "DESCRIPTION".into(),
            body: man::Body::Paragraphs(vec![PROSE.into()]),
        }],
    }];
    // The pager fills its padded inner width at every terminal size.
    for (width, widest) in [(MINIMUM_WIDTH, 59), (160, 139)] {
        let mut root = new_root(InitialPage::Home, of(&services), help.clone());
        root.handle_event(key(KeyCode::BackTab), of(&services));
        let mut terminal = Terminal::new(TestBackend::new(width, MINIMUM_HEIGHT))?;
        terminal.draw(|frame| root.render(frame))?;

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
    let mut root = new_root(InitialPage::Home, of(&services), pages(1));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;

    let text = rendered(&terminal);
    for (index, label) in ["1 Overview", "2 Init", "3 Config", "4 Commit"]
        .into_iter()
        .enumerate()
    {
        let y = 4 + u16::try_from(index)?;
        assert_eq!(position(&terminal, label), Some((3, y)), "{text}");
    }
    // The margin, then the widest label and two columns on each side.
    let rule = 1 + 2 + 10 + 2;
    let fifth: String = text
        .lines()
        .nth(8)
        .unwrap_or_default()
        .chars()
        .take(rule)
        .collect();
    assert_eq!(fifth.trim(), "", "no fifth page: {text}");
    let rule = u16::try_from(rule)?;
    let buffer = terminal.backend().buffer();
    for y in 3..=last_body_row(MINIMUM_HEIGHT) {
        assert_eq!(buffer[(rule, y)].symbol(), "│", "row {y}");
        assert_eq!(buffer[(rule, y)].fg, theme().rule, "row {y}");
    }
    assert_eq!(position(&terminal, "GITSERIOUS(1)"), Some((rule + 3, 4)));

    for x in 1..rule {
        let top = &buffer[(x, 3)];
        assert_eq!(top.symbol(), " ", "sidebar top padding at {x}");
        assert_eq!(top.bg, theme().band, "sidebar top padding at {x}");
        let cell = &buffer[(x, 4)];
        assert_eq!((cell.fg, cell.bg), (theme().ground, theme().text), "{x}");
        assert!(cell.modifier.contains(Modifier::BOLD), "{x}");
    }
    for x in (rule + 1)..(MINIMUM_WIDTH - 1) {
        assert_eq!(buffer[(x, 3)].symbol(), " ", "pager top padding at {x}");
    }
    let (x, y) = position(&terminal, "2 Init").ok_or("missing Init")?;
    assert_eq!(
        (buffer[(x, y)].fg, buffer[(x, y)].bg),
        (theme().dim, theme().band)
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
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(page_scroll(&terminal), Some(0));

    for code in [KeyCode::Right, KeyCode::Down, KeyCode::Down, KeyCode::Left] {
        root.handle_event(key(code), of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;
    let scrolled = rendered(&terminal);
    assert_eq!(page_scroll(&terminal), Some(2), "reading scrolled the page");
    root.handle_event(key(KeyCode::Up), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        rendered(&terminal),
        scrolled,
        "up on the first page scrolls nothing"
    );

    root.handle_event(key(KeyCode::Down), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-INIT(1)"));
    root.handle_event(key(KeyCode::Up), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        page_scroll(&terminal),
        Some(0),
        "a new page starts at its top"
    );

    root.handle_event(key(KeyCode::Char('3')), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-CONFIG(1)"));
    root.handle_event(key(KeyCode::Char('5')), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-CONFIG(1)"));

    root.handle_event(key(KeyCode::Right), of(&services));
    let (x, y) = position(&terminal, "4 Commit").ok_or("missing Commit")?;
    root.handle_event(click(Rect::new(x, y, 1, 1)), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-COMMIT(1)"));
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);
    root.handle_event(key(KeyCode::Down), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        top(&terminal).as_deref(),
        Some("GITSERIOUS-COMMIT(1)"),
        "the last page stays chosen"
    );
    Ok(())
}

#[test]
fn reading_focus_scrolls_by_line_by_screen_and_to_either_end()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let mut press = |code| -> Result<Option<usize>, Box<dyn std::error::Error>> {
        root.handle_event(key(code), of(&services));
        terminal.draw(|frame| root.render(frame))?;
        Ok(page_scroll(&terminal))
    };

    assert_eq!(press(KeyCode::Right)?, Some(0), "reading starts at the top");
    assert_eq!(press(KeyCode::Down)?, Some(1));
    // The body's 24 rows at 30, minus 1 row top and bottom padding and 1 prompt row.
    assert_eq!(press(KeyCode::PageDown)?, Some(1 + 21));
    assert_eq!(press(KeyCode::PageUp)?, Some(1));
    assert_eq!(press(KeyCode::Up)?, Some(0));
    assert_eq!(press(KeyCode::Up)?, Some(0), "the top stops scrolling");
    assert_eq!(press(KeyCode::Char('j'))?, Some(1));
    assert_eq!(press(KeyCode::Enter)?, Some(2));
    assert_eq!(press(KeyCode::Char('k'))?, Some(1));
    assert_eq!(press(KeyCode::Char('k'))?, Some(0));
    assert_eq!(press(KeyCode::Char(' '))?, Some(21));
    assert_eq!(press(KeyCode::Char('b'))?, Some(0));
    // 105 page lines, from the header to the footer, less the 21 on screen.
    assert_eq!(press(KeyCode::Char('G'))?, Some(84));
    assert_eq!(
        press(KeyCode::Char('j'))?,
        Some(84),
        "the last line stops scrolling"
    );
    assert_eq!(
        press(KeyCode::Enter)?,
        Some(84),
        "enter stops at the last line too"
    );
    assert_eq!(press(KeyCode::Char('g'))?, Some(0));
    assert_eq!(press(KeyCode::End)?, Some(84));
    assert_eq!(press(KeyCode::Home)?, Some(0));

    let buffer = terminal.backend().buffer();
    let (x, y) = position(&terminal, "1 Overview").ok_or("missing Overview")?;
    assert_eq!(
        (buffer[(x, y)].fg, buffer[(x, y)].bg),
        (theme().text, theme().band)
    );
    assert!(
        buffer[(x, y)]
            .modifier
            .contains(Modifier::BOLD | Modifier::UNDERLINED)
    );
    assert_eq!(buffer[(x - 1, y)].bg, theme().band, "no highlight bar");
    let (x, y) = position(&terminal, "2 Init").ok_or("missing Init")?;
    assert_eq!(buffer[(x, y)].fg, theme().dim);
    assert!(
        footer(&terminal)
            .starts_with(" ← pages  ↑↓/jk scroll  b/space screen  g/G top/end  / search "),
        "{}",
        footer(&terminal)
    );

    root.handle_event(key(KeyCode::Left), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    root.handle_event(key(KeyCode::Enter), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert!(
        footer(&terminal).contains("↑↓/jk scroll"),
        "enter reads too"
    );
    Ok(())
}

#[test]
fn help_reads_to_its_last_line_and_keeps_the_way_back_at_the_minimum_size()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(40));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    assert!(!rendered(&terminal).contains("line 40"));
    let (left, _) = position(&terminal, "line 1").ok_or("missing first line")?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));

    root.handle_event(key(KeyCode::Right), of(&services));
    for _ in 0..4 {
        root.handle_event(key(KeyCode::PageDown), of(&services));
        terminal.draw(|frame| root.render(frame))?;
    }
    let last = last_body_row(MINIMUM_HEIGHT) - 2;
    assert_eq!(position(&terminal, "line 40"), Some((left, last - 2)));
    assert_eq!(
        position(&terminal, "2026-12-03").map(|(_, y)| y),
        Some(last),
        "the page's footer is its last line"
    );
    let hints = footer(&terminal);
    assert!(
        hints.contains("← pages  ↑↓/jk scroll  b/space screen"),
        "{hints}"
    );
    assert!(
        hints.ends_with("tab nav bar  q quit "),
        "/ searches: {hints}"
    );

    root.handle_event(key(KeyCode::Up), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(position(&terminal, "line 39"), Some((left, last - 2)));
    Ok(())
}

#[test]
fn a_help_entry_opens_help_in_the_sidebar_on_its_command_page()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let help = pages(1);
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    for (command, label, top_line) in [
        (Some("config"), "3 Config", "GITSERIOUS-CONFIG(1)"),
        (None, "1 Overview", "GITSERIOUS(1)"),
        (Some("help"), "1 Overview", "GITSERIOUS(1)"),
    ] {
        let entry = InitialPage::Help {
            command: command.map(str::to_owned),
        };
        let mut root = new_root(entry, of(&services), help.clone());
        terminal.draw(|frame| root.render(frame))?;

        assert_eq!(root.section, Section::Help, "{command:?}");
        assert_eq!(top(&terminal).as_deref(), Some(top_line), "{command:?}");
        let (x, y) = position(&terminal, label).ok_or(label)?;
        assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);
        assert!(
            footer(&terminal).starts_with(" → read  ↑↓ pages  1-4 jump "),
            "{}",
            footer(&terminal)
        );
        root.handle_event(key(KeyCode::Esc), of(&services));
        assert_eq!(root.section, Section::Home, "esc goes Home");
        assert_eq!(
            root.handle_event(key(KeyCode::Char('q')), of(&services)),
            Some(Action::Quit)
        );
    }
    Ok(())
}

#[test]
fn returning_to_help_starts_in_the_sidebar_on_the_page_left_last()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(1));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    root.handle_event(key(KeyCode::BackTab), of(&services));
    root.handle_event(key(KeyCode::Char('3')), of(&services));
    root.handle_event(key(KeyCode::Right), of(&services));
    root.handle_event(key(KeyCode::Esc), of(&services));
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
        root.handle_event(event, of(&services));
    }
    assert_eq!(root.section, Section::Help);
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(top(&terminal).as_deref(), Some("GITSERIOUS-CONFIG(1)"));
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    let (x, y) = position(&terminal, "3 Config").ok_or("missing Config")?;
    assert_eq!(terminal.backend().buffer()[(x, y)].bg, theme().text);

    root.handle_event(key(KeyCode::Right), of(&services));
    root.handle_event(key(KeyCode::Tab), of(&services));
    assert_eq!(
        root.section,
        Section::Home,
        "tab still leaves while reading"
    );
    root.handle_event(click(root.tabs.area(Section::Help)), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert!(footer(&terminal).contains("→ read  ↑↓ pages  1-4 jump"));
    root.handle_event(key(KeyCode::Right), of(&services));
    assert_eq!(
        root.handle_event(key(KeyCode::Char('q')), of(&services)),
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
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;

    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 2, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (0, y + 1)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 3, y + 2)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 3, y + 2)),
    ] {
        root.handle_event(event, of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;

    assert_eq!(highlighted(&terminal), ["ne 1", "    line 2", "    line"]);
    assert!(
        footer(&terminal).starts_with(" ← pages  ↑↓/jk scroll "),
        "pressing the page reads it: {}",
        footer(&terminal)
    );
    Ok(())
}

#[test]
fn a_press_without_a_drag_selects_nothing_and_clears_the_selection()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        of(&services),
    );
    terminal.draw(|frame| root.render(frame))?;
    assert!(highlighted(&terminal).is_empty(), "a press alone");
    root.handle_event(
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        of(&services),
    );
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(highlighted(&terminal), ["line 1"]);

    for event in [
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 1, y + 3)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 1, y + 3)),
    ] {
        root.handle_event(event, of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;
    assert!(highlighted(&terminal).is_empty(), "a press on the page");

    let rail = position(&terminal, "1 Overview").ok_or("missing rail")?;
    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Down(MouseButton::Left), rail),
        mouse(MouseEventKind::Up(MouseButton::Left), rail),
    ] {
        root.handle_event(event, of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;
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
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;

    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        of(&services),
    );
    for _ in 0..3 {
        root.handle_event(
            mouse(
                MouseEventKind::Drag(MouseButton::Left),
                (x + 6, MINIMUM_HEIGHT - 1),
            ),
            of(&services),
        );
        terminal.draw(|frame| root.render(frame))?;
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
            .nth(usize::from(last_body_row(MINIMUM_HEIGHT) - 2))
            .is_some_and(|row| row.contains(last.as_str())),
        "the selection reaches the last row of text: {rows:?}"
    );
    Ok(())
}

#[test]
fn choosing_another_page_clears_the_selection() -> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 5, y)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 5, y)),
        key(KeyCode::Left),
        key(KeyCode::Down),
        key(KeyCode::Up),
    ] {
        root.handle_event(event, of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;

    assert_eq!(page_scroll(&terminal), Some(0));
    assert!(highlighted(&terminal).is_empty());
    Ok(())
}

#[test]
fn ctrl_c_copies_the_selected_text_and_quits_without_a_selection()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(100));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    let (x, y) = position(&terminal, "line 1").ok_or("missing page")?;
    let control_c = || Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), (x + 2, y)),
        mouse(MouseEventKind::Drag(MouseButton::Left), (x + 3, y + 2)),
        mouse(MouseEventKind::Up(MouseButton::Left), (x + 3, y + 2)),
    ] {
        root.handle_event(event, of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;
    assert!(
        footer(&terminal).contains(" ctrl+c copy "),
        "{}",
        footer(&terminal)
    );

    let copied = Some(SessionEffect::Copy("ne 1\n    line 2\n    line".into()));
    assert_eq!(root.session_event(control_c(), of(&services)), copied);
    terminal.draw(|frame| root.render(frame))?;
    assert!(
        footer(&terminal).contains(" ctrl+c copied "),
        "{}",
        footer(&terminal)
    );
    assert_eq!(highlighted(&terminal), ["ne 1", "    line 2", "    line"]);
    assert_eq!(
        root.session_event(control_c(), of(&services)),
        copied,
        "the selection stays to copy again"
    );

    let rail = position(&terminal, "1 Overview").ok_or("missing rail")?;
    root.handle_event(
        mouse(MouseEventKind::Down(MouseButton::Left), rail),
        of(&services),
    );
    terminal.draw(|frame| root.render(frame))?;
    assert!(
        !footer(&terminal).contains("ctrl+c"),
        "{}",
        footer(&terminal)
    );
    assert_eq!(
        root.session_event(control_c(), of(&services)),
        Some(SessionEffect::Quit)
    );
    Ok(())
}

/// The text on each row drawn on `background`.
fn on(terminal: &Terminal<TestBackend>, background: ratatui::style::Color) -> Vec<String> {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| &buffer[(x, y)])
                .filter(|cell| cell.bg == background)
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        })
        .filter(|row| !row.is_empty())
        .collect()
}

/// The row of the first cell drawn on `background`.
fn on_row(terminal: &Terminal<TestBackend>, background: ratatui::style::Color) -> Option<u16> {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .find(|&y| (0..buffer.area.width).any(|x| buffer[(x, y)].bg == background))
}

/// Help reading the overview of `pages(lines)` on a 100 by 30 terminal.
fn reading(lines: usize) -> Result<(Root, Terminal<TestBackend>), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(lines));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    root.handle_event(key(KeyCode::Right), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    Ok((root, terminal))
}

#[test]
fn a_search_highlights_every_match_and_n_and_shift_n_move_the_current_one_around()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let (mut root, mut terminal) = reading(40)?;
    search(&mut root, "line 1");
    terminal.draw(|frame| root.render(frame))?;

    let every = vec!["line 1"; 9];
    assert_eq!(on(&terminal, theme().dim), every, "{}", rendered(&terminal));
    assert_eq!(on(&terminal, theme().pending), ["line 1"]);
    assert_eq!(
        position(&terminal, "line 1 ").map(|(_, y)| y),
        on_row(&terminal, theme().pending),
        "the first match from the top is current"
    );
    assert!(rendered(&terminal).contains("/line 1  1 of 11"));
    let hints = footer(&terminal);
    assert!(
        hints.contains("← pages  ↑↓/jk scroll  b/space screen  n/N match  esc close  / search "),
        "{hints}"
    );
    assert!(hints.ends_with("tab nav bar  q quit "), "{hints}");

    let mut current = |code| -> Result<Option<String>, Box<dyn std::error::Error>> {
        root.handle_event(key(code), of(&services));
        terminal.draw(|frame| root.render(frame))?;
        let row = on_row(&terminal, theme().pending).ok_or("no current match")?;
        Ok(rendered(&terminal)
            .lines()
            .nth(usize::from(row))
            .and_then(|text| text.split('│').nth(1))
            .map(|text| text.trim().to_owned()))
    };
    assert_eq!(current(KeyCode::Char('n'))?.as_deref(), Some("line 10"));
    assert_eq!(current(KeyCode::Char('N'))?.as_deref(), Some("line 1"));
    assert_eq!(
        current(KeyCode::Char('N'))?.as_deref(),
        Some("line 19"),
        "previous wraps from the first match to the last"
    );
    assert_eq!(
        current(KeyCode::Char('n'))?.as_deref(),
        Some("line 1"),
        "next wraps from the last match to the first"
    );
    Ok(())
}

#[test]
fn a_search_scrolls_its_match_into_view_and_searches_from_the_top_line_on_screen()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let (mut root, mut terminal) = reading(100)?;
    search(&mut root, "line 50");
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(on(&terminal, theme().pending), ["line 50"]);
    assert_eq!(page_scroll(&terminal), Some(50 + 2), "the match on top");

    root.handle_event(key(KeyCode::Char('g')), of(&services));
    root.handle_event(key(KeyCode::PageDown), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    let top = page_scroll(&terminal);
    assert!(top.is_some_and(|top| (8..30).contains(&top)), "{top:?}");
    search(&mut root, "line 3");
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        position(&terminal, "line 30").map(|(_, y)| y),
        on_row(&terminal, theme().pending),
        "line 3 is above the screen, so the first match from the top line is line 30: {}",
        rendered(&terminal)
    );
    assert_eq!(
        page_scroll(&terminal),
        top,
        "a match on screen scrolls nothing"
    );
    Ok(())
}

#[test]
fn esc_closes_a_search_and_stays_in_help_then_goes_home() -> Result<(), Box<dyn std::error::Error>>
{
    let services = Services;
    let (mut root, mut terminal) = reading(40)?;
    search(&mut root, "line");
    root.handle_event(key(KeyCode::Esc), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(root.section, Section::Help, "esc closes the search");
    assert!(
        on(&terminal, theme().dim).is_empty(),
        "{}",
        rendered(&terminal)
    );
    assert!(on(&terminal, theme().pending).is_empty());
    assert!(!rendered(&terminal).contains("/line"));
    assert!(!footer(&terminal).contains("n/N"), "{}", footer(&terminal));

    search(&mut root, "line");
    for code in [KeyCode::Left, KeyCode::Down, KeyCode::Up] {
        root.handle_event(key(code), of(&services));
    }
    terminal.draw(|frame| root.render(frame))?;
    assert!(
        on(&terminal, theme().pending).is_empty(),
        "another page clears the search"
    );

    root.handle_event(key(KeyCode::Right), of(&services));
    root.handle_event(key(KeyCode::Esc), of(&services));
    assert_eq!(root.section, Section::Home, "with no search, esc goes Home");
    Ok(())
}

#[test]
fn slash_opens_the_palette_from_the_pages_and_a_search_while_reading()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(40));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    root.handle_event(key(KeyCode::Char('/')), of(&services));
    assert!(root.overlay.is_some(), "the palette opens in Pages focus");

    let (mut root, mut terminal) = reading(40)?;
    root.handle_event(key(KeyCode::Char('/')), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert!(root.overlay.is_none(), "reading searches instead");
    assert_eq!(footer(&terminal).trim(), "enter search  esc cancel");
    let (x, _) = position(&terminal, "LINES").ok_or("missing page")?;
    assert_eq!(
        position(&terminal, "/ "),
        Some((x, last_body_row(30) - 1)),
        "the query sits on the pager's bottom inner row"
    );

    root.handle_event(key(KeyCode::Esc), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(root.section, Section::Help, "esc cancels the query");
    assert!(footer(&terminal).starts_with(" ← pages  ↑↓/jk scroll "));
    Ok(())
}

#[test]
fn a_query_takes_q_tab_and_left_as_text_and_ctrl_c_still_quits()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let (mut root, mut terminal) = reading(40)?;
    root.handle_event(key(KeyCode::Char('/')), of(&services));
    for code in [
        KeyCode::Char('q'),
        KeyCode::Tab,
        KeyCode::Left,
        KeyCode::Char('Q'),
        KeyCode::Char('x'),
        KeyCode::Backspace,
    ] {
        assert_eq!(
            root.handle_event(key(code), of(&services)),
            None,
            "{code:?}"
        );
    }
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(root.section, Section::Help);
    assert!(
        rendered(&terminal).contains("/qQ "),
        "{}",
        rendered(&terminal)
    );
    assert!(footer(&terminal).contains("enter search  esc cancel"));

    let control_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(
        root.session_event(control_c, of(&services)),
        Some(SessionEffect::Quit),
        "ctrl+c quits from a query with nothing selected"
    );
    Ok(())
}

#[test]
fn an_open_search_keeps_the_way_back_at_the_minimum_size() -> Result<(), Box<dyn std::error::Error>>
{
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(40));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    root.handle_event(key(KeyCode::Right), of(&services));
    search(&mut root, "line 2");
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;
    let hints = footer(&terminal);
    assert!(
        hints.contains("← pages  ↑↓/jk scroll  n/N match  esc close"),
        "{hints}"
    );
    assert!(hints.ends_with("tab nav bar  q quit "), "{hints}");
    Ok(())
}

#[test]
fn header_and_footer_span_the_pager_flush_with_its_right_padding()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    for width in [MINIMUM_WIDTH, 140] {
        let mut root = new_root(
            InitialPage::Help {
                command: Some("init".into()),
            },
            of(&services),
            pages(1),
        );
        let mut terminal = Terminal::new(TestBackend::new(width, MINIMUM_HEIGHT))?;
        terminal.draw(|frame| root.render(frame))?;

        let buffer = terminal.backend().buffer();
        let right_edge = width - 4;
        let (_, footer_y) = position(&terminal, "2026-12-03").ok_or("missing footer")?;
        for y in [4, footer_y] {
            assert_eq!(
                buffer[(right_edge, y)].symbol(),
                ")",
                "width {width}, row {y}: right title ends flush at padded edge"
            );
            assert_eq!(buffer[(width - 3, y)].symbol(), " ", "width {width}");
            assert_eq!(buffer[(width - 2, y)].symbol(), " ", "width {width}");
        }
    }
    Ok(())
}

#[test]
fn reading_focus_shows_colon_and_end_on_the_pager_prompt_row()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let mut root = new_root(InitialPage::Home, of(&services), pages(40));
    root.handle_event(key(KeyCode::BackTab), of(&services));
    let mut terminal = Terminal::new(TestBackend::new(MINIMUM_WIDTH, MINIMUM_HEIGHT))?;
    terminal.draw(|frame| root.render(frame))?;

    let (left, _) = position(&terminal, "GITSERIOUS(1)").ok_or("missing header")?;
    let prompt_y = last_body_row(MINIMUM_HEIGHT) - 1;
    let prompt_text = |terminal: &Terminal<TestBackend>| -> String {
        let buffer = terminal.backend().buffer();
        (left..MINIMUM_WIDTH - 1)
            .map(|x| buffer[(x, prompt_y)].symbol())
            .collect::<String>()
            .trim()
            .to_owned()
    };

    assert_eq!(
        prompt_text(&terminal),
        "",
        "unfocused sidebar leaves prompt blank"
    );

    root.handle_event(key(KeyCode::Right), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(prompt_text(&terminal), ":", "focused pager shows colon");

    root.handle_event(key(KeyCode::Char('G')), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        prompt_text(&terminal),
        "(END)",
        "bottom of page shows (END)"
    );
    assert_eq!(
        position(&terminal, "2026-12-03").map(|(_, y)| y),
        Some(prompt_y - 1),
        "manpage footer sits directly above (END)"
    );

    root.handle_event(key(KeyCode::Left), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        prompt_text(&terminal),
        "",
        "returning to sidebar clears prompt"
    );

    let mut short = new_root(InitialPage::Home, of(&services), pages(1));
    short.handle_event(key(KeyCode::BackTab), of(&services));
    short.handle_event(key(KeyCode::Right), of(&services));
    terminal.draw(|frame| short.render(frame))?;
    assert_eq!(
        prompt_text(&terminal),
        "(END)",
        "a short page shows (END) as soon as it is focused"
    );
    Ok(())
}

#[test]
fn searching_for_a_missing_pattern_waits_for_return_then_restores_the_prompt()
-> Result<(), Box<dyn std::error::Error>> {
    let services = Services;
    let (mut root, mut terminal) = reading(40)?;
    let (left, _) = position(&terminal, "GITSERIOUS(1)").ok_or("missing header")?;
    let prompt_y = last_body_row(30) - 1;
    let prompt_text = |terminal: &Terminal<TestBackend>| -> String {
        let buffer = terminal.backend().buffer();
        (left..99)
            .map(|x| buffer[(x, prompt_y)].symbol())
            .collect::<String>()
            .trim()
            .to_owned()
    };

    search(&mut root, "does-not-exist");
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(prompt_text(&terminal), "Pattern not found  (press RETURN)");
    assert_eq!(footer(&terminal).trim(), "enter continue");

    for code in [
        KeyCode::Char('j'),
        KeyCode::Char('q'),
        KeyCode::Tab,
        KeyCode::Left,
    ] {
        assert_eq!(
            root.handle_event(key(code), of(&services)),
            None,
            "{code:?} stays on the prompt"
        );
    }
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(root.section, Section::Help);
    assert_eq!(page_scroll(&terminal), Some(0));
    assert_eq!(prompt_text(&terminal), "Pattern not found  (press RETURN)");

    root.handle_event(key(KeyCode::Enter), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(prompt_text(&terminal), ":");
    assert!(footer(&terminal).starts_with(" ← pages  ↑↓/jk scroll "));

    search(&mut root, "still-missing");
    root.handle_event(key(KeyCode::Esc), of(&services));
    terminal.draw(|frame| root.render(frame))?;
    assert_eq!(
        root.section,
        Section::Help,
        "esc dismisses without leaving Help"
    );
    assert_eq!(prompt_text(&terminal), ":");
    Ok(())
}
