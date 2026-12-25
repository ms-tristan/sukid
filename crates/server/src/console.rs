//! The server's console: commands typed on its standard input, for whoever runs it. Nothing of it
//! goes through the network: players can't reach it.
//!
//! [`run`] does what a line says and answers in plain text; [`ConsolePlugin`] feeds it the lines
//! typed. It breaks no rule of the game's: it kills and heals by the messages [`crate::combat`]
//! reads, and resets a player by letting it join as a new one.

use crate::combat::{Heal, Slay};
use crate::npcs::HordeClock;
use crate::players::Motion;
use crate::props::PropSpawn;
use crate::saves::{Kept, Kits, Saves};
use crate::settings::ServerSettings;
use crate::sky::Clock;
use crate::surprises::Blackouts;
use crate::trains::{Anew, OwnTrain};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use clap::{Parser, Subcommand};
use core::fmt::Write;
use std::io::{self, BufRead};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use sukid_shared::arena::Arena;
use sukid_shared::inventory::{Carried, HotbarSlot, Inventory, SelectedSlot};
use sukid_shared::items::AmmoKind;
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player::{self, MAX_HEALTH};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{
    FramePosition, Heading, Health, Latency, Momentum, PlayerId, Position, Stance, Traversal,
};
use sukid_shared::sky::Weather;

/// How far in front of a player what it is given appears, in meters, besides its own size.
const AHEAD: f32 = 0.9;
/// The most things given at once.
const MAX_GIVEN: u8 = 20;

/// Reads the console's commands on the standard input. Without one (a container, a service), there
/// are none.
pub struct ConsolePlugin;

/// The lines typed, from the thread that waits for them.
#[derive(Resource)]
struct Typed(Mutex<Receiver<String>>);

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        let (sender, receiver) = channel();
        // It waits for a line for as long as the server runs: a thread of its own, which goes with
        // the process.
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        app.insert_resource(Typed(Mutex::new(receiver)));
        app.add_systems(Update, obey);
        info!("Type `help` for the console's commands");
    }
}

fn obey(world: &mut World) {
    let lines: Vec<String> = match world.resource::<Typed>().0.lock() {
        Ok(typed) => typed.try_iter().collect(),
        Err(_) => return,
    };
    for line in lines {
        let answer = run(world, &line);
        if !answer.is_empty() {
            println!("{}", answer.trim_end());
        }
    }
}

#[derive(Parser)]
#[command(no_binary_name = true, override_usage = "<COMMAND> [ARGUMENTS]")]
#[command(
    after_help = "A player goes by its name or how it begins, in \"quotes\" if it has spaces."
)]
struct Line {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the players in the game, and those saved
    Players,
    /// Say everything about a player: where it is, its health, what it carries
    Info { player: String },
    /// Kill a player (with others standing it goes down first: again finishes it)
    Kill { player: String },
    /// Give a player its health back
    Heal { player: String },
    /// Forget a player's save (`all` for everyone's): it starts over, in the introduction if the map has one
    Reset { player: String },
    /// Give a player an item, or put a prop in front of it (without a thing: list them)
    Give {
        player: Option<String>,
        thing: Option<String>,
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=i64::from(MAX_GIVEN)))]
        count: u8,
    },
    /// Move a player to another one, or to a place: `tp tristan 10 4 -20`
    #[command(allow_negative_numbers = true)]
    Tp {
        player: String,
        #[arg(required = true, num_args = 1..=3)]
        to: Vec<String>,
    },
    /// Change something of the world: `set time 22`; without a value, list what there is
    #[command(allow_negative_numbers = true)]
    Set {
        what: Option<String>,
        value: Option<String>,
    },
    /// Save everyone and stop the server
    Stop,
}

