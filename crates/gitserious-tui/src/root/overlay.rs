use ratatui::Frame;
use ratatui::crossterm::event::Event;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Block;

use super::palette::{Palette, Step};
use super::{Action, Capabilities, Root};
use crate::shared::components::confirmation_dialog::{
    self, Answer, Confirmation, DISCARD_AND_QUIT,
};
use crate::theme::{JET_BLACK, frame_style};
use crate::ui::chrome::frame::FooterState;
use crate::ui::layout::popup;

fn quit_question() -> Confirmation<'static> {
    Confirmation {
        title: "Quit",
        message: "Discard unapplied changes and quit?".into(),
        choices: DISCARD_AND_QUIT,
    }
}

/// The root's own overlays, which every page shares.
pub(super) enum Overlay {
    Palette(Palette),
    QuitConfirm,
}

impl Root {
    pub(super) fn open_palette(&mut self) {
        self.overlay = Some(Overlay::Palette(Palette::default()));
    }

    pub(super) fn handle_overlay(
        &mut self,
        event: Event,
        capabilities: Capabilities<'_>,
    ) -> Option<Action> {
        let overlay = self.overlay.take()?;
        match overlay {
            Overlay::QuitConfirm => match self.quit_dialog.handle_event(DISCARD_AND_QUIT, &event) {
                Some(Answer::Confirm) => return Some(Action::Quit),
                Some(Answer::Keep | Answer::Alternate) => self.quit_dialog.invalidate(),
                None => self.overlay = Some(Overlay::QuitConfirm),
            },
            Overlay::Palette(mut palette) => match palette.event(event, self.palette_items()) {
                Step::Keep => self.overlay = Some(Overlay::Palette(palette)),
                Step::Close => {}
                Step::Run(action) => return self.execute(action, capabilities),
            },
        }
        None
    }

    /// The footer while the quit prompt is open, which shows only its choices.
    pub(super) fn quit_footer(&self) -> Option<FooterState> {
        matches!(self.overlay, Some(Overlay::QuitConfirm)).then(|| FooterState {
            page_hints: confirmation_dialog::hints(DISCARD_AND_QUIT),
            ..FooterState::default()
        })
    }

    /// Draws the open overlay over the page: the quit prompt, the palette, or Commit's modal,
    /// each framed in the middle of `area`.
    pub(super) fn render_overlay(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.quit_dialog.invalidate();
        let items = self.palette_items();
        match &mut self.overlay {
            Some(Overlay::QuitConfirm) => self.quit_dialog.render(frame, &quit_question()),
            Some(Overlay::Palette(palette)) => {
                let inner = popup(frame, area, 54, 13, overlay_block());
                palette.render(frame, inner, items);
            }
            None if self.commit.modal() => {
                let inner = popup(frame, area, 54, 13, overlay_block());
                self.commit.render_modal(frame, inner);
            }
            None => {}
        }
    }
}

/// The frame around the palette and Commit's modal.
fn overlay_block() -> Block<'static> {
    Block::bordered()
        .border_style(frame_style())
        .style(Style::default().fg(Color::White).bg(JET_BLACK))
}
