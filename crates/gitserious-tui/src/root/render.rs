use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Paragraph};

use super::Root;
use super::navigation::{Section, Tabs};
use crate::theme::{
    FOOTER_HEIGHT, MINIMUM_HEIGHT, MINIMUM_WIDTH, ROOT_HINTS, edit_footer_height,
    normalize_background, render_edit_footer, render_footer_block, theme,
};
use crate::ui::chrome::frame::{FooterState, Hint, render_footer};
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
            let [header, body] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);
            self.render_header(frame, header);
            if self.section == Section::Config {
                self.config.render(frame, body);
                if self.config.modal() {
                    crate::theme::dim_region(frame, header);
                }
            } else {
                let commit_hints = hints(&self.commit.hints());
                let root_hints = hints(&match self.section {
                    Section::Help => self.help.root_hints(),
                    Section::Commit => self.commit.root_hints().to_vec(),
                    Section::Home | Section::Config => ROOT_HINTS.to_vec(),
                });
                let editor_badge = self
                    .commit
                    .footer_badge()
                    .filter(|_| self.section == Section::Commit);
                let footer_height = editor_badge.map_or(FOOTER_HEIGHT, |badge| {
                    edit_footer_height(body.width, badge, &commit_hints, &root_hints)
                });
                let [content, footer] =
                    Layout::vertical([Constraint::Min(1), Constraint::Length(footer_height)])
                        .areas(body);
                let footer = render_footer_block(frame, footer);
                match self.section {
                    Section::Home => self.home.render(frame, content),
                    Section::Commit => self.commit.render(frame, content),
                    Section::Help => self.help.render(frame, content),
                    Section::Config => {}
                }
                let page_hints = match self.section {
                    Section::Commit => commit_hints,
                    Section::Help => hints(&self.help.hints()),
                    Section::Home => hints(&self.home.hints()),
                    Section::Config => Vec::new(),
                };
                if let Some(badge) = editor_badge {
                    render_edit_footer(frame, footer, badge, &page_hints, &root_hints);
                } else {
                    let state = FooterState {
                        page_hints,
                        global_hints: root_hints,
                    };
                    render_footer(frame, footer, &state);
                }
            }
        }
        self.render_overlay(frame, area);
        normalize_background(frame, area);
    }

    fn render_header(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let band = Style::new().fg(theme().dim).bg(theme().band);
        frame.render_widget(Block::new().style(band), area);
        let version = format!("gitserious {} ", env!("CARGO_PKG_VERSION"));
        frame.render_widget(Paragraph::new(version).style(band).right_aligned(), area);
        self.tabs.render(frame, area, self.section);
    }
}

fn hints(pairs: &[(&'static str, &'static str)]) -> Vec<Hint> {
    pairs.iter().copied().map(Hint::from).collect()
}
