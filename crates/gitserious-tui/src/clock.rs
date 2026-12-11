//! Time as pages read it, so a page that waits can be tested without waiting.

use std::time::Instant;

pub(crate) trait Clock {
    fn now(&self) -> Instant;
}

pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A clock that stands still.
#[cfg(test)]
pub(crate) struct FakeClock(Instant);

#[cfg(test)]
impl Default for FakeClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.0
    }
}
