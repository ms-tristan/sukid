//! The creatures of the city: pigeons, cats, zombies, the Listener and Grandfather Frost. The server alone decides what they do;
//! clients see them interpolated, like props.
//!
//! Every tick goes through the same steps, whatever the kind:
//! 1. sense: what is around and what is heard ([`Noise`]), for everyone at once
//!    ([`senses::Crowd`]);
//! 2. think: each creature's [`Behavior`] turns what it perceives into an [`Intent`], and the
//!    [`Activity`] clients play;
//! 3. move: its [`Locomotion`] carries the intent out, under the same rules as players' bodies
//!    (the city and heavy props stop them).
//!
//! What they do to others goes through the rest of the server: a blow is a
//! [`Strike`](crate::combat::Strike) for combat to apply, petting is a player's action. Only
//! combat hurts and kills them, like players.
//!
//! Adding a kind is implementing [`Behavior`] for the component holding its state of mind, and
//! registering it with [`AddBehavior::add_behavior`]: the population, the senses, the locomotion
//! and the combat are shared.

mod cat;
mod frost;
mod hunting;
mod kin;
mod listener;
mod locomotion;
mod noise;
mod paths;
mod petting;
mod pigeon;
mod population;
mod senses;
mod siege;
mod zombie;

pub(crate) use noise::Noise;
pub(crate) use population::{Pack, Placed, somewhere_open};
pub use population::{Population, PopulationError};
pub(crate) use senses::RUNNING_SPEED;
pub(crate) use zombie::Zombie;

use crate::combat::{PoseHistory, Strike, Vitals};
use crate::players::{Motion, PlayerActionSystems};
use crate::store::Power;
use bevy::ecs::component::Mutable;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use lightyear::prelude::*;
use locomotion::{Footing, Locomotion};
use paths::Paths;
use senses::Crowd;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, Npc, NpcKind, Pats};
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::protocol::{Heading, Health, Position};

/// The system set where creatures sense, think and move, once players moved and before they act:
/// players' blows judge creatures where they just went.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct NpcSystems;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NpcStep {
    Sense,
    Think,
    Move,
}

pub(crate) fn plugin(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (NpcStep::Sense, NpcStep::Think, NpcStep::Move)
            .chain()
            .in_set(NpcSystems),
    );
    app.configure_sets(
        FixedUpdate,
        NpcSystems
            .after(PlayerMovementSystems)
            .before(PlayerActionSystems),
    );
    app.init_resource::<Brains>();
    app.add_plugins((
        senses::plugin,
        noise::plugin,
        locomotion::plugin,
        population::plugin,
        petting::plugin,
        paths::plugin,
        frost::plugin,
        kin::plugin,
    ));
    app.add_behavior::<pigeon::Pigeon>()
        .add_behavior::<cat::Cat>()
        .add_behavior::<zombie::Zombie>()
        .add_behavior::<listener::Listener>()
        .add_behavior::<frost::Frost>();
}

/// How a kind of creature behaves: its state of mind, a component of each one.
pub(crate) trait Behavior: Component<Mutability = Mutable> + Default {
    /// The kinds that behave so.
    const KINDS: &'static [NpcKind];
    /// How long a camera's flash dazzles it, in seconds: 0 for who has no eyes.
    const DAZZLED: f32 = 0.0;

    /// How it moves, starting at `feet`.
    fn locomotion(feet: Vec3) -> Locomotion;

    /// Somewhere it could appear: the population checks the place is free and out of players'
    /// sight before spawning it there.
    fn habitat(arena: &Arena, rng: &mut Rng) -> Vec3;

    /// Whether its eyes are open, for a flash to dazzle it.
    fn sees(&self) -> bool {
        true
    }

    /// Dazzled, it loses what it was doing.
    fn startle(&mut self) {}

    /// What it does during this tick, given what it perceives.
    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent;
}

/// What a creature knows about itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Me<'a> {
    /// The world it lives in.
    pub arena: &'a Arena,
    /// The ways on foot inside its halls.
    pub paths: &'a Paths,
    pub entity: Entity,
    pub kind: NpcKind,
    pub feet: Vec3,
    /// Which way it faces.
    pub facing: Vec3,
    /// Where it appeared: it doesn't stray far from there.
    pub home: Vec3,
    /// Whether it couldn't go where it wanted on the last tick.
    pub blocked: bool,
    /// Whether a player petted it since the last tick.
    pub petted: bool,
    /// Whether it is in a hall without power: machines stand there and wait.
    pub asleep: bool,
    /// Whether somebody hurt it.
    pub hurt: bool,
    /// The duration of the tick, in seconds.
    pub dt: f32,
}

#[cfg(test)]
impl<'a> Me<'a> {
    /// A creature standing at `feet`, where it appeared, that nothing has happened to.
    pub fn at(arena: &'a Arena, feet: Vec3) -> Self {
        static NONE: std::sync::LazyLock<Paths> = std::sync::LazyLock::new(Paths::default);
        Self {
            arena,
            paths: &NONE,
            entity: Entity::from_raw_u32(1).unwrap_or(Entity::PLACEHOLDER),
            kind: NpcKind::Zombie,
            feet,
            facing: Vec3::NEG_Z,
            home: feet,
            blocked: false,
            petted: false,
            asleep: false,
            hurt: false,
            dt: 1.0 / 64.0,
        }
    }
}

/// What a creature wants to do during a tick.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Intent {
    /// What clients show it doing.
    pub activity: Activity,
    pub goal: Goal,
    /// A blow it lands on this tick.
    pub blow: Option<Blow>,
}

impl Intent {
    pub fn new(activity: Activity, goal: Goal) -> Self {
        Self {
            activity,
            goal,
            blow: None,
        }
    }
}

