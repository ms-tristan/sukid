//! The game, saved whole: a server runs the one of a team, which finds it again as it left it, whether the
//! server ran meanwhile or not (nothing moves while nobody plays: see [`crate::players`]).
//!
//! A [`Save`] is a folder: the map the game is played on, written once as it starts, and the state of the
//! world on it ([`Game`]), written when it changed, every [`SAVE_EVERY`] and as the server stops. Who leaves
//! is remembered with what it carries ([`Roster`]), and comes back where it stood.
//!
//! Once the game is over ([`GameOver`]), its save is set aside and the server exits with [`NEW_GAME`], for
//! another to start.

use crate::doors::{self, Opening};
use crate::explosions::Wear;
use crate::introduction::Introduction;
use crate::mission::Sought;
use crate::npcs::{Brains, NpcSpawn, Placed, Zombie};
use crate::paint::{MAX_ON_ONE, MAX_ON_THE_WORLD};
use crate::props::PropSpawn;
use crate::ragdolls::Bodies;
use crate::settings::ServerSettings;
use crate::sky::Clock;
use crate::surprises::{Blackouts, LeftAt};
use crate::trains::merchant::{Merchant, Visit};
use crate::trains::{self, Berths, Block, Home, Line};
use bevy::app::{RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::time::common_conditions::on_real_timer;
use core::time::Duration;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Charge, Charger, Power};
use sukid_shared::decorations::Calling;
use sukid_shared::doors::Door;
use sukid_shared::glass::BrokenPanes;
use sukid_shared::introduction::Levers;
use sukid_shared::inventory::{Carried, HotbarSlot, Inventory};
use sukid_shared::items::{AmmoKind, Loaded};
use sukid_shared::life::{DeathCause, Life};
use sukid_shared::names::PlayerName;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::pack::{MapPack, PackError};
use sukid_shared::paint::{Canvas, Paint, Splat, Splats};
use sukid_shared::pose::SCALES;
use sukid_shared::props::{PropKind, PropScale};
use sukid_shared::protocol::{FramePosition, Heading, Health, Orientation, PlayerId, Position};
use sukid_shared::sky::Weather;
use sukid_shared::train::{Bolted, Car, CarControls, CarDoors, Lever};
use sukid_shared::upgrades::Upgrades;
use sukid_shared::uses::SwitchedOff;
use sukid_shared::vehicles::Wrecked;

/// The code the server exits with once a game is over: whoever runs it starts it again, for a new one.
pub const NEW_GAME: u8 = 75;

/// How often what changed is saved: what a crash of the server loses at most.
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// The files of a save.
const MAP: &str = "map.sukmap";
const WORLD: &str = "world.ron";
/// How far the players' train goes for who stayed behind to come back in it, in meters.
const LEFT_BEHIND: f32 = 60.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<GameOver>();
    app.init_resource::<Roster>();
    app.add_observer(remember);
    // Before clients are told that the server stops.
    app.add_systems(Update, start_over.run_if(on_message::<GameOver>));
    let Some(Save { folder, game }) = app.world().resource::<ServerSettings>().save.clone() else {
        return;
    };
    if game.is_some() {
        app.add_systems(
            RunFixedMainLoop,
            // Over what a new game starts with, which is there by then.
            lay.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                .run_if(run_once),
        );
    }
    app.insert_resource(Saves { folder, last: game });
    app.add_systems(
        Last,
        write
            .run_if(resource_exists::<Saves>)
            .run_if(on_message::<AppExit>.or_else(on_real_timer(SAVE_EVERY))),
    );
}

/// The game is over for all the players: a new one starts, from the very beginning.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct GameOver;

/// Where a game is saved, and how it was left, if it was played.
#[derive(Clone)]
pub struct Save {
    folder: PathBuf,
    game: Option<Game>,
}

impl Save {
    /// The game saved in `folder`, with the map it is played on, or a new one on the map `new` makes.
    pub fn open(
        folder: PathBuf,
        new: impl FnOnce() -> Result<MapPack, PackError>,
    ) -> io::Result<(Self, MapPack)> {
        let map = folder.join(MAP);
        if map.try_exists()? {
            // Never written over: without its map, the rest means nothing.
            let pack = MapPack::load(&map)
                .map_err(|error| io::Error::other(format!("{}: {error}", map.display())))?;
            let game = load(&folder.join(WORLD))?;
            return Ok((Self { folder, game }, pack));
        }
        let pack = new().map_err(io::Error::other)?;
        let bytes = pack.to_bytes().map_err(io::Error::other)?;
        fs::create_dir_all(&folder)?;
        set_aside(&folder)?;
        replace(&map, &bytes)?;
        Ok((Self { folder, game: None }, pack))
    }
}

