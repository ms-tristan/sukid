//! When a player jumps, and how high: the timing that makes jumps forgiving and controllable.
//!
//! - Coyote time: a player who walks off an edge can still jump for a moment, as if it hadn't.
//! - Jump buffering: a press shortly before landing jumps as soon as the player lands.
//! - Variable height: letting the button go while going up cuts the jump short, so a tap hops and
//!   a hold jumps high.
//!
//! Part of the movement rules (see [`crate::player::step`]): it counts ticks, not seconds, so it
//! stays deterministic. Holding the button still jumps again on landing, as before.

use crate::config::TICK_RATE_HZ;
use crate::protocol::JumpTiming;

/// How long a player can still jump after walking off an edge, in ticks: about 0.1 s.
pub const COYOTE_TICKS: u8 = 6;
/// How long a press in the air is remembered, to jump on landing, in ticks: about 0.1 s.
pub const BUFFER_TICKS: u8 = 6;
/// What is left of the upward speed when the button is let go during a rise: a tap rises about a
/// quarter as high as a held jump.
pub const RELEASE_CUT: f32 = 0.5;

const _: () = assert!(COYOTE_TICKS as u64 * 1000 / TICK_RATE_HZ >= 90);
const _: () = assert!(BUFFER_TICKS as u64 * 1000 / TICK_RATE_HZ >= 90);

impl JumpTiming {
    /// Whether a player jumps this tick: on the ground or within coyote time, with the button held
    /// or pressed shortly before.
    pub fn jumps(&self, held: bool, grounded: bool) -> bool {
        (grounded || self.coyote > 0) && (held || self.buffer > 0)
    }

    /// The timing after a tick, with the button `held` or not, on the ground or not, and whether
    /// the player `jumped` during the tick. A jump uses up both the coyote time and the buffer: a
    /// single press never jumps twice.
    pub fn next(self, held: bool, grounded: bool, jumped: bool) -> Self {
        let pressed = held && !self.held;
        let (coyote, buffer) = if jumped {
            (0, 0)
        } else if grounded {
            (COYOTE_TICKS, 0)
        } else if pressed {
            (self.coyote.saturating_sub(1), BUFFER_TICKS)
        } else {
            (self.coyote.saturating_sub(1), self.buffer.saturating_sub(1))
        };
        Self {
            coyote,
            buffer,
            held,
        }
    }

    /// The vertical velocity once the jump is cut short: on the tick the button is let go while
    /// going up, or at once for a jump started from a buffered tap, already let go.
    pub fn cut(&self, held: bool, jumped: bool, vertical_velocity: f32) -> f32 {
        let released = !held && (self.held || jumped);
        if released && vertical_velocity > 0.0 {
            vertical_velocity * RELEASE_CUT
        } else {
            vertical_velocity
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking_off_an_edge_leaves_a_moment_to_jump() {
        let on_ground = JumpTiming::default().next(false, true, false);
        let mut timing = on_ground;
        for _ in 0..COYOTE_TICKS {
            assert!(timing.jumps(true, false));
            timing = timing.next(false, false, false);
        }
        assert!(!timing.jumps(true, false));
    }

    #[test]
    fn a_jump_uses_up_the_coyote_time_and_the_buffer() {
        let on_ground = JumpTiming::default().next(false, true, false);
        let jumped = on_ground.next(true, true, true);
        assert_eq!((jumped.coyote, jumped.buffer), (0, 0));
        // In the air, holding or pressing again doesn't jump.
        assert!(!jumped.jumps(true, false));
        let released = jumped.next(false, false, false);
        let pressed = released.next(true, false, false);
        assert!(!pressed.jumps(true, false));
    }

    #[test]
    fn a_press_just_before_landing_jumps_on_landing() {
        let falling = JumpTiming::default();
        // A tap: pressed for a tick, then let go.
        let mut timing = falling.next(true, false, false).next(false, false, false);
        for _ in 1..BUFFER_TICKS {
            assert!(timing.jumps(false, true));
            timing = timing.next(false, false, false);
        }
        assert!(!timing.jumps(false, true));
        // Holding the button jumps on landing, however long ago it was pressed.
        assert!(timing.jumps(true, true));
    }

    #[test]
    fn letting_go_during_a_rise_cuts_the_jump_once() {
        let holding = JumpTiming {
            held: true,
            ..JumpTiming::default()
        };
        assert_eq!(holding.cut(false, false, 6.0), 6.0 * RELEASE_CUT);
        assert_eq!(holding.cut(true, false, 6.0), 6.0);
        // Falling, or already let go: nothing to cut.
        assert_eq!(holding.cut(false, false, -3.0), -3.0);
        let released = holding.next(false, false, false);
        assert_eq!(released.cut(false, false, 3.0), 3.0);
        // A buffered tap, already let go when the jump starts, hops.
        assert_eq!(released.cut(false, true, 8.0), 8.0 * RELEASE_CUT);
    }
}
