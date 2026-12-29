//! The introduction, on a map that has one (see [`sukid_shared::introduction`]): players wake there, in
//! its old chargers, until theirs has power. The dead come back at the furthest camp any of them reached, so that
//! nobody climbs all of it again, nor waits below, then at that charger (see [`crate::trains::Berths`]). The car
//! that leaves with one of them is their train from then on (see [`crate::trains::Home`]).
//!
//! Its levers are pulled for good (see [`crate::items`]): one opens the way up, the other sets the
//! car down, whose landing brings down the door of those who were shut in there.

use bevy::prelude::*;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use sukid_shared::arena::Arena;
use sukid_shared::doors::Door;
use sukid_shared::introduction::{
    CAMP, CAMPS, CAR, CRADLES, CROSS, FIRST_ROBOT, LAIR, Levers, Site,
};
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::paint::{Canvas, Paint, Splat};
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::protocol::{Heading, PlayerId, Position, Traversal};
use sukid_shared::ragdoll::{Corpse, Remains};

use crate::doors::Opening;
use crate::npcs::{Brains, Noise, NpcSpawn, Placed};
use crate::paint::stretch_canvas;
use crate::ragdolls::Fallen;
use crate::settings::ServerSettings;
use crate::trains::{Berth, Home, Landed};

/// How far the door coming down is heard, in meters: by those behind it, who come to the car.
const RACKET: f32 = 50.0;

/// How far the introduction went.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub(crate) struct Introduction {
    /// How many players woke in it.
    woken: usize,
    /// The furthest camp a player reached.
    camp: Option<usize>,
}

impl Introduction {
    /// Where the next player wakes, if there is an introduction.
    pub(crate) fn cradle(&mut self, arena: &Arena) -> Option<Berth> {
        let site = arena.introduction()?;
        let cradle = CRADLES[self.woken % CRADLES.len()];
        self.woken += 1;
        Some(Berth {
            heading: Heading::new(site.yaw(core::f32::consts::FRAC_PI_2)),
            traversal: Traversal::Undocking(0),
            ..Berth::standing(site.at(cradle))
        })
    }

    /// Where a player who died in the introduction comes back.
    pub(crate) fn camp(&mut self, arena: &Arena) -> Option<Berth> {
        match self.camp.and_then(|camp| CAMPS.get(camp)) {
            Some(&camp) => Some(Berth::standing(arena.introduction()?.at(camp))),
            None => self.cradle(arena),
        }
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Introduction>();
    app.add_systems(
        PreUpdate,
        (set_up, smear.after(stretch_canvas)).run_if(resource_exists_and_changed::<Arena>),
    );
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

/// The first robot's cross, on the lair's wall.
fn smear(arena: Res<Arena>, canvas: Query<Entity, With<Canvas>>, mut commands: Commands) {
    let Some(site) = arena.introduction() else {
        return;
    };
    for on in &canvas {
        for (at, direction) in CROSS {
            let splat = Splat {
                on,
                at: site.at(at),
                direction: site.along(direction),
                paint: Paint::Red,
            };
            commands.spawn((splat, Replicate::to_clients(NetworkTarget::All)));
        }
    }
}

fn reach_camps(
    arena: Res<Arena>,
    home: Res<Home>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut introduction: ResMut<Introduction>,
) {
    let Some(site) = arena.introduction().filter(|_| home.0.is_none()) else {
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
