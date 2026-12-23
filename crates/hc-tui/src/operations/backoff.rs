//! Pauses between compare-and-swap attempts. Writers that lose to each other
//! and retry at once keep colliding; random, growing pauses spread them out.
use std::hash::{BuildHasher, RandomState};
use std::time::Duration;
use tokio::time::Instant;

/// How long a write keeps retrying. An action's own deadline is longer, so
/// a lost race is reported as one and not as a timeout.
const RETRY_FOR: Duration = Duration::from_secs(3);
const FIRST: Duration = Duration::from_millis(4);
const LONGEST: Duration = Duration::from_millis(100);

pub(crate) struct Backoff {
    until: Instant,
    longest: Duration,
}

impl Backoff {
    pub(crate) fn new() -> Self {
        Self {
            until: Instant::now() + RETRY_FOR,
            longest: FIRST,
        }
    }

    /// Waits before the next attempt; `false` once there is no time for one.
    pub(crate) async fn pause(&mut self) -> bool {
        // A fresh `RandomState` hashes the same input differently each time.
        let share = RandomState::new().hash_one(0_u8) as u32;
        let wait = self.longest.mul_f64(f64::from(share) / f64::from(u32::MAX));
        self.longest = (self.longest * 2).min(LONGEST);
        if Instant::now() + wait >= self.until {
            return false;
        }
        tokio::time::sleep(wait).await;
        true
    }
}