/// The save of the game being played, and what it says now.
#[derive(Resource)]
struct Saves {
    folder: PathBuf,
    last: Option<Game>,
}

/// A save as its file has it, by version. The files outlive the game's code: a field added to
/// [`Game`] or what it holds needs no new version (older files leave it out), but anything else that would
/// keep an older file from being read (a kind of prop renamed, say) needs one, the version before kept here
/// and turned into the new one as it's read.
#[derive(Serialize, Deserialize)]
enum Versioned {
    V1(Game),
}

/// All that a game changes of its map, and its players.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Game {
    /// Those in the game, and those who left it.
    players: BTreeMap<PlayerName, Record>,
    /// Bodies aside: they are held together by joints.
    props: Vec<Thing>,
    creatures: Vec<Creature>,
    /// The paint on the city.
    paint: Vec<Dab>,
    /// The doors that aren't shut, and how far they swung.
    doors: Vec<(u16, f32)>,
    broken: BrokenPanes,
    /// Which way each junction's switch is set.
    switches: Vec<bool>,
    trains: Vec<Block>,
    cars: Vec<Coach>,
    home: Home,
    introduction: Introduction,
    levers: Levers,
    blackouts: Blackouts,
    /// Not its visit: it is out of sight once the game starts again.
    merchant: Merchant,
    /// The time of day and the weather.
    sky: Option<(f32, Weather)>,
}

/// A splat of paint, in the frame of what it's on (see [`Splat`]).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Dab {
    at: Vec3,
    direction: Vec3,
    paint: Paint,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Thing {
    kind: PropKind,
    at: Vec3,
    turn: Quat,
    scale: f32,
    #[serde(default)]
    paint: Vec<Dab>,
    /// The rounds or the paint left in an item.
    #[serde(default)]
    loaded: Option<u16>,
    /// What is left in a battery, and in those on a charger.
    #[serde(default)]
    charge: Option<f32>,
    #[serde(default)]
    batteries: Option<[Option<f32>; 2]>,
    #[serde(default)]
    lever: Option<Lever>,
    #[serde(default)]
    switched_off: bool,
    #[serde(default)]
    wear: f32,
    #[serde(default)]
    wrecked: bool,
    /// Where it lay, until it draws its pack (see [`crate::mission`]).
    #[serde(default)]
    sought: Option<Vec3>,
    /// Where it calls from, until it is moved (see [`crate::surprises`]).
    #[serde(default)]
    calls: Option<Vec3>,
    /// How far it is loosened from where others bolted it, until it is off.
    #[serde(default)]
    bolted: Option<f32>,
}

/// A living creature.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Creature {
    npc: Npc,
    at: Vec3,
    heading: Heading,
    health: f32,
    /// Whether the population doesn't count it.
    #[serde(default)]
    placed: bool,
    /// Whether it knows where players are, however far, and whether it is after one.
    #[serde(default)]
    hunter: bool,
    #[serde(default)]
    chasing: bool,
    /// Whether it still sits slumped in its station.
    #[serde(default)]
    slumped: bool,
    /// What a Leech drank, in a charger's full batteries.
    #[serde(default)]
    swallowed: f32,
}

/// A train's car, which its train places.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Coach {
    car: Car,
    doors: CarDoors,
    #[serde(default)]
    brake: bool,
    #[serde(default)]
    paint: Vec<Dab>,
}

/// Those who left the game, by name, until they are back.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Roster(pub(crate) BTreeMap<PlayerName, Record>);

/// How a player stood as it left.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Record {
    /// Where it was: its body, if it was down.
    frame: FramePosition,
    /// Where the players' train was, if they had one.
    train: Option<Vec3>,
    health: f32,
    /// None in older saves, of players who had no train yet.
    power: Option<f32>,
    #[serde(default)]
    pub(crate) upgrades: Upgrades,
    /// What it carried, slot by slot, and its rounds.
    slots: Vec<Option<Carried>>,
    rounds: Vec<(AmmoKind, u16)>,
    /// What it died of, or was dying of: it doesn't get away from that by leaving.
    pub(crate) death: Option<DeathCause>,
}

