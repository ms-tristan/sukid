//! How many creatures live in the city: those missing appear where they live, out of players'
//! sight, and the dead go once their body has taken their place. The creatures the map places by
//! hand stand where it says when the server starts, besides the population: nothing replaces them.

use super::locomotion::free_ground;
use super::{Brains, NpcSpawn};
use crate::settings::ServerSettings;
use bevy::prelude::*;
use core::f32::consts::PI;
use core::str::FromStr;
use lightyear::prelude::{LocalTimeline, Tick};
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::protocol::{Heading, PlayerId, Position};

/// How often the census is taken, in ticks (half a second).
const CENSUS_EVERY: u32 = TICK_RATE_HZ as u32 / 2;
/// A creature that died is replaced after this long, in seconds.
const REPLACEMENT_DELAY: f32 = 30.0;
/// New creatures appear this far from every player, at least, if a place can be found, in meters.
pub(super) const OUT_OF_SIGHT: f32 = 30.0;
/// How many places are tried for each new creature.
const TRIES: usize = 24;
/// A dead creature stays this long, in ticks: until clients show its body instead (they show it a
/// little in the past).
const HANDOVER_TICKS: i32 = TICK_RATE_HZ as i32;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_placed);
    app.add_message::<Pack>();
    app.add_systems(FixedUpdate, (take_census, call_packs, despawn_the_dead));
}

/// `count` zombies to come from around a place, besides the population: nothing replaces them.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Pack {
    pub around: Vec3,
    pub count: usize,
}

/// How near its place a pack appears, and how far, in meters.
const PACK_RING: (f32, f32) = (OUT_OF_SIGHT, OUT_OF_SIGHT + 20.0);

/// A creature that isn't of the population, which doesn't count it: placed by the map, a pack's or the
/// horde's.
#[derive(Component)]
pub(super) struct Placed;

/// Spawns the packs called, all from about the same side, on the surface: none on a server without
/// zombies.
fn call_packs(
    mut packs: MessageReader<Pack>,
    settings: Res<ServerSettings>,
    arena: Res<Arena>,
    brains: Res<Brains>,
    players: Query<&Position, With<PlayerId>>,
    mut commands: Commands,
) {
    let zombie = NpcKind::Zombie;
    for pack in packs.read().filter(|_| settings.npcs.of(zombie) > 0) {
        let mut rng = Rng::new(rand::random());
        let side = rng.range(-PI, PI);
        info!("A pack of {} comes from around {}", pack.count, pack.around);
        for _ in 0..pack.count {
            let feet = place(
                &arena,
                |_, rng| {
                    // Wider and wider around that side, for one where nobody can stand.
                    let angle = side + rng.range(-1.0, 1.0) * rng.range(0.3, PI);
                    let away = rng.range(PACK_RING.0, PACK_RING.1);
                    pack.around + Quat::from_rotation_y(angle) * Vec3::X * away
                },
                &players,
                &mut rng,
            );
            let Some(feet) = feet else {
                continue;
            };
            let variants = zombie.definition().variants.max(1);
            let spawn = NpcSpawn {
                npc: Npc {
                    kind: zombie,
                    variant: rng.pick(usize::from(variants)) as u8,
                },
                feet,
                heading: Heading::new(rng.range(-PI, PI)),
                seed: rand::random(),
            };
            if let Some(entity) = spawn.spawn(&brains, &mut commands) {
                commands.entity(entity).insert(Placed);
            }
        }
    }
}

