//! The trains: the server puts one entity per car of every train the arena stands on the rails
//! (see [`sukid_shared::train`]) and of the one the players share, moves them along the track
//! as players pull them by hand (see [`motion`]), opens and closes their doors for the players who
//! use them, and slides them, never shutting them on a body in the doorway.
//!
//! A player grabs a car as it grabs a prop (see [`crate::grabs`]): by the point it aims at, which
//! it then pulls towards where it aims, with its strength. What goes along the track moves the
//! train, a heavy one.
//!
//! The players have one train ([`Home`]): the introduction's car, once it has left it, or one that waits for
//! them on a map without. It couples to the trains it meets, and they run as one [`Block`] from then on. They
//! wake, charge and come back to their charger, wherever it is ([`Berths`]).
//!
//! An engine set on a car's mount drives its block as its lever says (see [`motion::driven`]):
//! the server holds it there ([`seat_props`]), a prop riding the car, until a player drags it off.
//!
//! So it holds a horn on the bracket of a car's front. A driver's brake stops the whole block, and holds it
//! against its engines and any hand (see [`controls`]).
//!
//! All of it runs on the chargers on its cars' mounts (see [`battery`]).
//!
//! The junctions' switches are set by hand, a lever beside the track (see [`Switches`]), never under
//! a train. The server's track ([`Line`]) goes the way they are set.
//!
//! A car is a kinematic body of the physics simulation, moved by its velocity, so props bump into
//! it, lie on its floor and ride it; players and creatures meet it through the movement rules. Its
//! doors open and shut whether it stands or moves, and it moves with them open: who is on it rides
//! it, inside or on its roof, and who steps off keeps its speed (see `sukid_shared::player`).

mod battery;
mod controls;
mod handcar;
mod wrecks;

pub(crate) use handcar::Hung;

use crate::grabs::{Holders, SLIP_DISTANCE, held_by};
use crate::items::pick_up_items;
use crate::players::PlayerActionSystems;
use crate::props::PropSpawn;
pub(crate) use controls::Worked;

use avian3d::prelude::{
    AngularVelocity, Collider, LinearVelocity, Position as BodyPosition, RigidBody,
    Rotation as BodyRotation,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use core::time::Duration;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Charger, is_at_charger, stands_at};
use sukid_shared::city::StandingTrain;
use sukid_shared::city::tunnel::car;
use sukid_shared::explosions::EventChannel;
use sukid_shared::introduction::{HOIST, HUNG, Levers};
use sukid_shared::life::Life;
use sukid_shared::obstacles;
use sukid_shared::player::{self, PlayerMovementSystems, STRENGTH};
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{
    FramePosition, Heading, HorizontalVelocity, Orientation, PlayerId, Position, Stance, Traversal,
};
use sukid_shared::train::motion::{self, Run};
use sukid_shared::train::pump;
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::{
    self, Car, CarControls, CarDoors, CarKind, CarPlace, Crash, Lever, Points, SHUT, Side,
};

/// The track as its switches are set, which trains follow: the arena's has them all straight on.
#[derive(Resource, Default, Deref, DerefMut)]
pub(crate) struct Line(Track);

/// The junctions' switches, for who pulls their levers.
#[derive(SystemParam)]
pub(crate) struct Switches<'w, 's> {
    line: ResMut<'w, Line>,
    blocks: Query<'w, 's, &'static Block>,
}

impl Switches<'_, '_> {
    /// Sets the `index`th switch the other way: not under a train, whose bogies would part.
    pub(crate) fn throw(&mut self, index: usize) {
        let held = self.blocks.iter().any(|block| {
            let under = self.line.switches_under(block.run.middle, block.half());
            under.iter().any(|&(switch, _)| switch == index)
        });
        if !held {
            let branch = !self.line.is_set(index);
            self.line.set(index, branch);
        }
    }
}

/// The players' train, for the horde that finds it.
#[derive(SystemParam)]
pub(crate) struct PlayersTrain<'w, 's> {
    line: Res<'w, Line>,
    home: Res<'w, Home>,
    blocks: Query<'w, 's, &'static Block>,
}

impl PlayersTrain<'_, '_> {
    /// Its middle on the track, and how many cars it has, if there is one.
    pub(crate) fn place(&self) -> Option<(RailPlace, u8)> {
        let block = self.blocks.iter().find(|block| block.has(*self.home))?;
        Some((block.run.middle, block.cars()))
    }

    pub(crate) fn rails(&self) -> &Track {
        &self.line
    }
}

/// The introduction's car stands on the track.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Landed;

/// The car the players live in, that of their charger, once there is one. Their train is the block it is in.
#[derive(Resource, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Home(pub(crate) Option<Car>);

/// Where the server slides a car's doors to, on each side: 0 shut, 1 open.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DoorTargets(pub(crate) [f32; 2]);

/// How fast a train held near where its holder wants it closes the gap, per meter left.
const SETTLE_RATE: f32 = 2.0;
/// How long a player takes to put its strength into a train's speed, in seconds.
const GRIP_RESPONSE: f32 = 0.06;

/// A train as it was laid: which one (see [`Car::train`]), how many cars it has, and what they are.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Train {
    id: u16,
    cars: u8,
    #[serde(default)]
    kind: CarKind,
}

/// Trains that run as one, coupled, front first (a train alone is a block of its own): where it is
/// on the track and how fast it goes. Only the server knows it: clients see its cars, which keep
/// their names in it, as their passengers know them by them.
#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Block {
    trains: Vec<Train>,
    run: Run,
    /// How high over the track it hangs: the introduction's car, until it is set down.
    hung: f32,
}

impl Block {
    fn cars(&self) -> u8 {
        self.trains
            .iter()
            .fold(0, |cars, train| cars.saturating_add(train.cars))
    }

    /// What its cars are, front first.
    fn kinds(&self) -> Vec<CarKind> {
        let kinds = |train: &Train| core::iter::repeat_n(train.kind, usize::from(train.cars));
        self.trains.iter().flat_map(kinds).collect()
    }

    /// How far it reaches from its middle, in meters.
    fn half(&self) -> f32 {
        rail::half_length(&self.kinds())
    }

    /// Whether it stands whole on the track: a save may be damaged.
    pub(crate) fn stands(&self, rails: &Track) -> bool {
        let on_track = rails
            .get(self.run.middle.stretch)
            .is_some_and(|stretch| (0.0..=stretch.length).contains(&self.run.middle.along));
        on_track && self.cars() > 0 && rail::fits(rails, self.run.middle, self.half())
    }

    /// The same where it is, at a standstill: nobody may be aboard any more.
    pub(crate) fn standing(&self) -> Self {
        let mut block = self.clone();
        block.run.speed = 0.0;
        block.hung = if block.hung > 0.0 {
            HUNG.min(block.hung)
        } else {
            0.0
        };
        block
    }

    /// Whether it is the players' train.
    fn has(&self, home: Home) -> bool {
        home.0.is_some_and(|car| self.index_of(car).is_some())
    }

    /// Its cars, front first, and where each is.
    fn places(&self, rails: &Track) -> impl Iterator<Item = (Car, CarPlace)> {
        let cars = (self.trains.iter()).flat_map(
            |&Train {
                 id: train, cars, ..
             }| { (0..cars).map(move |index| Car { train, index }) },
        );
        let up = Vec3::Y * self.hung;
        let places = rail::train_places(rails, self.run.middle, &self.kinds()).into_iter();
        cars.zip(places.map(move |place| CarPlace {
            position: place.position + up,
            ..place
        }))
    }