impl Record {
    /// Where it stands again, in the world and in its frame. None if the players' train went on without it.
    pub(crate) fn place(&self, berths: &Berths) -> Option<(Vec3, FramePosition)> {
        let FramePosition { car, feet } = self.frame;
        if !feet.is_finite() {
            return None;
        }
        if let Some(car) = car {
            return Some((berths.place_of(car)?.to_world(feet), self.frame));
        }
        let stayed = match (self.train, berths.train()) {
            (Some(was), Some(is)) => was.distance(is) < LEFT_BEHIND,
            (was, is) => was.is_none() && is.is_none(),
        };
        stayed.then_some((feet, self.frame))
    }

    pub(crate) fn health(&self) -> Health {
        Health::new(within(self.health, f32::MAX))
    }

    pub(crate) fn power(&self) -> Power {
        Power(self.power.map_or(1.0, |power| within(power, 1.0)))
    }

    pub(crate) fn inventory(&self) -> Inventory {
        let mut inventory = Inventory::default();
        for (slot, carried) in HotbarSlot::all().zip(&self.slots) {
            if let Some(carried) = carried {
                inventory.insert(Carried::new(carried.item, carried.loaded), slot);
            }
        }
        for &(kind, rounds) in &self.rounds {
            inventory.restock(kind, rounds);
        }
        inventory
    }
}

