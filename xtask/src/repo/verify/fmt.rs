//! Formatting check (`cargo xtask verify fmt`).

use super::gate::Checkout;

pub(super) fn run(checkout: &Checkout<'_>) -> Result<(), String> {
    checkout.cargo.fmt_check()
}
