//! What a player finds again when it comes back: its train as it left it (the engine on its mount,
//! what decorates it or lies on its floor, the paint on all of it), and what it carried aboard.
//!
//! [`Saves`] is the only one to know where saves are: a file per player, named after it. What a save
//! contains says nothing of whose it is, so that an account can take the name's place there. Saved
//! when they change (looked at every [`SAVE_EVERY`]), when their player leaves and when the server
//! stops.
//!
//! What is saved leaves the world with its player's train, or it would be there twice once the
//! player is back. What a player carries on foot isn't saved: it drops it as it leaves, for others.

use crate::items::{Loaded, scatter_items};
use crate::paint::MAX_ON_ONE;
use crate::props::PropSpawn;
use crate::settings::ServerSettings;
use crate::trains::OwnTrain;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use core::fmt::Write;
use core::time::Duration;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::car;
use sukid_shared::inventory::{Carried, HotbarSlot, Inventory};
use sukid_shared::items::AmmoKind;
use sukid_shared::names::PlayerName;
use sukid_shared::paint::{Paint, Splat, Splats};
use sukid_shared::pose::SCALES;
use sukid_shared::props::{Grabbed, PropKind, PropScale};
use sukid_shared::protocol::{FramePosition, Orientation, PlayerId, Position};
use sukid_shared::train::{self, Car, CarPlace};
use sukid_shared::uses::SwitchedOff;

/// How often what changed is saved: what a crash of the server loses at most.
const SAVE_EVERY: Duration = Duration::from_secs(10);

pub(crate) fn plugin(app: &mut App) {
    let settings = app.world().resource::<ServerSettings>();
    let Some(folder) = settings.saves.clone() else {
        return;
    };
    app.insert_resource(Saves { folder });
    app.add_observer(save_who_leaves);
    app.add_systems(
        Last,
        save_what_changed.run_if(on_message::<AppExit>.or_else(on_timer(SAVE_EVERY))),
    );
}

/// A save as its file has it, by version. The files outlive the game's code: a field added to
/// [`Save`] needs no new version (older files leave it out), but anything else that would keep an
/// older file from being read (a kind of prop renamed, say) needs one, the version before kept here
/// and turned into the new one as it's read.
#[derive(Serialize, Deserialize)]
enum Versioned {
    V1(Save),
}

/// What is saved of a player, places in its car's frame. A new player's is empty.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct Save {
    /// The paint on the car, oldest first.
    paint: Vec<Dab>,
    /// What is in the car.
    props: Vec<Aboard>,
    /// What the player carries, slot by slot.
    slots: Vec<Option<Carried>>,
    /// The rounds it carries.
    rounds: Vec<(AmmoKind, u16)>,
}

/// A splat of paint, in the frame of what it's on (see [`Splat`]).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Dab {
    at: Vec3,
    direction: Vec3,
    paint: Paint,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Aboard {
    kind: PropKind,
    at: Vec3,
    turn: Quat,
    scale: f32,
    /// The rounds or the paint left in an item.
    loaded: Option<u16>,
    paint: Vec<Dab>,
    #[serde(default)]
    switched_off: bool,
}

/// What the save of a player in the game says. A player without it isn't saved: its save couldn't be
/// read, and must not be written over.
#[derive(Component)]
pub(crate) struct Kept(Save);

/// Where the saves are.
#[derive(Resource)]
pub(crate) struct Saves {
    folder: PathBuf,
}

