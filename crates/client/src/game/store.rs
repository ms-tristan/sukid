//! What works in a department store: its main breaker, whose blades go home with a spark; the steel shutter of its
//! strongroom, whose slats go behind the lintel one after the other; its trolleys (see `store.py` in
//! `tools/blender/fixtures/models/`).

use super::effects::{Effects, Glare};
use super::handcar::{Piece, piece};
use super::trains::{TrainModels, draw_parts};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::uses::SwitchedOff;

/// The breaker's hinge, from the middle of its board, and how far its blades hang out of it, in radians, before it is
/// thrown (see `store.py`).
const HINGE: Vec3 = Vec3::new(0.0, -0.2, 0.1);
const OPEN: f32 = 1.25;
/// How fast they are thrown, in radians per second.
const THROWN: f32 = 6.5;
/// The arc of its blades closing, as long as a blink.
const ARC: Glare = Glare {
    brightness: 1.6,
    range: 9.0,
    burns: 0.03,
    dies: 0.16,
    white: true,
};
/// How many slats the shutter has.
const SLATS: usize = 21;

/// The blades of a breaker: how far out they are.
#[derive(Component)]
struct Knife(f32);

/// A slat of a shutter.
#[derive(Component)]
struct Slat;

/// On a shutter heard rolling up.
#[derive(Component)]
struct Rolling;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (throw, roll)
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

/// Draws the prop `on` is given to, one of the store's.
pub(super) fn draw(on: &mut ChildSpawnerCommands, models: &TrainModels, kind: PropKind) {
    match kind {
        PropKind::Breaker => {
            piece(on, models, Piece::Breaker, Transform::IDENTITY);
            let open =
                Transform::from_translation(HINGE).with_rotation(Quat::from_rotation_x(OPEN));
            on.spawn((Knife(OPEN), open, Visibility::default()))
                .with_children(|on| draw_parts(on, models.piece(Piece::Knife)));
        }
        PropKind::Shutter => {
            let high = kind.definition().shape.size().y;
            for slat in 0..SLATS {
                let up = high * ((slat as f32 + 0.5) / SLATS as f32 - 0.5);
                on.spawn((
                    Slat,
                    Transform::from_xyz(0.0, up, 0.0),
                    Visibility::default(),
                ))
                .with_children(|on| draw_parts(on, models.piece(Piece::Slat)));
            }
        }
        _ => piece(on, models, Piece::Trolley, Transform::IDENTITY),
    }
}

/// The blades of a breaker follow what the server says of it; they strike home with a spark.
fn throw(
    time: Res<Time>,
    breakers: Query<(&GlobalTransform, Has<SwitchedOff>), With<PropKind>>,
    mut knives: Query<(&ChildOf, &mut Knife, &mut Transform)>,
    mut effects: Effects,
    mut commands: Commands,
) {
    for (on, mut knife, mut transform) in &mut knives {
        let Ok((board, is_off)) = breakers.get(on.parent()) else {
            continue;
        };
        let there = if is_off { OPEN } else { 0.0 };
        if knife.0 == there {
            continue;
        }
        let step = THROWN * time.delta_secs();
        knife.0 += (there - knife.0).clamp(-step, step);
        transform.rotation = Quat::from_rotation_x(knife.0);
        if knife.0 == 0.0 {
            let jaws = board.transform_point(HINGE + Vec3::Y * 0.38);
            effects.sparks(jaws, 24);
            effects.light(jaws, ARC, None);
            commands.trigger(PlaySound::new(SoundEffect::PowerUp).at(jaws));
        }
    }
}

/// A shutter going up is heard, and only what is under the lintel is seen of it.
fn roll(
    arena: Res<Arena>,
    moved: Query<(Entity, &PropKind, &Position, &Children, Has<Rolling>), Changed<Position>>,
    mut slats: Query<(&Transform, &mut Visibility), With<Slat>>,
    mut commands: Commands,
) {
    for (shutter, kind, at, children, is_rolling) in &moved {
        if *kind != PropKind::Shutter {
            continue;
        }
        let high = kind.definition().shape.size().y;
        let foot = at.0 - Vec3::Y * (high / 2.0);
        let floor = arena.ground(foot + Vec3::Y * 0.1);
        for child in children {
            if let Ok((slat, mut seen)) = slats.get_mut(*child) {
                let is_under = at.0.y + slat.translation.y < floor + high;
                seen.set_if_neq(match is_under {
                    true => Visibility::Inherited,
                    false => Visibility::Hidden,
                });
            }
        }
        if foot.y > floor + 0.05 && !is_rolling {
            commands.entity(shutter).insert(Rolling);
            commands.trigger(
                PlaySound::new(SoundEffect::Shutter)
                    .at(at.0)
                    .with_speed(0.7),
            );
        }
    }
}
