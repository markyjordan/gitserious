use ratatui::Frame;
use ratatui::crossterm::event::Event;
use ratatui::layout::{Rect, Size};

use super::InputMode;
use super::navigation::Section;
use super::palette::{Palette, Step};
use super::{Action, Capabilities, Root};
use crate::shared::components::confirmation_dialog::{
    self, Answer, Confirmation, ConfirmationDialog, DISCARD_AND_QUIT,
};
use crate::ui::chrome::frame::FooterState;
use crate::ui::layout::popup;
use crate::ui::theme::popup_block;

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

    /// The popup the open page asks the shell to frame. A too-small terminal hides the page,
    /// so only a popup that still takes every event shows over its message.
    fn page_modal(&self) -> Option<Size> {
        if self.too_small && self.input_mode() != InputMode::Exclusive {
            return None;
        }
        match self.section {
            Section::Commit => self.commit.modal_size(),
            Section::Config => self.config.modal_size(),
            Section::Home | Section::Help => None,
        }
    }

    /// Whether a popup holds the keyboard, which dims the header: a root overlay, a page's
    /// popup, or a page that takes every event, as Config's edit form does.
    pub(super) fn modal_open(&self) -> bool {
        self.overlay.is_some()
            || self.page_modal().is_some()
            || self.input_mode() == InputMode::Exclusive
    }

    /// Draws the open popups in the middle of `area`, each in the same frame: the page's, then
    /// the root's quit prompt or palette over it.
    pub(super) fn render_overlay(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.quit_dialog.invalidate();
        if let Some(size) = self.page_modal() {
            let inner = popup(frame, area, size, popup_block());
            match self.section {
                Section::Commit => self.commit.render_modal(frame, inner),
                Section::Config => self.config.render_modal(frame, inner),
                Section::Home | Section::Help => {}
            }
        }
        let items = self.palette_items();
        match &mut self.overlay {
            Some(Overlay::QuitConfirm) => {
                let inner = popup(frame, area, ConfirmationDialog::SIZE, popup_block());
                self.quit_dialog.render(frame, inner, &quit_question());
            }
            Some(Overlay::Palette(palette)) => {
                let inner = popup(frame, area, Size::new(54, 13), popup_block());
                palette.render(frame, inner, items);
            }
            None => {}
        }
    }
}