impl Saves {
    /// A name may differ from another only by its case, or be one Windows reserves: its lowercase
    /// letters and digits are kept, the rest is escaped.
    fn path(&self, player: &PlayerName) -> PathBuf {
        let mut file = "player-".to_owned();
        for byte in player.as_str().bytes() {
            if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
                file.push(byte.into());
            } else {
                // Writing to a string can't fail.
                let _ = write!(file, "%{byte:02X}");
            }
        }
        self.folder.join(file + ".ron")
    }

    /// Whether `player` played before.
    pub fn knows(&self, player: &PlayerName) -> bool {
        let path = self.path(player);
        path.exists() || with_suffix(&path, ".bak").exists()
    }

    /// Who has a save.
    pub fn names(&self) -> Vec<PlayerName> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut names: Vec<_> = files
            .filter_map(|file| player_of(file.file_name().to_str()?))
            .collect();
        names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        names.dedup();
        names
    }

    /// Sets the save of `player` aside: it is a new one the next time it joins.
    pub fn forget(&self, player: &PlayerName) -> io::Result<()> {
        let path = self.path(player);
        let backup = with_suffix(&path, ".bak");
        // The one before first: it is what is left if the last is missing.
        for path in [&backup, &path] {
            match fs::rename(path, with_suffix(&self.path(player), ".reset")) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Saves `player`, who has nothing to be given, from now on.
    pub fn keep(&self, commands: &mut Commands, player: Entity) {
        commands.entity(player).insert(Kept(Save::default()));
    }

    /// The save of `player`, or the one before if it can't be understood, or an empty one. What
    /// isn't understood is set aside, not lost. An error if it's there but can't be read.
    fn load(&self, player: &PlayerName) -> io::Result<Save> {
        let path = self.path(player);
        for path in [&path, &with_suffix(&path, ".bak")] {
            let text = match fs::read(path) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            match ron::de::from_bytes(&text) {
                Ok(Versioned::V1(save)) => return Ok(save),
                Err(error) => {
                    let aside = with_suffix(path, ".unreadable");
                    warn!("{}: {error}, set aside as {aside:?}", path.display());
                    fs::rename(path, aside)?;
                }
            }
        }
        Ok(Save::default())
    }

    /// Writes the save of `player`, whole or not at all, keeping the one before.
    // shortcut: written on the game's thread, a few dozen kilobytes at most; move it to a task if
    // the disk is slow enough to be felt.
    fn store(&self, player: &PlayerName, save: &Save) -> io::Result<()> {
        let text = ron::ser::to_string_pretty(&Versioned::V1(save.clone()), default())
            .map_err(io::Error::other)?;
        let path = self.path(player);
        let new = with_suffix(&path, ".tmp");
        fs::create_dir_all(&self.folder)?;
        fs::write(&new, text)?;
        if path.exists() {
            fs::rename(&path, with_suffix(&path, ".bak"))?;
        }
        fs::rename(new, path)
    }

    /// Gives `player`, who just joined, what its save says: in its train, whose car is `car`, at
    /// `place`, and in its hands.
    pub fn give(
        &self,
        commands: &mut Commands,
        (player, name): (Entity, &PlayerName),
        (car, place): (Entity, CarPlace),
    ) {
        let save = match self.load(name) {
            Ok(save) => save,
            Err(error) => {
                error!("{name}'s save can't be read, it won't be saved: {error}");
                return;
            }
        };
        paint(commands, car, &save.paint);
        for prop in &save.props {
            // Files are edited and damaged: the physics panics on what isn't a number.
            let sound = is_aboard(prop.kind, prop.at)
                && prop.turn.is_normalized()
                && SCALES.contains(&prop.scale)
                && can_be_kept(prop.kind);
            if !sound {
                warn!("{name}'s save has a {:?} that can't be", prop.kind);
                continue;
            }
            let spawn = PropSpawn {
                orientation: place.rotation() * prop.turn,
                velocity: place.rotation() * Vec3::X * place.speed,
                scale: prop.scale,
                ..PropSpawn::new(prop.kind, place.to_world(prop.at))
            };
            let mut entity = commands.spawn(spawn.bundle());
            if let Some(loaded) = prop.loaded {
                entity.insert(Loaded(loaded));
            }
            if prop.switched_off {
                entity.insert(SwitchedOff);
            }
            let entity = entity.id();
            paint(commands, entity, &prop.paint);
        }
        let mut inventory = Inventory::default();
        for (slot, carried) in HotbarSlot::all().zip(&save.slots) {
            if let Some(carried) = carried {
                inventory.insert(Carried::new(carried.item, carried.loaded), slot);
            }
        }
        for &(kind, rounds) in &save.rounds {
            inventory.restock(kind, rounds);
        }
        commands.entity(player).insert((inventory, Kept(save)));
    }
}

/// Whose save the file called `name` is, the last or the one before (see [`Saves::path`]).
fn player_of(name: &str) -> Option<PlayerName> {
    let name = name.strip_suffix(".bak").unwrap_or(name);
    let mut escaped = name.strip_prefix("player-")?.strip_suffix(".ron")?.bytes();
    let mut bytes = Vec::new();
    while let Some(byte) = escaped.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [escaped.next()?, escaped.next()?];
                u8::from_str_radix(core::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            _ => byte,
        });
    }
    PlayerName::new(core::str::from_utf8(&bytes).ok()?).ok()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

