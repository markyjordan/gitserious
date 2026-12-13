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
    terminal: Terminal<TestBackend>,
}

impl Reading {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut reading = Self {
            pager: Pager::default(),
            terminal: Terminal::new(TestBackend::new(20, 13))?,
        };
        reading.draw()?;
        Ok(reading)
    }

    fn draw(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let pager = &mut self.pager;
        self.terminal.draw(|frame| {
            pager.render(frame, frame.area(), |_| {
                (1..=40)
                    .map(|line| Line::from(format!("line {line}")))
                    .collect()
            });
        })?;
        Ok(())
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
        (KeyCode::Char('k'), "line 2"),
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
    for code in [KeyCode::Char('q'), KeyCode::Char('x'), KeyCode::Enter] {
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
            pager.render(frame, frame.area(), |width| {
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
