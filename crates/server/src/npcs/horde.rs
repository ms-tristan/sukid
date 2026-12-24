//! The horde: it finds a train that stays. The longer the players' train stands in the same place,
//! the more it stirs, then zombies come down the tunnel in waves, each bigger than the last, along
//! the track and up onto the platform. The train gone further, it has to find it again.
//!
//! Players are only told how near it is ([`Horde`]): they hear it, and the lamps falter.

use super::population::{OUT_OF_SIGHT, Placed};
use super::zombie::Zombie;
use super::{Brains, NpcSpawn};
use crate::settings::ServerSettings;
use crate::trains::PlayersTrain;
use bevy::prelude::*;
use core::ops::RangeInclusive;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::city::tunnel::car;
use sukid_shared::city::tunnel::{PLATFORM_EDGE, PLATFORM_HEIGHT, heading, right_of};
use sukid_shared::horde::Horde;
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player;
use sukid_shared::protocol::{Heading, PlayerId, Position, Stance};
use sukid_shared::train::rail::{self, RailPlace, Track};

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
/// How far down the tunnel from the train's end a wave appears: the nearest out of players' sight.
const AWAY: [f32; 4] = [35.0, 50.0, 65.0, 80.0];
/// How far beside the track's middle it walks, clear of the cars, in meters.
const BESIDE: f32 = 2.5;
/// How far apart the points of its way are along the track, in meters.
const STRIDE: f32 = 4.0;
/// How far from a station's middle its platform may end, and how far from the track, in meters.
const PLATFORM_REACH: f32 = 45.0;
const PLATFORM_DEPTH: f32 = 9.0;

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
#[derive(Resource, Default, Debug)]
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

/// A zombie of the horde.
#[derive(Component)]
struct OfTheHorde;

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
    (wave + players).min((3 + 3 * players).saturating_sub(living))
}

/// What players are told after `stood` seconds.
fn seen(stood: f32) -> Horde {
    Horde {
        dread: ((stood / DREAD_EVERY) as u8).min(Horde::MAX_DREAD),
        coming: waves(stood + WARNING) > waves(stood),
    }
}

/// Counts how long the train stands, tells the players, and sends the waves: none on a server
/// without zombies.
fn stir(
    time: Res<Time<Fixed>>,
    settings: Res<ServerSettings>,
    arena: Res<Arena>,
    brains: Res<Brains>,
    train: PlayersTrain,
    players: Query<&Position, With<PlayerId>>,
    horde: Query<&Life, With<OfTheHorde>>,
    mut clock: ResMut<HordeClock>,
    mut shown: Query<&mut Horde>,
    mut commands: Commands,
) {
    let place = train
        .place()
        .filter(|_| settings.npcs.of(NpcKind::Zombie) > 0);
    let at = place.map(|(middle, _)| rail::point(train.rails(), middle));
    let wave = clock.tick(at, time.delta_secs());
    for mut shown in &mut shown {
        shown.set_if_neq(seen(clock.stood));
    }
    let Some((wave, (middle, cars))) = wave.zip(place) else {
        return;
    };
    let living = horde.iter().filter(|life| life.is_alive()).count();
    let count = size(wave, players.iter().count(), living);
    let mut rng = Rng::new(rand::random());
    let hidden = |at: Vec3| players.iter().all(|p| p.distance(at) > OUT_OF_SIGHT);
    let Some(way) = way(&arena, train.rails(), middle, cars, hidden, &mut rng) else {
        info!("No way for a wave of the horde");
        return;
    };
    info!("A wave of {count} of the horde comes from {}", way[0]);
    for index in 0..count {
        // One behind the other, the first the furthest on its way.
        let along = (count - 1 - index) as f32 * 1.2;
        let feet = way[0] + (way[1] - way[0]).normalize_or_zero() * along.min(STRIDE);
        let kind = NpcKind::Zombie;
        let variants = usize::from(kind.definition().variants.max(1));
        let spawn = NpcSpawn {
            npc: Npc {
                kind,
                variant: rng.pick(variants) as u8,
            },
            feet,
            heading: Heading::default(),
            seed: rand::random(),
        };
        if let Some(zombie) = spawn.spawn(&brains, &mut commands) {
            let on_its_way = Zombie::along(way[1..].to_vec());
            commands
                .entity(zombie)
                .insert((Placed, OfTheHorde, on_its_way));
        }
    }
}