/// Does what `line` says: what to answer.
pub fn run(world: &mut World, line: &str) -> String {
    let words = words(line);
    if words.is_empty() {
        return String::new();
    }
    let command = match Line::try_parse_from(words) {
        Ok(line) => line.command,
        Err(error) => return error.to_string(),
    };
    let answer = match command {
        Command::Players => Ok(players(world)),
        Command::Info { player } => find(world, &player).map(|player| info(world, player)),
        Command::Kill { player } => find(world, &player).map(|player| {
            world.write_message(Slay(player));
            "Done".to_owned()
        }),
        Command::Heal { player } => find(world, &player).map(|target| {
            world.write_message(Heal {
                target,
                amount: MAX_HEALTH,
            });
            "Done".to_owned()
        }),
        Command::Reset { player } => reset(world, &player),
        Command::Give {
            player: Some(player),
            thing: Some(thing),
            count,
        } => find(world, &player).and_then(|player| give(world, player, &thing, count)),
        Command::Give { .. } => {
            let things: Vec<_> = things().map(|(name, _)| name).collect();
            Ok(format!(
                "give <player> <thing> [count]: {}",
                things.join(", ")
            ))
        }
        Command::Tp { player, to } => {
            find(world, &player).and_then(|player| teleport(world, player, &to))
        }
        Command::Set {
            what: Some(what),
            value: Some(value),
        } => set(world, &what, &value),
        Command::Set { .. } => Ok(settings(world)),
        Command::Stop => {
            world.write_message(AppExit::Success);
            Ok("Stopping".to_owned())
        }
    };
    answer.unwrap_or_else(|error| error)
}

/// The words of a line, those between double quotes being one.
fn words(line: &str) -> Vec<String> {
    line.split('"')
        .enumerate()
        .flat_map(|(index, part)| match index % 2 {
            0 => part.split_whitespace().map(str::to_owned).collect(),
            _ => vec![part.to_owned()],
        })
        .collect()
}

/// The player in the game called `name`, or the only one whose name begins so, whatever the case.
fn find(world: &mut World, name: &str) -> Result<Entity, String> {
    let wanted = name.to_lowercase();
    let mut all = world.query::<(Entity, &PlayerName)>();
    let found: Vec<(Entity, String)> = all
        .iter(world)
        .map(|(entity, name)| (entity, name.as_str().to_lowercase()))
        .filter(|(_, name)| name.starts_with(&wanted))
        .collect();
    match found[..] {
        [] => Err(format!("No player in the game is called {name}")),
        [(player, _)] => Ok(player),
        _ => (found.iter().find(|(_, name)| *name == wanted))
            .map(|&(player, _)| player)
            .ok_or_else(|| format!("Several players' names begin with {name}")),
    }
}

fn players(world: &mut World) -> String {
    let mut all = world.query::<(&PlayerName, &Health, &Life, &Position, &Latency)>();
    let mut answer = format!("{} in the game\n", all.iter(world).count());
    for (name, health, life, at, latency) in all.iter(world) {
        let state = state(life);
        let (health, at) = (health.current(), at.0);
        // Writing to a string can't fail, here and below.
        let _ = writeln!(
            answer,
            "  {name}: {state}, {health:.0} health, at {at:.1}, {} ms",
            latency.0
        );
    }
    if let Some(saves) = world.get_resource::<Saves>() {
        let names: Vec<String> = saves.names().iter().map(ToString::to_string).collect();
        let _ = writeln!(answer, "Saved: {}", names.join(", "));
    }
    answer
}

fn state(life: &Life) -> &'static str {
    match life {
        Life::Alive => "alive",
        Life::Downed(_) => "down",
        Life::Dead(_) => "dead",
    }
}

