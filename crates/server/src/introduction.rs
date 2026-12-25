//! The introduction, on a map that has one (see [`sukid_shared::introduction`]): players without a
//! save wake there, on their cradles, until its car leaves with one of them (see
//! [`crate::trains`]). The dead come back at the furthest camp any of them reached, so that nobody
//! climbs all of it again, nor waits below.
//!
//! Its levers are pulled for good (see [`crate::items`]): one opens the way up, the other sets the
//! car down, whose landing brings down the door of those who were shut in there.

use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::doors::Door;
use sukid_shared::introduction::{
    CAMP, CAMPS, CAR, CRADLES, FIRST_ROBOT, LAIR, Levers, MARKS, MOUNT_MARKS, Site,
};
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::paint::{Canvas, Paint, Splat};
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::protocol::{Heading, PlayerId, Position};
use sukid_shared::ragdoll::{Corpse, Remains};
use sukid_shared::train::{Car, CarPlace};

use crate::doors::Opening;
use crate::npcs::{Brains, Noise, NpcSpawn, Placed};
use crate::ragdolls::Fallen;
use crate::settings::ServerSettings;
use crate::trains::Landed;

/// How far the door coming down is heard, in meters: by those behind it, who come to the car.
const RACKET: f32 = 50.0;

/// How far the introduction went.
#[derive(Resource, Default)]
pub(crate) struct Introduction {
    /// How many players woke in it.
    woken: usize,
    /// The furthest camp a player reached.
    camp: Option<usize>,
    /// Whether its car left it: nobody wakes there anymore.
    pub(crate) left: bool,
}

/// On the players who woke in the introduction, until they have a train of their own.
#[derive(Component)]
pub(crate) struct Introduced;

impl Introduction {
    /// Where the next player wakes, if it does in the introduction.
    pub(crate) fn cradle(&mut self, arena: &Arena) -> Option<Vec3> {
        let site = arena.introduction().filter(|_| !self.left)?;
        let cradle = CRADLES[self.woken % CRADLES.len()];
        self.woken += 1;
        Some(site.at(cradle))
    }

    /// Where a player who died in the introduction comes back.
    pub(crate) fn camp(&self, arena: &Arena) -> Option<Vec3> {
        let camp = self.camp.map_or(CRADLES[0], |camp| CAMPS[camp]);
        Some(arena.introduction()?.at(camp))
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Introduction>();
    app.add_systems(
        PreUpdate,
        set_up.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(Update, smear.run_if(resource_exists::<Arena>));
    app.add_systems(
        FixedUpdate,
        (reach_camps, open_the_way, let_them_out)
            .after(PlayerMovementSystems)
            .run_if(resource_exists::<Arena>),
    );
}

/// Its levers, not pulled yet, and the body of the first robot, by the engine it dragged.
fn set_up(
    arena: Res<Arena>,
    old: Query<Entity, With<Levers>>,
    mut introduction: ResMut<Introduction>,
    mut commands: Commands,
) {
    *introduction = Introduction::default();
    for levers in &old {
        commands.entity(levers).despawn();
    }
    let Some(site) = arena.introduction() else {
        return;
    };
    commands.spawn((
        Name::new("Levers"),
        Levers::default(),
        Replicate::to_clients(NetworkTarget::All),
    ));
    Fallen {
        corpse: Corpse {
            // Newer than any other (see `combat::kill`): it stays, whoever dies.
            id: u32::MAX,
            of: Remains::Player(PeerId::Server),
        },
        feet: site.at(FIRST_ROBOT),
        facing: Quat::from_rotation_y(site.yaw(core::f32::consts::FRAC_PI_2)),
        velocity: Vec3::ZERO,
        push: None,
    }
    .spawn(&mut commands);
}

/// What the first robot smeared, on the walls and on the car.
fn smear(
    arena: Res<Arena>,
    canvas: Query<Entity, Added<Canvas>>,
    cars: Query<(Entity, &CarPlace), Added<Car>>,
    introduction: Res<Introduction>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    let mut splat = |on, at, direction, paint| {
        let splat = Splat {
            on,
            at,
            direction,
            paint,
        };
        commands.spawn((splat, Replicate::to_clients(NetworkTarget::All)));
    };
    for canvas in &canvas {
        for (at, direction, paint) in MARKS {
            splat(canvas, site.at(at), site.along(direction), paint);
        }
    }
    for (car, place) in &cars {
        if !introduction.left && site.contains(place.position) {
            for (at, direction) in MOUNT_MARKS {
                splat(car, at, direction, Paint::Yellow);
            }
        }
    }
}

fn reach_camps(
    arena: Res<Arena>,
    players: Query<(&Position, &Life), With<Introduced>>,
    mut introduction: ResMut<Introduction>,
) {
    let Some(site) = arena.introduction().filter(|_| !players.is_empty()) else {
        return;
    };
    let reached = players
        .iter()
        .filter(|(_, life)| life.is_alive())
        .filter_map(|(feet, _)| {
            CAMPS
                .iter()
                .rposition(|&camp| site.at(camp).distance(feet.0) < CAMP)
        })
        .max();
    if reached > introduction.camp {
        introduction.camp = reached;
    }
}

/// Swings the `index`th of the doors the levers open away from `from`.
fn swing(
    arena: &Arena,
    site: Site,
    index: usize,
    from: Vec3,
    doors: &mut Query<(&Door, &mut Opening)>,
) {
    let Some(at) = site.door(arena, index) else {
        return;
    };
    let hung = doors.iter_mut().find(|(door, _)| usize::from(door.0) == at);
    if let (Some((_, mut opening)), Some(doorway)) = (hung, arena.doors().get(at)) {
        opening.swing(doorway, from);
    }
}

/// The first lever opens the stairs up to the depot.
fn open_the_way(
    arena: Res<Arena>,
    levers: Query<&Levers, Changed<Levers>>,
    mut doors: Query<(&Door, &mut Opening)>,
) {
    if let Some(site) = arena.introduction()
        && levers.iter().any(|levers| levers.is_pulled(0))
    {
        swing(&arena, site, 0, site.at(CAMPS[1]), &mut doors);
    }
}

/// The car lands, a door comes down: whoever was shut in comes out, one more for each teammate.
fn let_them_out(
    arena: Res<Arena>,
    settings: Res<ServerSettings>,
    brains: Res<Brains>,
    mut landed: MessageReader<Landed>,
    players: Query<(), With<PlayerId>>,
    mut doors: Query<(&Door, &mut Opening)>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    for _ in landed.read() {
        swing(&arena, site, 1, site.at(LAIR[0]), &mut doors);
        noises.write(Noise {
            at: site.at(Vec3::X * CAR),
            reach: RACKET,
        });
        if settings.npcs.of(NpcKind::Zombie) == 0 {
            continue;
        }
        let looks = NpcKind::Zombie.definition().variants.max(1);
        for (index, &at) in LAIR.iter().take(1 + players.iter().count()).enumerate() {
            let zombie = NpcSpawn {
                npc: Npc {
                    kind: NpcKind::Zombie,
                    variant: rand::random::<u8>() % looks,
                },
                feet: site.at(at),
                heading: Heading::new(site.yaw(core::f32::consts::FRAC_PI_2)),
                seed: index as u64 + 1,
            };
            if let Some(zombie) = zombie.spawn(&brains, &mut commands) {
                commands.entity(zombie).insert(Placed);
            }
        }
    }
}
