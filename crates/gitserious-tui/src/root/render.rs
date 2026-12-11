use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::widgets::{Block, Paragraph};

use super::Root;
use super::navigation::{Section, Tabs};
use crate::theme::{
    FOOTER_HEIGHT, MINIMUM_HEIGHT, MINIMUM_WIDTH, normalize_background, render_footer_block, theme,
};
use crate::ui::chrome::frame::{self, FooterState, render_footer, render_header};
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
        } else if self.section == Section::Home {
            let quit = self.quit_footer();
            self.tabs = Tabs(frame::draw(
                frame,
                Section::ALL.map(Section::label),
                self.section.index(),
                |frame, body| {
                    self.home.render(frame, body);
                    quit.unwrap_or_else(|| self.home.footer_state())
                },
            ));
        } else {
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
            if self.section == Section::Config {
                self.config.render(frame, body);
                if self.config.modal() {
                    crate::theme::dim_region(frame, header);
                }
            } else {
                let [content, footer] =
                    Layout::vertical([Constraint::Min(1), Constraint::Length(FOOTER_HEIGHT)])
                        .areas(body);
                let footer = render_footer_block(frame, footer);
                match self.section {
                    Section::Commit => self.commit.render(frame, content),
                    Section::Help => self.help.render(frame, content),
                    Section::Home | Section::Config => {}
                }
                let state = match self.section {
                    Section::Help => self.help.footer_state(),
                    Section::Commit => self.commit.footer_state(),
                    Section::Home | Section::Config => FooterState::default(),
                };
                render_footer(frame, footer, &state);
            }
        }
        self.render_overlay(frame, area);
        normalize_background(frame, area);
    }
}