fn info(world: &mut World, player: Entity) -> String {
    let mut query = world.query::<(
        (&PlayerName, &PlayerId, &Latency),
        (&Health, &Life, &Stance, &Traversal),
        (&Position, &FramePosition, &Motion),
        (&Inventory, &SelectedSlot),
        Option<&OwnTrain>,
        Has<Kept>,
    )>();
    let Ok((who, body, place, (inventory, selected), own, kept)) = query.get(world, player) else {
        return String::new();
    };
    let mut answer = format!("{} ({}, {} ms)\n", who.0, who.1.0, who.2.0);
    let (health, life, stance, traversal) = body;
    let _ = writeln!(
        answer,
        "  {}, {:.0} of {MAX_HEALTH} health, {stance:?}, {traversal:?}",
        state(life),
        health.current()
    );
    let (at, frame, motion) = place;
    let _ = write!(
        answer,
        "  at {:.2}, {:.1} m/s",
        at.0,
        motion.velocity.length()
    );
    if let Some(car) = frame.car {
        let _ = write!(answer, ", in car {} of train {}", car.index, car.train);
    }
    let own = own.map_or("none".to_owned(), |own| own.0.train.to_string());
    let _ = writeln!(answer, "\n  its train: {own}; saved: {kept}");
    for (index, slot) in HotbarSlot::all().enumerate() {
        if let Some(Carried { item, loaded, .. }) = inventory.carried(slot) {
            let held = if slot == selected.0 { ", in hand" } else { "" };
            let _ = writeln!(
                answer,
                "  {}: {} ({loaded}){held}",
                index + 1,
                item.definition().prop.label
            );
        }
    }
    for kind in AmmoKind::ALL {
        let rounds = inventory.ammunition().rounds(kind);
        let _ = writeln!(answer, "  {kind:?} rounds: {rounds}");
    }
    answer
}

fn reset(world: &mut World, name: &str) -> Result<String, String> {
    let all = name == "all";
    let playing: Vec<Entity> = match all {
        true => world
            .query_filtered::<Entity, With<PlayerName>>()
            .iter(world)
            .collect(),
        false => find(world, name).ok().into_iter().collect(),
    };
    // On its feet: only combat raises the dead.
    if playing
        .iter()
        .any(|&player| !world.get::<Life>(player).is_some_and(Life::is_alive))
    {
        return Err("Down or dead: wait until it's back".to_owned());
    }
    let mut names: Vec<PlayerName> = playing
        .iter()
        .filter_map(|&player| world.get::<PlayerName>(player).cloned())
        .collect();
    let saves = world.get_resource::<Saves>();
    let saved = saves.map(Saves::names).unwrap_or_default();
    names.extend(saved.into_iter().filter(|saved| {
        all || playing.is_empty() && saved.as_str().to_lowercase() == name.to_lowercase()
    }));
    names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    names.dedup();
    if names.is_empty() {
        return Err(format!("{name} is neither in the game nor saved"));
    }
    if let Some(saves) = saves {
        for name in &names {
            let forgotten = saves.forget(name);
            forgotten.map_err(|error| format!("{name}'s save can't be set aside: {error}"))?;
        }
    }
    for &player in &playing {
        // What was in its train would have been saved: it goes too.
        let mut kits = SystemState::<Kits>::new(world);
        let kit = kits.get(world).ok().and_then(|kits| kits.of(player));
        for prop in kit.map(|(_, props)| props).unwrap_or_default() {
            world.despawn(prop);
        }
        let mut player = world.entity_mut(player);
        player.remove::<Kept>();
        player.insert(Anew);
        if let Some(mut inventory) = player.get_mut::<Inventory>() {
            *inventory = Inventory::default();
        }
        let target = player.id();
        world.write_message(Heal {
            target,
            amount: MAX_HEALTH,
        });
    }
    let names: Vec<String> = names.iter().map(ToString::to_string).collect();
    let mut answer = format!(
        "{} will start over (old saves are kept as .reset files)",
        names.join(", ")
    );
    let introduction = world.resource::<crate::introduction::Introduction>();
    if introduction.left && world.resource::<Arena>().introduction().is_some() {
        answer += "\nThe introduction's train has left it: restart the server to wake there again";
    }
    Ok(answer)
}

