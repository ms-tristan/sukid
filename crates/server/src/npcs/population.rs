//! How many creatures live in the city: those missing appear where they live, out of players'
//! sight, and the dead go once their body has taken their place. The creatures the map places by
//! hand stand where it says when the server starts, besides the population: nothing replaces them.

use super::locomotion::{free_ground, street};
use super::zombie::Zombie;
use super::{Brains, NpcSpawn};
use crate::settings::ServerSettings;
use bevy::prelude::*;
use core::f32::consts::PI;
use core::str::FromStr;
use lightyear::prelude::{LocalTimeline, Tick};
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::city::tunnel::dressing;
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::protocol::{Heading, PlayerId, Position};
use sukid_shared::relief::Patch;

/// How often the census is taken, in ticks (half a second).
const CENSUS_EVERY: u32 = TICK_RATE_HZ as u32 / 2;
/// A creature that died is replaced after this long, in seconds.
const REPLACEMENT_DELAY: f32 = 15.0;
/// New creatures appear this far from every player, at least, if a place can be found, in meters.
pub(super) const OUT_OF_SIGHT: f32 = 30.0;
/// How many places are tried for each new creature.
const TRIES: usize = 24;
/// A dead creature stays this long, in ticks: until clients show its body instead (they show it a
/// little in the past).
const HANDOVER_TICKS: i32 = TICK_RATE_HZ as i32;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, (spawn_placed, spawn_left));
    app.add_message::<Pack>();
    app.add_systems(FixedUpdate, (take_census, call_packs, despawn_the_dead));
}

/// `count` zombies to come from around a place for the players, wherever they are, besides the
/// population: nothing replaces them.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Pack {
    pub around: Vec3,
    pub count: usize,
}

/// How near its place a pack appears, and how far, in meters.
const PACK_RING: (f32, f32) = (OUT_OF_SIGHT, OUT_OF_SIGHT + 20.0);

/// Somewhere a pack called `around` a place appears, on a `side` of it.
fn ring(around: Vec3, side: f32, rng: &mut Rng) -> Vec3 {
    // Wider and wider around that side, for one where nobody can stand.
    let angle = side + rng.range(-1.0, 1.0) * rng.range(0.3, PI);
    let away = rng.range(PACK_RING.0, PACK_RING.1);
    around + Quat::from_rotation_y(angle) * Vec3::X * away
}

/// A creature that isn't of the population, which doesn't count it: placed by the map or a pack's.
#[derive(Component)]
pub(crate) struct Placed;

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
                |_, rng| ring(pack.around, side, rng),
                Some(pack.around),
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
                (commands.entity(entity)).insert((Placed, Zombie::minding(true, false)));
            }
        }
    }
}

