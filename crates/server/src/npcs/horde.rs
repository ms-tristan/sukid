//! The horde: it finds a train that stays. The longer the players' train stands at a station with a
//! way out, the more it stirs, then zombies come from the surface in waves, each bigger than the last,
//! down its stairs to the platform. The train gone further, or under no way out, it has to find it
//! again.
//!
//! Players are only told how near it is ([`Horde`]): they hear it, and the lamps falter.

use super::population::{OfTheHorde, Pack};
use crate::settings::ServerSettings;
use crate::trains::PlayersTrain;
use bevy::prelude::*;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use sukid_shared::arena::Arena;
use sukid_shared::horde::Horde;
use sukid_shared::life::Life;
use sukid_shared::npc::NpcKind;
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::train::rail;

/// How long the train stands before the first wave, then between two, in seconds.
const FIRST_WAVE: f32 = 300.0;
const EVERY: f32 = 120.0;
/// How long before a wave players are warned, in seconds.
const WARNING: f32 = 15.0;
/// How often the dread rises, in seconds.
const DREAD_EVERY: f32 = 30.0;
/// How far the train goes to lose the horde, in meters: more than along a platform.
const LOST: f32 = 60.0;
/// How far from every player the horde's zombies left behind are forgotten, in meters.
const FORGOTTEN: f32 = 80.0;
/// How far from the train the way out the horde comes down may be, in meters: at its station.
const NEAR: f32 = 80.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<HordeClock>();
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn((
            Name::new("Horde"),
            Horde::default(),
            Replicate::to_clients(NetworkTarget::All),
        ));
    });
    app.add_systems(
        FixedUpdate,
        (stir, forget).chain().run_if(resource_exists::<Arena>),
    );
}

/// How long the players' train has stood where it is, in seconds, and where.
#[derive(Resource, Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct HordeClock {
    pub stood: f32,
    at: Option<Vec3>,
}

impl HordeClock {
    /// `dt` seconds more with the train `at` a place, if there is one: the wave that comes, if one
    /// does. Far enough from where it stood, the train starts over.
    fn tick(&mut self, at: Option<Vec3>, dt: f32) -> Option<usize> {
        let stays = at
            .zip(self.at)
            .is_some_and(|(at, stood)| at.distance(stood) < LOST);
        if !stays {
            *self = Self { stood: 0.0, at };
        }
        let before = waves(self.stood);
        self.stood += if at.is_some() { dt } else { 0.0 };
        Some(waves(self.stood)).filter(|&wave| wave > before)
    }
}

/// How many waves came in `stood` seconds.
fn waves(stood: f32) -> usize {
    match stood < FIRST_WAVE {
        true => 0,
        false => 1 + ((stood - FIRST_WAVE) / EVERY) as usize,
    }
}

/// How many zombies the `wave`th wave brings to `players` players when `living` of the horde still
/// are: fewer for who is alone, and never more at once than they can face.
fn size(wave: usize, players: usize, living: usize) -> usize {
    (2 * (wave + players)).min((6 + 4 * players).saturating_sub(living))
}

/// What players are told after `stood` seconds.
fn seen(stood: f32) -> Horde {
    Horde {
        dread: ((stood / DREAD_EVERY) as u8).min(Horde::MAX_DREAD),
        coming: waves(stood + WARNING) > waves(stood),
        dark: false,
    }
}

/// Counts how long the train stands, tells the players, and sends the waves: none on a server
/// without zombies.
fn stir(
    time: Res<Time<Fixed>>,
    settings: Res<ServerSettings>,
    arena: Res<Arena>,
    train: PlayersTrain,
    players: Query<(), With<PlayerId>>,
    horde: Query<&Life, With<OfTheHorde>>,
    mut clock: ResMut<HordeClock>,
    mut shown: Query<&mut Horde>,
    mut packs: MessageWriter<Pack>,
) {
    let exit = train
        .place()
        .filter(|_| settings.npcs.of(NpcKind::Zombie) > 0)
        .map(|(middle, _)| rail::point(train.rails(), middle))
        .and_then(|at| Some((at, arena.exit_near(at, NEAR)?)));
    let wave = clock.tick(exit.map(|(at, _)| at), time.delta_secs());
    for mut shown in &mut shown {
        let dark = shown.dark;
        shown.set_if_neq(Horde {
            dark,
            ..seen(clock.stood)
        });
    }
    if let Some((wave, (_, around))) = wave.zip(exit) {
        let living = horde.iter().filter(|life| life.is_alive()).count();
        let count = size(wave, players.iter().count(), living);
        packs.write(Pack {
            around,
            count,
            horde: true,
        });
    }
}

/// The horde's zombies far from every player are gone: the train left them behind.
fn forget(
    clock: Res<HordeClock>,
    horde: Query<(Entity, &Position), With<OfTheHorde>>,
    players: Query<&Position, With<PlayerId>>,
    mut commands: Commands,
) {
    // While the train stands there, they are on their way.
    if clock.stood > FIRST_WAVE {
        return;
    }
    for (zombie, at) in &horde {
        if players
            .iter()
            .all(|player| player.distance(at.0) > FORGOTTEN)
        {
            commands.entity(zombie).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_come_after_a_while_each_bigger_and_warned_of() {
        assert_eq!(waves(FIRST_WAVE - 1.0), 0);
        assert_eq!(waves(FIRST_WAVE), 1);
        assert_eq!(waves(FIRST_WAVE + 2.5 * EVERY), 3);
        assert!(!seen(FIRST_WAVE - WARNING - 1.0).coming);
        assert!(seen(FIRST_WAVE - WARNING + 1.0).coming);
        assert!(!seen(FIRST_WAVE + 1.0).coming);
        assert!(seen(0.0).dread < seen(100.0).dread);
        assert_eq!(seen(1e6).dread, Horde::MAX_DREAD);
        // Alone, fewer; and never too many at once.
        assert_eq!((size(1, 1, 0), size(2, 1, 0), size(1, 4, 0)), (4, 6, 10));
        assert_eq!((size(9, 1, 0), size(9, 1, 6), size(9, 1, 10)), (10, 4, 0));
    }

    #[test]
    fn a_train_loses_the_horde_by_going_on() {
        let mut clock = HordeClock::default();
        assert_eq!(clock.tick(Some(Vec3::ZERO), FIRST_WAVE - 1.0), None);
        // Along the platform, it stays.
        assert_eq!(clock.tick(Some(Vec3::X * 20.0), 1.5), Some(1));
        assert_eq!(clock.tick(Some(Vec3::X * 20.0), 1.5), None);
        assert_eq!(clock.tick(Some(Vec3::X * 70.0), EVERY), None);
        assert_eq!(clock.stood, EVERY);
        // Without players, there is no train, nor horde.
        assert_eq!(clock.tick(None, 1e4), None);
        assert_eq!(clock.stood, 0.0);
    }
}
