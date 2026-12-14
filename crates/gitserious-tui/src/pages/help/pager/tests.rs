use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::Line;

use super::Pager;
use crate::ui::theme::theme;

/// Forty numbered lines in a pager ten text rows tall, so the last line reaches the bottom
/// with `line 31` on top.
struct Reading {
    pager: Pager,
    focused: bool,
    terminal: Terminal<TestBackend>,
}

impl Reading {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut reading = Self {
            pager: Pager::default(),
            focused: true,
            terminal: Terminal::new(TestBackend::new(20, 13))?,
        };
        reading.draw()?;
        Ok(reading)
    }

    fn draw(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let pager = &mut self.pager;
        let focused = self.focused;
        self.terminal.draw(|frame| {
            pager.render(frame, frame.area(), focused, |_| {
                (1..=40)
                    .map(|line| Line::from(format!("line {line}")))
                    .collect()
            });
        })?;
        Ok(())
    }

    fn prompt_row(&self) -> String {
        let buffer = self.terminal.backend().buffer();
        let y = buffer.area.height - 2;
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
            .trim()
            .to_owned()
    }

    /// Presses `code` and returns the top line on screen after.
    fn press(&mut self, code: KeyCode) -> Result<String, Box<dyn std::error::Error>> {
        self.pager.key(code.into());
        self.draw()?;
        let buffer = self.terminal.backend().buffer();
        let row = (0..buffer.area.width).map(|x| buffer[(x, 1)].symbol());
        Ok(row.collect::<String>().trim().to_owned())
    }
}

#[test]
fn each_reading_key_moves_by_a_line_a_screen_or_to_an_end() -> Result<(), Box<dyn std::error::Error>>
{
    let mut reading = Reading::new()?;
    for (code, top) in [
        (KeyCode::Char('j'), "line 2"),
        (KeyCode::Down, "line 3"),
        (KeyCode::Enter, "line 4"),
        (KeyCode::Char('k'), "line 3"),
        (KeyCode::Up, "line 2"),
        (KeyCode::Up, "line 1"),
        (KeyCode::Char(' '), "line 11"),
        (KeyCode::PageDown, "line 21"),
        (KeyCode::Char('b'), "line 11"),
        (KeyCode::PageUp, "line 1"),
        (KeyCode::Char('G'), "line 31"),
        (KeyCode::Char('g'), "line 1"),
        (KeyCode::End, "line 31"),
        (KeyCode::Home, "line 1"),
    ] {
        assert_eq!(reading.press(code)?, top, "{code:?}");
    }
    Ok(())
}

#[test]
fn reading_stops_at_the_last_line_and_at_the_top() -> Result<(), Box<dyn std::error::Error>> {
    let mut reading = Reading::new()?;
    for code in [KeyCode::Char('k'), KeyCode::Char('b'), KeyCode::Char('g')] {
        assert_eq!(reading.press(code)?, "line 1", "{code:?} at the top");
    }
    reading.press(KeyCode::Char('j'))?;
    for _ in 0..2 {
        reading.press(KeyCode::Char(' '))?;
    }
    assert_eq!(
        reading.press(KeyCode::Char(' '))?,
        "line 31",
        "a short last screen"
    );
    for code in [
        KeyCode::Char('j'),
        KeyCode::Enter,
        KeyCode::Char(' '),
        KeyCode::Char('G'),
        KeyCode::End,
    ] {
        assert_eq!(reading.press(code)?, "line 31", "{code:?} at the last line");
    }
    assert_eq!(
        reading.press(KeyCode::Char('k'))?,
        "line 30",
        "up leaves the last line at once"
    );
    Ok(())
}

#[test]
fn keys_the_pager_does_not_read_leave_the_page_where_it_is()
-> Result<(), Box<dyn std::error::Error>> {
    let mut reading = Reading::new()?;
    reading.press(KeyCode::Char('j'))?;
    for code in [KeyCode::Char('q'), KeyCode::Char('x'), KeyCode::Tab] {
        assert_eq!(reading.press(code)?, "line 2", "{code:?}");
    }
    Ok(())
}

