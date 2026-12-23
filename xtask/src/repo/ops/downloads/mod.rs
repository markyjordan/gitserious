//! The install count the README's downloads badge shows, published on the `status` branch.

mod fetch;
mod publish;
#[cfg(test)]
mod tests;

pub use publish::{Status, publish};