/// Everything there is to give, by the name typed for it: `Item(Spray(Red))` goes by `red`.
fn things() -> impl Iterator<Item = (String, PropKind)> {
    PropKind::all().map(|kind| {
        let name = format!("{kind:?}").trim_end_matches(')').to_lowercase();
        let name = name.rsplit('(').next().unwrap_or(&name).to_owned();
        (name, kind)
    })
}

fn give(world: &mut World, player: Entity, thing: &str, count: u8) -> Result<String, String> {
    let wanted = thing.to_lowercase();
    let kind = things()
        .find(|(name, _)| *name == wanted)
        .map(|(_, kind)| kind)
        .ok_or_else(|| format!("There is no {thing}: `give` alone lists what there is"))?;
    let mut carried = 0;
    for _ in 0..count {
        let selected = world
            .get::<SelectedSlot>(player)
            .copied()
            .unwrap_or_default();
        if let Some(item) = kind.item()
            && let Some(mut inventory) = world.get_mut::<Inventory>(player)
            && inventory.free_slot(selected.0).is_some()
        {
            // Full, whatever it holds.
            inventory.insert(Carried::new(item, u16::MAX), selected.0);
            carried += 1;
        } else if let Some(at) = in_front(world, player, kind) {
            world.spawn(PropSpawn::new(kind, at).bundle());
        }
    }
    let label = kind.definition().label;
    Ok(match carried {
        0 => format!("{count} {label} in front of it"),
        _ if carried == count => format!("{count} {label} in its hands"),
        _ => format!("{carried} {label} in its hands, the rest in front of it"),
    })
}

/// Where a prop fits in front of a player: not through a wall, over the ground.
fn in_front(world: &World, player: Entity, kind: PropKind) -> Option<Vec3> {
    let (feet, stance) = (
        world.get::<Position>(player)?.0,
        world.get::<Stance>(player)?,
    );
    let direction = world.get::<Heading>(player)?.to_quat() * Vec3::NEG_Z;
    let radius = kind.definition().shape.bounding_radius();
    let eye = player::eye_position(feet, *stance);
    let arena = world.get_resource::<Arena>()?;
    let wall = arena.raycast(eye, direction, AHEAD + 2.0 * radius);
    let away = wall.map_or(AHEAD + radius, |wall| (wall - radius).max(0.0));
    let at = eye + direction * away;
    Some(at.with_y((feet.y + radius).max(arena.ground(at) + radius)))
}

fn teleport(world: &mut World, player: Entity, to: &[String]) -> Result<String, String> {
    let (at, frame) = match to {
        [x, y, z] => {
            let [x, y, z] = [x, y, z].map(|number| number.parse::<f32>());
            let at = (x.ok().zip(y.ok()).zip(z.ok()))
                .map(|((x, y), z)| Vec3::new(x, y, z))
                .filter(|at| at.is_finite())
                .ok_or("A place is three numbers, in meters: x, y (up) and z")?;
            (at, FramePosition::world(at))
        }
        [other] => {
            let other = find(world, other)?;
            let place = (
                world.get::<Position>(other),
                world.get::<FramePosition>(other),
            );
            let (Some(at), Some(frame)) = place else {
                return Err("It is nowhere".to_owned());
            };
            (at.0, *frame)
        }
        _ => return Err("Where to: a player, or x, y and z".to_owned()),
    };
    let mut entity = world.entity_mut(player);
    entity.insert((Position(at), frame, Momentum::default()));
    if let Some(mut motion) = entity.get_mut::<Motion>() {
        motion.reset(at);
    }
    Ok(format!("Moved to {at:.1}"))
}

const WEATHERS: [Weather; 5] = [
    Weather::Clear,
    Weather::Overcast,
    Weather::Rain,
    Weather::Fog,
    Weather::Snow,
];