/// The text on each row of `terminal` drawn on `background`.
fn on(terminal: &Terminal<TestBackend>, background: ratatui::style::Color) -> Vec<(u16, String)> {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            let text = (0..buffer.area.width)
                .map(|x| &buffer[(x, y)])
                .filter(|cell| cell.bg == background)
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            (y, text)
        })
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

#[test]
fn matches_follow_the_lines_when_a_narrower_render_rewraps_them()
-> Result<(), Box<dyn std::error::Error>> {
    const TEXT: &str = "a cat and a cat and a cat";
    fn draw(
        terminal: &mut Terminal<TestBackend>,
        pager: &mut Pager,
    ) -> Result<(), Box<dyn std::error::Error>> {
        terminal.draw(|frame| {
            pager.render(frame, frame.area(), true, |width| {
                let characters: Vec<char> = TEXT.chars().collect();
                characters
                    .chunks(usize::from(width))
                    .map(|chunk| Line::from(chunk.iter().collect::<String>()))
                    .collect()
            });
        })?;
        Ok(())
    }
    let mut pager = Pager::default();
    let mut wide = Terminal::new(TestBackend::new(40, 6))?;
    draw(&mut wide, &mut pager)?;
    for code in "/cat"
        .chars()
        .map(KeyCode::Char)
        .chain([KeyCode::Enter, KeyCode::Char('n')])
    {
        pager.key(code.into());
    }
    draw(&mut wide, &mut pager)?;
    assert_eq!(on(&wide, theme().dim), [(1, "catcat".to_owned())]);
    assert_eq!(on(&wide, theme().pending), [(1, "cat".to_owned())]);

    let mut narrow = Terminal::new(TestBackend::new(14, 6))?;
    draw(&mut narrow, &mut pager)?;
    assert_eq!(
        on(&narrow, theme().dim),
        [(1, "cat".to_owned()), (3, "cat".to_owned())],
        "every match on its own wrapped line"
    );
    assert_eq!(
        on(&narrow, theme().pending),
        [(2, "cat".to_owned())],
        "the second match stays current"
    );
    Ok(())
}

#[test]
fn the_pager_claims_slash_then_every_key_while_typing_then_its_search_keys()
-> Result<(), Box<dyn std::error::Error>> {
    let mut reading = Reading::new()?;
    let claims = |pager: &Pager, codes: &[KeyCode]| -> Vec<bool> {
        codes
            .iter()
            .map(|code| pager.captures(&KeyEvent::from(*code)))
            .collect()
    };
    let codes = [
        KeyCode::Char('/'),
        KeyCode::Char('n'),
        KeyCode::Char('N'),
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Tab,
        KeyCode::Left,
    ];
    assert_eq!(
        claims(&reading.pager, &codes),
        [true, false, false, false, false, false, false],
        "closed"
    );
    reading.press(KeyCode::Char('/'))?;
    assert_eq!(claims(&reading.pager, &codes), [true; 7], "typing");
    for code in [KeyCode::Char('3'), KeyCode::Enter] {
        reading.press(code)?;
    }
    assert_eq!(
        claims(&reading.pager, &codes),
        [true, true, true, true, false, false, false],
        "open"
    );
    reading.press(KeyCode::Esc)?;
    assert_eq!(
        claims(&reading.pager, &codes),
        [true, false, false, false, false, false, false],
        "closed again"
    );
    Ok(())
}

#[test]
fn opening_and_closing_a_search_keeps_the_text_viewport_fixed()
-> Result<(), Box<dyn std::error::Error>> {
    let mut reading = Reading::new()?;
    let visible = |terminal: &Terminal<TestBackend>| -> Vec<String> {
        let buffer = terminal.backend().buffer();
        (1..11)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .collect()
    };
    let before = visible(&reading.terminal);
    assert_eq!(before.first().map(String::as_str), Some("line 1"));
    assert_eq!(before.last().map(String::as_str), Some("line 10"));

    reading.press(KeyCode::Char('/'))?;
    assert_eq!(visible(&reading.terminal), before);
    reading.press(KeyCode::Esc)?;
    assert_eq!(visible(&reading.terminal), before);
    Ok(())
}

