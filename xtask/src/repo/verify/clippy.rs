//! Clippy lint check (`cargo xtask verify lint`).

use super::gate::Checkout;

pub(super) fn run(checkout: &Checkout<'_>) -> Result<(), String> {
    checkout.cargo.clippy()
}