    /// Where `car` is in the block, counted from its front, if it is one of its.
    fn index_of(&self, car: Car) -> Option<usize> {
        let mut ahead = 0;
        for train in &self.trains {
            if train.id == car.train {
                return Some(ahead + usize::from(car.index));
            }
            ahead += usize::from(train.cars);
        }
        None
    }
}

/// How many places along the track the players' train is tried at: the one farthest from the
/// other trains wins.
const CANDIDATES: usize = 32;
/// How far apart two trains stand at least, coupler to coupler, in meters.
const GAP: f32 = 2.0;
/// How near its seat an engine on the mount of a car standing still must be to stay where it is,
/// in meters, and in radians from how it faces there: it rests on the floor, a little into it.
const SEATED: f32 = 0.01;
/// Slower than this, a train stopped by something only touches it, in meters per second.
const CRASH: f32 = 0.5;
/// How fast a train rams what is on the track, in meters per second: faster than pushed by hand.
const FAST: f32 = 2.0;
/// How far around the car being set down nobody may stand, in meters.
const UNDER: f32 = 0.4;
/// How hard it lands, as a train that hits something this fast, in meters per second.
const LANDING: f32 = 2.5;
/// How near its end what it rams is, in meters: more than a body's radius and a tick's way.
const BUMPER: f32 = 0.7;
/// How many trains a block holds at most.
const MAX_TRAINS: usize = 4;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Line>();
    app.init_resource::<Home>();
    app.init_resource::<Drawn>();
    app.add_message::<Crash>();
    app.add_message::<Landed>();
    app.add_message::<Worked>();
    app.add_observer(battery::let_go);
    app.add_systems(
        PreUpdate,
        park_trains.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(
        Update,
        leave_the_introduction.run_if(resource_exists::<Arena>),
    );
    app.add_systems(
        FixedUpdate,
        (
            (
                drop_riders,
                (set_down, run_trains, ram_props, open_gangways, seat_props)
                    .chain()
                    .run_if(resource_exists::<Arena>),
                (
                    handcar::hang,
                    handcar::lower,
                    handcar::roll,
                    handcar::assemble,
                )
                    .chain()
                    .run_if(resource_exists::<Arena>),
            )
                .chain()
                .before(PlayerMovementSystems),
            slide_doors.after(PlayerMovementSystems),
            (show_points, tell_crashes).after(PlayerActionSystems),
            (
                controls::fit_horns,
                controls::work_controls,
                controls::uncouple,
            )
                .chain()
                .in_set(PlayerActionSystems)
                .after(pick_up_items),
            battery::fill,
            battery::take_out
                .in_set(PlayerActionSystems)
                .after(pick_up_items),
            battery::plug_in.after(PlayerActionSystems),
            wrecks::unbolt.in_set(PlayerActionSystems),
            (
                battery::drain,
                wrecks::light,
                battery::strand,
                battery::end_game,
            )
                .chain()
                .after(PlayerActionSystems)
                .run_if(on_timer(Duration::from_secs_f32(battery::EVERY))),
        ),
    );
}

/// One entity per car of every train of the arena, its doors shut, and one for each train; the
/// players' own; and one for the track's switches, all straight on.
fn park_trains(
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    mut home: ResMut<Home>,
    parked: Query<Entity, Or<(With<Car>, With<Block>, With<Points>)>>,
    mut commands: Commands,
) {
    line.0 = arena.rails().clone();
    *home = Home::default();
    commands.spawn((
        Name::new("Points"),
        Points::default(),
        Replicate::to_clients(NetworkTarget::All),
    ));
    for entity in &parked {
        commands.entity(entity).despawn();
    }
    let mut park = |id: u16, train: StandingTrain| {
        let StandingTrain {
            middle,
            cars,
            kind,
            dead,
        } = train;
        let block = Block {
            trains: vec![Train { id, cars, kind }],
            run: Run { middle, speed: 0.0 },
            hung: 0.0,
        };
        let cars = spawn_block(&mut commands, &line, block);
        if let Some(&(_, first, place)) = cars.first() {
            match dead {
                true => {
                    let left = doors(kind, wrecks::doors(kind));
                    commands.entity(first).insert(left);
                    wrecks::dress(&mut commands, &line, middle, place);
                }
                false => power_up(&mut commands, place),
            }
        }
    };
    for (id, &train) in arena.trains().iter().enumerate() {
        let Ok(id) = u16::try_from(id) else {
            warn!("the map has more trains than the game can tell apart: the last ones stay away");
            break;
        };
        park(id, train);
    }
    let Some(car) = players_car(&arena) else {
        return;
    };
    // In the introduction, they make theirs (see [`handcar`]).
    if arena.introduction().is_none()
        && let Some(middle) = wake_place(&arena, &line)
    {
        let train = StandingTrain {
            middle,
            cars: 1,
            kind: CarKind::Metro,
            dead: false,
        };
        park(car.train, train);
        home.0 = Some(car);
    }
}

/// The car the players start with, named after the map's trains.
fn players_car(arena: &Arena) -> Option<Car> {
    Some(Car {
        train: u16::try_from(arena.trains().len()).ok()?,
        index: 0,
    })
}

/// Sets the introduction's car down once its lever is pulled, not on whoever is under it.
fn set_down(
    time: Res<Time<Fixed>>,
    line: Res<Line>,
    levers: Query<&Levers>,
    mut blocks: Query<&mut Block>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut landed: MessageWriter<Landed>,
    mut crashes: MessageWriter<Crash>,
) {
    if !levers.iter().any(|levers| levers.is_pulled(1)) {
        return;
    }
    for mut block in blocks.iter_mut().filter(|block| block.hung > 0.0) {
        let Some(kind) = block.trains.first().map(|train| train.kind) else {
            continue;
        };
        let place = rail::car_place(&line, block.run.middle, kind);
        let is_under = |feet: Vec3| {
            let at = place.to_local(feet);
            at.y < block.hung
                && at.x.abs() < kind.length() / 2.0 + UNDER
                && at.z.abs() < car::WIDTH / 2.0 + UNDER
        };
        if (players.iter()).any(|(feet, life)| life.is_alive() && is_under(feet.0)) {
            continue;
        }
        block.hung = (block.hung - HOIST * time.delta_secs()).max(0.0);
        if block.hung == 0.0 {
            landed.write(Landed);
            crashes.write(Crash {
                position: place.position,
                speed: LANDING,
            });
        }
    }
}

/// `block` on the track, its doors shut: one entity for it, and one per car, returned with where it is,
/// front first.
pub(crate) fn spawn_block(
    commands: &mut Commands,
    rails: &Track,
    block: Block,
) -> Vec<(Car, Entity, CarPlace)> {
    let cars = block
        .places(rails)
        .map(|(car, place)| {
            let entity = commands.spawn((
                Name::new("Car"),
                car,
                place,
                doors(place.kind, CarDoors::default()),
                CarControls::default(),
                Replicate::to_clients(NetworkTarget::All),
                InterpolationTarget::to_clients(NetworkTarget::All),
                RigidBody::Kinematic,
                BodyPosition(place.position),
                BodyRotation(place.rotation()),
            ));
            (car, entity.id(), place)
        })
        .collect();
    commands.spawn((Name::new("Train"), block));
    cars
}