/// Puts the creatures of the map where it says, on free ground.
fn spawn_placed(map: Res<Map>, arena: Res<Arena>, brains: Res<Brains>, mut commands: Commands) {
    for (index, creature) in map.creatures.iter().enumerate() {
        // On the floor it is placed on, in a building of several.
        let placed = creature.pose.position;
        let upstairs = placed.with_y(arena.ground(placed + Vec3::Y * 0.1));
        let feet = if upstairs.y > arena.floor(placed.xz()) + 0.05 {
            Some(arena.clamp(upstairs)).filter(|feet| feet.distance(upstairs) < 1e-3)
        } else {
            free_ground(&arena, creature.at())
        };
        let Some(feet) = feet else {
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

/// Puts the zombies left in the stations of the map there (see [`dressing::left`]), besides the population: none on
/// a server without zombies. Nothing replaces them.
fn spawn_left(
    map: Res<Map>,
    settings: Res<ServerSettings>,
    brains: Res<Brains>,
    mut commands: Commands,
) {
    if settings.npcs.of(NpcKind::Zombie) == 0 {
        return;
    }
    for (index, left) in dressing::left(&map).into_iter().enumerate() {
        let variants = left.kind.definition().variants.max(1);
        let spawn = NpcSpawn {
            npc: Npc {
                kind: left.kind,
                variant: (index % usize::from(variants)) as u8,
            },
            feet: left.at.position,
            heading: Heading::new(left.at.yaw),
            seed: (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15),
        };
        if let Some(entity) = spawn.spawn(&brains, &mut commands) {
            let mut zombie = commands.entity(entity);
            zombie.insert((Placed, Zombie::left(left.slumped)));
            if left.slumped {
                zombie.insert(Activity::Slumped);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PopulationError {
    #[error("expected `kind=count`, got `{0}`")]
    Syntax(String),
    #[error(
        "no creature is called `{0}` (pigeon, cat, zombie, listener, frost, porter, leech, crawler)"
    )]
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
            let Some(feet) = place(
                &arena,
                |arena, rng| home(arena, brain.habitat, rng),
                None,
                &players,
                &mut rng,
            ) else {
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

/// A free place among those `somewhere` picks, as far from players as possible.
fn place(
    arena: &Arena,
    somewhere: impl Fn(&Arena, &mut Rng) -> Vec3,
    called_to: Option<Vec3>,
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
        let Some(feet) = candidate(arena, &somewhere, called_to, rng) else {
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

/// Somewhere a kind of creature lives. Its habitat, laid out for the town square, may be off another
/// map: anywhere in it then. Over a network, in one of its towns, clear of the fog round it, which it
/// wouldn't come through: nothing lives in the snow between, and a store has whoever its map puts there.
fn home(arena: &Arena, habitat: impl Fn(&Arena, &mut Rng) -> Vec3, rng: &mut Rng) -> Vec3 {
    let within = |half: Vec2, rng: &mut Rng| {
        let inside = half * 0.95;
        Vec2::new(
            rng.range(-inside.x, inside.x),
            rng.range(-inside.y, inside.y),
        )
    };
    let streets = |town: &&Patch| {
        let halls = arena.halls();
        !(halls.iter()).any(|hall| town.covers(hall.room.center.xz()))
    };
    let towns: Vec<&Patch> = arena.towns().iter().filter(streets).collect();
    if !towns.is_empty() {
        let town = towns[rng.pick(towns.len())];
        let point = town.world(within(town.clear(), rng));
        return Vec3::new(point.x, 0.0, point.y);
    }
    let point = habitat(arena, rng);
    let half = arena.half_extent();
    if point.xz().abs().cmplt(half).all() {
        return point;
    }
    let point = within(half, rng);
    Vec3::new(point.x, 0.0, point.y)
}

/// Somewhere in the streets anyone could come across, if there is a street.
pub(crate) fn somewhere_open(arena: &Arena, rng: &mut Rng) -> Option<Vec3> {
    let streets = |arena: &Arena, rng: &mut Rng| home(arena, |_, rng| street(rng), rng);
    (0..200).find_map(|_| candidate(arena, streets, None, rng))
}

/// A place `somewhere` picks where a creature could appear, if this try found one.
fn candidate(
    arena: &Arena,
    somewhere: impl Fn(&Arena, &mut Rng) -> Vec3,
    called_to: Option<Vec3>,
    rng: &mut Rng,
) -> Option<Vec3> {
    let point = somewhere(arena, rng).xz();
    if !point.abs().cmplt(arena.half_extent()).all() {
        return None;
    }
    let feet = free_ground(arena, point)?;
    // Creatures come from the open, not from inside a building, nor from behind the map's
    // invisible walls, as seen from where players appear or from the place itself they are called
    // to: they would never come out.
    let mut reached = arena.spawn_points().chain(called_to).peekable();
    let behind_the_walls = reached.peek().is_some()
        && reached.all(|place| arena.crosses_a_clip(feet.xz(), place.xz()));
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
    use sukid_shared::train::rail;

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
                let Some(feet) = candidate(
                    &arena,
                    |arena, rng| home(arena, habitat, rng),
                    None,
                    &mut rng,
                ) else {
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
    fn over_a_network_creatures_live_in_its_towns() {
        use sukid_shared::city::tunnel::network::generate_under;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/maps/kedrovy.sukmap");
        let town = MapPack::load(path.as_ref()).unwrap();
        let arena = Arena::new(&generate_under(3, &Default::default(), &[town]).1.map);
        let mut rng = Rng::new(7);
        let found: Vec<Vec3> = (0..400)
            .filter_map(|_| {
                candidate(
                    &arena,
                    |arena, rng| home(arena, Zombie::habitat, rng),
                    None,
                    &mut rng,
                )
            })
            .collect();
        assert!(found.len() > 50, "only {} places found", found.len());
        assert!(found.iter().all(|&feet| arena.is_in_a_town(feet)));
        // A pack appears around where it is called, at every station's way out, in a town or not.
        let rails = arena.rails();
        let exits: Vec<Vec3> = (arena.stops().iter())
            .filter_map(|&stop| arena.exit_near(rail::point(rails, stop), 80.0))
            .collect();
        assert!(exits.iter().any(|&exit| arena.is_in_a_town(exit)));
        assert!(exits.iter().any(|&exit| !arena.is_in_a_town(exit)));
        for exit in exits {
            let found: Vec<Vec3> = (0..200)
                .filter_map(|_| {
                    candidate(&arena, |_, rng| ring(exit, 0.0, rng), Some(exit), &mut rng)
                })
                .collect();
            assert!(found.len() > 20, "only {} around {exit}", found.len());
            let away = |feet: &Vec3| feet.xz().distance(exit.xz());
            assert!(found.iter().all(|feet| (29.0..51.0).contains(&away(feet))));
        }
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