/// Where a creature goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Goal {
    /// Nowhere.
    #[default]
    Stay,
    /// Turns towards a point, staying where it is.
    Face(Vec3),
    /// Walks or runs towards a point on the ground, at `speed` meters per second.
    Walk { to: Vec3, speed: f32 },
    /// Flies to a point, and lands there.
    Fly(Vec3),
    /// Holds on to a car, at a point of its frame.
    Cling { car: Entity, at: Vec3 },
}

/// A blow at someone (see [`Strike`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Blow {
    pub target: Entity,
    pub reach: f32,
    pub damage: f32,
    pub impulse: f32,
    pub throw: f32,
}

/// The private state of every creature: its own random numbers, and where it appeared.
#[derive(Component, Clone, Debug)]
struct Mind {
    rng: Rng,
    home: Vec3,
    /// How long it is still dazzled, in seconds.
    dazzled: f32,
}

/// How to give each kind of creature its behavior, as registered.
#[derive(Resource, Default)]
pub(crate) struct Brains(HashMap<NpcKind, Brain>);

#[derive(Clone, Copy)]
struct Brain {
    /// Inserts the behavior's components on a new creature, at its feet.
    insert: fn(&mut EntityCommands, Vec3),
    habitat: fn(&Arena, &mut Rng) -> Vec3,
}

/// Registers the behavior of a kind of creature.
pub(crate) trait AddBehavior {
    fn add_behavior<B: Behavior>(&mut self) -> &mut Self;
}

impl AddBehavior for App {
    fn add_behavior<B: Behavior>(&mut self) -> &mut Self {
        let brain = Brain {
            insert: |entity, feet| {
                entity.insert((B::default(), B::locomotion(feet)));
            },
            habitat: B::habitat,
        };
        let brains = &mut self.world_mut().resource_mut::<Brains>().0;
        brains.extend(B::KINDS.iter().map(|&kind| (kind, brain)));
        self.add_systems(FixedUpdate, think::<B>.in_set(NpcStep::Think))
    }
}

/// Lets the creatures of a kind decide what they do. The dead do nothing: they're a body now.
fn think<B: Behavior>(
    time: Res<Time<Fixed>>,
    (arena, paths, power): (Res<Arena>, Res<Paths>, Res<Power>),
    crowd: Res<Crowd>,
    mut creatures: Query<(
        (Entity, &Npc),
        &mut B,
        &mut Mind,
        (&Position, &Heading),
        (&Life, &Health),
        &Footing,
        Option<Ref<Pats>>,
        &mut Intent,
        &mut Activity,
    )>,
    mut strikes: MessageWriter<Strike>,
) {
    for (
        (entity, npc),
        mut behavior,
        mut mind,
        (feet, heading),
        (life, health),
        footing,
        pats,
        mut intent,
        mut activity,
    ) in &mut creatures
    {
        if !life.is_alive() {
            intent.set_if_neq(Intent::default());
            continue;
        }
        let me = Me {
            arena: &arena,
            paths: &paths,
            entity,
            kind: npc.kind,
            feet: feet.0,
            facing: heading.to_quat() * Vec3::NEG_Z,
            home: mind.home,
            blocked: footing.blocked,
            petted: pats.is_some_and(|pats| pats.is_changed() && !pats.is_added()),
            asleep: power.at(&arena, feet.0) == Some(false),
            hurt: health.current() < npc.kind.definition().health,
            dt: time.delta_secs(),
        };
        if B::DAZZLED > 0.0 && behavior.sees() && crowd.dazzles(&me) {
            mind.dazzled = B::DAZZLED;
            behavior.startle();
        }
        mind.dazzled -= me.dt;
        let next = if mind.dazzled > 0.0 {
            Intent::new(Activity::Dazzled, Goal::Stay)
        } else {
            behavior.think(&me, &crowd, &mut mind.rng)
        };
        if let Some(blow) = next.blow {
            strikes.write(Strike {
                attacker: entity,
                target: blow.target,
                reach: blow.reach,
                damage: blow.damage,
                impulse: blow.impulse,
                throw: blow.throw,
            });
        }
        // Only write actual changes: unchanged components are not re-sent over the network.
        activity.set_if_neq(if footing.climbing {
            Activity::Climb
        } else {
            next.activity
        });
        intent.set_if_neq(next);
    }
}

/// A creature to add to the city.
pub(crate) struct NpcSpawn {
    pub npc: Npc,
    pub feet: Vec3,
    pub heading: Heading,
    /// Seeds its own random numbers.
    pub seed: u64,
}

impl NpcSpawn {
    /// Spawns it, with the behavior registered for its kind. Returns `None` if there's none.
    pub(crate) fn spawn(self, brains: &Brains, commands: &mut Commands) -> Option<Entity> {
        let Some(brain) = brains.0.get(&self.npc.kind) else {
            warn!("No behavior for {:?}: none spawned", self.npc.kind);
            return None;
        };
        let definition = self.npc.kind.definition();
        let mut entity = commands.spawn((
            Name::new(definition.label),
            self.npc,
            (
                Position(self.feet),
                self.heading,
                Activity::default(),
                Health::new(definition.health),
                Life::Alive,
                Replicate::to_clients(NetworkTarget::All),
                InterpolationTarget::to_clients(NetworkTarget::All),
            ),
            (
                Mind {
                    rng: Rng::new(self.seed),
                    home: self.feet,
                    dazzled: 0.0,
                },
                Intent::default(),
                Footing::default(),
                Motion::at(self.feet),
                Vitals::default(),
                PoseHistory::default(),
            ),
        ));
        if definition.pettable {
            entity.insert(Pats::default());
        }
        (brain.insert)(&mut entity, self.feet);
        Some(entity.id())
    }
}