/// The doors of a car of a `kind` open or shut as `doors` says, staying so.
pub(crate) fn doors(kind: CarKind, doors: CarDoors) -> impl Bundle {
    (doors, DoorTargets(doors.sides), train::body(kind, doors))
}

/// A charger with a full battery on the mount of the car at `place`: what every train comes with.
pub(crate) fn power_up(commands: &mut Commands, place: CarPlace) {
    let Some(seat) = train::seats(place.kind, PropKind::Charger).next() else {
        return;
    };
    let spawn = PropSpawn {
        orientation: place.rotation() * seat.rotation,
        velocity: place.rotation() * Vec3::X * place.speed,
        ..PropSpawn::new(PropKind::Charger, place.to_world(seat.translation))
    };
    commands.spawn((spawn.bundle(), Charger::full()));
}

/// What bringing robots back took of the chargers' batteries since they last drained, in full ones.
#[derive(Resource, Default)]
pub(crate) struct Drawn(pub(crate) f32);

/// How a player wakes or comes back: where its feet are, in the world and in its frame, which way it faces, and
/// what it is doing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Berth {
    pub(crate) at: Vec3,
    pub(crate) frame: FramePosition,
    pub(crate) heading: Heading,
    pub(crate) traversal: Traversal,
}

impl Berth {
    /// On its feet, in the world.
    pub(crate) fn standing(at: Vec3) -> Self {
        Self {
            at,
            frame: FramePosition::world(at),
            heading: Heading::default(),
            traversal: Traversal::Free,
        }
    }
}

