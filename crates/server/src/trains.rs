//! The trains: the server puts one entity per car of every train the arena stands on the rails
//! (see [`sukid_shared::train`]) and of the one each player wakes in, moves them along the track
//! as players pull them by hand (see [`motion`]), opens and closes their doors for the players who
//! use them, and slides them, never shutting them on a body in the doorway.
//!
//! A player grabs a car as it grabs a prop (see [`crate::grabs`]): by the point it aims at, which
//! it then pulls towards where it aims, with its strength. What goes along the track moves the
//! train, a heavy one.
//!
//! Coupled trains run as one block: a newcomer's train arrives through the tunnels by itself and
//! couples to the players' (see [`arrival`]); a train whose player leaves goes, and the trains on
//! either side of it part where they stand.
//!
//! An engine set on a car's mount drives its block as its lever says (see [`motion::driven`]):
//! the server holds it there ([`seat_props`]), a prop riding the car, until a player drags it off.
//!
//! So it holds a horn on the bracket of a car's front. A driver's brake stops the whole block, and holds it
//! against its engines and any hand; one arriving brakes by itself (see [`controls`]).
//!
//! The junctions' switches are set by hand, a lever beside the track (see [`Switches`]), never under
//! a train. The server's track ([`Line`]) goes the way they are set.
//!
//! A car is a kinematic body of the physics simulation, moved by its velocity, so props bump into
//! it, lie on its floor and ride it; players and creatures meet it through the movement rules. Its
//! doors open and shut whether it stands or moves, and it moves with them open: who is on it rides
//! it, inside or on its roof, and who steps off keeps its speed (see `sukid_shared::player`).

mod controls;

use crate::grabs::{Holders, SLIP_DISTANCE, held_by};
use crate::introduction::{Afresh, Introduced, Introduction};
use crate::items::pick_up_items;
use crate::players::{Motion, PlayerActionSystems};
use crate::saves::Saves;
pub(crate) use controls::Worked;

