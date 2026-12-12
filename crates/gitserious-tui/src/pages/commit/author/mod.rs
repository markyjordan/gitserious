mod citation_picker;
pub(super) mod components;
mod composer;
mod render;
mod review;
mod state;
#[cfg(test)]
mod tests;
mod type_picker;

pub(crate) use render::{STAGE, hints, render, render_confirmation};
pub(crate) use state::{AuthoringOutcome, AuthoringSession, Stage};

/// A project context over the built-in taxonomies, with no type chosen.
#[cfg(test)]
pub(crate) fn built_in_context() -> Result<gitserious_app::CommitAuthoringContext, String> {
    let taxonomies = gitserious_core::built_in_taxonomies();
    gitserious_app::CommitAuthoringContext::new(taxonomies.to_vec(), taxonomies[0].id(), None)
}
