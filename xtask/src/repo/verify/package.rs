//! Release build and package listing check (`cargo xtask verify package`).

use super::gate::Checkout;

pub(super) fn run(checkout: &Checkout<'_>) -> Result<(), String> {
    checkout.cargo.package()
}
