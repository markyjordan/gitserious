//! The Homebrew handoff of a stable release: its formula, the check that the GitHub
//! Release is the one the bundle was built for, and the tap pull request.

mod formula;
mod tap;
#[cfg(test)]
mod tests;

pub use tap::{Handoff, Identity, handoff, validate};
