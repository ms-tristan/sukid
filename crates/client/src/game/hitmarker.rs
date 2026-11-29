//! The hitmarker: four little diagonal ticks round the crosshair when a shot of the player hurts
//! someone, white for a hit and red for the shot that kills.
//!
//! The server tells the shooter, and only the shooter, that a shot landed ([`HitConfirmed`]): the
//! target's health only shows up a moment later, and says nothing of who hurt it. The ticks are
//! small squares, as the rest of the picture: it is drawn at 448 lines, where a rotated line would
//! blur. They stay for a moment and are gone, and start a little wider, as if struck.

use super::GameState;
use crate::ui::{self, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use lightyear::prelude::{Client, MessageReceiver};
use sukid_shared::hits::{HitConfirmed, Outcome};

/// How long the marker stays after a hit, and after a kill, in seconds.
const HURT_TIME: f32 = 0.18;
const KILL_TIME: f32 = 0.45;
/// For this long after a hit, the marker is wider, in seconds, and by how much.
const STRIKE_TIME: f32 = 0.05;
const STRIKE_SCALE: f32 = 1.6;
/// The size of a square, in pixels, how far from the middle the nearest one of a tick is, and how
/// many squares make a tick.
const SQUARE: f32 = 2.0;
const GAP: f32 = 5.0;
const SQUARES_PER_TICK: usize = 3;
/// The four ticks, as the side of the middle they are on, horizontally and vertically.
const DIAGONALS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Playing), spawn);
    app.add_systems(
        Update,
        (receive, animate)
            .chain()
            .run_if(in_state(GameState::Playing)),
    );
}

/// The marker as a whole: what the last hit was, and how long ago.
#[derive(Component, Debug)]
struct Hitmarker {
    /// Seconds since the last hit, which the marker shows until it is [`Self::lifetime`].
    age: f32,
    outcome: Outcome,
}

impl Hitmarker {
    /// A marker that is not showing.
    fn idle() -> Self {
        Self {
            age: f32::MAX,
            outcome: Outcome::Hurt,
        }
    }

    fn lifetime(&self) -> f32 {
        match self.outcome {
            Outcome::Hurt => HURT_TIME,
            Outcome::Killed => KILL_TIME,
        }
    }

    fn is_showing(&self) -> bool {
        self.age < self.lifetime()
    }

    /// Takes a confirmation in. A kill isn't taken back by a hit that comes just after it.
    fn hit(&mut self, outcome: Outcome) {
        if !(self.is_showing() && self.outcome == Outcome::Killed) {
            self.outcome = outcome;
        }
        self.age = 0.0;
    }

    /// How much wider than usual the marker is now: struck, then settled.
    fn scale(&self) -> f32 {
        if self.age < STRIKE_TIME {
            STRIKE_SCALE
        } else {
            1.0
        }
    }

    fn color(&self) -> Color {
        match self.outcome {
            Outcome::Hurt => palette::TEXT,
            Outcome::Killed => palette::ERROR,
        }
    }
}

/// One square of a tick.
#[derive(Component)]
struct Square;

fn spawn(mut commands: Commands) {
    let squares: Vec<_> = DIAGONALS
        .into_iter()
        .flat_map(|(side, above)| {
            (0..SQUARES_PER_TICK).map(move |step| {
                let from_middle = GAP + step as f32 * SQUARE;
                (
                    Square,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(side * from_middle - SQUARE / 2.0),
                        top: px(above * from_middle - SQUARE / 2.0),
                        width: px(SQUARE),
                        height: px(SQUARE),
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                    // Readable on bright and dark backgrounds alike.
                    Outline::new(px(1), px(0), Color::BLACK),
                )
            })
        })
        .collect();
    commands
        .spawn((
            Name::new("Hitmarker"),
            DespawnOnExit(GameState::Playing),
            ui::screen(),
            Pickable::IGNORE,
        ))
        .with_child((
            // A dot of no size, in the middle of the picture, as the crosshair's.
            Hitmarker::idle(),
            Node {
                width: px(0),
                height: px(0),
                ..default()
            },
            Visibility::Hidden,
            UiTransform::default(),
            Children::spawn(SpawnIter(squares.into_iter())),
        ));
}

/// Takes in the hits the server tells about.
fn receive(
    mut receivers: Query<&mut MessageReceiver<HitConfirmed>, With<Client>>,
    mut marker: Single<&mut Hitmarker>,
) {
    for mut receiver in &mut receivers {
        for HitConfirmed { outcome } in receiver.receive() {
            marker.hit(outcome);
        }
    }
}

/// Shows the marker while it is young, struck and then settled.
fn animate(
    time: Res<Time>,
    marker: Single<(&mut Hitmarker, &mut Visibility, &mut UiTransform)>,
    mut squares: Query<&mut BackgroundColor, With<Square>>,
) {
    let (mut marker, mut visibility, mut transform) = marker.into_inner();
    if marker.is_showing() {
        marker.age += time.delta_secs();
    }
    let shown = if marker.is_showing() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    visibility.set_if_neq(shown);
    transform.scale = Vec2::splat(marker.scale());
    for mut square in &mut squares {
        square.set_if_neq(BackgroundColor(marker.color()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_shows_for_a_moment_and_a_kill_for_longer() {
        let mut marker = Hitmarker::idle();
        assert!(!marker.is_showing());
        marker.hit(Outcome::Hurt);
        assert!(marker.is_showing());
        marker.age = HURT_TIME + 0.01;
        assert!(!marker.is_showing());
        marker.hit(Outcome::Killed);
        marker.age = HURT_TIME + 0.01;
        assert!(marker.is_showing(), "a kill stays longer than a hit");
        marker.age = KILL_TIME + 0.01;
        assert!(!marker.is_showing());
    }

    #[test]
    fn a_hit_just_after_a_kill_does_not_take_the_kill_back() {
        let mut marker = Hitmarker::idle();
        marker.hit(Outcome::Killed);
        marker.age = 0.1;
        marker.hit(Outcome::Hurt);
        assert_eq!(marker.outcome, Outcome::Killed);
        assert_eq!(marker.age, 0.0, "but the marker starts again");
        // Once the kill's marker is gone, a hit is a hit.
        marker.age = KILL_TIME + 1.0;
        marker.hit(Outcome::Hurt);
        assert_eq!(marker.outcome, Outcome::Hurt);
    }

    #[test]
    fn the_marker_is_struck_wide_and_then_settles() {
        let mut marker = Hitmarker::idle();
        marker.hit(Outcome::Hurt);
        assert!(marker.scale() > 1.0);
        marker.age = STRIKE_TIME + 0.01;
        assert_eq!(marker.scale(), 1.0);
    }

    #[test]
    fn a_kill_is_red_and_a_hit_is_not() {
        let mut marker = Hitmarker::idle();
        marker.hit(Outcome::Hurt);
        let hit = marker.color();
        marker.age = KILL_TIME + 1.0;
        marker.hit(Outcome::Killed);
        assert_ne!(marker.color(), hit);
    }
}
