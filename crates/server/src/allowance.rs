//! How often each client may talk: chat messages, emotes and voice packets.
//!
//! These arrive as messages rather than inputs, so nothing else bounds their rate: without a limit,
//! one client could flood every other with chat lines or voice.

use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use sukid_shared::voice::MAX_PACKETS_PER_SECOND;

pub(crate) fn plugin(app: &mut App) {
    app.register_required_components::<ClientOf, Allowance>();
}

/// What a client may still send, on its link entity.
#[derive(Component, Debug)]
pub(crate) struct Allowance {
    pub chat: Bucket,
    pub emotes: Bucket,
    pub voice: Bucket,
}

impl Default for Allowance {
    fn default() -> Self {
        Self {
            // A few lines in a row, then one a second.
            chat: Bucket::new(5.0, 1.0),
            emotes: Bucket::new(2.0, 1.0),
            // A third of a second ahead of real time, for packets bunched up by the network.
            voice: Bucket::new(12.0, MAX_PACKETS_PER_SECOND),
        }
    }
}

/// A token bucket: holds up to `burst` tokens, refilled at `rate` per second; each message takes
/// one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bucket {
    tokens: f32,
    burst: f32,
    rate: f32,
    /// When it was last refilled, in seconds.
    refilled: f32,
}

impl Bucket {
    fn new(burst: f32, rate: f32) -> Self {
        Self {
            tokens: burst,
            burst,
            rate,
            refilled: 0.0,
        }
    }

    /// Takes a token at `now` (in seconds), if there is one left.
    pub fn take(&mut self, now: f32) -> bool {
        let elapsed = (now - self.refilled).max(0.0);
        self.tokens = (self.tokens + elapsed * self.rate).min(self.burst);
        self.refilled = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_allow_a_burst_then_their_rate() {
        let mut bucket = Bucket::new(3.0, 2.0);
        let allowed = (0..10).filter(|_| bucket.take(0.0)).count();
        assert_eq!(allowed, 3);
        assert!(!bucket.take(0.4));
        assert!(bucket.take(0.5));
        // A long silence doesn't save more than a burst.
        let allowed = (0..10).filter(|_| bucket.take(100.0)).count();
        assert_eq!(allowed, 3);
    }
}