/// Where players wake and come back: against their charger, wherever it is, or on the floor around it.
#[derive(SystemParam)]
pub(crate) struct Berths<'w, 's> {
    pub(crate) home: Res<'w, Home>,
    arena: Option<Res<'w, Arena>>,
    cars: Query<'w, 's, (&'static Car, &'static CarPlace, &'static CarDoors)>,
    #[allow(clippy::type_complexity)]
    chargers:
        Query<'w, 's, (&'static Position, &'static Orientation, &'static Charger), With<PropKind>>,
    #[allow(clippy::type_complexity)]
    props: Query<
        'w,
        's,
        (
            &'static PropKind,
            &'static Position,
            &'static Orientation,
            &'static Collider,
            Option<&'static Grabbed>,
        ),
    >,
}

/// How far apart players wake, in meters.
const BERTH: f32 = 0.9;
/// How far around their charger places to lie are looked for, in steps, and how long a step is, in meters.
const AROUND: i32 = 6;
const STEP: f32 = 0.5;

impl Berths<'_, '_> {
    /// Where `car` is.
    pub(crate) fn place_of(&self, car: Car) -> Option<&CarPlace> {
        let found = self.cars.iter().find(|(other, ..)| **other == car);
        found.map(|(_, place, _)| place)
    }

    /// Where the players' train is, if they have one.
    pub(crate) fn train(&self) -> Option<Vec3> {
        self.home
            .0
            .and_then(|car| Some(self.place_of(car)?.position))
    }

    /// Where a player wakes, clear of the others `up`: against the
    /// charger nearest the players' train, of those with power left, else from the floor beside it. Without any
    /// power, by a charger all the same once the crew has a train, for who joins it. None otherwise.
    pub(crate) fn free(&self, up: impl Iterator<Item = Vec3> + Clone) -> Option<Berth> {
        let home = self.train();
        let away = |at: Vec3| home.map_or(0.0, |home| home.distance(at));
        let (at, turn, _) = (self.chargers.iter())
            .filter(|(.., charger)| home.is_some() || charger.left() > 0.0)
            .min_by(|(a, _, one), (b, _, other)| {
                let is_flat = |charger: &Charger| charger.left() <= 0.0;
                (is_flat(one).cmp(&is_flat(other))).then(away(a.0).total_cmp(&away(b.0)))
            })?;
        let charger = (at.0, turn.0);
        let foot = at.0 - Vec3::Y * PropKind::Charger.definition().shape.size().y / 2.0;
        let mut steps: Vec<_> = (-AROUND..=AROUND)
            .flat_map(|x| (-AROUND..=AROUND).map(move |z| (x, z)))
            .collect();
        steps.sort_by_key(|(x, z)| x * x + z * z);
        let around = steps
            .into_iter()
            .map(|(x, z)| foot + turn.0 * Vec3::new(x as f32, 0.0, z as f32) * STEP);
        let places = (stands_at(charger).into_iter().chain(around))
            .filter_map(|feet| self.stand_up(feet + Vec3::Y * 0.2))
            .filter(|(feet, frame)| frame.car.is_some() || self.is_open(at.0, *feet));
        let mut first = None;
        let free = places
            .inspect(|place| first = first.or(Some(*place)))
            .find(|(feet, _)| up.clone().all(|other| other.distance(*feet) > BERTH));
        let (feet, frame) = free.or(first)?;
        // Out of it, or towards it.
        let (faces, traversal) = match is_at_charger(charger, feet) {
            true => (turn.0 * Vec3::X, Traversal::Undocking(0)),
            false => (at.0 - feet, Traversal::Waking(0)),
        };
        Some(Berth {
            at: feet,
            frame,
            heading: Heading::facing(faces.xz()),
            traversal,
        })
    }

    /// Whether no wall is between a charger at `at` and who stands at `feet`.
    fn is_open(&self, at: Vec3, feet: Vec3) -> bool {
        let to = feet + Vec3::Y * player::HEIGHT / 2.0 - at;
        let wall = (self.arena.as_ref())
            .and_then(|arena| arena.raycast(at, to.normalize_or_zero(), to.length()));
        wall.is_none()
    }

    /// Where who lies at `body` stands up, in the world and in its frame: in the car it lies in, or on
    /// the ground. None if it has no room there.
    pub(crate) fn stand_up(&self, body: Vec3) -> Option<(Vec3, FramePosition)> {
        let blocking = |feet| player::blocking_props(self.props.iter(), feet, None);
        let car = self.cars.iter().find(|(_, place, _)| place.holds(body));
        let Some((&car, place, doors)) = car else {
            let arena = self.arena.as_ref()?;
            let feet = body.with_y(arena.ground(body));
            let fits = body.y - feet.y < LYING
                && player::has_room(arena, feet, Stance::Standing, blocking(feet));
            return fits.then_some((feet, FramePosition::world(feet)));
        };
        let layout = place.kind.layout();
        let (low, high) = layout.inside;
        let margin = Vec3::new(player::RADIUS, 0.0, player::RADIUS);
        let feet = place
            .to_local(body)
            .clamp(low + margin, high - margin)
            .with_y(layout.floor());
        let world = place.to_world(feet);
        let walls = train::obstacles(*place, *doors);
        let blocked = obstacles::overlaps(walls, world, Stance::Standing)
            || obstacles::overlaps(blocking(world), world, Stance::Standing);
        let frame = FramePosition {
            car: Some(car),
            feet,
        };
        (!blocked).then_some((world, frame))
    }
}

/// How high a body may lie over the ground and still stand up there, in meters. On anything higher
/// (a car's roof, a crate), it stands up beside who revived it.
const LYING: f32 = 0.6;

/// How far a train of `cars` metro cars reaches from its middle, in meters.
fn half_length(cars: u8) -> f32 {
    f32::from(cars) * CarKind::Metro.length() / 2.0
}

/// What the players' train keeps clear of: the map's (the middle of each and half its length), and the
/// spawn points, where players appear on foot.
fn obstacles_to_trains(arena: &Arena) -> Vec<(Vec3, f32)> {
    let trains = arena.trains().iter();
    trains
        .map(|train| {
            let kinds = vec![train.kind; usize::from(train.cars)];
            let middle = rail::point(arena.rails(), train.middle);
            (middle, rail::half_length(&kinds))
        })
        .chain(arena.spawn_points().map(|spawn| (spawn, 0.0)))
        .collect()
}

/// Where a new train of `cars` cars may stand on the track: of the places at `picks` (fractions of
/// the track's length, from 0 to 1), those where it stands whole on it and [`GAP`] clear of
/// everything of `clear` (points, and how far around each), the farthest from them. None if there
/// is no room.
fn free_place(
    rails: &Track,
    clear: &[(Vec3, f32)],
    cars: u8,
    picks: impl IntoIterator<Item = f32>,
) -> Option<RailPlace> {
    let total: f32 = rails.iter().map(|stretch| stretch.length).sum();
    // Straight from its middle: never longer than along the track, so never too near.
    let room = |place: RailPlace| {
        let at = rail::point(rails, place);
        clear
            .iter()
            .map(|&(point, around)| at.distance(point) - half_length(cars) - around - GAP)
            .fold(f32::INFINITY, f32::min)
    };
    picks
        .into_iter()
        .filter_map(|pick| {
            let mut along = pick.clamp(0.0, 1.0) * total;
            let stretch = rails.iter().position(|stretch| {
                let on = along <= stretch.length;
                if !on {
                    along -= stretch.length;
                }
                on
            })?;
            Some(RailPlace { stretch, along })
        })
        .filter(|&place| rail::fits(rails, place, half_length(cars)))
        .map(|place| (place, room(place)))
        .filter(|&(_, room)| room >= 0.0)
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(place, _)| place)
}

/// Where the players' train waits for them (see [`free_place`]): at a platform under a town if one is
/// free, whose stairs lead into it; else at another; else anywhere.
fn wake_place(arena: &Arena, rails: &Track) -> Option<RailPlace> {
    let clear = &obstacles_to_trains(arena);
    let picks = core::iter::repeat_with(rand::random::<f32>).take(CANDIDATES);
    free_place(rails, clear, 1, stops(arena, true))
        .or_else(|| free_place(rails, clear, 1, stops(arena, false)))
        .or_else(|| free_place(rails, clear, 1, picks))
}

/// The stations' platforms in a town or out of one, as shares of the track (see [`free_place`]).
fn stops(arena: &Arena, in_a_town: bool) -> Vec<f32> {
    let rails = arena.rails();
    let total: f32 = rails.iter().map(|stretch| stretch.length).sum();
    let before = |stretch: usize| rails[..stretch].iter().map(|s| s.length).sum::<f32>();
    arena
        .stops()
        .iter()
        .filter(|&&stop| arena.is_in_a_town(rail::point(rails, stop)) == in_a_town)
        .map(|stop| (before(stop.stretch) + stop.along) / total)
        .collect()
}

/// Whether `point` is within the box of the car at `place`.
fn in_car(place: &CarPlace, point: Vec3) -> bool {
    let local = place.to_local(point);
    let layout = place.kind.layout();
    local.cmpge(layout.min).all() && local.cmple(layout.max).all()
}

/// Once the introduction's car is out of it, it is the players' train: they come back to it from then on.
fn leave_the_introduction(
    arena: Res<Arena>,
    line: Res<Line>,
    mut home: ResMut<Home>,
    blocks: Query<&Block>,
) {
    let Some(site) = arena.introduction().filter(|_| home.0.is_none()) else {
        return;
    };
    let car = Home(players_car(&arena));
    let block = blocks.iter().find(|block| block.has(car));
    if block.is_some_and(|block| !site.contains(rail::point(&line, block.run.middle))) {
        *home = car;
    }
}

/// `block` with `other` coupled to it, behind it if `behind`, ahead otherwise, every car
/// staying where it stands: one block, standing still.
fn coupled(rails: &Track, block: &Block, other: &Block, behind: bool) -> Block {
    let by = other.half();
    let (trains, by) = if behind {
        ([&block.trains[..], &other.trains].concat(), -by)
    } else {
        ([&other.trains[..], &block.trains].concat(), by)
    };
    Block {
        trains,
        run: Run {
            middle: rail::moved(rails, block.run.middle, by),
            speed: 0.0,
        },
        hung: 0.0,
    }
}

/// Puts back in the world whoever rides a car gone (the map changed), where it was.
fn drop_riders(cars: Query<&Car>, mut riders: Query<(&Position, &mut FramePosition)>) {
    for (position, mut frame) in &mut riders {
        if frame
            .car
            .is_some_and(|car| !cars.iter().any(|other| *other == car))
        {
            *frame = FramePosition::world(position.0);
        }
    }
}

/// How fast a train that ran as `before` hit something, if it did: another train or the end of the
/// track stop it where it was, when it eases or brakes to a stop anywhere else.
fn struck(before: Run, after: Run) -> Option<f32> {
    let dead = after.speed == 0.0 && after.middle == before.middle;
    Some(before.speed.abs()).filter(|&speed| dead && speed > CRASH)
}

/// Whether what stands `at` a place is on the track right ahead of a car running fast.
pub(crate) fn rams(place: &CarPlace, at: Vec3) -> bool {
    let local = place.to_local(at);
    let ahead = local.x * place.speed.signum() - place.kind.length() / 2.0;
    place.speed.abs() > FAST
        && (0.0..BUMPER).contains(&ahead)
        && local.z.abs() < place.kind.width() / 2.0
        && (-1.0..car::FLOOR - 0.1).contains(&local.y)
}

/// The props on the track that a train runs into: the physics throws them. Once pushed, they go as
/// fast as it.
fn ram_props(
    cars: Query<&CarPlace>,
    props: Query<(&BodyPosition, &LinearVelocity), With<PropKind>>,
    mut crashes: MessageWriter<Crash>,
) {
    for place in cars.iter().filter(|place| place.speed.abs() > FAST) {
        let along = place.rotation() * Vec3::X * place.speed.signum();
        for (at, velocity) in &props {
            if rams(place, at.0) && velocity.dot(along) < place.speed.abs() / 2.0 {
                crashes.write(Crash {
                    position: at.0,
                    speed: place.speed.abs(),
                });
            }
        }
    }
}

/// Tells every client what the trains hit.
fn tell_crashes(
    mut crashes: MessageReader<Crash>,
    mut senders: Query<&mut MessageSender<Crash>, (With<ClientOf>, With<Connected>)>,
) {
    for crash in crashes.read() {
        for mut sender in &mut senders {
            sender.send::<EventChannel>(*crash);
        }
    }
}

/// What a player using a car's doors on `side` does to them: opens them if they're shut, shuts
/// them otherwise, standing or on the move.
pub(crate) fn use_car_doors(doors: CarDoors, targets: &mut DoorTargets, side: Side) {
    let target = &mut targets.0[side as usize];
    *target = if doors.side(side) < SHUT && *target == 0.0 {
        1.0
    } else {
        0.0
    };
}

/// Moves every block along the track, its doors open or shut, as the players who grabbed its cars
/// pull it (see [`motion`]) or as its engines drive it, and its cars' bodies with it: by their
/// velocities, so that what lies in them rides along. A grip lets go as a prop's does. The players'
/// train couples to any it meets.
#[allow(clippy::type_complexity)]
fn run_trains(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    home: Res<Home>,
    mut blocks: Query<(Entity, &mut Block)>,
    mut cars: Query<(
        (Entity, &Car),
        &mut CarPlace,
        &mut CarControls,
        Option<&Grabbed>,
        &mut BodyPosition,
        &mut BodyRotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
    holders: Holders,
    riders: Query<(&PlayerId, &FramePosition, &HorizontalVelocity)>,
    props: Query<(&PropKind, &Position, &Orientation, Option<&Lever>), Without<Grabbed>>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let standing: Vec<_> = cars
        .iter()
        .map(|((_, car), place, ..)| (*car, *place))
        .collect();
    // The blocks that ran into others: which, which train they met, and whether from behind.
    let mut meetings = Vec::new();
    for (entity, mut block) in &mut blocks {
        let kinds = block.kinds();
        let mass = motion::mass(&kinds);
        let mut force = 0.0;
        // What the levers of the engines on its cars' mounts ask for, and whether its brakes are on.
        let mut levers = Vec::new();
        let mut braked = false;
        // Which way each end of a pump on it is pushed.
        let mut pushed = [None; 2];
        let mut is_pumped = false;
        for ((entity, car), place, controls, grabbed, ..) in &cars {
            if block.index_of(*car).is_none() {
                continue;
            }
            braked |= controls.brake;
            let aboard = riders
                .iter()
                .filter(|(_, frame, _)| frame.car == Some(*car));
            let has_pump = has_pump(place, props.iter().map(|(kind, at, ..)| (kind, at)));
            is_pumped |= has_pump;
            for (id, frame, _) in aboard.filter(|_| has_pump) {
                let way = held_by(id.0, &holders)
                    .and_then(|(eye, aim)| pump::pushes(place, frame.feet, eye, aim));
                if let Some(way) = way {
                    pushed[usize::from(way > 0.0)] = Some(way);
                }
            }
            let engine = props.iter().find(|(kind, position, ..)| {
                **kind == PropKind::Engine
                    && train::is_seated(place.kind, PropKind::Engine, place.to_local(position.0))
            });
            levers.extend(engine.map(|(.., lever)| lever.copied().unwrap_or_default().speed()));
            let Some(grabbed) = grabbed else {
                continue;
            };
            let point = place.to_world(grabbed.grip);
            // Nobody pulls a train it rides.
            let walker = riders
                .iter()
                .find(|(id, frame, _)| id.0 == grabbed.by && frame.car.is_none());
            let Some(((eye, direction), (.., walking))) = held_by(grabbed.by, &holders)
                .filter(|(eye, _)| eye.distance(point) <= SLIP_DISTANCE)
                .zip(walker)
            else {
                commands.entity(entity).try_remove::<Grabbed>();
                continue;
            };
            let along = place.rotation() * Vec3::X;
            let offset = (eye + direction * grabbed.distance - point).dot(along);
            let pace = walking.0.dot(Vec2::new(along.x, along.z));
            force += hand_force(mass, offset, block.run.speed, pace);
        }
        let still = Run {
            speed: 0.0,
            ..block.run
        };
        // Its engines drive it, and hold it at stop, unless players push it with every lever at stop.
        // Faster than a hand, it brakes down to a hand's pace, with its engines or without.
        let engines = u8::try_from(levers.len()).unwrap_or(u8::MAX);
        let driven = block.run.speed.abs() > motion::PUSH_SPEED
            || (engines > 0 && (force == 0.0 || levers.iter().any(|&speed| speed != 0.0)));
        let hands = pushed.iter().flatten().count() as u8;
        let rolls = is_pumped && block.run.speed.abs() > motion::PUSH_SPEED;
        let run = if block.hung > 0.0 {
            still
        } else if braked {
            motion::braked(&line, &kinds, block.run, dt)
        } else if engines == 0 && force == 0.0 && (hands > 0 || rolls) {
            // Pushed both ways from a standstill, it goes towards its front.
            let way = pushed
                .iter()
                .flatten()
                .fold(-1.0, |way: f32, one| way.max(*one));
            motion::pumped(&line, &kinds, hands, block.run, way, dt)
        } else if driven {
            let speed = match engines {
                0 => 0.0,
                _ => levers.iter().sum::<f32>() / f32::from(engines),
            };
            motion::driven(&line, &kinds, engines, block.run, speed, dt)
        } else {
            let others = (standing.iter()).filter(|(car, _)| block.index_of(*car).is_none());
            let stops = free_stops(
                &line,
                arena.stops(),
                &kinds,
                others.map(|(_, place)| *place),
            );
            motion::advanced(&line, &stops, &kinds, block.run, force, dt)
        };
        // Running into another train or a rockfall, it stops short.
        let ahead = rail::train_places(&line, run.middle, &kinds);
        let others = standing
            .iter()
            .filter(|(car, _)| block.index_of(*car).is_none())
            .map(|(car, place)| (car.train, place));
        let met = bumps(&ahead, run.speed, others);
        // The way it goes now: a pull may have turned it round within the tick.
        let behind = run.speed > 0.0;
        let blocked = (leading(&ahead, run.speed)).is_some_and(|coupler| {
            (props.iter())
                .filter(|(kind, ..)| **kind == PropKind::Rockfall)
                .any(|(_, at, turn, _)| is_in_rockfall(coupler, at.0, turn.0))
        });
        let run = if met.is_some() || blocked { still } else { run };
        if let Some(struck) = struck(block.run, run) {
            let end = usize::from(block.run.speed > 0.0);
            let car = if end == 1 {
                ahead.first()
            } else {
                ahead.last()
            };
            crashes.write_batch(car.map(|car| Crash {
                position: car.to_world(car.kind.layout().couplers[end]),
                speed: struck,
            }));
        }
        meetings.extend(met.map(|met| (entity, met, behind)));
        block.run = run;
        // Out of a way its switch isn't set to, it pushes it over.
        for (switch, branch) in line.switches_under(run.middle, rail::half_length(&kinds)) {
            if line.is_set(switch) != branch {
                line.set(switch, branch);
            }
        }
        let places: Vec<_> = block.places(&line).collect();
        for (
            (_, car),
            mut place,
            mut controls,
            _,
            mut position,
            mut rotation,
            mut linear,
            mut angular,
        ) in &mut cars
        {
            let Some(&(_, next)) = places.iter().find(|(other, _)| other == car) else {
                continue;
            };
            // Coupled to a train whose brakes are on, a car's go on.
            if controls.brake != braked {
                controls.brake = braked;
            }
            // From where it is to where it goes, over the tick; a turn the shortest way round.
            position.0 = place.position;
            rotation.0 = place.rotation();
            linear.0 = (next.position - place.position) / dt;
            let turn = (next.yaw - place.yaw + core::f32::consts::PI)
                .rem_euclid(core::f32::consts::TAU)
                - core::f32::consts::PI;
            angular.0 = Vec3::Y * turn / dt;
            place.set_if_neq(CarPlace {
                speed: run.speed,
                ..next
            });
        }
    }
    for (entity, met, behind) in meetings {
        let target = blocks
            .iter()
            .find(|(_, block)| block.trains.iter().any(|train| train.id == met))
            .map(|(target, _)| target);
        let pair = target.and_then(|target| blocks.get_many_mut([entity, target]).ok());
        if let Some([(_, runner), (_, mut block)]) = pair
            && (runner.has(*home) || block.has(*home))
            && block.trains.len() + runner.trains.len() <= MAX_TRAINS
        {
            *block = coupled(&line, &block, &runner, behind);
            commands.entity(entity).despawn();
            // The others meet again on the next tick: these may be of them.
            break;
        }
    }
}

/// Shows clients the switches as they are set.
fn show_points(line: Res<Line>, mut points: Query<&mut Points>) {
    if !line.is_changed() {
        return;
    }
    let set = (0..line.switches().len()).map(|switch| line.is_set(switch));
    if let Ok(mut points) = points.single_mut() {
        points.set_if_neq(Points(set.collect()));
    }
}

/// Holds what is on a car's mount there, turned as its seat says and riding it: one a mount, the first there. Any other engine's lever goes back to stop, so that none drives off as it's set on.
#[allow(clippy::type_complexity)]
fn seat_props(
    cars: Query<
        (
            Entity,
            &CarPlace,
            &BodyPosition,
            &BodyRotation,
            &LinearVelocity,
            &AngularVelocity,
        ),
        With<Car>,
    >,
    mut props: Query<
        (
            Entity,
            (&PropKind, &Position),
            (Option<&Grabbed>, Option<&Lever>),
            &mut BodyPosition,
            &mut BodyRotation,
            &mut LinearVelocity,
            &mut AngularVelocity,
        ),
        Without<Car>,
    >,
    mut commands: Commands,
) {
    let mut taken = Vec::new();
    for (entity, (kind, position), (grabbed, lever), mut body, mut turn, mut linear, mut angular) in
        &mut props
    {
        if train::mounted(*kind).is_none() {
            continue;
        }
        let on = cars
            .iter()
            .find_map(|(car, place, body, turn, linear, angular)| {
                let local = place.to_local(position.0);
                if grabbed.is_some() || !train::is_seated(place.kind, *kind, local) {
                    return None;
                }
                let away = |seat: &Transform| seat.translation.distance(local);
                let seat =
                    train::seats(place.kind, *kind).min_by(|a, b| away(a).total_cmp(&away(b)))?;
                // An engine's is the pump's too.
                let mount = (car, seat.translation.xz());
                (!taken.contains(&mount)).then_some((mount, seat, (body, turn, linear, angular)))
            });
        let Some((mount, seat, (car_body, car_turn, car_linear, car_angular))) = on else {
            if lever.is_some_and(|lever| lever.0 != 0) {
                commands.entity(entity).insert(Lever::default());
            }
            continue;
        };
        taken.push(mount);
        // Where the physics has the car over this tick, moving as it does. A car standing still
        // leaves it asleep where it sits, so that it isn't sent again.
        let arm = car_turn.0 * seat.translation;
        let still = car_linear.0 == Vec3::ZERO && car_angular.0 == Vec3::ZERO;
        let facing = car_turn.0 * seat.rotation;
        let is_there =
            body.0.distance(car_body.0 + arm) < SEATED && turn.0.angle_between(facing) < SEATED;
        if still && is_there {
            continue;
        }
        body.0 = car_body.0 + arm;
        turn.0 = facing;
        linear.0 = car_linear.0 + car_angular.0.cross(arm);
        angular.0 = car_angular.0;
    }
}

/// Opens the end doors of every car onto the gangway to the next car of its block, if that has walls too, and
/// shuts the others: onto a bare deck, whatever climbs it would walk in. And says which of its ends hold
/// another train.
fn open_gangways(
    blocks: Query<&Block>,
    mut cars: Query<(
        &Car,
        &CarPlace,
        &mut CarDoors,
        &mut CarControls,
        &mut Collider,
    )>,
) {
    for (car, place, mut doors, mut controls, mut collider) in &mut cars {
        let Some((block, index)) = blocks
            .iter()
            .find_map(|block| Some((block, block.index_of(*car)?)))
        else {
            continue;
        };
        let kinds = block.kinds();
        let beside = [Some(index + 1), index.checked_sub(1)];
        let ends = beside.map(|next| {
            next.and_then(|next| kinds.get(next))
                .is_some_and(|next| next.is_closed() && place.kind.is_closed())
        });
        let train = (block.trains.iter()).position(|train| train.id == car.train);
        let cars = train.map_or(1, |train| block.trains[train].cars);
        let coupled = [
            car.index + 1 == cars && train.is_some_and(|train| train + 1 < block.trains.len()),
            car.index == 0 && train.is_some_and(|train| train > 0),
        ];
        if controls.coupled != coupled {
            controls.coupled = coupled;
        }
        if doors.ends != ends {
            doors.ends = ends;
            *collider = train::body(place.kind, *doors);
        }
    }
}

/// Whether one of `props`, by its kind and where it is, is the pump of the car at `place`, on its mount.
pub(crate) fn has_pump<'a>(
    place: &CarPlace,
    mut props: impl Iterator<Item = (&'a PropKind, &'a Position)>,
) -> bool {
    place.kind.layout().pump.is_some()
        && props.any(|(kind, at)| {
            *kind == PropKind::Pump && train::is_seated(place.kind, *kind, place.to_local(at.0))
        })
}

/// Those of `stops` where a train of `cars` would stand clear of the `others`: the middle of a platform doesn't draw
/// a train just let go of back to the one that stands in its way, to couple to it again.
fn free_stops(
    rails: &Track,
    stops: &[RailPlace],
    cars: &[CarKind],
    others: impl Iterator<Item = CarPlace>,
) -> Vec<RailPlace> {
    let half = rail::half_length(cars);
    let others: Vec<_> = others.collect();
    let is_free = |stop: &&RailPlace| {
        let at = rail::point(rails, **stop);
        // Straight from its middle: never longer than along the track.
        (others.iter()).all(|other| other.position.distance(at) >= half + other.kind.length() / 2.0)
    };
    stops.iter().filter(is_free).copied().collect()
}

/// Which train a train whose cars stand at `places` (front first), going at `speed` (towards its
/// front if positive), runs into: the one of `others` (each car's train and place) its leading
/// coupler is in, if any.
fn bumps<'a>(
    places: &[CarPlace],
    speed: f32,
    mut others: impl Iterator<Item = (u16, &'a CarPlace)>,
) -> Option<u16> {
    let point = leading(places, speed)?;
    others
        .find(|(_, other)| in_car(other, point))
        .map(|(train, _)| train)
}

/// Whether the coupler at `coupler` is in the rockfall whose middle is `at`, turned by `turn`.
fn is_in_rockfall(coupler: Vec3, at: Vec3, turn: Quat) -> bool {
    let half = PropKind::Rockfall.definition().shape.size() / 2.0;
    let local = turn.inverse() * (coupler - at);
    local.abs().cmple(half).all()
}

/// Where the coupler is that a train whose cars stand at `places`, front first, going at `speed`, has ahead,
/// unless it stands.
fn leading(places: &[CarPlace], speed: f32) -> Option<Vec3> {
    let (place, end) = if speed > 0.0 {
        (places.first()?, 1)
    } else if speed < 0.0 {
        (places.last()?, 0)
    } else {
        return None;
    };
    let coupler = place.kind.layout().couplers.get(end)?;
    Some(place.to_world(*coupler))
}

/// How hard, along the track, a player pulls a train of `mass` kilograms going at `speed`, holding
/// it `offset` meters behind where it wants it, itself going at `pace` along the track: at its own
/// pace, plus what brings the train to where it holds it braking in time not to go past it, within
/// its strength. A train is too heavy to follow a hand at once as a prop does: it would swing to
/// and fro around it.
fn hand_force(mass: f32, offset: f32, speed: f32, pace: f32) -> f32 {
    let brake = STRENGTH / mass;
    let closing = (2.0 * brake * offset.abs())
        .sqrt()
        .min(SETTLE_RATE * offset.abs());
    let wanted = pace + closing.copysign(offset);
    ((wanted - speed) * mass / GRIP_RESPONSE).clamp(-STRENGTH, STRENGTH)
}

/// Slides every car's doors towards where they go, unless a living body is in the doorway of
/// doors closing.
fn slide_doors(
    time: Res<Time<Fixed>>,
    mut cars: Query<(&CarPlace, &mut CarDoors, &DoorTargets, &mut Collider)>,
    bodies: Query<(&Position, Option<&Stance>, &Life), Without<Car>>,
) {
    let dt = time.delta_secs();
    for (place, mut doors, targets, mut collider) in &mut cars {
        let mut next = *doors;
        for side in Side::BOTH {
            next.sides[side as usize] = doors.slid(side, targets.0[side as usize], dt);
        }
        if next == *doors {
            continue;
        }
        // How deep the leaves are in the bodies around the car, as open as `doors` says: closing,
        // they must not go deeper.
        let depth = |doors: CarDoors| {
            let leaves: Vec<_> = train::obstacles(*place, doors).collect();
            bodies
                .iter()
                .filter(|(feet, _, life)| life.is_alive() && place.is_near(feet.0))
                .flat_map(|(feet, stance, _)| {
                    let stance = stance.copied().unwrap_or_default();
                    let (body, center) = obstacles::player_body(feet.0, stance);
                    leaves
                        .iter()
                        .filter_map(move |leaf| leaf.touch(body, center, 0.0))
                })
                .map(|contact| contact.penetration)
                .fold(0.0_f32, f32::max)
        };
        let closing = Side::BOTH
            .into_iter()
            .any(|side| next.side(side) < doors.side(side));
        if closing && depth(next) > obstacles::CONTACT_MARGIN.max(depth(*doors) + 1e-4) {
            continue;
        }
        *doors = next;
        *collider = train::body(place.kind, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::tunnel::Stretch;

    /// Where a car held `offset` meters short of where its holder wants it, rolling at `speed`,
    /// ends up after `seconds` of the holder going at `pace`: its offset and speed then.
    fn held(mut offset: f32, mut speed: f32, pace: f32, seconds: f32) -> (f32, f32) {
        let mass = motion::CAR_MASS;
        let dt = 1.0 / 64.0;
        for _ in 0..(seconds / dt) as usize {
            speed += hand_force(mass, offset, speed, pace) / mass * dt;
            offset += (pace - speed) * dt;
        }
        (offset, speed)
    }

    #[test]
    fn a_train_hits_the_end_of_the_track_and_not_the_platform_it_eases_onto() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/maps/outpost.ron");
        let map = sukid_shared::pack::MapPack::load(path.as_ref())
            .unwrap()
            .map;
        let arena = Arena::new(&map);
        let (rails, stop) = (arena.rails(), arena.stops()[0]);
        let dt = 1.0 / 64.0;
        // Let go at a hand's fastest, from anywhere near the middle of the platform.
        for tenth in -40..40 {
            let mut run = Run {
                middle: rail::moved(rails, stop, tenth as f32 / 10.0 + 0.05),
                speed: motion::PUSH_SPEED,
            };
            for _ in 0..64 * 4 {
                let next = motion::advanced(rails, arena.stops(), &[CarKind::Metro], run, 0.0, dt);
                assert_eq!(struck(run, next), None, "{run:?} {next:?}");
                run = next;
            }
        }
        // Driven on until the track ends: once.
        let mut run = Run {
            middle: stop,
            speed: 0.0,
        };
        let mut hits = Vec::new();
        for _ in 0..64 * 300 {
            let next = motion::driven(rails, &[CarKind::Metro], 1, run, motion::FULL_SPEED, dt);
            hits.extend(struck(run, next));
            run = next;
        }
        assert_eq!(hits.len(), 1, "{hits:?}");
    }

    #[test]
    fn a_hand_brings_a_car_to_rest_where_it_holds_it() {
        // Rolling past its holder standing still, it stops, without going far past nor swinging
        // back and forth.
        let (offset, speed) = held(0.0, motion::PUSH_SPEED, 0.0, 20.0);
        assert!(
            offset.abs() < 0.01 && speed.abs() < 0.01,
            "{offset} {speed}"
        );
        let mut worst: f32 = 0.0;
        for tenth in 1..200 {
            let (offset, _) = held(0.0, motion::PUSH_SPEED, 0.0, tenth as f32 / 10.0);
            worst = worst.min(offset);
        }
        let stopping = motion::PUSH_SPEED.powi(2) / (2.0 * STRENGTH / motion::CAR_MASS);
        assert!(worst > -stopping - 0.1, "{worst}");
        // Walked along, it keeps up with its holder's pace, within its strength.
        let (offset, speed) = held(0.5, 0.0, 1.0, 10.0);
        assert!(
            (speed - 1.0).abs() < 0.01 && offset.abs() < 0.05,
            "{offset} {speed}"
        );
        assert!(hand_force(motion::CAR_MASS, 100.0, 0.0, 9.0) <= STRENGTH);
    }

    #[test]
    fn the_players_train_stands_whole_on_the_track_clear_of_trains_and_spawns() {
        use sukid_shared::city::tunnel::network::{NetworkParams, generate};
        for seed in [1, 2, 3] {
            let arena = Arena::new(&generate(seed, &NetworkParams::default()).map());
            let rails = arena.rails();
            let middle =
                wake_place(&arena, rails).unwrap_or_else(|| panic!("seed {seed}: no room"));
            assert!(rail::fits(rails, middle, half_length(1)));
            let at = rail::point(rails, middle);
            for &StandingTrain {
                middle: other,
                cars,
                ..
            } in arena.trains()
            {
                let apart = at.distance(rail::point(rails, other));
                assert!(apart >= half_length(1 + cars) + GAP);
            }
            for spawn in arena.spawn_points() {
                assert!(at.distance(spawn) >= half_length(1) + GAP);
            }
        }
        // Without track, there is no room.
        assert_eq!(free_place(&Track::default(), &[], 1, [0.5]), None);
    }

    #[test]
    fn the_players_train_waits_under_the_town() {
        use sukid_shared::city::tunnel::network::{NetworkParams, generate};
        use sukid_shared::pack::MapPack;
        let kedrovy = MapPack::from_bytes(include_bytes!("../../shared/maps/kedrovy.sukmap"));
        let network = generate(3, &NetworkParams::default());
        let arena = Arena::new(&network.map_with(&[kedrovy.unwrap()]).map);
        let middle = wake_place(&arena, arena.rails()).unwrap();
        assert!(arena.is_in_a_town(rail::point(arena.rails(), middle)));
    }

    #[test]
    fn a_platform_does_not_draw_a_train_back_to_the_one_that_let_go_of_it() {
        let rails = straight(400.0);
        let at = |along| RailPlace { stretch: 0, along };
        let stops = [at(100.0), at(300.0)];
        // A handcar let go of by a metro car whose middle was near the platform's.
        let handcar = rail::car_place(&rails, at(110.0), CarKind::Handcar);
        let metro = [CarKind::Metro];
        let free = |others: &[CarPlace]| free_stops(&rails, &stops, &metro, others.iter().copied());
        assert_eq!(free(&[handcar]), [at(300.0)]);
        assert_eq!(free(&[]), stops);
        let clear = rail::car_place(&rails, at(112.0), CarKind::Handcar);
        assert_eq!(free(&[clear]), stops);
    }

    #[test]
    fn a_train_running_into_another_stops_at_its_coupler() {
        let at = |x: f32, z: f32| CarPlace {
            position: Vec3::new(x, 0.0, z),
            yaw: 0.0,
            speed: 0.0,
            ..default()
        };
        let met = |speed, other: CarPlace| bumps(&[at(0.0, 0.0)], speed, [(7, &other)].into_iter());
        let layout = CarKind::Metro.layout();
        let length = layout.max.x - layout.min.x;
        // Its front coupler into the next one's rear, but not if it backs away from it.
        let touching = at(length - 0.05, 0.0);
        assert_eq!(met(1.0, touching), Some(7));
        assert_eq!(met(-1.0, touching), None);
        assert_eq!(met(0.0, touching), None);
        // Short of it, or beside it on another track, it goes on.
        assert_eq!(met(1.0, at(length + 0.05, 0.0)), None);
        assert_eq!(met(1.0, at(length - 0.05, 6.0)), None);
        // Backing into one behind it, it stops too.
        assert_eq!(met(-1.0, at(0.05 - length, 0.0)), Some(7));
    }

    #[test]
    fn a_train_meets_a_rockfall_with_the_end_it_goes_by() {
        // Down a track along z, whose rocks lie across it.
        let turn = Quat::from_rotation_y(-core::f32::consts::FRAC_PI_2);
        let place = CarPlace {
            position: Vec3::new(5.0, 0.0, 20.0),
            yaw: -core::f32::consts::FRAC_PI_2,
            speed: 0.0,
            ..default()
        };
        let half = PropKind::Rockfall.definition().shape.size() / 2.0;
        let front = leading(&[place], 1.0).unwrap();
        assert!(front.z > 20.0 + CarKind::Metro.layout().max.x - 1.0);
        let met = |speed: f32, z: f32| {
            let rocks = Vec3::new(5.0, half.y, z);
            leading(&[place], speed).is_some_and(|coupler| is_in_rockfall(coupler, rocks, turn))
        };
        let touching = front.z + half.x - 0.05;
        assert!(met(1.0, touching));
        assert!(!met(1.0, touching + 0.1));
        // Backing away from it, or standing, it isn't stopped by it.
        assert!(!met(-1.0, touching) && !met(0.0, touching));
    }

    /// A straight track along x from 0, `length` meters long.
    fn straight(length: f32) -> Track {
        Track::new(vec![Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length,
            bend: 0.0,
        }])
    }

    fn standing(trains: Vec<Train>, along: f32) -> Block {
        Block {
            trains,
            run: Run {
                middle: RailPlace { stretch: 0, along },
                speed: 0.0,
            },
            hung: 0.0,
        }
    }

    #[test]
    fn coupled_trains_run_as_one_where_they_stand() {
        let rails = straight(400.0);
        let map = standing(
            vec![Train {
                id: 0,
                cars: 2,
                kind: CarKind::Metro,
            }],
            200.0,
        );
        let behind = standing(
            vec![Train {
                id: 1,
                cars: 1,
                kind: CarKind::Metro,
            }],
            200.0 - 1.5 * car::LENGTH,
        );
        let ahead = standing(
            vec![Train {
                id: 2,
                cars: 1,
                kind: CarKind::Metro,
            }],
            200.0 + 1.5 * car::LENGTH,
        );
        let block = coupled(&rails, &map, &behind, true);
        let block = coupled(&rails, &block, &ahead, false);
        let after: Vec<_> = block.places(&rails).collect();
        assert_eq!(after.len(), 4);
        for (car, place) in [&map, &behind, &ahead]
            .iter()
            .flat_map(|b| b.places(&rails))
        {
            let (_, now) = after[block.index_of(car).unwrap()];
            assert!(now.position.distance(place.position) < 1e-3, "{car:?}");
        }
        let home = |train| Home(Some(Car { train, index: 0 }));
        assert!(block.has(home(1)) && !block.has(home(9)) && !block.has(Home(None)));
    }

    #[test]
    fn players_wake_against_the_charger_then_around_it() {
        use bevy::ecs::system::RunSystemOnce;
        for kind in [CarKind::Metro, CarKind::Handcar] {
            let mut world = World::new();
            let place = CarPlace {
                kind,
                ..CarPlace::default()
            };
            let car = Car { train: 0, index: 0 };
            world.insert_resource(Home(Some(car)));
            world.spawn((car, place, CarDoors::default()));
            world
                .run_system_once(move |mut commands: Commands| {
                    power_up(&mut commands, place);
                    // Another, flat, by the train's middle, brings nobody back.
                    commands.spawn((
                        PropKind::Charger,
                        Position(place.position),
                        Orientation::default(),
                        Charger::default(),
                    ));
                })
                .unwrap();
            let collider = PropKind::Charger.definition().shape.collider();
            let chargers: Vec<_> = (world.query::<(Entity, &Charger)>().iter(&world))
                .filter(|(_, charger)| charger.left() > 0.0)
                .map(|(charger, _)| charger)
                .collect();
            for charger in chargers {
                world.entity_mut(charger).insert(collider.clone());
            }
            let mut up: Vec<Vec3> = Vec::new();
            for index in 0..4 {
                let others = up.clone();
                let berth = world
                    .run_system_once(move |berths: Berths| berths.free(others.iter().copied()))
                    .unwrap()
                    .unwrap();
                let against = matches!(berth.traversal, Traversal::Undocking(0));
                assert_eq!(against, index == 0, "{kind:?} {berth:?}");
                assert_eq!(berth.frame.car, Some(car));
                assert!(train::inside(kind, berth.frame.feet + Vec3::Y * 0.5));
                assert!(
                    up.iter().all(|other| other.distance(berth.at) > BERTH),
                    "{up:?} {berth:?}"
                );
                up.push(berth.at);
            }
        }
    }

    #[test]
    fn using_a_cars_doors_opens_them_then_shuts_them() {
        let mut targets = DoorTargets::default();
        use_car_doors(CarDoors::default(), &mut targets, Side::Right);
        assert_eq!(targets.0, [0.0, 1.0]);
        // Opening, or open, a use shuts them.
        use_car_doors(CarDoors::sides([0.0, 0.4]), &mut targets, Side::Right);
        assert_eq!(targets.0, [0.0, 0.0]);
    }
}