/// The way of a wave to a train of `cars` cars whose middle is at `middle`: from down the tunnel at
/// one of its ends, where nobody sees it appear, beside the track, to the train, or up onto the
/// platform if it stands at one.
fn way(
    arena: &Arena,
    rails: &Track,
    middle: RailPlace,
    cars: u8,
    hidden: impl Fn(Vec3) -> bool,
    rng: &mut Rng,
) -> Option<Vec<Vec3>> {
    let half = f32::from(cars) * car::LENGTH / 2.0;
    let first = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let (out, away) = [first, -first].into_iter().find_map(|out| {
        let away = AWAY.into_iter().map(|away| half + away).find(|away| {
            rail::reached(rails, middle, out * away)
                .is_some_and(|place| hidden(rail::point(rails, place)))
        })?;
        Some((out, away))
    })?;
    let train = rail::point(rails, middle);
    let platform = (arena.stops().iter())
        .map(|&stop| (stop, rail::point(rails, stop)))
        .filter(|(_, at)| at.distance(train) < PLATFORM_REACH)
        .min_by(|(_, a), (_, b)| a.distance(train).total_cmp(&b.distance(train)))
        .and_then(|(stop, at)| {
            let yaw = rails[stop.stretch].yaw_at(stop.along);
            let out = heading(yaw) * out;
            let (side, stairs) = stairs(arena, at, out, right_of(yaw))?;
            Some((at, out, side, stairs))
        });
    let right = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let steps = ((away - half) / STRIDE) as usize;
    let mut points = Vec::new();
    for step in 0..=steps + (PLATFORM_REACH / STRIDE) as usize {
        let by = away - step as f32 * STRIDE;
        if by < 0.0 || (platform.is_none() && step > steps) {
            break;
        }
        let place = rail::moved(rails, middle, out * by);
        let at = rail::point(rails, place);
        let beside = right_of(rails[place.stretch].yaw_at(place.along));
        let mut side = beside * right * BESIDE;
        if let Some((stop, out, platform_side, [foot, _])) = platform {
            side = beside * beside.dot(platform_side).signum() * BESIDE;
            // The tunnel's mouth is just before the stairs: there, across to their foot.
            if (at - stop).dot(out) < (foot - stop).dot(out) {
                break;
            }
        }
        // The other side where something fills this one (a walkway, rubble).
        let free = |at: &Vec3| {
            arena.ground(*at + Vec3::Y * PLATFORM_HEIGHT) < at.y + 0.3
                && player::has_room(arena, *at, Stance::Standing, core::iter::empty())
        };
        points.push([at + side, at - side].into_iter().find(free).unwrap_or(at));
    }
    if let Some((.., stairs)) = platform {
        points.extend(stairs);
    }
    (points.len() > 1).then_some(points)
}

/// The way up onto the platform for who is down on the track at `feet`, by the nearest of its stairs:
/// across the track to their foot, then to their top. `None` out of a station.
pub(super) fn up_from_the_track(arena: &Arena, feet: Vec3) -> Option<Vec<Vec3>> {
    let rails = arena.rails();
    let near = |&(_, at): &(RailPlace, Vec3)| at.distance(feet) < PLATFORM_REACH;
    let stops = arena.stops().iter();
    let (stop, at) = stops
        .map(|&stop| (stop, rail::point(rails, stop)))
        .find(near)?;
    let yaw = rails[stop.stretch].yaw_at(stop.along);
    let (out, [foot, top]) = [heading(yaw), -heading(yaw)]
        .into_iter()
        .filter_map(|out| Some((out, stairs(arena, at, out, right_of(yaw))?.1)))
        .min_by(|(_, [a, _]), (_, [b, _])| a.distance(feet).total_cmp(&b.distance(feet)))?;
    Some(vec![at + out * (foot - at).dot(out), foot, top])
}

