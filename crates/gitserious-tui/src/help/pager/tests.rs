use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use ratatui::text::Line;

use super::Pager;

/// Forty numbered lines in a pager ten text rows tall, below its one row of padding, so the
/// last line reaches the bottom with `line 31` on top.
struct Reading {
    pager: Pager,
    terminal: Terminal<TestBackend>,
}

impl Reading {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut reading = Self {
            pager: Pager::default(),
            terminal: Terminal::new(TestBackend::new(20, 11))?,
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
