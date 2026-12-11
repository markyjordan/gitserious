use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::widgets::{Block, Paragraph};

use super::Root;
use super::navigation::{Section, Tabs};
use crate::theme::{MINIMUM_HEIGHT, MINIMUM_WIDTH, normalize_background, theme};
use crate::ui::chrome::frame::{self, render_header};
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
        } else if self.section == Section::Config {
            let [header, body] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);
            frame.render_widget(
                Block::new().style(Style::new().fg(theme().dim).bg(theme().band)),
                header,
            );
            self.tabs = Tabs(render_header(
                frame,
                header,
                Section::ALL.map(Section::label),
                self.section.index(),
            ));
            self.config.render(frame, body);
            if self.config.modal() {
                crate::theme::dim_region(frame, header);
            }
        } else {
            let quit = self.quit_footer();
            let section = self.section;
            self.tabs = Tabs(frame::draw(
                frame,
                Section::ALL.map(Section::label),
                section.index(),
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
                        Section::Help | Section::Config => {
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