/// What `set` changes, with what it is now.
fn settings(world: &World) -> String {
    let sky = world.resource::<Clock>().sky;
    let time = sky.time * 24.0;
    let mut answer = format!(
        "time {:.0}:{:02.0} (an hour, 0 to 24)\nweather {:?} (clear, overcast, rain, fog, snow)\n\
         day {:.1} (minutes from one noon to the next)\n\
         horde {:.0} (seconds the train has stood: the first wave comes at 300)\n\
         blackout {:.0} (seconds until the next, while someone is in the streets)\n",
        time.floor(),
        (time.fract() * 60.0).floor(),
        sky.weather,
        sky.day_seconds / 60.0,
        world.resource::<HordeClock>().stood,
        world.resource::<Blackouts>().until,
    );
    for kind in NpcKind::ALL {
        let count = world.resource::<ServerSettings>().npcs.of(kind);
        let _ = writeln!(answer, "{} {count} (how many live there)", kind.name());
    }
    answer.to_lowercase()
}

fn set(world: &mut World, what: &str, value: &str) -> Result<String, String> {
    let number = |range: core::ops::RangeInclusive<f32>| {
        (value.parse::<f32>().ok())
            .filter(|number| range.contains(number))
            .ok_or_else(|| format!("{what} goes from {} to {}", range.start(), range.end()))
    };
    let what = what.to_lowercase();
    match what.as_str() {
        "time" => {
            let time = number(0.0..=24.0)? / 24.0 % 1.0;
            world.resource_mut::<Clock>().change(|sky| sky.time = time);
        }
        "day" => {
            let seconds = number(0.1..=1440.0)? * 60.0;
            (world.resource_mut::<Clock>()).change(|sky| sky.day_seconds = seconds);
        }
        "weather" => {
            let weather = WEATHERS
                .into_iter()
                .find(|weather| format!("{weather:?}").eq_ignore_ascii_case(value))
                .ok_or("The weather is clear, overcast, rain, fog or snow")?;
            (world.resource_mut::<Clock>()).change(|sky| sky.weather = weather);
        }
        "horde" => world.resource_mut::<HordeClock>().stood = number(0.0..=3600.0)?,
        "blackout" => world.resource_mut::<Blackouts>().until = number(0.0..=3600.0)?,
        name => {
            let kind = NpcKind::ALL
                .into_iter()
                .find(|kind| kind.name() == name)
                .ok_or_else(|| format!("There is no {name} to set: `set` alone lists them"))?;
            let count = number(0.0..=200.0)? as usize;
            let mut settings = world.resource_mut::<ServerSettings>();
            settings.npcs = settings.npcs.clone().with(kind, count);
            // Those too many go at once; those missing come one at a time.
            let mut all = world.query::<(Entity, &Npc)>();
            let kin = all.iter(world).filter(|(_, npc)| npc.kind == kind);
            let extra: Vec<Entity> = kin.map(|(entity, _)| entity).skip(count).collect();
            for creature in extra {
                world.despawn(creature);
            }
        }
    }
    Ok(format!("{what} is now {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use sukid_shared::items::ItemKind;

    #[test]
    fn a_line_is_words_and_quoted_names() {
        assert_eq!(words("  kill   bob "), ["kill", "bob"]);
        assert_eq!(words("tp \"Player 2\" bob"), ["tp", "Player 2", "bob"]);
        assert_eq!(words(" \t"), Vec::<String>::new());
    }

    #[test]
    fn commands_are_sound_and_explained() {
        Line::command().debug_assert();
        let mut world = World::new();
        assert!(run(&mut world, "help").contains("reset"));
        assert!(run(&mut world, "dance").contains("dance"));
        assert!(run(&mut world, "kill bob").contains("bob"));
        assert_eq!(run(&mut world, ""), "");
    }

    #[test]
    fn everything_to_give_has_a_name_of_its_own() {
        let mut names: Vec<String> = things().map(|(name, _)| name).collect();
        assert!(names.contains(&"engine".to_owned()), "{names:?}");
        assert!(things().any(|thing| thing == ("bat".to_owned(), PropKind::Item(ItemKind::Bat))));
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "{names:?}");
    }
}
