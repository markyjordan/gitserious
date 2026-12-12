use gitserious_app::{NodeRef, TaxonomyOrigin};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use super::outline::{self, Row};
use crate::pages::config::ConfigCommand;
use crate::shell::PaletteItem;
use crate::ui::chrome::frame::Hint;

/// What the selected NAV row lets the user do, in footer order. The footer hints each offer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Offer {
    Open,
    Close,
    /// Enter on the new taxonomy row.
    NewTaxonomy,
    /// Enter on an add type or add property row.
    Add,
    Fork,
    Edit,
    Copy,
    Delete,
    Reorder,
}

impl Offer {
    pub(super) const fn hint(self) -> Hint {
        let (key, action) = match self {
            Self::Open => ("enter", "open"),
            Self::Close => ("enter", "close"),
            Self::NewTaxonomy => ("enter", "new"),
            Self::Add => ("enter", "add"),
            Self::Fork => ("f", "fork"),
            Self::Edit => ("e", "edit"),
            Self::Copy => ("c", "copy property to other types"),
            Self::Delete => ("d", "delete"),
            Self::Reorder => ("alt+↑/↓", "reorder"),
        };
        Hint::new(key, action)
    }

    /// The palette's commands for the offer on `row`, each beside the key its hint names and
    /// pressing that key. Reorder lists a move each way.
    pub(super) fn palette_items(self, row: Row<'_>) -> Vec<PaletteItem<ConfigCommand>> {
        let kind = match row {
            Row::Node(NodeRef::Taxonomy(_)) | Row::NewTaxonomy => "taxonomy",
            Row::Node(NodeRef::Type { .. }) | Row::AddType(_) => "type",
            Row::Node(NodeRef::Property { .. }) | Row::AddProperty(..) => "property",
        };
        let keyed = |label: String, code| {
            PaletteItem::new(label, ConfigCommand::press(code, KeyModifiers::NONE))
                .with_key(self.hint().key)
        };
        let item = match self {
            Self::Open => keyed(format!("Open {kind}"), KeyCode::Enter),
            Self::Close => keyed(format!("Close {kind}"), KeyCode::Enter),
            Self::NewTaxonomy => keyed(format!("New {kind}"), KeyCode::Enter),
            Self::Add => keyed(format!("Add {kind}"), KeyCode::Enter),
            Self::Fork => keyed(format!("Fork {kind}"), KeyCode::Char('f')),
            Self::Edit => keyed(format!("Edit {kind}"), KeyCode::Char('e')),
            Self::Copy => keyed("Copy property to other types".into(), KeyCode::Char('c')),
            Self::Delete => keyed(format!("Delete {kind}"), KeyCode::Char('d')),
            Self::Reorder => {
                return [
                    ("up", "alt+↑", KeyCode::Up),
                    ("down", "alt+↓", KeyCode::Down),
                ]
                .into_iter()
                .map(|(way, key, code)| {
                    PaletteItem::new(
                        format!("Move {kind} {way}"),
                        ConfigCommand::press(code, KeyModifiers::ALT),
                    )
                    .with_key(key)
                })
                .collect();
            }
        };
        vec![item]
    }
}

/// The offers of `row` in NAV. `open` says whether the row's node is expanded.
pub(super) fn offers(row: Row<'_>, read_only: bool, open: bool) -> Vec<Offer> {
    let toggle = || {
        outline::has_children(row, read_only).then_some(if open {
            Offer::Close
        } else {
            Offer::Open
        })
    };
    let node = match row {
        Row::NewTaxonomy => return vec![Offer::NewTaxonomy],
        Row::AddType(_) | Row::AddProperty(..) => return vec![Offer::Add],
        Row::Node(_) if read_only => return toggle().into_iter().collect(),
        Row::Node(node) => node,
    };
    let custom = node.taxonomy().origin() == TaxonomyOrigin::Custom;
    let movable = match node {
        NodeRef::Taxonomy(_) => false,
        NodeRef::Type { taxonomy, .. } => taxonomy.types().len() > 1,
        NodeRef::Property { commit_type, .. } => commit_type.properties().len() > 1,
    };
    let reorder = (custom && movable).then_some(Offer::Reorder);
    if custom && matches!(node, NodeRef::Property { .. }) {
        return [Offer::Edit, Offer::Copy, Offer::Delete]
            .into_iter()
            .chain(reorder)
            .collect();
    }
    let mut offers: Vec<Offer> = toggle().into_iter().collect();
    offers.push(Offer::Fork);
    if custom {
        offers.extend([Offer::Edit, Offer::Delete]);
    }
    offers.extend(reorder);
    offers
}
