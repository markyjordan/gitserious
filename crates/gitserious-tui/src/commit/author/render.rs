use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

use super::citation_picker;
use super::composer;
use super::review;
use super::state::{AuthoringSession, ConfirmationAction, Stage};
use super::type_picker;
use crate::shared::components::confirmation_dialog::{Confirmation, DISCARD};
use crate::ui::chrome::frame::Hint;
use crate::ui::layout::centered_rect;
use crate::ui::theme::{JET_BLACK, section_heading_style};

const MINIMUM_WIDTH: u16 = 60;
const MINIMUM_HEIGHT: u16 = 16;

/// `target` names where Git puts the commit, as the review's commit row reads, and `refusal`
/// why Git would refuse it, which Review shows under that row.
pub(crate) fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    session: &mut AuthoringSession,
    target: &str,
    refusal: Option<&str>,
) {
    session.discard_dialog.invalidate();
    session.catalog_tabs.clear();
    session.type_rows.clear();
    session.too_small = area.width < MINIMUM_WIDTH || area.height < MINIMUM_HEIGHT;
    if session.too_small {
        render_centered_notice(
            frame,
            area,
            "Terminal too small",
            "Resize or press esc/q to cancel",
            None,
        );
        return;
    }

    match session.visible_stage() {
        Stage::SelectType => type_picker::render(frame, area, session),
        Stage::Compose => composer::render(frame, area, &mut session.composer),
        Stage::Review => review::render(frame, area, session, target, refusal),
        Stage::Confirm => unreachable!("confirmation resolves to its underlying stage"),
    }
    if session.stage == Stage::Compose {
        citation_picker::render(
            frame,
            area,
            session.composer.layout().cursor_row,
            &mut session.citation_picker,
            &session.paths,
            &session.commits,
        );
    }
}

/// Draws `session` in `area` and its discard confirmation framed over the terminal, as the
/// shell does.
#[cfg(test)]
pub(super) fn render_framed(
    frame: &mut Frame<'_>,
    area: Rect,
    session: &mut AuthoringSession,
    target: &str,
    refusal: Option<&str>,
) {
    render(frame, area, session, target, refusal);
    if session.stage == Stage::Confirm {
        let inner = crate::ui::layout::popup(
            frame,
            frame.area(),
            crate::shared::components::confirmation_dialog::ConfirmationDialog::SIZE,
            crate::ui::theme::popup_block(),
        );
        render_confirmation(frame, inner, session);
    }
}

pub(crate) const STAGE: Hint = Hint::new("ctrl+g", "stage");

/// The footer keys of the stage on screen.
pub(crate) fn hints(session: &AuthoringSession) -> Vec<Hint> {
    if session.citation_picker.is_some() && session.stage == Stage::Compose {
        return vec![
            Hint::new("enter", "cite"),
            Hint::new("↑/↓", "move"),
            Hint::new("←/→", "kind"),
            Hint::new("esc", "cancel"),
        ];
    }
    match session.visible_stage() {
        Stage::SelectType => vec![
            Hint::new("enter", "choose"),
            Hint::new("↑/↓", "move"),
            Hint::new("←/→", "taxonomy"),
            STAGE,
            Hint::new("esc", "back"),
        ],
        Stage::Compose => vec![
            Hint::new("ctrl+s", "review"),
            Hint::new("ctrl+t", "type"),
            Hint::new("↑/↓", "move"),
            STAGE,
            Hint::new("esc", "back"),
        ],
        Stage::Review => vec![
            Hint::new("enter", "commit"),
            STAGE,
            Hint::new("esc", "keep editing"),
            Hint::new("↑/↓", "scroll"),
        ],
        Stage::Confirm => unreachable!("confirmation shows over the composer"),
    }
}

/// Draws the open discard confirmation in `inner`, the area inside the shell's frame.
pub(crate) fn render_confirmation(
    frame: &mut Frame<'_>,
    inner: Rect,
    session: &mut AuthoringSession,
) {
    if session.stage != Stage::Confirm {
        return;
    }
    let message = match session.confirmation {
        ConfirmationAction::Cancel => "Discard this draft and cancel the commit?",
        ConfirmationAction::ChangeType => "Discard this draft and choose another type?",
    };
    session.discard_dialog.render(
        frame,
        inner,
        &Confirmation {
            title: "Discard Message",
            message: message.into(),
            choices: DISCARD,
        },
    );
}

fn render_centered_notice(
    frame: &mut Frame<'_>,
    area: Rect,
    heading: &'static str,
    message: &'static str,
    controls: Option<&'static str>,
) {
    let lines = if let Some(controls) = controls {
        vec![
            Line::styled(heading, section_heading_style()),
            Line::default(),
            Line::from(message),
            Line::default(),
            Line::from(controls),
        ]
    } else {
        vec![
            Line::styled(heading, section_heading_style()),
            Line::default(),
            Line::from(message),
        ]
    };
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let popup = centered_rect(54, height, area);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Block::default().style(Style::default().bg(JET_BLACK)),
        popup,
    );
    frame.render_widget(Paragraph::new(lines).centered(), popup);
}

pub(super) const fn inset_horizontally(area: Rect, amount: u16) -> Rect {
    Rect::new(
        area.x.saturating_add(amount),
        area.y,
        area.width.saturating_sub(amount.saturating_mul(2)),
        area.height,
    )
}