/// The players in the game, as they would be remembered.
#[derive(SystemParam)]
struct Records<'w, 's> {
    #[allow(clippy::type_complexity)]
    players: Query<
        'w,
        's,
        (
            &'static PlayerName,
            (&'static Position, &'static FramePosition),
            (&'static Life, &'static Health, &'static Power),
            (&'static Inventory, &'static Upgrades),
        ),
        With<PlayerId>,
    >,
    berths: Berths<'w, 's>,
    bodies: Bodies<'w, 's>,
}

impl Records<'_, '_> {
    fn of(&self, player: Entity) -> Option<(PlayerName, Record)> {
        let (name, (feet, frame), (life, health, power), (inventory, upgrades)) =
            self.players.get(player).ok()?;
        let death = match life {
            Life::Alive => None,
            Life::Downed(down) => Some(down.cause),
            Life::Dead(death) => Some(death.cause),
        };
        let record = Record {
            frame: match death {
                None => *frame,
                Some(_) => FramePosition::world(self.bodies.whereabouts(life, feet.0)),
            },
            train: self.berths.train(),
            health: health.current(),
            power: Some(power.0),
            upgrades: *upgrades,
            slots: HotbarSlot::all()
                .map(|slot| inventory.carried(slot))
                .collect(),
            rounds: AmmoKind::ALL
                .map(|kind| (kind, inventory.ammunition().rounds(kind)))
                .to_vec(),
            death,
        };
        Some((name.clone(), record))
    }
}

/// Remembers who leaves.
fn remember(trigger: On<Remove<Inventory>>, records: Records, mut roster: ResMut<Roster>) {
    roster.0.extend(records.of(trigger.entity));
}

/// Everything of the world that is saved.
#[derive(SystemParam)]
struct Scene<'w, 's> {
    roster: Res<'w, Roster>,
    records: Records<'w, 's>,
    connected: Query<'w, 's, Entity, With<PlayerId>>,
    #[allow(clippy::type_complexity)]
    props: Query<
        'w,
        's,
        (
            (Entity, &'static PropKind, &'static PropScale),
            (&'static Position, &'static Orientation),
            (
                Option<&'static Loaded>,
                Option<&'static Charge>,
                Option<&'static Charger>,
            ),
            (Option<&'static Lever>, Has<SwitchedOff>, Has<Wrecked>),
            (
                Option<&'static Sought>,
                Option<&'static LeftAt>,
                Option<&'static Bolted>,
            ),
        ),
    >,
    #[allow(clippy::type_complexity)]
    creatures: Query<
        'w,
        's,
        (
            (&'static Npc, &'static Position, &'static Heading),
            (&'static Life, &'static Health),
            (Has<Placed>, Option<&'static Zombie>),
        ),
    >,
    canvas: Query<'w, 's, Entity, With<Canvas>>,
    painted: Query<'w, 's, &'static Splats>,
    splats: Query<'w, 's, &'static Splat>,
    doors: Query<'w, 's, (&'static Door, &'static Opening)>,
    panes: Query<'w, 's, &'static BrokenPanes>,
    cars: Query<
        'w,
        's,
        (
            Entity,
            &'static Car,
            &'static CarDoors,
            &'static CarControls,
        ),
        Without<Visit>,
    >,
    blocks: Query<'w, 's, &'static Block>,
    levers: Query<'w, 's, &'static Levers>,
    rules: (
        Res<'w, Line>,
        Res<'w, Introduction>,
        Res<'w, Blackouts>,
        Res<'w, Merchant>,
        Res<'w, Clock>,
        Res<'w, Wear>,
    ),
}

impl Scene<'_, '_> {
    fn game(&self) -> Game {
        let (line, introduction, blackouts, merchant, clock, wear) = &self.rules;
        let mut players = self.roster.0.clone();
        players.extend(self.connected.iter().filter_map(|id| self.records.of(id)));
        let props = (self.props.iter())
            .filter(|((_, kind, _), ..)| can_be_saved(**kind))
            .map(
                |(
                    (entity, kind, scale),
                    (at, turn),
                    (loaded, charge, charger),
                    (lever, off, wrecked),
                    lay,
                )| {
                    Thing {
                        kind: *kind,
                        at: at.0,
                        turn: turn.0,
                        scale: scale.0,
                        paint: self.paint_on(entity),
                        loaded: loaded.map(|loaded| loaded.0),
                        charge: charge.map(|charge| charge.0),
                        batteries: charger.map(|charger| charger.batteries),
                        lever: lever.copied(),
                        switched_off: off,
                        wear: wear.of(entity),
                        wrecked,
                        sought: lay.0.map(|sought| sought.0),
                        calls: lay.1.map(|left| left.0),
                        bolted: lay.2.map(|bolted| bolted.0),
                    }
                },
            )
            .collect();
        let creatures = (self.creatures.iter())
            .filter(|(_, (life, _), _)| life.is_alive())
            .map(
                |((npc, at, heading), (_, health), (placed, zombie))| Creature {
                    npc: *npc,
                    at: at.0,
                    heading: *heading,
                    health: health.current(),
                    placed,
                    hunter: zombie.is_some_and(|zombie| zombie.hunter),
                    chasing: zombie.is_some_and(|zombie| zombie.chasing),
                    slumped: zombie.is_some_and(|zombie| zombie.slumped),
                    swallowed: zombie.map_or(0.0, |zombie| zombie.swallowed),
                },
            )
            .collect();
        Game {
            players,
            props,
            creatures,
            paint: (self.canvas.iter())
                .flat_map(|canvas| self.paint_on(canvas))
                .collect(),
            doors: (self.doors.iter())
                .filter(|(_, opening)| opening.target != 0.0)
                .map(|(door, opening)| (door.0, opening.target))
                .collect(),
            broken: self.panes.iter().next().cloned().unwrap_or_default(),
            switches: (0..line.switches().len())
                .map(|switch| line.is_set(switch))
                .collect(),
            trains: self.blocks.iter().cloned().collect(),
            cars: (self.cars.iter())
                .map(|(entity, car, doors, controls)| Coach {
                    car: *car,
                    doors: *doors,
                    brake: controls.brake,
                    paint: self.paint_on(entity),
                })
                .collect(),
            home: *self.records.berths.home,
            introduction: (*introduction).clone(),
            levers: self.levers.iter().next().copied().unwrap_or_default(),
            blackouts: (*blackouts).clone(),
            merchant: (*merchant).clone(),
            sky: Some((clock.sky.time, clock.sky.weather)),
        }
    }

    fn paint_on(&self, on: Entity) -> Vec<Dab> {
        let Ok(list) = self.painted.get(on) else {
            return Vec::new();
        };
        self.splats
            .iter_many(list.collection())
            .filter_map(Result::ok)
            .map(|splat| Dab {
                at: splat.at,
                direction: splat.direction,
                paint: splat.paint,
            })
            .collect()
    }
}

// shortcut: written on the game's thread, a few hundred kilobytes; move it to a task if the disk is slow
// enough to be felt.
fn write(mut saves: ResMut<Saves>, scene: Scene) {
    let game = scene.game();
    if saves.last.as_ref() == Some(&game) {
        return;
    }
    let path = saves.folder.join(WORLD);
    let stored = ron::to_string(&Versioned::V1(game.clone()))
        .map_err(io::Error::other)
        .and_then(|text| replace(&path, text.as_bytes()));
    match stored {
        Ok(()) => saves.last = Some(game),
        Err(error) => error!("The game can't be saved: {error}"),
    }
}

/// Puts the world back as it was left, over that of a new game.
#[allow(clippy::type_complexity)]
fn lay(
    saves: Res<Saves>,
    arena: Res<Arena>,
    brains: Res<Brains>,
    fresh: (
        Query<(Entity, &PropKind)>,
        Query<Entity, Or<(With<Npc>, With<Splat>)>>,
        Query<Entity, Or<(With<Block>, With<Car>)>>,
    ),
    canvas: Query<Entity, With<Canvas>>,
    doors: Query<(Entity, &Door)>,
    mut panes: Query<&mut BrokenPanes>,
    mut levers: Query<&mut Levers>,
    (mut line, mut wear, mut clock): (ResMut<Line>, ResMut<Wear>, ResMut<Clock>),
    mut commands: Commands,
) {
    let Some(game) = &saves.last else {
        return;
    };
    info!("The game goes on where it was left");
    // An older save has no charger, without which nobody comes back: the map's stays, or its train gets one.
    let has_charger = (game.props.iter()).any(|thing| thing.kind == PropKind::Charger);
    // Nor telephones: the map's stay.
    let has_telephone = (game.props.iter()).any(|thing| thing.kind == PropKind::Telephone);
    let stays = |kind: PropKind| match kind {
        PropKind::Charger => !has_charger && game.home.0.is_none(),
        PropKind::Telephone => !has_telephone,
        _ => !can_be_saved(kind),
    };
    let props = (fresh.0.iter()).filter(|(_, kind)| !stays(**kind));
    for entity in props.map(|(prop, _)| prop).chain(&fresh.1) {
        commands.entity(entity).try_despawn();
    }
    // An older save, left before its players made their handcar, has the parts of one: the map's stands there instead.
    let own = arena
        .introduction()
        .and_then(|_| trains::players_car(&arena));
    let is_unmade = own.is_some() && !game.trains.iter().any(|block| block.has(Home(own)));
    for thing in &game.props {
        if is_unmade && matches!(thing.kind, PropKind::Axle | PropKind::Pallet) {
            continue;
        }
        // Files are edited and damaged: the physics panics on what isn't a number.
        let sound = thing.at.is_finite()
            && thing.turn.is_normalized()
            && SCALES.contains(&thing.scale)
            && can_be_saved(thing.kind);
        if !sound {
            warn!("The save has a {:?} that can't be", thing.kind);
            continue;
        }
        let spawn = PropSpawn {
            orientation: thing.turn,
            scale: thing.scale,
            ..PropSpawn::new(thing.kind, thing.at)
        };
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(loaded) = thing.loaded {
            prop.insert(Loaded(loaded));
        }
        if let Some(charge) = thing.charge {
            prop.insert(Charge(within(charge, 1.0)));
        }
        if let Some(batteries) = thing.batteries {
            prop.insert(Charger {
                batteries: batteries.map(|left| left.map(|left| within(left, 1.0))),
                robot: None,
            });
        }
        if let Some(lever) = thing.lever {
            prop.insert(lever);
        }
        if thing.switched_off {
            prop.insert(SwitchedOff);
        }
        if thing.wrecked {
            prop.insert(Wrecked);
        }
        if let Some(at) = thing.sought {
            prop.insert(Sought(at));
        }
        if let Some(loosened) = thing.bolted {
            prop.insert(Bolted(within(loosened, 1.0)));
        }
        if let Some(at) = thing.calls {
            prop.insert((Calling, LeftAt(at)));
        }
        let prop = prop.id();
        wear.wear(prop, thing.kind, thing.wear);
        paint(&mut commands, prop, &thing.paint, MAX_ON_ONE);
    }
    for (index, creature) in game.creatures.iter().enumerate() {
        if !creature.at.is_finite() || !creature.heading.0.is_finite() {
            continue;
        }
        // One in the air comes down.
        let feet = match creature.npc.kind {
            NpcKind::Pigeon => creature.at.with_y(arena.ground(creature.at)),
            _ => creature.at,
        };
        let spawn = NpcSpawn {
            npc: creature.npc,
            feet,
            heading: Heading::new(creature.heading.0),
            seed: (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15),
        };
        let Some(entity) = spawn.spawn(&brains, &mut commands) else {
            continue;
        };
        let mut entity = commands.entity(entity);
        entity.insert(Health::new(within(creature.health, f32::MAX)));
        if creature.npc.kind.is_zombie() {
            let mut zombie = Zombie::minding(creature.hunter, creature.chasing);
            zombie.slumped = creature.slumped;
            zombie.swallowed = within(creature.swallowed, 2.0);
            entity.insert(zombie);
        }
        if creature.placed {
            entity.insert(Placed);
        }
    }
    for canvas in &canvas {
        paint(&mut commands, canvas, &game.paint, MAX_ON_THE_WORLD);
    }
    for (entity, door) in &doors {
        let swung = game.doors.iter().find(|(index, _)| *index == door.0);
        if let Some(&(_, swing)) = swung
            && swing.is_finite()
            && let Some(doorway) = arena.doors().get(usize::from(door.0))
        {
            commands.entity(entity).insert(doors::hung(doorway, swing));
        }
    }
    for mut panes in &mut panes {
        *panes = game.broken.clone();
    }
    for mut levers in &mut levers {
        *levers = game.levers;
    }
    for (switch, set) in (0..line.switches().len()).zip(&game.switches) {
        line.set(switch, *set);
    }
    // Otherwise the players keep the trains of a new game: they can do without anything else.
    if game.trains.iter().all(|block| block.stands(&line)) {
        for entity in &fresh.2 {
            commands.entity(entity).despawn();
        }
        let ready = (0..).zip(arena.trains()).last().filter(|_| is_unmade);
        let ready = ready.map(|(id, train)| Block::parked(id, train));
        for block in game.trains.iter().chain(&ready) {
            for (car, entity, place) in trains::spawn_block(&mut commands, &line, block.standing())
            {
                let Some(coach) = game.cars.iter().find(|coach| coach.car == car) else {
                    continue;
                };
                let open = |side: f32| if side > 0.5 { 1.0 } else { 0.0 };
                let doors = CarDoors {
                    sides: coach.doors.sides.map(open),
                    ..coach.doors
                };
                let controls = CarControls {
                    brake: coach.brake,
                    ..default()
                };
                commands
                    .entity(entity)
                    .insert((trains::doors(place.kind, doors), controls));
                if !has_charger && game.home.0 == Some(car) {
                    trains::power_up(&mut commands, place);
                }
                paint(&mut commands, entity, &coach.paint, MAX_ON_ONE);
            }
        }
        commands.insert_resource(game.home);
    } else {
        warn!("The save has a train off the rails: they are where they were at first");
    }
    if let Some((time, weather)) = game.sky {
        clock.change(|sky| {
            sky.time = within(time, 1.0);
            sky.weather = weather;
        });
    }
    commands.insert_resource(game.introduction.clone());
    commands.insert_resource(game.blackouts.clone());
    commands.insert_resource(game.merchant.clone());
    commands.insert_resource(Roster(game.players.clone()));
}

fn paint(commands: &mut Commands, on: Entity, dabs: &[Dab], most: usize) {
    for dab in dabs.iter().take(most) {
        if !dab.at.is_finite() || !dab.direction.is_normalized() {
            continue;
        }
        let splat = Splat {
            on,
            at: dab.at,
            direction: dab.direction,
            paint: dab.paint,
        };
        commands.spawn((splat, Replicate::to_clients(NetworkTarget::All)));
    }
}

/// `value` from 0 to `most`, whatever a damaged file says.
fn within(value: f32, most: f32) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    value.clamp(0.0, most)
}

fn can_be_saved(kind: PropKind) -> bool {
    !matches!(kind, PropKind::Body(_))
}

/// Sets the game's save aside and stops the server, for a new one.
fn start_over(
    saves: Option<Res<Saves>>,
    mut exits: MessageWriter<AppExit>,
    mut commands: Commands,
) {
    info!("The game is over: a new one starts");
    let exit = match saves.map(|saves| set_aside(&saves.folder)) {
        Some(Err(error)) => {
            error!("Its save can't be set aside, it would start again: {error}");
            AppExit::error()
        }
        _ => AppExit::from_code(NEW_GAME),
    };
    // Nothing of it is written any more.
    commands.remove_resource::<Saves>();
    exits.write(exit);
}

/// Sets the game saved in `folder` aside, over the one set aside before.
fn set_aside(folder: &Path) -> io::Result<()> {
    let (map, world) = (folder.join(MAP), folder.join(WORLD));
    let aside = |path: &Path| with_suffix(path, ".over");
    // The one before first: it is what is left if the last is missing. The map last: without it, there is
    // no game.
    for (from, to) in [
        (with_suffix(&world, ".bak"), aside(&world)),
        (world.clone(), aside(&world)),
        (map.clone(), aside(&map)),
    ] {
        match fs::rename(from, to) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// The game in the file at `path`, or the one before if it can't be understood. What isn't understood is
/// set aside, not lost. An error if it's there but can't be read.
fn load(path: &Path) -> io::Result<Option<Game>> {
    for path in [path, &with_suffix(path, ".bak")] {
        let text = match fs::read(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        match ron::de::from_bytes(&text) {
            Ok(Versioned::V1(game)) => return Ok(Some(game)),
            Err(error) => {
                let aside = with_suffix(path, ".unreadable");
                warn!("{}: {error}, set aside as {aside:?}", path.display());
                fs::rename(path, aside)?;
            }
        }
    }
    Ok(None)
}

/// Writes a file whole or not at all, keeping the one before.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = with_suffix(path, ".tmp");
    fs::write(&new, bytes)?;
    if path.try_exists()? {
        fs::rename(path, with_suffix(path, ".bak"))?;
    }
    fs::rename(new, path)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::decorations::DecorationKind;
    use sukid_shared::items::ItemKind;
    use sukid_shared::map::Map;

    /// A folder of its own, empty.
    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sukid-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn new() -> Result<MapPack, PackError> {
        Ok(MapPack::of(Map::empty(Vec2::splat(10.0))))
    }

    fn never() -> Result<MapPack, PackError> {
        panic!("a new game was made over the one there")
    }

    fn at(time: f32) -> Game {
        Game {
            sky: Some((time, Weather::Fog)),
            ..default()
        }
    }

    fn store(folder: &Path, game: Game) {
        let text = ron::to_string(&Versioned::V1(game)).unwrap();
        replace(&folder.join(WORLD), text.as_bytes()).unwrap();
    }

    /// A file of the first version, which players have: never change it, whatever becomes of the
    /// game's types.
    const V1: &str = r#"V1((
        players: {"Bob": (
            frame: (car: Some((train: 1, index: 0)), feet: (1.0, 1.2, 0.0)), train: Some((5.0, 0.0, 3.0)),
            health: 60.0, power: Some(0.5), slots: [None, Some((item: Pistol, loaded: 3))],
            rounds: [(Pistol, 7), (Rifle, 0)], death: Some(Drained),
        )},
        props: [
            (kind: Engine, at: (-7.0, 1.5, 0.5), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, lever: Some((2))),
            (kind: Battery, at: (-5.0, 1.5, 0.5), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, charge: Some(0.25)),
            (kind: Decoration(Gnome), at: (0.0, 1.5, 0.0), turn: (0.0, 1.0, 0.0, 0.0), scale: 2.0,
                paint: [(at: (0.0, 0.1, 0.1), direction: (0.0, 0.0, -1.0), paint: Blue)], switched_off: true),
            (kind: Item(Spray(Green)), at: (1.0, 1.5, 0.0), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, loaded: Some(12)),
            (kind: Vehicle(Zhiguli), at: (2.0, 1.5, 0.0), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, wear: 20.0, wrecked: true),
        ],
        creatures: [(npc: (kind: Zombie, variant: 1), at: (3.0, 0.0, 4.0), heading: (1.5), health: 40.0,
            placed: true, horde: true, hunter: true, chasing: true)],
        paint: [(at: (1.0, 2.0, 1.5), direction: (0.0, 0.0, -1.0), paint: Red)],
        doors: [(4, -1.5)],
        broken: ([5]),
        switches: [false, true],
        trains: [(trains: [(id: 1, cars: 1)], run: (middle: (stretch: 0, along: 30.0), speed: 2.0), hung: 0.0)],
        cars: [(car: (train: 1, index: 0), doors: (sides: (1.0, 0.0), ends: (false, false), broken: 2), brake: true)],
        home: (Some((train: 1, index: 0))),
        introduction: (woken: 2, camp: Some(1)),
        levers: (1),
        horde: (stood: 120.0, at: Some((5.0, 0.0, 3.0))),
        blackouts: (until: 90.0, left: 0.0),
        sky: Some((0.75, Rain)),
    ))"#;

    #[test]
    fn older_saves_are_still_read() {
        let folder = folder("older");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(WORLD);
        fs::write(&path, V1).unwrap();
        let game = load(&path).unwrap().unwrap();
        let bob = &game.players[&PlayerName::new("Bob").unwrap()];
        assert_eq!(bob.death, Some(DeathCause::Drained));
        assert_eq!(bob.power(), Power(0.5));
        let inventory = bob.inventory();
        assert_eq!(inventory.ammunition().rounds(AmmoKind::Pistol), 7);
        assert_eq!(bob.slots[1], Some(Carried::new(ItemKind::Pistol, 3)));
        assert_eq!(game.props[0].lever, Some(Lever(2)));
        assert_eq!(game.props[1].charge, Some(0.25));
        assert_eq!(
            game.props[2].kind,
            PropKind::Decoration(DecorationKind::Gnome)
        );
        assert_eq!(game.props[2].paint[0].paint, Paint::Blue);
        assert_eq!(game.props[3].loaded, Some(12));
        assert!(game.props[4].wrecked && game.creatures[0].hunter && game.cars[0].brake);
        assert_eq!(game.sky, Some((0.75, Weather::Rain)));
        // Written again, it says the same.
        store(&folder, game.clone());
        assert_eq!(load(&path).unwrap(), Some(game));
        // What a file leaves out is as in a new game.
        fs::write(&path, "V1(())").unwrap();
        assert_eq!(load(&path).unwrap(), Some(Game::default()));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_game_goes_on_with_its_map_until_it_is_over() {
        let folder = folder("game");
        let (save, pack) = Save::open(folder.clone(), new).unwrap();
        assert!(save.game.is_none());
        store(&folder, at(0.25));
        let (save, again) = Save::open(folder.clone(), never).unwrap();
        assert_eq!((save.game, again.map), (Some(at(0.25)), pack.map));
        // Over, it is set aside, the one before with it.
        store(&folder, at(0.5));
        set_aside(&folder).unwrap();
        let aside = load(&folder.join(WORLD).with_extension("ron.over")).unwrap();
        assert_eq!(aside, Some(at(0.5)));
        assert!(Save::open(folder.clone(), new).unwrap().0.game.is_none());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_damaged_save_is_set_aside_for_the_one_before() {
        let folder = folder("damaged");
        Save::open(folder.clone(), new).unwrap();
        store(&folder, at(0.1));
        store(&folder, at(0.2));
        // Not even text, then of a version yet to come.
        let path = folder.join(WORLD);
        fs::write(&path, [0xff, 0xfe, 0]).unwrap();
        assert_eq!(load(&path).unwrap(), Some(at(0.1)));
        fs::write(with_suffix(&path, ".bak"), "V999(())").unwrap();
        assert_eq!(load(&path).unwrap(), None);
        let aside = fs::read_to_string(with_suffix(&path, ".bak.unreadable")).unwrap();
        assert_eq!(aside, "V999(())");
        // There, but out of reach, or on a map that can't be read: an error, not a new game over it.
        fs::create_dir(&path).unwrap();
        assert!(Save::open(folder.clone(), never).is_err());
        fs::remove_dir(&path).unwrap();
        fs::write(folder.join(MAP), "nonsense").unwrap();
        assert!(Save::open(folder.clone(), never).is_err());
        assert_eq!(fs::read(folder.join(MAP)).unwrap(), b"nonsense");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_a_save_says_of_numbers_that_are_none_is_harmless() {
        assert_eq!((within(f32::NAN, 1.0), within(7.0, 1.0)), (0.0, 1.0));
        let record = Record {
            frame: FramePosition::world(Vec3::NAN),
            train: None,
            health: f32::NAN,
            power: Some(f32::INFINITY),
            slots: vec![Some(Carried::from(ItemKind::Bat)); 50],
            rounds: vec![(AmmoKind::Pistol, u16::MAX)],
            death: None,
            upgrades: Upgrades::default(),
        };
        assert_eq!(record.power(), Power(1.0));
        let rounds = record.inventory().ammunition().rounds(AmmoKind::Pistol);
        assert_eq!(rounds, AmmoKind::Pistol.max_carried());
    }
}