/// The stairs from the track onto the platform of the station whose middle is at `stop`, at its
/// end towards `out`: which side the platform is on, their foot and their top. Found by walking the
/// platform to its end: only over its stairs does the ground go down step by step.
fn stairs(arena: &Arena, stop: Vec3, out: Vec3, right: Vec3) -> Option<(Vec3, [Vec3; 2])> {
    const STEP: f32 = 0.1;
    /// Higher than a step of theirs, less than two.
    const DROP: RangeInclusive<f32> = -0.25..=0.25;
    let descent = |across: Vec3| {
        let from = stop + across + Vec3::Y * PLATFORM_HEIGHT;
        let mut height = arena.ground(from + Vec3::Y * 0.1);
        if (height - from.y).abs() > 0.1 {
            return None;
        }
        let mut top = from;
        for step in 1..(PLATFORM_REACH / STEP) as usize {
            let at = from + out * (step as f32 * STEP);
            let ground = arena.ground(at.with_y(height + 0.1));
            if !DROP.contains(&(ground - height)) {
                return None;
            }
            if ground > from.y - 0.05 {
                top = at.with_y(ground);
            }
            if ground < stop.y + 0.05 {
                return Some([at.with_y(ground) + out * 0.5, top - out]);
            }
            height = ground;
        }
        None
    };
    [right, -right].into_iter().find_map(|side| {
        let offsets = ((PLATFORM_DEPTH - PLATFORM_EDGE) / 0.2) as usize;
        let found: Vec<[Vec3; 2]> = (1..offsets)
            .filter_map(|i| descent(side * (PLATFORM_EDGE + i as f32 * 0.2)))
            .collect();
        // Down the middle of them.
        found.get(found.len() / 2).map(|&stairs| (side, stairs))
    })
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
    use super::super::senses::{Creature, Crowd, What};
    use super::super::{Behavior, Goal, Me};
    use super::*;
    use sukid_shared::pack::MapPack;
    use sukid_shared::player::PlayerState;
    use sukid_shared::protocol::PlayerInput;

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
        assert_eq!((size(1, 1, 0), size(2, 1, 0), size(1, 4, 0)), (2, 3, 5));
        assert_eq!((size(9, 1, 0), size(9, 1, 4), size(9, 1, 6)), (6, 2, 0));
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

    /// Where a `zombie` starting at `from` gets to strike `prey`, a player standing still.
    fn chase(arena: &Arena, mut zombie: Zombie, from: Vec3, prey: Vec3) -> Vec3 {
        let crowd = Crowd::of([Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: prey,
            velocity: Vec3::ZERO,
            what: What::Player,
        }]);
        let mut me = Me {
            arena,
            entity: Entity::from_raw_u32(1).unwrap(),
            feet: from,
            home: from,
            blocked: false,
            petted: false,
            dt: 1.0 / 64.0,
        };
        let mut rng = Rng::new(1);
        let mut state = PlayerState {
            position: Position(from),
            ..default()
        };
        for _ in 0..64 * 60 {
            let Goal::Walk { to, .. } = zombie.think(&me, &crowd, &mut rng).goal else {
                return me.feet;
            };
            let to = (to - me.feet).xz().normalize_or_zero() * 0.5;
            let input = PlayerInput::from_direction(to);
            state = player::step(input, state, arena, core::iter::empty(), me.dt);
            let next = state.position.0;
            me.blocked = next.xz().distance(me.feet.xz()) < 0.3 * 3.0 * me.dt;
            me.feet = next;
        }
        panic!("from {from} to {prey}: stuck at {}", me.feet);
    }

    /// At every station, from both ends of the tunnel, whatever the train's length.
    #[test]
    fn a_wave_walks_up_onto_the_platform() {
        for name in ["kedrovy.sukmap", "outpost.ron", "tunnels.ron"] {
            let path = format!("{}/../shared/maps/{name}", env!("CARGO_MANIFEST_DIR"));
            let arena = Arena::new(&MapPack::load(path.as_ref()).unwrap().map);
            assert!(!arena.stops().is_empty());
            for &stop in arena.stops() {
                for (seed, cars) in [(1, 1), (2, 1), (3, 3), (4, 4), (5, 1), (6, 2)] {
                    let mut rng = Rng::new(seed);
                    let rails = arena.rails();
                    let way = way(&arena, rails, stop, cars, |_| true, &mut rng).unwrap();
                    let on_platform = rail::point(rails, stop).y + PLATFORM_HEIGHT;
                    assert!((way.last().unwrap().y - on_platform).abs() < 0.1, "{way:?}");
                    let last = *way.last().unwrap();
                    let prey = last.lerp(rail::point(rails, stop).with_y(last.y), 0.3);
                    let zombie = Zombie::along(way[1..].to_vec());
                    let at = chase(&arena, zombie, way[0], prey);
                    assert!((at.y - on_platform).abs() < 0.2, "{name}: {at}");
                    // Fallen on the track beside the platform, back up.
                    let track = rail::point(rails, stop);
                    let at = chase(&arena, Zombie::default(), track, prey);
                    assert!((at.y - on_platform).abs() < 0.2, "{name}: {at}");
                }
            }
        }
    }
}
