//! What players take out of the zombies they killed: parts of their works, which the merchant is paid with.
//! A body has one, or a few of the kinds that are harder to kill, and gives them all at once to who holds the pick-up button on it long enough, with a noise.

use crate::npcs::Noise;
use crate::players::PlayerActionSystems;
use crate::props::PropSpawn;
use crate::ragdolls::Bodies;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::items::{ItemKind, Loaded, Salvage};
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Actions, PlayerId, PlayerInput, Position, Stance};
use sukid_shared::ragdoll::Corpse;

/// How long a body takes to strip, in seconds, and how far it is heard by creatures, in meters.
const STRIPS: f32 = 3.0;
const HEARD: f32 = 14.0;
/// How fast the part comes out, upwards, in meters per second.
const OUT: f32 = 1.6;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, strip.in_set(PlayerActionSystems));
}

/// What players work at, holding the pick-up button on it.
#[derive(SystemParam)]
pub(crate) struct Toil<'w, 's> {
    caster: PropCaster<'w, 's>,
    players: Query<
        'w,
        's,
        (
            &'static ActionState<PlayerInput>,
            &'static Position,
            &'static Stance,
            &'static Life,
        ),
        With<PlayerId>,
    >,
}

impl Toil<'_, '_> {
    /// The prop each of them is at.
    pub fn props(&self) -> impl Iterator<Item = Entity> {
        (self.players.iter())
            .filter(|(input, .., life)| {
                life.is_alive() && input.0.actions().contains(Actions::PICK_UP)
            })
            .filter_map(|(input, feet, stance, _)| {
                let eye = player::eye_position(feet.0, *stance);
                Some(self.caster.target(eye, input.0.aim())?.entity)
            })
    }
}

/// Players holding the pick-up button on a body with a part left in it get it out, together all the faster.
fn strip(
    time: Res<Time<Fixed>>,
    toil: Toil,
    bodies: Bodies,
    mut left: Query<(Entity, &Corpse, &Position, &mut Salvage)>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    for part in toil.props() {
        let Some(body) = bodies.of(part) else {
            continue;
        };
        let Some((root, corpse, at, mut salvage)) =
            (left.iter_mut()).find(|(_, corpse, ..)| corpse.id == body)
        else {
            continue;
        };
        let before = salvage.0;
        salvage.0 += time.delta_secs() / STRIPS;
        if (before * Salvage::PULLS).floor() < (salvage.0 * Salvage::PULLS).floor() {
            noises.write(Noise {
                at: at.0,
                reach: HEARD,
            });
        }
        // Two players at it finish it once.
        if before < 1.0 && salvage.0 >= 1.0 {
            commands.entity(root).try_remove::<Salvage>();
            let spawn = PropSpawn {
                velocity: Vec3::Y * OUT,
                ..PropSpawn::new(PropKind::Item(ItemKind::Part), at.0 + Vec3::Y * 0.3)
            };
            commands.spawn((spawn.bundle(), Loaded(corpse.of.parts())));
        }
    }
}