#[test]
fn focused_pager_shows_colon_until_the_end_and_nothing_when_unfocused()
-> Result<(), Box<dyn std::error::Error>> {
    let mut reading = Reading::new()?;
    assert_eq!(reading.prompt_row(), ":");
    let buffer = reading.terminal.backend().buffer();
    assert_eq!(buffer[(2, 11)].fg, theme().text);

    reading.focused = false;
    reading.draw()?;
    assert_eq!(reading.prompt_row(), "");

    reading.focused = true;
    reading.press(KeyCode::Char('G'))?;
    assert_eq!(reading.prompt_row(), "(END)");
    let buffer = reading.terminal.backend().buffer();
    for x in 2..7 {
        assert_eq!(
            (buffer[(x, 11)].fg, buffer[(x, 11)].bg),
            (theme().ground, theme().text),
            "inverted (END) at column {x}"
        );
    }

    reading.press(KeyCode::Char('k'))?;
    assert_eq!(reading.prompt_row(), ":");

    reading.press(KeyCode::Char('/'))?;
    assert_eq!(reading.prompt_row(), "/");
    reading.press(KeyCode::Esc)?;
    assert_eq!(reading.prompt_row(), ":");
    Ok(())
}

#[test]
fn a_short_page_that_fits_on_screen_shows_end_when_focused()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pager = Pager::default();
    let mut terminal = Terminal::new(TestBackend::new(20, 13))?;
    let draw = |terminal: &mut Terminal<TestBackend>,
                pager: &mut Pager,
                focused: bool|
     -> Result<(), Box<dyn std::error::Error>> {
        terminal.draw(|frame| {
            pager.render(frame, frame.area(), focused, |_| {
                (1..=5)
                    .map(|line| Line::from(format!("line {line}")))
                    .collect()
            });
        })?;
        Ok(())
    };
    let prompt_row = |terminal: &Terminal<TestBackend>| -> String {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.width)
            .map(|x| buffer[(x, 11)].symbol())
            .collect::<String>()
            .trim()
            .to_owned()
    };

    draw(&mut terminal, &mut pager, false)?;
    assert_eq!(prompt_row(&terminal), "");
    draw(&mut terminal, &mut pager, true)?;
    assert_eq!(prompt_row(&terminal), "(END)");
    Ok(())
}

#[test]
fn a_missing_search_shows_pattern_not_found_until_return() -> Result<(), Box<dyn std::error::Error>>
{
    let mut pager = Pager::default();
    let mut terminal = Terminal::new(TestBackend::new(45, 13))?;
    let draw = |terminal: &mut Terminal<TestBackend>,
                pager: &mut Pager|
     -> Result<(), Box<dyn std::error::Error>> {
        terminal.draw(|frame| {
            pager.render(frame, frame.area(), true, |_| {
                (1..=40)
                    .map(|line| Line::from(format!("line {line}")))
                    .collect()
            });
        })?;
        Ok(())
    };
    let prompt_row = |terminal: &Terminal<TestBackend>| -> String {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.width)
            .map(|x| buffer[(x, 11)].symbol())
            .collect::<String>()
            .trim()
            .to_owned()
    };

    draw(&mut terminal, &mut pager)?;
    for code in "/missing"
        .chars()
        .map(KeyCode::Char)
        .chain([KeyCode::Enter])
    {
        pager.key(code.into());
    }
    draw(&mut terminal, &mut pager)?;
    assert_eq!(prompt_row(&terminal), "Pattern not found  (press RETURN)");
    let buffer = terminal.backend().buffer();
    for x in 2..35 {
        assert_eq!(
            (buffer[(x, 11)].fg, buffer[(x, 11)].bg),
            (theme().ground, theme().text),
            "inverted not-found prompt at column {x}"
        );
    }

    for code in [
        KeyCode::Char('j'),
        KeyCode::Char('q'),
        KeyCode::Char('/'),
        KeyCode::Left,
    ] {
        assert!(pager.captures(&KeyEvent::from(code)), "{code:?}");
        pager.key(code.into());
    }
    draw(&mut terminal, &mut pager)?;
    assert_eq!(
        prompt_row(&terminal),
        "Pattern not found  (press RETURN)",
        "other keys do not dismiss the prompt"
    );

    pager.key(KeyCode::Enter.into());
    draw(&mut terminal, &mut pager)?;
    assert_eq!(prompt_row(&terminal), ":", "Return restores the colon");
    Ok(())
}
