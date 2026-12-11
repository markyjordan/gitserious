use ratatui::Frame;
use ratatui::style::Style;
use ratatui::widgets::{Block, Paragraph};

use super::Root;
use super::navigation::{Section, Tabs};
use crate::theme::{MINIMUM_HEIGHT, MINIMUM_WIDTH, normalize_background, theme};
use crate::ui::chrome::frame;
use crate::ui::layout::centered_rect;

impl Root {
    pub(crate) fn render(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        self.too_small = area.width < MINIMUM_WIDTH || area.height < MINIMUM_HEIGHT;
        self.tabs = Tabs::default();
        frame.render_widget(
            Block::default().style(Style::default().fg(theme().text).bg(theme().ground)),
            area,
        );
        if self.too_small {
            let message = if self.section == Section::Config && self.config.modal() {
                "Terminal too small\nResize to continue"
            } else {
                "Terminal too small\nResize or press esc/q to quit"
            };
            frame.render_widget(
                Paragraph::new(message).centered(),
                centered_rect(54, 3, area),
            );
        } else {
            let quit = self.quit_footer();
            let section = self.section;
            self.tabs = Tabs(frame::draw(
                frame,
                Section::ALL.map(Section::label),
                section.index(),
                section == Section::Config && self.config.modal(),
                |frame, body| {
                    let page = match section {
                        Section::Home => {
                            self.home.render(frame, body);
                            self.home.footer_state()
                        }
                        Section::Commit => {
                            self.commit.render(frame, body);
                            self.commit.footer_state()
                        }
                        Section::Config => {
                            self.config.render(frame, body);
                            self.config.footer_state(body.width)
                        }
                        Section::Help => {
                            self.help.render(frame, body);
                            self.help.footer_state()
                        }
                    };
                    quit.unwrap_or(page)
                },
            ));
        }
        self.render_overlay(frame, area);
        normalize_background(frame, area);
    }
}
