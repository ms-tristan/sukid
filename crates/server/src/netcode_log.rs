//! Tells the operator why connections fail, without letting strangers flood the log.
//!
//! Netcode warns about every packet it rejects, junk included, so its own lines are filtered out
//! (see `main.rs`). The same errors arrive as [`NetcodeServerError`] messages: they are counted
//! here, and each kind is reported at most once per [`REPORT_INTERVAL`].

use bevy::prelude::*;
use core::time::Duration;
use lightyear::netcode::{Error, NetcodeServerError};

/// The shortest time between two lines about the same kind of problem.
const REPORT_INTERVAL: Duration = Duration::from_secs(10);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, report_errors);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    ServerFull,
    AlreadyInUse,
    ClockWentBackwards,
    Rejected,
}

impl Problem {
    const COUNT: usize = 4;

    /// `None` for what isn't a problem.
    fn of(error: &Error) -> Option<Self> {
        match error {
            // Late packets of clients that are gone: netcode itself only logs them for debugging.
            Error::Ignored(_) => None,
            Error::ServerIsFull(_) => Some(Self::ServerFull),
            Error::ConnectTokenInUse(_) | Error::ClientIdInUse(_) => Some(Self::AlreadyInUse),
            Error::SystemTime(_) => Some(Self::ClockWentBackwards),
            _ => Some(Self::Rejected),
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::ServerFull => "Refused a player: the server is full",
            Self::AlreadyInUse => "Refused a connection: its token or client id is already in use",
            Self::ClockWentBackwards => "The system clock went backwards",
            Self::Rejected => "Rejected packets (junk, or from a client this server can't accept)",
        }
    }
}

/// One kind of problem since its last line.
#[derive(Default)]
struct Tally {
    count: u32,
    /// The last error of the kind, as an example.
    example: String,
    reported: Option<Duration>,
}

impl Tally {
    /// How many occurrences to report at `now`, if it's time for a line.
    fn take(&mut self, now: Duration) -> Option<u32> {
        let too_soon = self
            .reported
            .is_some_and(|last| now.saturating_sub(last) < REPORT_INTERVAL);
        if self.count == 0 || too_soon {
            return None;
        }
        self.reported = Some(now);
        Some(core::mem::take(&mut self.count))
    }
}

fn report_errors(
    time: Res<Time<Real>>,
    mut errors: MessageReader<NetcodeServerError>,
    mut tallies: Local<[(Option<Problem>, Tally); Problem::COUNT]>,
) {
    for NetcodeServerError { error, .. } in errors.read() {
        let Some(problem) = Problem::of(error) else {
            continue;
        };
        let (kind, tally) = &mut tallies[problem as usize];
        *kind = Some(problem);
        // Formatting costs: only the first of a batch is kept, not each packet of a flood.
        if tally.count == 0 {
            tally.example = error.to_string();
        }
        tally.count = tally.count.saturating_add(1);
    }
    for (kind, tally) in tallies.iter_mut() {
        if let Some(problem) = *kind
            && let Some(count) = tally.take(time.elapsed())
        {
            warn!(
                "{} ({count} since the last report, e.g. {})",
                problem.describe(),
                tally.example
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_makes_one_line_per_interval() {
        let mut tally = Tally::default();
        let mut lines = Vec::new();
        // A thousand errors a second for 25 seconds.
        for millisecond in 0..25_000 {
            tally.count += 1;
            lines.extend(tally.take(Duration::from_millis(millisecond)));
        }
        assert_eq!(lines, [1, 10_000, 10_000]);
        // What is left is reported once the interval has passed, and then nothing is.
        assert_eq!(tally.take(Duration::from_secs(25)), None);
        assert_eq!(tally.take(Duration::from_secs(30)), Some(4_999));
        assert_eq!(tally.take(Duration::from_secs(60)), None);
    }
}
