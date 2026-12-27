//! The introduction, on a map that has one (see [`sukid_shared::introduction`]): players without a
//! save wake there, on their cradles. The dead come back at the furthest camp any of them reached,
//! so that nobody climbs all of it again, nor waits below.
//!
//! It is there for everyone: once its car left with one of them, another hangs from the hoist for
//! those still inside (see [`crate::trains`]), and who wakes there alone finds it as it was at first
//! ([`Afresh`]).
//!
//! Its levers stay pulled meanwhile (see [`crate::items`]): one opens the way up, the other sets the
//! car down, whose landing brings down the door of those who were shut in there.

use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::doors::Door;
use sukid_shared::glass::BrokenPanes;
use sukid_shared::introduction::{
    CAMP, CAMPS, CAR, CRADLES, CROSS, FIRST_ROBOT, LAIR, Levers, Site,
};
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::paint::{Canvas, Paint, Splat};
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{Heading, PlayerId, Position};
use sukid_shared::ragdoll::{Corpse, Remains};
use sukid_shared::train::{Car, CarPlace};

use crate::doors::Opening;
use crate::glass::mend;
use crate::npcs::{Brains, Noise, NpcSpawn, Placed};
use crate::props::PropSpawn;
use crate::ragdolls::Fallen;
use crate::restock::Restocks;
use crate::saves::is_aboard;
use crate::settings::ServerSettings;
use crate::trains::{Block, Hoisted, Landed, hang_car};

/// How far the door coming down is heard, in meters: by those behind it, who come to the car.
const RACKET: f32 = 50.0;

/// How far the introduction went.
#[derive(Resource, Default)]
pub(crate) struct Introduction {
    /// How many players woke in it.
    woken: usize,
    /// The furthest camp a player reached.
    camp: Option<usize>,
    /// The train players find in it, by its id: none once it left, until another hangs there.
    pub(crate) train: Option<u16>,
}

/// A new player wakes in the introduction, which others went through and nobody is in anymore.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Afresh;

/// On the players who woke in the introduction, until they have a train of their own.
#[derive(Component)]
pub(crate) struct Introduced;

impl Introduction {
    /// Whether a player woke in it already.
    pub(crate) fn has_begun(&self) -> bool {
        self.woken > 0
    }

    /// Where the next player wakes, if the map has an introduction.
    pub(crate) fn cradle(&mut self, arena: &Arena) -> Option<Vec3> {
        let site = arena.introduction()?;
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
    app.add_message::<Afresh>();
    app.add_systems(
        PreUpdate,
        set_up.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(
        Update,
        (
            smear,
            // It sees the car hung before, not one hung meanwhile.
            set_again.run_if(on_message::<Afresh>).before(hang_car),
            make_ready.run_if(on_message::<Hoisted>),
        )
            .run_if(resource_exists::<Arena>),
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

/// Puts it back as it was at first, for who wakes there alone: its car and its props (what players
/// use up comes back by itself, see [`crate::restock`]), its levers, its doors and its glass; the
/// creatures left there go. What is in a player's train stays, and bodies, the first robot's too.
fn set_again(
    arena: Res<Arena>,
    mut introduction: ResMut<Introduction>,
    blocks: Query<(Entity, &Block)>,
    cars: Query<(Entity, &Car, &CarPlace)>,
    props: Query<(Entity, &PropKind, &Position), (Without<Restocks>, Without<Grabbed>)>,
    creatures: Query<(Entity, &Position), With<Npc>>,
    mut levers: Query<&mut Levers>,
    mut doors: Query<(&Door, &mut Opening)>,
    mut glazing: Query<&mut BrokenPanes>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    introduction.camp = None;
    let old = introduction.train.take();
    for (entity, car, _) in cars.iter().filter(|(_, car, _)| Some(car.train) == old) {
        commands.entity(entity).despawn();
        // Nobody's yet, it is coupled to no other: its block goes with it.
        let block = blocks
            .iter()
            .find(|(_, block)| block.index_of(*car).is_some());
        if let Some((block, _)) = block {
            commands.entity(block).despawn();
        }
    }
    for (prop, kind, at) in &props {
        let is_kept = cars.iter().any(|(_, car, place)| {
            Some(car.train) != old && is_aboard(*kind, place.to_local(at.0))
        });
        if site.contains(at.0) && !is_kept && !matches!(kind, PropKind::Body(_)) {
            commands.entity(prop).despawn();
        }
    }
    for (creature, _) in creatures.iter().filter(|(_, at)| site.contains(at.0)) {
        commands.entity(creature).despawn();
    }
    // The engine comes with the next car (see `make_ready`).
    for placed in site.props().filter(|prop| prop.kind != PropKind::Engine) {
        let spawn = PropSpawn::of(&placed);
        if Restocks::of(&spawn).is_none() {
            commands.spawn(spawn.bundle());
        }
    }
    for mut levers in &mut levers {
        levers.set_if_neq(Levers::default());
    }
    for (door, mut opening) in &mut doors {
        let doorway = arena.doors().get(usize::from(door.0));
        if doorway.is_some_and(|doorway| site.contains(doorway.hinge)) {
            opening.shut();
        }
    }
    if let Ok(mut broken) = glazing.single_mut() {
        mend(&arena, &mut broken, |at| site.contains(at), &mut commands);
    }
}

/// Another car hangs from the hoist: the lair is shut again, and an engine waits for the car.
fn make_ready(
    arena: Res<Arena>,
    cars: Query<&CarPlace>,
    engines: Query<(&PropKind, &Position)>,
    mut doors: Query<(&Door, &mut Opening)>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    let lair = site.door(&arena, 1);
    for (_, mut opening) in (doors.iter_mut()).filter(|(door, _)| Some(door.0.into()) == lair) {
        opening.shut();
    }
    let lies_there = engines.iter().any(|(kind, at)| {
        *kind == PropKind::Engine
            && site.contains(at.0)
            && !cars.iter().any(|car| is_aboard(*kind, car.to_local(at.0)))
    });
    let engine = site.props().find(|prop| prop.kind == PropKind::Engine);
    if let Some(engine) = engine.filter(|_| !lies_there) {
        commands.spawn(PropSpawn::of(&engine).bundle());
    }
}

/// The first robot's cross, on the lair's wall.
fn smear(arena: Res<Arena>, canvas: Query<Entity, Added<Canvas>>, mut commands: Commands) {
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

/// The car lands, a door comes down: whoever was shut in comes out, one more for each player there.
fn let_them_out(
    arena: Res<Arena>,
    settings: Res<ServerSettings>,
    brains: Res<Brains>,
    mut landed: MessageReader<Landed>,
    players: Query<&Position, With<PlayerId>>,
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
        let there = (players.iter()).filter(|at| site.contains(at.0)).count();
        for (index, &at) in LAIR.iter().take(1 + there).enumerate() {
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