/// Puts the creatures of the map where it says, on free ground.
fn spawn_placed(map: Res<Map>, arena: Res<Arena>, brains: Res<Brains>, mut commands: Commands) {
    for (index, creature) in map.creatures.iter().enumerate() {
        let Some(feet) = free_ground(&arena, creature.at()) else {
            warn!(
                "The map places a {:?} at {}, which is blocked: none spawned",
                creature.kind,
                creature.at()
            );
            continue;
        };
        let seed = (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rng = Rng::new(seed);
        let variants = creature.kind.definition().variants.max(1);
        let spawn = NpcSpawn {
            npc: Npc {
                kind: creature.kind,
                variant: rng.pick(usize::from(variants)) as u8,
            },
            feet,
            heading: creature.pose.heading(),
            seed,
        };
        if let Some(entity) = spawn.spawn(&brains, &mut commands) {
            commands.entity(entity).insert(Placed);
        }
    }
}

/// How many creatures of each kind live in the city.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Population([usize; NpcKind::ALL.len()]);

impl Default for Population {
    /// As many as each kind's definition says.
    fn default() -> Self {
        Self(NpcKind::ALL.map(|kind| kind.definition().population))
    }
}

impl Population {
    /// No creature at all.
    pub const fn none() -> Self {
        Self([0; NpcKind::ALL.len()])
    }

    /// The same, with `count` of `kind`.
    pub fn with(mut self, kind: NpcKind, count: usize) -> Self {
        self.0[kind as usize] = count;
        self
    }

    pub fn of(&self, kind: NpcKind) -> usize {
        self.0[kind as usize]
    }
}

/// Changes to the default population, as `kind=count` pairs separated by commas, such as
/// `zombie=0,cat=10`.
impl FromStr for Population {
    type Err = PopulationError;

    fn from_str(changes: &str) -> Result<Self, Self::Err> {
        let mut population = Self::default();
        for change in changes.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            let (name, count) = change
                .split_once('=')
                .ok_or_else(|| PopulationError::Syntax(change.to_owned()))?;
            let kind = NpcKind::ALL
                .into_iter()
                .find(|kind| kind.name() == name.trim())
                .ok_or_else(|| PopulationError::UnknownKind(name.trim().to_owned()))?;
            let count = count
                .trim()
                .parse()
                .map_err(|_| PopulationError::Syntax(change.to_owned()))?;
            population = population.with(kind, count);
        }
        Ok(population)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PopulationError {
    #[error("expected `kind=count`, got `{0}`")]
    Syntax(String),
    #[error("no creature is called `{0}` (pigeon, cat, zombie)")]
    UnknownKind(String),
}

/// When each kind may get a new creature, in seconds of the server's clock.
#[derive(Default)]
struct Census {
    taken: bool,
    next: [f32; NpcKind::ALL.len()],
    spawned: u64,
}

fn take_census(
    time: Res<Time<Fixed>>,
    timeline: Res<LocalTimeline>,
    settings: Res<ServerSettings>,
    brains: Res<Brains>,
    arena: Res<Arena>,
    creatures: Query<(&Npc, &Life), Without<Placed>>,
    players: Query<&Position, With<PlayerId>>,
    mut census: Local<Census>,
    mut commands: Commands,
) {
    if census.taken && !timeline.tick().0.is_multiple_of(CENSUS_EVERY) {
        return;
    }
    let now = time.elapsed_secs();
    let mut rng = Rng::new(census.spawned ^ u64::from(timeline.tick().0));
    for kind in NpcKind::ALL {
        let living = creatures
            .iter()
            .filter(|(npc, life)| npc.kind == kind && life.is_alive())
            .count();
        let wanted = settings.npcs.of(kind);
        // At first, all at once; then one at a time, a while after the last time there were
        // enough of them.
        let taken = census.taken;
        let next = &mut census.next[kind as usize];
        let missing = if !taken {
            wanted.saturating_sub(living)
        } else if living >= wanted {
            *next = now + REPLACEMENT_DELAY;
            0
        } else if now >= *next {
            *next = now + REPLACEMENT_DELAY;
            1
        } else {
            0
        };
        let Some(brain) = brains.0.get(&kind) else {
            continue;
        };
        for _ in 0..missing {
            let Some(feet) = place(&arena, brain.habitat, &players, &mut rng) else {
                continue;
            };
            let variants = kind.definition().variants.max(1);
            census.spawned += 1;
            let spawn = NpcSpawn {
                npc: Npc {
                    kind,
                    variant: rng.pick(usize::from(variants)) as u8,
                },
                feet,
                heading: Heading::new(rng.range(-PI, PI)),
                seed: census.spawned.wrapping_mul(0x9e37_79b9_7f4a_7c15),
            };
            spawn.spawn(&brains, &mut commands);
        }
    }
    census.taken = true;
}

/// A free place in the creature's habitat, as far from players as possible.
fn place(
    arena: &Arena,
    habitat: impl Fn(&Arena, &mut Rng) -> Vec3,
    players: &Query<&Position, With<PlayerId>>,
    rng: &mut Rng,
) -> Option<Vec3> {
    let nearest_player = |feet: Vec3| {
        players
            .iter()
            .map(|player| player.distance(feet))
            .fold(f32::MAX, f32::min)
    };
    let mut best: Option<(Vec3, f32)> = None;
    for _ in 0..TRIES {
        let Some(feet) = candidate(arena, &habitat, rng) else {
            continue;
        };
        let distance = nearest_player(feet);
        if distance >= OUT_OF_SIGHT {
            return Some(feet);
        }
        if best.is_none_or(|(_, best)| distance > best) {
            best = Some((feet, distance));
        }
    }
    best.map(|(feet, _)| feet)
}

/// A place in the creature's habitat where it could appear, if this try found one.
fn candidate(
    arena: &Arena,
    habitat: impl Fn(&Arena, &mut Rng) -> Vec3,
    rng: &mut Rng,
) -> Option<Vec3> {
    // A habitat laid out for the town square may be off another map: anywhere in it then.
    let mut point = habitat(arena, rng).xz();
    let half = arena.half_extent();
    if !point.abs().cmplt(half).all() {
        let inside = half * 0.95;
        point = Vec2::new(
            rng.range(-inside.x, inside.x),
            rng.range(-inside.y, inside.y),
        );
    }
    let feet = free_ground(arena, point)?;
    // Creatures come from the open, not from inside a building, nor from behind the map's
    // invisible walls: they would never come out.
    let mut spawns = arena.spawn_points().peekable();
    let behind_the_walls =
        spawns.peek().is_some() && spawns.all(|spawn| arena.crosses_a_clip(feet.xz(), spawn.xz()));
    (arena.is_open_sky(feet) && !behind_the_walls).then_some(feet)
}

/// Once a creature's body is there for everyone to see, the creature goes.
fn despawn_the_dead(
    timeline: Res<LocalTimeline>,
    creatures: Query<(Entity, &Life), With<Npc>>,
    mut commands: Commands,
) {
    let now: Tick = timeline.tick();
    for (entity, life) in &creatures {
        if let Some(death) = life.death()
            && now - death.tick > HANDOVER_TICKS
        {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Behavior, cat::Cat, pigeon::Pigeon, zombie::Zombie};
    use super::*;
    use sukid_shared::pack::MapPack;

    /// Kedrovy's mountain is past invisible walls, east of x = 53 (as designed, built bigger) but
    /// for the road's cut: a creature appearing on it would never come down.
    #[test]
    fn creatures_appear_where_players_can_go() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/maps/kedrovy.sukmap");
        let arena = Arena::new(&MapPack::load(path.as_ref()).unwrap().map);
        let mut rng = Rng::new(7);
        let habitats: [fn(&Arena, &mut Rng) -> Vec3; 3] =
            [Cat::habitat, Zombie::habitat, Pigeon::habitat];
        let mut found = 0;
        for habitat in habitats {
            for _ in 0..400 {
                let Some(feet) = candidate(&arena, habitat, &mut rng) else {
                    continue;
                };
                found += 1;
                let s = sukid_shared::city::FIXTURE_SCALE;
                assert!(
                    feet.x < 53.0 * s || feet.z.abs() < 6.6 * s,
                    "on the mountain: {feet}"
                );
            }
        }
        assert!(found > 300, "only {found} places found");
    }

    #[test]
    fn populations_are_read_from_kind_count_pairs() {
        let default = Population::default();
        assert_eq!(
            default.of(NpcKind::Cat),
            NpcKind::Cat.definition().population
        );
        let changed: Population = " zombie=0, cat=10 ".parse().unwrap();
        assert_eq!(changed.of(NpcKind::Zombie), 0);
        assert_eq!(changed.of(NpcKind::Cat), 10);
        assert_eq!(changed.of(NpcKind::Pigeon), default.of(NpcKind::Pigeon));
        assert_eq!("".parse::<Population>(), Ok(default));
        assert!(matches!(
            "dog=3".parse::<Population>(),
            Err(PopulationError::UnknownKind(_))
        ));
        assert!(matches!(
            "cat=many".parse::<Population>(),
            Err(PopulationError::Syntax(_))
        ));
        assert!(matches!(
            "cat".parse::<Population>(),
            Err(PopulationError::Syntax(_))
        ));
    }
}
