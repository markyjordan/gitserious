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

/// A clock that stands still until a test moves it. Clones share one time.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct FakeClock(std::rc::Rc<std::cell::Cell<Instant>>);

#[cfg(test)]
impl FakeClock {
    pub(crate) fn advance(&self, by: std::time::Duration) {
        self.0.set(self.0.get() + by);
    }
}

#[cfg(test)]
impl Default for FakeClock {
    fn default() -> Self {
        Self(std::rc::Rc::new(std::cell::Cell::new(Instant::now())))
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.0.get()
    }
}