/// The bodies of the dead are held together by joints, and vehicles don't fit in a car.
/// Whether a prop of `kind` at `at`, a point of a car's frame, goes with the car: in it, or on its mount, as
/// a horn is on its front.
pub(crate) fn is_aboard(kind: PropKind, at: Vec3) -> bool {
    train::inside(at) || train::is_seated(kind, at)
}

fn can_be_kept(kind: PropKind) -> bool {
    !matches!(kind, PropKind::Body(_) | PropKind::Vehicle(_))
}

fn paint(commands: &mut Commands, on: Entity, dabs: &[Dab]) {
    for dab in dabs.iter().take(MAX_ON_ONE) {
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

/// The players who are saved, and what is in their trains.
#[derive(SystemParam)]
pub(crate) struct Kits<'w, 's> {
    players: Query<
        'w,
        's,
        (
            &'static PlayerId,
            &'static OwnTrain,
            &'static FramePosition,
            &'static Inventory,
        ),
        With<Kept>,
    >,
    cars: Query<'w, 's, (Entity, &'static Car, &'static CarPlace)>,
    props: Query<
        'w,
        's,
        (
            Entity,
            &'static PropKind,
            &'static PropScale,
            (&'static Position, &'static Orientation),
            Option<&'static Loaded>,
            Option<&'static Grabbed>,
            Has<SwitchedOff>,
        ),
    >,
    painted: Query<'w, 's, &'static Splats>,
    splats: Query<'w, 's, &'static Splat>,
}

impl Kits<'_, '_> {
    /// What there is to save of `player`, and the props that are part of it. None if it isn't saved,
    /// or has no train.
    pub(crate) fn of(&self, player: Entity) -> Option<(Save, Vec<Entity>)> {
        let (id, own, frame, inventory) = self.players.get(player).ok()?;
        let (car, _, place) = self.cars.iter().find(|(_, car, _)| **car == own.0)?;
        let mut save = Save {
            paint: self.paint_on(car),
            ..default()
        };
        let mut taken = Vec::new();
        for (entity, kind, scale, (at, turn), loaded, grabbed, switched_off) in &self.props {
            let at = place.to_local(at.0);
            // The gangways of two cars overlap: each car keeps what is on its side.
            let is_aboard = is_aboard(*kind, at) && at.x.abs() < car::LENGTH / 2.0;
            // What another player holds stays with it.
            let is_held = grabbed.is_some_and(|grabbed| grabbed.by != id.0);
            if !is_aboard || is_held || !can_be_kept(*kind) {
                continue;
            }
            taken.push(entity);
            save.props.push(Aboard {
                kind: *kind,
                at,
                turn: (place.rotation().inverse() * turn.0).normalize(),
                scale: scale.0,
                loaded: loaded.map(|loaded| loaded.0),
                paint: self.paint_on(entity),
                switched_off,
            });
        }
        if is_carried_away(frame) {
            save.slots = HotbarSlot::all()
                .map(|slot| inventory.carried(slot))
                .collect();
            save.rounds = AmmoKind::ALL
                .map(|kind| (kind, inventory.ammunition().rounds(kind)))
                .to_vec();
        }
        Some((save, taken))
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

/// Whether a player who is saved keeps what it carries as it leaves: aboard a train, its own or
/// another's. On foot, it drops it.
pub(crate) fn is_carried_away(frame: &FramePosition) -> bool {
    frame.car.is_some()
}

fn save_what_changed(
    saves: Res<Saves>,
    kits: Kits,
    mut players: Query<(Entity, &PlayerName, &mut Kept)>,
) {
    for (player, name, mut kept) in &mut players {
        let Some((save, _)) = kits.of(player) else {
            continue;
        };
        if save == kept.0 {
            continue;
        }
        match saves.store(name, &save) {
            Ok(()) => kept.0 = save,
            Err(error) => error!("{name} can't be saved: {error}"),
        }
    }
}

/// Saves a player who leaves, and takes what was saved out of the world, as its train goes. If it
/// can't be saved, everything stays there.
fn save_who_leaves(
    trigger: On<Remove<OwnTrain>>,
    saves: Res<Saves>,
    kits: Kits,
    players: Query<(&PlayerName, &Position, &FramePosition, &Inventory), With<Kept>>,
    arena: Res<Arena>,
    mut commands: Commands,
) {
    let Ok((name, feet, frame, inventory)) = players.get(trigger.entity) else {
        return;
    };
    let stored = kits
        .of(trigger.entity)
        .ok_or_else(|| io::Error::other("its train is gone"))
        .and_then(|(save, taken)| saves.store(name, &save).map(|()| taken));
    match stored {
        Ok(taken) => {
            for prop in taken {
                commands.entity(prop).despawn();
            }
        }
        Err(error) => {
            error!("{name} can't be saved: {error}");
            // Otherwise dropped as it leaves (see `items`).
            if is_carried_away(frame) {
                scatter_items(&mut commands, &arena, inventory, feet.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::decorations::DecorationKind;
    use sukid_shared::items::ItemKind;

    /// Saves in a folder of their own, empty.
    fn saves(test: &str) -> Saves {
        let folder = std::env::temp_dir().join(format!("sukid-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Saves { folder }
    }

    fn name(name: &str) -> PlayerName {
        PlayerName::new(name).unwrap()
    }

    fn with_rounds(rounds: u16) -> Save {
        Save {
            rounds: vec![(AmmoKind::Pistol, rounds)],
            ..default()
        }
    }

    /// A file of the first version, which players have: never change it, whatever becomes of the
    /// game's types.
    const V1: &str = "V1((
        paint: [(at: (1.0, 2.0, 1.5), direction: (0.0, 0.0, -1.0), paint: Red)],
        props: [
            (kind: Engine, at: (-7.0, 1.5, 0.5), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, loaded: None, paint: []),
            (kind: Decoration(Gnome), at: (0.0, 1.5, 0.0), turn: (0.0, 1.0, 0.0, 0.0), scale: 2.0, loaded: None,
                paint: [(at: (0.0, 0.1, 0.1), direction: (0.0, 0.0, -1.0), paint: Blue)]),
            (kind: Item(Spray(Green)), at: (1.0, 1.5, 0.0), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, loaded: Some(12), paint: []),
            (kind: Pickup(FirstAid), at: (2.0, 1.5, 0.0), turn: (0.0, 0.0, 0.0, 1.0), scale: 1.0, loaded: None, paint: []),
        ],
        slots: [None, Some((item: Pistol, loaded: 3))],
        rounds: [(Pistol, 7), (Rifle, 0)],
    ))";

    #[test]
    fn older_saves_are_still_read() {
        let saves = saves("older");
        let bob = name("bob");
        fs::create_dir_all(&saves.folder).unwrap();
        fs::write(saves.path(&bob), V1).unwrap();
        let save = saves.load(&bob).unwrap();
        assert_eq!(save.paint[0].paint, Paint::Red);
        let kinds: Vec<_> = save.props.iter().map(|prop| prop.kind).collect();
        assert_eq!(kinds[0], PropKind::Engine);
        assert_eq!(kinds[1], PropKind::Decoration(DecorationKind::Gnome));
        assert_eq!(save.props[1].paint[0].paint, Paint::Blue);
        assert_eq!(save.props[2].loaded, Some(12));
        assert_eq!(save.slots[1], Some(Carried::new(ItemKind::Pistol, 3)));
        assert_eq!(save.rounds[0], (AmmoKind::Pistol, 7));
        // Written again, it says the same.
        saves.store(&bob, &save).unwrap();
        assert_eq!(saves.load(&bob).unwrap(), save);
        // What a file leaves out is empty.
        fs::write(saves.path(&bob), "V1(())").unwrap();
        assert_eq!(saves.load(&bob).unwrap(), Save::default());
        fs::remove_dir_all(&saves.folder).unwrap();
    }

    #[test]
    fn a_damaged_save_is_set_aside_for_the_one_before() {
        let saves = saves("damaged");
        let bob = name("Bob");
        assert_eq!(saves.load(&bob).unwrap(), Save::default());
        saves.store(&bob, &with_rounds(1)).unwrap();
        saves.store(&bob, &with_rounds(2)).unwrap();
        assert_eq!(saves.load(&bob).unwrap(), with_rounds(2));
        // Not even text, then of a version yet to come.
        let path = saves.path(&bob);
        fs::write(&path, [0xff, 0xfe, 0]).unwrap();
        assert_eq!(saves.load(&bob).unwrap(), with_rounds(1));
        fs::write(with_suffix(&path, ".bak"), "V999(())").unwrap();
        assert_eq!(saves.load(&bob).unwrap(), Save::default());
        let aside = fs::read_to_string(with_suffix(&path, ".bak.unreadable")).unwrap();
        assert_eq!(aside, "V999(())");
        // There, but out of reach: an error, not a new player.
        fs::create_dir(&path).unwrap();
        assert!(saves.load(&bob).is_err());
        fs::remove_dir_all(&saves.folder).unwrap();
    }

    #[test]
    fn every_name_has_a_file_of_its_own_in_the_folder() {
        let saves = saves("names");
        let names = ["..", "con", "Bob", "bob", "bob 2", "Zoé", "a.b", "l'Été"];
        let mut files: Vec<_> = names
            .into_iter()
            .map(|text| {
                let path = saves.path(&name(text));
                assert_eq!(path.parent(), Some(saves.folder.as_path()));
                // As a disk that ignores the case tells them apart.
                path.to_str().unwrap().to_lowercase()
            })
            .collect();
        files.sort();
        files.dedup();
        assert_eq!(files.len(), names.len());
    }

    #[test]
    fn a_save_that_makes_no_sense_gives_what_does() {
        let mut world = World::new();
        let (player, car) = (world.spawn_empty().id(), world.spawn_empty().id());
        let saves = saves("nonsense");
        let bob = name("bob");
        let gnome = |at: Vec3, scale: f32| Aboard {
            kind: PropKind::Decoration(DecorationKind::Gnome),
            at,
            turn: Quat::IDENTITY,
            scale,
            loaded: None,
            paint: Vec::new(),
            switched_off: false,
        };
        let floor = crate::trains::berth() + Vec3::Y * 0.3;
        let dab = Dab {
            at: Vec3::NAN,
            direction: Vec3::X,
            paint: Paint::Red,
        };
        let save = Save {
            paint: vec![dab],
            props: vec![
                gnome(Vec3::NAN, 1.0),
                gnome(floor, f32::INFINITY),
                gnome(floor + Vec3::Y * 1e6, 1.0),
                gnome(floor, 1.0),
            ],
            slots: vec![Some(Carried::from(ItemKind::Bat)); 50],
            rounds: vec![(AmmoKind::Pistol, u16::MAX)],
        };
        saves.store(&bob, &save).unwrap();
        saves.give(
            &mut world.commands(),
            (player, &bob),
            (car, CarPlace::default()),
        );
        world.flush();
        assert_eq!(world.query::<&PropKind>().iter(&world).count(), 1);
        assert_eq!(world.query::<&Splat>().iter(&world).count(), 0);
        let inventory = world.get::<Inventory>(player).unwrap();
        assert_eq!(
            inventory.ammunition().rounds(AmmoKind::Pistol),
            AmmoKind::Pistol.max_carried()
        );
        fs::remove_dir_all(&saves.folder).unwrap();
    }
}
