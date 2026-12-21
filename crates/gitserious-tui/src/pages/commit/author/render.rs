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
use crate::pages::commit::panel::{
    DetailKind, PanelTop, StatusAction, commit_panel, staged_detail,
};
use crate::ui::chrome::frame::Hint;
use crate::ui::components::confirmation_dialog::{Confirmation, DISCARD};
use crate::ui::layout::centered_rect;
use crate::ui::theme::{JET_BLACK, section_heading_style};

const MINIMUM_WIDTH: u16 = 60;
const MINIMUM_HEIGHT: u16 = 16;

/// Draws `session` inside the full-body Commit panel. `branch` is shown on the
/// header right of Composer and Review, `staged` is the staged file count for
/// the status row, and `refusal` names why Git would refuse the commit in Review.
pub(crate) fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    session: &mut AuthoringSession,
    branch: Option<&str>,
    staged: usize,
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
        Stage::SelectType => {
            let panel = commit_panel(frame, area, None);
            type_picker::render(frame, panel.content, session);
            let (detail, kind) = staged_detail(staged);
            panel.render_status(
                frame,
                &detail,
                kind,
                StatusAction::Hints(&[Hint::new("enter", "choose")]),
            );
        }
        Stage::Compose => {
            let taxonomy = session.catalog_label(session.type_catalog);
            let type_id = session.composer.definition().id().to_string();
            let panel = commit_panel(
                frame,
                area,
                Some(PanelTop {
                    taxonomy: &taxonomy,
                    commit_type: &type_id,
                    branch,
                }),
            );
            let composer_area = Rect {
                x: area.x.saturating_add(1),
                width: area.width.saturating_sub(2),
                y: panel.content.y,
                height: panel.status.bottom().saturating_sub(panel.content.y),
            };
            composer::render(frame, composer_area, &mut session.composer);
            panel.draw_bottom_rule(frame);
        }
        Stage::Review => {
            let taxonomy = session.catalog_label(session.type_catalog);
            let type_id = session.composer.definition().id().to_string();
            let panel = commit_panel(
                frame,
                area,
                Some(PanelTop {
                    taxonomy: &taxonomy,
                    commit_type: &type_id,
                    branch,
                }),
            );
            review::render(frame, inset_horizontally(panel.content, 1), session);
            let (detail, kind) = match refusal {
                Some(refusal) => (refusal.to_owned(), DetailKind::Blocker),
                None => staged_detail(staged),
            };
            panel.render_status(
                frame,
                &detail,
                kind,
                StatusAction::Hints(&[Hint::new("enter", "commit")]),
            );
        }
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
    branch: Option<&str>,
    staged: usize,
    refusal: Option<&str>,
) {
    render(frame, area, session, branch, staged, refusal);
    if session.stage == Stage::Confirm {
        let inner = crate::ui::layout::popup(
            frame,
            frame.area(),
            crate::ui::components::confirmation_dialog::ConfirmationDialog::SIZE,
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
            Hint::new("←/→", "taxonomy"),
            Hint::new("↑/↓", "move"),
            STAGE,
            Hint::new("enter", "select"),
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