use avian3d::prelude::{
    AngularVelocity, Collider, LinearVelocity, Position as BodyPosition, RigidBody,
    Rotation as BodyRotation,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::car;
use sukid_shared::explosions::EventChannel;
use sukid_shared::introduction::{CAR, HOIST, HUNG, Levers, Site};
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::obstacles;
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::player::STRENGTH;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{
    FramePosition, HorizontalVelocity, Momentum, PlayerId, Position, Stance, Traversal,
};
use sukid_shared::train::motion::{self, Run};
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::{
    self, Car, CarControls, CarDoors, CarPlace, Crash, Lever, Points, SHUT, Side, layout,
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
    /// Sets the `index`th switch the other way: not under a train, whose bogies would part, nor
    /// while a newcomer's train arrives, which would lose its way.
    pub(crate) fn throw(&mut self, index: usize) {
        let held = self.blocks.iter().any(|block| {
            let under = self.line.switches_under(block.run.middle, block.cars());
            block.arriving.is_some() || under.iter().any(|&(switch, _)| switch == index)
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
    blocks: Query<'w, 's, &'static Block>,
}

impl PlayersTrain<'_, '_> {
    /// Its middle on the track, and how many cars it has, if there is one.
    pub(crate) fn place(&self) -> Option<(RailPlace, u8)> {
        let blocks: Vec<&Block> = self.blocks.iter().collect();
        players_block(&blocks).map(|block| (block.run.middle, block.cars()))
    }

    pub(crate) fn rails(&self) -> &Track {
        &self.line
    }
}

/// How high over the track the introduction's car hangs, on its block, until it is set down.
#[derive(Component, Clone, Copy, Debug)]
struct Hung(f32);

/// The introduction's car stands on the track.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Landed;

/// A car hangs in the introduction, for its next players.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Hoisted;

/// How many players' trains there were: each is named by it, counted down from the top, apart from
/// the map's (counted up), and never named twice while a client may still know an old one by it.
#[derive(Resource, Default)]
pub(crate) struct Named(u16);

impl Named {
    fn next(&mut self) -> u16 {
        let id = u16::MAX - self.0;
        self.0 = self.0.wrapping_add(1);
        id
    }
}

/// Where the server slides a car's doors to, on each side: 0 shut, 1 open.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DoorTargets([f32; 2]);

/// How fast a train held near where its holder wants it closes the gap, per meter left.
const SETTLE_RATE: f32 = 2.0;
/// How long a player takes to put its strength into a train's speed, in seconds.
const GRIP_RESPONSE: f32 = 0.06;

/// A train of the map or of a player: which one (see [`Car::train`]), how many cars it has, and
/// the player whose own it is, if any.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Train {
    id: u16,
    cars: u8,
    owner: Option<Entity>,
}

/// Trains that run as one, coupled, front first (a train alone is a block of its own): where it is
/// on the track and how fast it goes, and, while a player's train arrives to couple, how far it
/// still has to go before it meets the trains it couples to, in meters. Only the server knows it:
/// clients see its cars, which keep their names in it, as their passengers know them by them.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Block {
    trains: Vec<Train>,
    run: Run,
    arriving: Option<f32>,
}

impl Block {
    fn cars(&self) -> u8 {
        self.trains
            .iter()
            .fold(0, |cars, train| cars.saturating_add(train.cars))
    }

    /// Whether a player's own train is in it.
    fn is_owned(&self) -> bool {
        self.trains.iter().any(|train| train.owner.is_some())
    }

    /// Where `car` is in the block, counted from its front, if it is one of its.
    pub(crate) fn index_of(&self, car: Car) -> Option<usize> {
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

/// How many places along the track a player's new train is tried at: the one farthest from the
/// other trains wins.
const CANDIDATES: usize = 32;
/// How far apart two trains stand at least, coupler to coupler, in meters.
const GAP: f32 = 2.0;
/// How far along the track a newcomer's train starts to arrive, in meters: out of sight of the
/// players it joins, in the tunnels.
const APPROACH: f32 = 120.0;
/// How far past where it should have met them an arriving train gives up, in meters: the trains it
/// was heading for left, or were pulled away.
const OVERRUN: f32 = 2.0;
/// How near its seat an engine on the mount of a car standing still must be to stay where it is,
/// in meters: it rests on the floor, a little into it.
const SEATED: f32 = 0.01;
/// Below this speed, in meters per second, a car stands still: who sleeps in it wakes.
const STILL: f32 = 0.05;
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
/// How many trains a block holds at most: one per player.
const MAX_TRAINS: usize = 4;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Line>();
    app.init_resource::<Named>();
    app.add_message::<Crash>();
    app.add_message::<Landed>();
    app.add_message::<Hoisted>();
    app.add_message::<Worked>();
    app.add_systems(
        PreUpdate,
        park_trains.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(
        Update,
        (
            wake_in_trains,
            leave_the_introduction,
            hang_car,
            scrap_trains,
        )
            .chain()
            .run_if(resource_exists::<Arena>),
    );
    app.add_systems(
        FixedUpdate,
        (
            (
                drop_riders,
                (
                    set_down,
                    run_trains,
                    ram_props,
                    open_gangways,
                    seat_props,
                    get_up,
                )
                    .chain()
                    .run_if(resource_exists::<Arena>),
            )
                .before(PlayerMovementSystems),
            slide_doors.after(PlayerMovementSystems),
            (show_points, tell_crashes).after(PlayerActionSystems),
            (controls::fit_horns, controls::work_controls)
                .chain()
                .in_set(PlayerActionSystems)
                .after(pick_up_items),
        ),
    );
}

/// One entity per car of every train of the arena, its doors shut, and one for each train; and one
/// for its switches, all straight on.
fn park_trains(
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    parked: Query<Entity, Or<(With<Car>, With<Block>, With<Points>)>>,
    mut commands: Commands,
) {
    line.0 = arena.rails().clone();
    commands.spawn((
        Name::new("Points"),
        Points::default(),
        Replicate::to_clients(NetworkTarget::All),
    ));
    for entity in &parked {
        commands.entity(entity).despawn();
    }
    for (id, &(middle, cars)) in arena.trains().iter().enumerate() {
        let Ok(id) = u16::try_from(id) else {
            warn!("the map has more trains than the game can tell apart: the last ones stay away");
            break;
        };
        let train = Train {
            id,
            cars,
            owner: None,
        };
        spawn_train(
            &mut commands,
            &line,
            train,
            Run { middle, speed: 0.0 },
            None,
        );
    }
}

/// Hangs the car players find in the introduction when there is none, at first and each time one left,
/// its lever up again: once no other car is under the hoist.
pub(crate) fn hang_car(
    arena: Res<Arena>,
    line: Res<Line>,
    mut introduction: ResMut<Introduction>,
    mut named: ResMut<Named>,
    places: Query<&CarPlace>,
    mut levers: Query<&mut Levers>,
    mut hoisted: MessageWriter<Hoisted>,
    mut commands: Commands,
) {
    let Some(site) = (arena.introduction()).filter(|_| introduction.train.is_none()) else {
        return;
    };
    let over = site.at(Vec3::X * CAR);
    if (places.iter()).any(|place| place.position.distance(over) < car::LENGTH + GAP) {
        return;
    }
    let Some(middle) = rail::snap(&line, over, 1.0) else {
        return;
    };
    let train = Train {
        id: named.next(),
        cars: 1,
        owner: None,
    };
    introduction.train = Some(train.id);
    let run = Run { middle, speed: 0.0 };
    let (block, cars) = spawn_train(&mut commands, &line, train, run, None);
    commands.entity(block).insert(Hung(HUNG));
    // Its doors are open: one goes through it.
    let doors = CarDoors {
        sides: [1.0; 2],
        ..default()
    };
    for car in cars {
        let open = (doors, DoorTargets([1.0; 2]), train::body(doors));
        commands.entity(car).insert(open);
    }
    for mut levers in levers.iter_mut().filter(|levers| levers.is_pulled(1)) {
        levers.raise(1);
    }
    hoisted.write(Hoisted);
}

/// Sets the introduction's car down once its lever is pulled, not on whoever is under it, nor on a
/// train driven back there.
fn set_down(
    time: Res<Time<Fixed>>,
    line: Res<Line>,
    levers: Query<&Levers>,
    mut hung: Query<(Entity, &Block, &mut Hung)>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    cars: Query<(&Car, &CarPlace)>,
    mut landed: MessageWriter<Landed>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    if !levers.iter().any(|levers| levers.is_pulled(1)) {
        return;
    }
    for (entity, block, mut hung) in &mut hung {
        let place = rail::car_place(&line, block.run.middle);
        let is_under = |feet: Vec3| {
            let at = place.to_local(feet);
            at.y < hung.0
                && at.x.abs() < car::LENGTH / 2.0 + UNDER
                && at.z.abs() < car::WIDTH / 2.0 + UNDER
        };
        let is_barred = cars.iter().any(|(car, other)| {
            block.index_of(*car).is_none() && other.position.distance(place.position) < car::LENGTH
        });
        if is_barred || (players.iter()).any(|(feet, life)| life.is_alive() && is_under(feet.0)) {
            continue;
        }
        hung.0 -= HOIST * time.delta_secs();
        if hung.0 <= 0.0 {
            commands.entity(entity).remove::<Hung>();
            landed.write(Landed);
            crashes.write(Crash {
                position: place.position,
                speed: LANDING,
            });
        }
    }
}

/// `train` running as `run` says, its doors shut, a block of its own (arriving as `arriving`
/// says): one entity for it, and one per car, returned, the cars front first.
fn spawn_train(
    commands: &mut Commands,
    rails: &Track,
    train: Train,
    run: Run,
    arriving: Option<f32>,
) -> (Entity, Vec<Entity>) {
    let block = commands.spawn((
        Name::new("Train"),
        Block {
            trains: vec![train],
            run,
            arriving,
        },
    ));
    let block = block.id();
    let places = rail::train_places(rails, run.middle, train.cars);
    let cars = (0..train.cars)
        .zip(places)
        .map(|(index, place)| {
            commands
                .spawn((
                    Name::new("Car"),
                    Car {
                        train: train.id,
                        index,
                    },
                    place,
                    CarDoors::default(),
                    CarControls::default(),
                    DoorTargets::default(),
                    Replicate::to_clients(NetworkTarget::All),
                    InterpolationTarget::to_clients(NetworkTarget::All),
                    RigidBody::Kinematic,
                    train::body(CarDoors::default()),
                    BodyPosition(place.position),
                    BodyRotation(place.rotation()),
                ))
                .id()
        })
        .collect();
    (block, cars)
}

/// On a player who starts over as if it had just joined, its save forgotten (see
/// [`crate::console`]): it wakes again, and the train it had goes.
#[derive(Component)]
pub(crate) struct Anew;

/// The car of a player's own train where it wakes, and comes back after a death.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct OwnTrain(pub(crate) Car);

/// Where a player wakes in its car: in the middle of its floor, between its doors.
pub(crate) fn berth() -> Vec3 {
    Vec3::Y * layout().floor()
}

/// How far a train of `cars` cars reaches from its middle, in meters.
fn half_length(cars: u8) -> f32 {
    f32::from(cars) * car::LENGTH / 2.0
}

/// What a new train keeps clear of: every other train (its middle and half its length), and the
/// spawn points, where players appear on foot.
fn obstacles_to_trains(arena: &Arena, trains: &[(RailPlace, u8)]) -> Vec<(Vec3, f32)> {
    trains
        .iter()
        .map(|&(middle, cars)| (rail::point(arena.rails(), middle), half_length(cars)))
        .chain(arena.spawn_points().map(|spawn| (spawn, 0.0)))
        // The introduction's track is for those who wake there.
        .chain(
            arena
                .introduction()
                .map(|site| (site.at(Vec3::X * CAR / 2.0), CAR / 2.0)),
        )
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
        .filter(|&place| rail::fits(rails, place, cars))
        .map(|place| (place, room(place)))
        .filter(|&(_, room)| room >= 0.0)
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(place, _)| place)
}

/// Where a waking player's train stands, clear of `clear` (see [`free_place`]): at a platform
/// under a town if one is free, whose stairs lead into it; else at another; else anywhere.
fn wake_place(arena: &Arena, rails: &Track, clear: &[(Vec3, f32)]) -> Option<RailPlace> {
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

/// The block a newcomer's train couples to: the players'.
fn players_block<'a>(blocks: &[&'a Block]) -> Option<&'a Block> {
    blocks
        .iter()
        .copied()
        .find(|block| block.arriving.is_none() && block.is_owned())
}

/// Sets the switches from `block` to where a train starts to arrive to it, as `run` says, `left`
/// meters short of it: as a car coming out to it would push them, or it could go another way.
fn set_the_way(rails: &mut Track, block: &Block, run: Run, left: f32) {
    let way = -run.speed.signum();
    let far = half_length(block.cars()) + half_length(1) + left;
    for step in 0..=(far / half_length(1)) as usize {
        let along = way * step as f32 * half_length(1);
        let Some(place) = rail::reached(rails, block.run.middle, along) else {
            break;
        };
        for (switch, branch) in rails.switches_under(place, 1) {
            rails.set(switch, branch);
        }
    }
}

/// How a newcomer's train of `cars` cars arrives to couple to the block of the players already
/// there, and how far it runs: from [`APPROACH`] along the track behind it (or ahead of it,
/// without room behind, or nearer on a short line), heading for it, on track no other train
/// stands on, out of the introduction (`site`), where another car hangs. None if there is no such
/// block, it is full, or there is no room.
fn arrival(rails: &Track, site: Option<Site>, blocks: &[&Block], cars: u8) -> Option<(Run, f32)> {
    let arriving = blocks
        .iter()
        .filter(|block| block.arriving.is_some())
        .count();
    let joined = players_block(blocks)?;
    if joined.trains.len() + arriving >= MAX_TRAINS {
        return None;
    }
    let others: Vec<CarPlace> = blocks
        .iter()
        .filter(|block| !core::ptr::eq(**block, joined))
        .flat_map(|block| rail::train_places(rails, block.run.middle, block.cars()))
        .collect();
    let reach = half_length(joined.cars()) + half_length(cars);
    // Behind the block (-1), it comes forwards; ahead of it, backwards. From nearer on a short
    // line.
    let ways = [1.0, 0.5, 0.25].map(|share| APPROACH * share);
    let ways = ways
        .into_iter()
        .flat_map(|approach| [(-1.0_f32, approach), (1.0, approach)]);
    ways.into_iter().find_map(|(end, approach)| {
        let coupled = rail::reached(rails, joined.run.middle, end * reach)?;
        let start = rail::reached(rails, coupled, end * approach)?;
        // What it runs over, from where it starts to where it couples, its own length included.
        let steps = ((approach + 2.0 * half_length(cars)) / 2.0) as usize;
        let clear = (0..=steps).all(|step| {
            let along = end * (step as f32 * 2.0 - half_length(cars));
            let at = rail::point(rails, rail::moved(rails, coupled, along)) + Vec3::Y * car::FLOOR;
            !others.iter().any(|other| in_car(other, at))
                && !site.is_some_and(|site| site.contains(at))
        });
        let run = Run {
            middle: start,
            speed: -end * motion::arriving(approach),
        };
        (clear && rail::fits(rails, start, cars)).then_some((run, approach))
    })
}

/// Whether `point` is within the box of the car at `place`.
fn in_car(place: &CarPlace, point: Vec3) -> bool {
    let local = place.to_local(point);
    local.cmpge(layout().min).all() && local.cmple(layout().max).all()
}

/// Every player who just joined wakes in a train of its own: one car, bare or as it left it (see
/// [`crate::saves`]), the player standing in it, arriving through the tunnels to couple to the
/// trains of the players already there, or somewhere free on the track if there are none, or no
/// room. Without track, or room left on it, it stays where it spawned. Who isn't saved wakes in the
/// introduction instead, as it was at first if nobody is there.
fn wake_in_trains(
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    saves: Option<Res<Saves>>,
    mut players: Query<(
        Entity,
        (Ref<PlayerId>, &PlayerName, Has<Anew>),
        &mut Position,
        &mut FramePosition,
        &mut Motion,
        &mut Momentum,
        &mut Traversal,
    )>,
    blocks: Query<&Block>,
    mut named: ResMut<Named>,
    mut introduction: ResMut<Introduction>,
    mut afresh: MessageWriter<Afresh>,
    mut commands: Commands,
) {
    // Others went through the introduction, and are neither there nor on their way out in its car.
    let is_deserted = introduction.has_begun()
        && arena.introduction().is_some_and(|site| {
            !(players.iter()).any(|(_, (id, _, anew), position, frame, ..)| {
                let rides = frame
                    .car
                    .is_some_and(|car| Some(car.train) == introduction.train);
                !id.is_added() && !anew && (rides || site.contains(position.0))
            })
        });
    let blocks: Vec<&Block> = blocks.iter().collect();
    let trains: Vec<_> = blocks
        .iter()
        .map(|block| (block.run.middle, block.cars()))
        .collect();
    let mut clear = obstacles_to_trains(&arena, &trains);
    // A train arriving keeps clear the track it still has to run.
    clear.extend(blocks.iter().filter_map(|block| {
        let left = block.arriving?.max(0.0);
        let at = rail::point(&line, block.run.middle);
        Some((at, half_length(block.cars()) + left))
    }));
    // One arrives at a time: the next would meet it on the way.
    let mut arrived = false;
    for (
        player,
        (id, name, anew),
        mut position,
        mut frame,
        mut motion,
        mut momentum,
        mut traversal,
    ) in &mut players
    {
        let joined = id.is_added() || anew;
        // Those who just joined; everyone when the map changed, which took their trains away.
        if !joined && !arena.is_changed() {
            continue;
        }
        if anew {
            commands.entity(player).remove::<Anew>();
        }
        let is_new = !saves.as_ref().is_some_and(|saves| saves.knows(name));
        if let Some(cradle) = is_new.then(|| introduction.cradle(&arena)).flatten() {
            if is_deserted {
                afresh.write(Afresh);
            }
            *momentum = Momentum::default();
            *traversal = Traversal::Asleep;
            position.0 = cradle;
            *frame = FramePosition::world(cradle);
            motion.reset(cradle);
            commands
                .entity(player)
                .remove::<OwnTrain>()
                .insert(Introduced);
            continue;
        }
        let arrival = (!arrived && !arena.is_changed())
            .then(|| arrival(&line, arena.introduction(), &blocks, 1))
            .flatten();
        let run = match arrival {
            Some((run, _)) => run,
            None => {
                let Some(middle) = wake_place(&arena, &line, &clear) else {
                    continue;
                };
                Run { middle, speed: 0.0 }
            }
        };
        arrived |= arrival.is_some();
        if let Some(((run, left), block)) = arrival.zip(players_block(&blocks)) {
            set_the_way(&mut line, block, run, left);
        }
        let id = named.next();
        let train = Train {
            id,
            cars: 1,
            owner: Some(player),
        };
        let (_, cars) = spawn_train(
            &mut commands,
            &line,
            train,
            run,
            arrival.map(|(_, left)| left),
        );
        let place = CarPlace {
            speed: run.speed,
            ..rail::car_place(&line, run.middle)
        };
        if joined && let (Some(saves), Some(&car)) = (&saves, cars.first()) {
            saves.give(&mut commands, (player, name), (car, place));
        }
        clear.push((rail::point(&line, run.middle), half_length(1)));
        let car = Car {
            train: id,
            index: 0,
        };
        commands.entity(player).insert(OwnTrain(car));
        let feet = berth();
        *momentum = Momentum::default();
        // Asleep on its floor until the train stands (see `get_up`).
        *traversal = Traversal::Asleep;
        position.0 = place.to_world(feet);
        *frame = FramePosition {
            car: Some(car),
            feet,
        };
        motion.reset(position.0);
    }
}

/// Once the introduction's car is out of it, it is the own one of a player who woke there: of who
/// rides it, or is nearest. Another hangs there then (see [`hang_car`]), for those still inside; a
/// train arrives for each of those who are out without one, one at a time, as for a newcomer, but
/// without it: it is up already.
fn leave_the_introduction(
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    saves: Option<Res<Saves>>,
    mut introduction: ResMut<Introduction>,
    mut named: ResMut<Named>,
    mut blocks: Query<&mut Block>,
    waiting: Query<(Entity, &FramePosition, &Position), With<Introduced>>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    let own = |player: Entity, car: Car, commands: &mut Commands| {
        if let Some(saves) = &saves {
            saves.keep(commands, player);
        }
        commands
            .entity(player)
            .remove::<Introduced>()
            .insert(OwnTrain(car));
    };
    let left = blocks.iter_mut().find_map(|block| {
        let at = rail::point(&line, block.run.middle);
        let found = |train: &Train| Some(train.id) == introduction.train;
        let train = block.trains.iter().position(found)?;
        (!site.contains(at)).then(|| (block.map_unchanged(|block| &mut block.trains[train]), at))
    });
    if let Some((mut train, at)) = left {
        introduction.train = None;
        let how_far = |frame: &FramePosition, feet: &Position| {
            let rides = frame.car.is_some_and(|car| car.train == train.id);
            if rides { 0.0 } else { feet.0.distance(at) }
        };
        let nearest = (waiting.iter())
            .map(|(player, frame, feet)| (player, how_far(frame, feet)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        if let Some((player, _)) = nearest {
            train.owner = Some(player);
            let car = Car {
                train: train.id,
                index: 0,
            };
            own(player, car, &mut commands);
        }
        return;
    }
    let Some((player, ..)) = waiting.iter().find(|(.., feet)| !site.contains(feet.0)) else {
        return;
    };
    let blocks: Vec<&Block> = blocks.iter().collect();
    let Some(joined) = players_block(&blocks) else {
        return;
    };
    let busy = blocks.iter().any(|block| block.arriving.is_some());
    if busy || joined.run.speed.abs() > STILL {
        return;
    }
    if let Some((run, left)) = arrival(&line, arena.introduction(), &blocks, 1) {
        set_the_way(&mut line, joined, run, left);
        let train = Train {
            id: named.next(),
            cars: 1,
            owner: Some(player),
        };
        spawn_train(&mut commands, &line, train, run, Some(left));
        let car = Car {
            train: train.id,
            index: 0,
        };
        own(player, car, &mut commands);
    }
}

/// Who sleeps in its train gets up once its car stands still (its train arrived): only the
/// server knows when, the trains' motion being its own.
fn get_up(mut players: Query<(&FramePosition, &mut Traversal)>, cars: Query<(&Car, &CarPlace)>) {
    for (frame, mut traversal) in &mut players {
        let still = || {
            frame.car.is_none_or(|car| {
                cars.iter()
                    .find(|(other, _)| **other == car)
                    .is_none_or(|(_, place)| place.speed.abs() < STILL)
            })
        };
        if *traversal == Traversal::Asleep && still() {
            *traversal = Traversal::Waking(0);
        }
    }
}

/// Takes away, with their cars, the trains of the players who left (or started over, see [`Anew`]): the trains coupled on either
/// side of one stay where they are, apart.
fn scrap_trains(
    line: Res<Line>,
    blocks: Query<(Entity, &Block)>,
    cars: Query<(Entity, &Car)>,
    players: Query<&OwnTrain, With<PlayerId>>,
    mut commands: Commands,
) {
    let gone = |train: &Train| {
        train.owner.is_some_and(|owner| {
            let own = players.get(owner);
            !own.is_ok_and(|own| own.0.train == train.id)
        })
    };
    for (entity, block) in &blocks {
        if !block.trains.iter().any(gone) {
            continue;
        }
        commands.entity(entity).despawn();
        for (car, _) in cars.iter().filter(|(_, car)| {
            block
                .trains
                .iter()
                .any(|train| gone(train) && train.id == car.train)
        }) {
            commands.entity(car).despawn();
        }
        for part in split(&line, block, gone) {
            commands.spawn((Name::new("Train"), part));
        }
    }
}

/// What is left of `block` without the trains `gone` says: each stretch of trains between them a
/// block of its own, where it stands.
fn split(rails: &Track, block: &Block, gone: impl Fn(&Train) -> bool) -> Vec<Block> {
    let total = f32::from(block.cars());
    let mut parts: Vec<(f32, Vec<Train>)> = Vec::new();
    let mut ahead = 0.0;
    let mut kept = false;
    for train in &block.trains {
        if gone(train) {
            kept = false;
        } else {
            if !kept {
                parts.push((ahead, Vec::new()));
            }
            kept = true;
            if let Some((_, trains)) = parts.last_mut() {
                trains.push(*train);
            }
        }
        ahead += f32::from(train.cars);
    }
    parts
        .into_iter()
        .map(|(ahead, trains)| {
            let cars: f32 = trains.iter().map(|train| f32::from(train.cars)).sum();
            let offset = ((total - cars) / 2.0 - ahead) * car::LENGTH;
            Block {
                trains,
                run: Run {
                    middle: rail::moved(rails, block.run.middle, offset),
                    ..block.run
                },
                arriving: None,
            }
        })
        .collect()
}

/// `block` with `arriving` coupled to it, behind it if `behind`, ahead otherwise, every car
/// staying where it stands: one block, standing still.
fn coupled(rails: &Track, block: &Block, arriving: &Block, behind: bool) -> Block {
    let by = half_length(arriving.cars());
    let (trains, by) = if behind {
        ([&block.trains[..], &arriving.trains].concat(), -by)
    } else {
        ([&arriving.trains[..], &block.trains].concat(), by)
    };
    Block {
        trains,
        run: Run {
            middle: rail::moved(rails, block.run.middle, by),
            speed: 0.0,
        },
        arriving: None,
    }
}

/// Puts back in the world whoever rides a car gone (its train taken away, or the map changed),
/// where it was.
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
    let ahead = local.x * place.speed.signum() - car::LENGTH / 2.0;
    place.speed.abs() > FAST
        && (0.0..BUMPER).contains(&ahead)
        && local.z.abs() < car::WIDTH / 2.0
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
/// pull it (see [`motion`]), as its engines drive it, or as it arrives, and its cars' bodies with
/// it: by their velocities, so that what lies in them rides along. A grip lets go as a prop's does.
/// An arriving train couples to the trains it runs into, and opens its doors; players' trains couple
/// as they meet.
#[allow(clippy::type_complexity)]
fn run_trains(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut line: ResMut<Line>,
    mut blocks: Query<(Entity, &mut Block)>,
    hung: Query<&Hung>,
    mut cars: Query<(
        (Entity, &Car),
        &mut CarPlace,
        &mut CarControls,
        &mut DoorTargets,
        Option<&Grabbed>,
        &mut BodyPosition,
        &mut BodyRotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
    holders: Holders,
    riders: Query<(&PlayerId, &FramePosition, &HorizontalVelocity)>,
    engines: Query<(&PropKind, &Position, Option<&Lever>), Without<Grabbed>>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let standing: Vec<_> = cars
        .iter()
        .map(|((_, car), place, ..)| (*car, *place))
        .collect();
    // The trains that ran into others, to couple: which, which train they met, and whether
    // from behind; and those that arrived, whose doors open.
    let mut couplings = Vec::new();
    let mut arrived = Vec::new();
    for (entity, mut block) in &mut blocks {
        let total = block.cars();
        let hung = hung.get(entity).ok();
        let mass = f32::from(total) * motion::CAR_MASS;
        let mut force = 0.0;
        // What the levers of the engines on its cars' mounts ask for, and whether its brakes are on.
        let mut levers = Vec::new();
        let mut braked = false;
        for ((entity, car), place, controls, _, grabbed, ..) in &cars {
            if block.index_of(*car).is_none() {
                continue;
            }
            braked |= controls.brake;
            let engine = engines.iter().find(|(kind, position, _)| {
                **kind == PropKind::Engine
                    && train::is_seated(PropKind::Engine, place.to_local(position.0))
            });
            levers.extend(engine.map(|(.., lever)| lever.copied().unwrap_or_default().speed()));
            let Some(grabbed) = grabbed else {
                continue;
            };
            let point = place.to_world(grabbed.grip);
            // Nobody pulls a train it rides, nor one arriving.
            let walker = riders
                .iter()
                .find(|(id, frame, _)| id.0 == grabbed.by && frame.car.is_none())
                .filter(|_| block.arriving.is_none());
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
        let run = match block.arriving {
            Some(left) => {
                let speed = motion::arriving(left).copysign(block.run.speed);
                rail::rolled(&line, block.run.middle, total, speed * dt)
                    .map_or(still, |middle| Run { middle, speed })
            }
            None if hung.is_some() => still,
            None if braked => motion::braked(&line, total, block.run, dt),
            None if driven => {
                let speed = match engines {
                    0 => 0.0,
                    _ => levers.iter().sum::<f32>() / f32::from(engines),
                };
                motion::driven(&line, total, engines, block.run, speed, dt)
            }
            None => motion::advanced(&line, arena.stops(), total, block.run, force, dt),
        };
        // Running into another train, it stops short; arriving, it couples to it.
        let ahead = rail::train_places(&line, run.middle, total);
        let others = standing
            .iter()
            .filter(|(car, _)| block.index_of(*car).is_none())
            .map(|(car, place)| (car.train, place));
        let met = bumps(&ahead, run.speed, others);
        let run = if met.is_some() { still } else { run };
        // One arriving couples.
        if let Some(struck) = struck(block.run, run).filter(|_| block.arriving.is_none()) {
            let end = usize::from(block.run.speed > 0.0);
            let car = if end == 1 {
                ahead.first()
            } else {
                ahead.last()
            };
            crashes.write_batch(car.map(|car| Crash {
                position: car.to_world(layout().couplers[end]),
                speed: struck,
            }));
        }
        if let Some(left) = block.arriving {
            let left = left - (run.speed * dt).abs();
            block.arriving = Some(left);
            if let Some(met) = met {
                couplings.push((entity, met, block.run.speed > 0.0));
            } else if run.speed == 0.0 || left < -OVERRUN {
                // Stopped short, or what it was heading for is gone: it arrives where it is.
                block.arriving = None;
                arrived.extend(block.trains.iter().map(|train| train.id));
            }
        } else if let Some(met) = met.filter(|_| block.is_owned()) {
            couplings.push((entity, met, block.run.speed > 0.0));
        }
        block.run = run;
        // Out of a way its switch isn't set to, it pushes it over.
        for (switch, branch) in line.switches_under(run.middle, total) {
            if line.is_set(switch) != branch {
                line.set(switch, branch);
            }
        }
        let mut places = rail::train_places(&line, run.middle, total);
        if let Some(hung) = hung {
            for place in &mut places {
                place.position.y += hung.0;
            }
        }
        for (
            (_, car),
            mut place,
            mut controls,
            _,
            _,
            mut position,
            mut rotation,
            mut linear,
            mut angular,
        ) in &mut cars
        {
            let Some(&next) = block.index_of(*car).and_then(|index| places.get(index)) else {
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
    let mut gone = Vec::new();
    for (entity, met, behind) in couplings {
        let target = blocks
            .iter()
            .filter(|(other, _)| !gone.contains(other) && !gone.contains(&entity))
            .find(|(_, block)| block.trains.iter().any(|train| train.id == met))
            .map(|(target, _)| target);
        let pair = target.and_then(|target| blocks.get_many_mut([entity, target]).ok());
        let Some([(_, arriving), (_, mut block)]) = pair.filter(|[(_, arriving), (_, block)]| {
            let meet = block.is_owned() && block.arriving.is_none();
            (arriving.arriving.is_some() || meet)
                && block.trains.len() + arriving.trains.len() <= MAX_TRAINS
        }) else {
            // Nothing it may couple to: it arrives where it stopped.
            if let Ok((_, mut arriving)) = blocks.get_mut(entity)
                && arriving.arriving.is_some()
            {
                arriving.arriving = None;
                arrived.extend(arriving.trains.iter().map(|train| train.id));
            }
            continue;
        };
        if arriving.arriving.is_some() {
            arrived.extend(arriving.trains.iter().map(|train| train.id));
        }
        gone.push(entity);
        *block = coupled(&line, &block, &arriving, behind);
        commands.entity(entity).despawn();
    }
    for ((_, car), _, _, mut targets, ..) in &mut cars {
        if arrived.contains(&car.train) {
            targets.0 = [1.0; 2];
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

/// Holds every engine and every horn on a car's mount there, turned as the car and riding it: one of a kind
/// a car, the first there. Any other engine's lever goes back to stop, so that none drives off as it's set on.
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
        let Some(seat) = train::seat(*kind) else {
            continue;
        };
        let car = cars.iter().find(|(car, place, ..)| {
            grabbed.is_none()
                && !taken.contains(&(*car, *kind))
                && train::is_seated(*kind, place.to_local(position.0))
        });
        let Some((car, _, car_body, car_turn, car_linear, car_angular)) = car else {
            if lever.is_some_and(|lever| lever.0 != 0) {
                commands.entity(entity).insert(Lever::default());
            }
            continue;
        };
        taken.push((car, *kind));
        // Where the physics has the car over this tick, moving as it does. A car standing still
        // leaves it asleep where it sits, so that it isn't sent again.
        let arm = car_turn.0 * seat;
        let still = car_linear.0 == Vec3::ZERO && car_angular.0 == Vec3::ZERO;
        if still && body.0.distance(car_body.0 + arm) < SEATED {
            continue;
        }
        body.0 = car_body.0 + arm;
        turn.0 = car_turn.0;
        linear.0 = car_linear.0 + car_angular.0.cross(arm);
        angular.0 = car_angular.0;
    }
}

/// Opens the end doors of every car onto the gangway to the next car of its block, and shuts those
/// with none there.
fn open_gangways(blocks: Query<&Block>, mut cars: Query<(&Car, &mut CarDoors, &mut Collider)>) {
    for (car, mut doors, mut collider) in &mut cars {
        let Some((block, index)) = blocks
            .iter()
            .find_map(|block| Some((block, block.index_of(*car)?)))
        else {
            continue;
        };
        let ends = [index + 1 < usize::from(block.cars()), index > 0];
        if doors.ends != ends {
            doors.ends = ends;
            *collider = train::body(*doors);
        }
    }
}

/// Which train a train whose cars stand at `places` (front first), going at `speed` (towards its
/// front if positive), runs into: the one of `others` (each car's train and place) its leading
/// coupler is in, if any.
fn bumps<'a>(
    places: &[CarPlace],
    speed: f32,
    mut others: impl Iterator<Item = (u16, &'a CarPlace)>,
) -> Option<u16> {
    let couplers = &layout().couplers;
    let leading = if speed > 0.0 {
        places.first().zip(couplers.get(1))
    } else if speed < 0.0 {
        places.last().zip(couplers.first())
    } else {
        None
    };
    let (place, &coupler) = leading?;
    let point = place.to_world(coupler);
    others
        .find(|(_, other)| in_car(other, point))
        .map(|(train, _)| train)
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
        *collider = train::body(next);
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
                let next = motion::advanced(rails, arena.stops(), 1, run, 0.0, dt);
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
            let next = motion::driven(rails, 1, 1, run, motion::FULL_SPEED, dt);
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
    fn players_trains_stand_whole_on_the_track_clear_of_trains_and_spawns() {
        use sukid_shared::city::tunnel::network::{NetworkParams, generate};
        for seed in [1, 2, 3] {
            let arena = Arena::new(&generate(seed, &NetworkParams::default()).map());
            let rails = arena.rails();
            let mut trains = arena.trains().to_vec();
            // Four players join, one after another, each tried at other places.
            for player in 0..4 {
                let clear = obstacles_to_trains(&arena, &trains);
                let picks = (0..CANDIDATES).map(|i| (i * 7 + player) as f32 / 230.0 % 1.0);
                let middle = free_place(rails, &clear, 1, picks)
                    .unwrap_or_else(|| panic!("seed {seed}: no room for player {player}"));
                assert!(rail::fits(rails, middle, 1));
                let at = rail::point(rails, middle);
                for &(other, cars) in &trains {
                    let apart = at.distance(rail::point(rails, other));
                    assert!(apart >= half_length(1 + cars) + GAP);
                }
                for spawn in arena.spawn_points() {
                    assert!(at.distance(spawn) >= half_length(1) + GAP);
                }
                trains.push((middle, 1));
            }
        }
        // Without track, there is no room.
        assert_eq!(free_place(&Track::default(), &[], 1, [0.5]), None);
    }

    #[test]
    fn a_player_wakes_under_the_town() {
        use sukid_shared::city::tunnel::network::{NetworkParams, generate};
        use sukid_shared::pack::MapPack;
        let kedrovy = MapPack::from_bytes(include_bytes!("../../shared/maps/kedrovy.sukmap"));
        let network = generate(3, &NetworkParams::default());
        let arena = Arena::new(&network.map_with(&[kedrovy.unwrap()]).map);
        let clear = obstacles_to_trains(&arena, arena.trains());
        let middle = wake_place(&arena, arena.rails(), &clear).unwrap();
        assert!(arena.is_in_a_town(rail::point(arena.rails(), middle)));
    }

    #[test]
    fn a_train_running_into_another_stops_at_its_coupler() {
        let at = |x: f32, z: f32| CarPlace {
            position: Vec3::new(x, 0.0, z),
            yaw: 0.0,
            speed: 0.0,
        };
        let met = |speed, other: CarPlace| bumps(&[at(0.0, 0.0)], speed, [(7, &other)].into_iter());
        let length = layout().max.x - layout().min.x;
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

    /// A straight track along x from 0, `length` meters long.
    fn straight(length: f32) -> Track {
        Track::new(vec![Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length,
            bend: 0.0,
        }])
    }

    fn train(id: u16, cars: u8, owner: Option<Entity>) -> Train {
        Train { id, cars, owner }
    }

    fn standing(trains: Vec<Train>, along: f32) -> Block {
        Block {
            trains,
            run: Run {
                middle: RailPlace { stretch: 0, along },
                speed: 0.0,
            },
            arriving: None,
        }
    }

    #[test]
    fn an_arriving_train_brakes_to_meet_its_block_gently() {
        let dt = 1.0 / 64.0;
        let (mut left, mut speed, mut seconds) = (APPROACH, motion::arriving(APPROACH), 0.0);
        assert_eq!(speed, motion::ARRIVAL_SPEED);
        while left > 0.0 {
            let next = motion::arriving(left);
            assert!(speed - next <= motion::BRAKING * dt * 1.5, "{speed} {next}");
            speed = next;
            left -= speed * dt;
            seconds += dt;
        }
        assert_eq!(speed, motion::COUPLING_SPEED);
        assert!(seconds < 20.0, "{seconds}");
    }

    #[test]
    fn a_newcomer_arrives_behind_the_players_trains_or_ahead_without_room() {
        let player = Some(Entity::from_raw_u32(1).unwrap());
        let rails = straight(400.0);
        // Behind them, coming forwards, starting a whole approach short of their rear.
        let joined = standing(vec![train(u16::MAX, 1, player)], 200.0);
        let (run, left) = arrival(&rails, None, &[&joined], 1).unwrap();
        assert!(run.speed > 0.0 && left == APPROACH);
        assert!((run.middle.along - (200.0 - car::LENGTH - APPROACH)).abs() < 1e-3);
        // Without room behind, ahead of them, backwards.
        let near_start = standing(vec![train(u16::MAX, 1, player)], 60.0);
        let (run, _) = arrival(&rails, None, &[&near_start], 1).unwrap();
        assert!(run.speed < 0.0 && run.middle.along > 60.0 + APPROACH);
        // A train in the way behind: ahead.
        let in_the_way = standing(vec![train(0, 1, None)], 120.0);
        let (run, _) = arrival(&rails, None, &[&joined, &in_the_way], 1).unwrap();
        assert!(run.speed < 0.0);
        // On a line too short for a whole approach, from nearer.
        let short = straight(150.0);
        let middle = standing(vec![train(u16::MAX, 1, player)], 75.0);
        let (run, left) = arrival(&short, None, &[&middle], 1).unwrap();
        assert!(left < APPROACH && run.speed > 0.0, "{left}");
        assert!((run.middle.along - (75.0 - car::LENGTH - left)).abs() < 1e-3);
        // No player's trains to join, or they are full: none.
        assert_eq!(arrival(&rails, None, &[&in_the_way], 1), None);
        let full = standing((0..4).map(|id| train(id, 1, player)).collect(), 200.0);
        assert_eq!(arrival(&rails, None, &[&full], 1), None);
    }

    #[test]
    fn a_newcomer_arrives_on_a_branch_whatever_its_switch_said() {
        use sukid_shared::city::tunnel::ModuleKind;
        // A junction after 200 m, its branch going on 200 m.
        let [stem, .., branch] = &ModuleKind::JunctionRight.rails()[..] else {
            panic!("a junction's rails");
        };
        let mut rails = ModuleKind::JunctionRight.rails();
        rails.push(Stretch {
            start: stem.start - Vec3::X * 200.0,
            length: 200.0,
            ..*stem
        });
        rails.push(Stretch {
            start: branch.end().0,
            length: 200.0,
            ..*stem
        });
        let on = rails.len() - 1;
        let mut rails = Track::new(rails);
        let player = Some(Entity::from_raw_u32(1).unwrap());
        for along in [5.0, 60.0] {
            // The players' train went down the branch, and the switch was set back behind it.
            let joined = Block {
                run: Run {
                    middle: RailPlace { stretch: on, along },
                    speed: 0.0,
                },
                ..standing(vec![train(u16::MAX, 1, player)], 0.0)
            };
            rails.set(0, false);
            let (run, left) = arrival(&rails, None, &[&joined], 1).unwrap();
            assert!(run.speed > 0.0);
            let met = |rails: &Track| rail::reached(rails, run.middle, left + car::LENGTH);
            assert!(met(&rails).is_none_or(|place| place.stretch != on));
            set_the_way(&mut rails, &joined, run, left);
            let place = met(&rails).unwrap();
            assert!(place.stretch == on && (place.along - along).abs() < 1e-2);
        }
    }

    #[test]
    fn coupled_trains_run_as_one_and_part_where_one_leaves() {
        let (a, b) = (
            Entity::from_raw_u32(1).unwrap(),
            Entity::from_raw_u32(2).unwrap(),
        );
        let rails = straight(400.0);
        let block = standing(vec![train(0, 2, None)], 200.0);
        let places = |block: &Block| rail::train_places(&rails, block.run.middle, block.cars());
        let before = places(&block);
        // Coupled behind, then ahead: every car stays where it stands.
        let behind = standing(vec![train(u16::MAX, 1, Some(a))], 200.0 - 1.5 * car::LENGTH);
        let block = coupled(&rails, &block, &behind, true);
        let ahead = standing(
            vec![train(u16::MAX - 1, 1, Some(b))],
            200.0 + 1.5 * car::LENGTH,
        );
        let block = coupled(&rails, &block, &ahead, false);
        let after = places(&block);
        let car = |train, index| after[block.index_of(Car { train, index }).unwrap()];
        for (index, place) in before.iter().enumerate() {
            assert!(car(0, index as u8).position.distance(place.position) < 1e-3);
        }
        assert!(
            car(u16::MAX, 0)
                .position
                .distance(places(&behind)[0].position)
                < 1e-3
        );
        assert!(
            car(u16::MAX - 1, 0)
                .position
                .distance(places(&ahead)[0].position)
                < 1e-3
        );
        assert_eq!(block.index_of(Car { train: 9, index: 0 }), None);

        // The map's train in the middle leaves with nobody: those on either side part there.
        let parts = split(&rails, &block, |train| train.id == 0);
        assert_eq!(parts.len(), 2);
        for part in &parts {
            assert_eq!(part.trains.len(), 1);
            let id = part.trains[0].id;
            let place = places(part)[0];
            assert!(place.position.distance(car(id, 0).position) < 1e-3, "{id}");
        }
        // One at an end leaves: the rest stays coupled, where it stands.
        let parts = split(&rails, &block, |train| train.owner == Some(b));
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].cars(), 3);
        assert!(places(&parts[0])[0].position.distance(car(0, 0).position) < 1e-3);
    }

    #[test]
    fn a_player_wakes_standing_in_its_car() {
        use sukid_shared::player::{PlayerState, step_aboard};
        use sukid_shared::protocol::PlayerInput;
        let place = CarPlace::default();
        let mut state = PlayerState {
            position: Position(berth()),
            ..PlayerState::default()
        };
        for _ in 0..64 {
            state = step_aboard(
                PlayerInput::default(),
                state,
                &place,
                CarDoors::default(),
                core::iter::empty(),
                1.0 / 64.0,
            );
        }
        assert!(state.position.0.distance(berth()) < 1e-3, "{state:?}");
        assert!(train::inside(state.position.0 + Vec3::Y * 0.5));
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
