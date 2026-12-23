//! Workspace test and doctest check (`cargo xtask verify test`).

use super::gate::Checkout;

pub(super) fn run(checkout: &Checkout<'_>) -> Result<(), String> {
    checkout.cargo.test(checkout.target)
}
