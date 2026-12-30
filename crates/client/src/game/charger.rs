//! The chargers robots wake in, charge in and come back to (see [`sukid_shared::battery`]): the crew's, a prop with
//! the batteries clipped on its back, and the old ones of the introduction's shelter, which are scenery (see
//! `charger.py` in `tools/blender/fixtures/models/`).
//!
//! Ready, its harness is up and its first lamp blinks. It comes down over whoever stands there to charge, who holds
//! on to its bar while the coils run up and down its back, arcs between them, and the lamps fill with its battery;
//! then goes up with a hiss. Who wakes in one hangs in it until its power comes back, then pushes it up. Carried,
//! or lying, everything of it is folded.

use super::PresentationSystems;
use super::carried_lamps;
use super::draw_distance::DrawDistance;
use super::driving::{self, Pieces};
use super::effects::{Effects, Glare};
use super::handcar::{Grips, Piece};
use super::models::{ModelStyle, Models, Shining};
use super::players::PlayerVisuals;
use super::props;
use super::render::RetroMaterial;
use super::trains::{Jolt, TrainModels, draw_parts};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, PI, TAU};
use lightyear::prelude::PeerId;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Charge, Charger, Power, Supply, is_at_charger};
use sukid_shared::config::TICK_DURATION;
use sukid_shared::introduction::{CRADLES, FIRST_CRADLE};
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{PlayerId, Traversal};
use sukid_shared::uses::SwitchedOff;

/// Its model stands on the floor, the prop around its middle, this much higher, in meters.
const MIDDLE: f32 = 0.8;
/// Where the harness hinges, how far it swings up, in radians, and where its bar is from there, shut, and each hand
/// on it, across.
const HINGE: Vec3 = Vec3::new(0.44, 1.3 - MIDDLE, 0.0);
const OPEN: f32 = 1.95;
const BAR: Vec3 = Vec3::new(0.615, -0.31, 0.0);
const HOLDS: f32 = 0.085;
/// Past this share of its way up, the bar is out of reach.
const LET_GO: f32 = 0.55;
/// Where the plate hinges, and how far it folds up, in radians.
const PLATE: Vec3 = Vec3::new(0.5, 0.045 - MIDDLE, 0.0);
const FOLDED: f32 = 1.5;
/// Where the coils run, from their lowest to their highest, how long they take there and back, in seconds, and how
/// far each is aside.
const COILS: [Vec3; 2] = [
    Vec3::new(0.485, 0.35 - MIDDLE, 0.0),
    Vec3::new(0.485, 1.35 - MIDDLE, 0.0),
];
const RUN: f32 = 2.6;
const COIL: f32 = 0.155;
/// How far from its middle an arc runs along the bar, each way.
const LEAP: f32 = 0.2;
/// The lamps down each side: the lowest, how far apart they are, and how many.
const LAMP: Vec3 = Vec3::new(0.36, 0.42 - MIDDLE, 0.301);
const LAMPS_APART: f32 = 0.17;
const LAMPS: usize = 5;
/// How quickly the harness and the plate move, in shares of their way per second: over a robot, back up, dropping
/// once there is no power left, and folding.
const DOWN: f32 = 2.4;
const UP: f32 = 4.2;
const DROOPS: f32 = 0.9;
const FOLDS: f32 = 3.0;
/// How often an arc jumps from the coils to who charges, in seconds, and how some of them light the place.
const CRACKLE: f32 = 0.09;
const GLARE: Glare = Glare {
    brightness: 0.14,
    range: 3.5,
    burns: 0.03,
    dies: 0.12,
    white: false,
};

/// When, in seconds from the start, one that wakes in a charger twitches as its power comes back, lifts its head in
/// two goes, puts its hands on the harness, strains against it, and throws it up. The clip `undock` of the character
/// (`tools/blender/wake_clips.py`) and what it sees (`trains::undocking_view`) go by the same.
pub(super) const TWITCHES: f32 = 0.55;
pub(super) const LIFTS: [f32; 2] = [0.95, 1.2];
pub(super) const HOLD_ON: f32 = 1.95;
pub(super) const STRAINS: f32 = 2.15;
pub(super) const THROWS: f32 = 2.4;
const THROWN: f32 = 0.5;

/// On whoever is in a harness with nothing in its hands: where they hold its bar, the right one first, from its
/// feet, along the axes of the world; and whether it charges.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Harnessed {
    pub hands: [Vec3; 2],
    pub charges: bool,
}

/// An old charger of the introduction's shelter, whose power nobody can use any more.
#[derive(Component)]
struct Old;

/// How a charger is shown.
#[derive(Component, Debug)]
struct Dock {
    /// How far up its harness is, from 0 to 1, how far folded its plate is, and how high its coils are.
    harness: f32,
    plate: f32,
    coils: f32,
    /// How long it has charged the same robot, in seconds, if it does.
    charges: Option<(PeerId, f32)>,
    /// How long ago one who wakes in it started to, in seconds, if one does.
    wakes: Option<f32>,
    batteries: [bool; 2],
}

/// What moves of a charger, or goes out, a child of its own.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Part {
    Harness,
    Plate,
    Coils,
    Lamp(usize),
    Battery(usize),
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            furnish,
            fit,
            (follow, strap).chain().run_if(resource_exists::<Arena>),
        )
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(PostUpdate, pose.in_set(PresentationSystems::SyncTransforms));
}

/// Stands the introduction's old chargers behind its cradles.
fn furnish(arena: Option<Res<Arena>>, old: Query<Entity, With<Old>>, mut commands: Commands) {
    let Some(arena) = arena.filter(|arena| arena.is_changed()) else {
        return;
    };
    for old in &old {
        commands.entity(old).despawn();
    }
    let Some(site) = arena.introduction() else {
        return;
    };
    let kind = PropKind::Charger;
    let back = kind.definition().shape.size().x / 2.0 + player::RADIUS + 0.03;
    let cradles = CRADLES.map(|feet| (feet, PI));
    for (feet, yaw) in cradles.into_iter().chain([(FIRST_CRADLE, FRAC_PI_2)]) {
        let turn = Quat::from_rotation_y(site.yaw(yaw));
        let at = site.at(feet) + turn * Vec3::new(-back, MIDDLE, 0.0);
        let mut charger = commands.spawn((
            Name::new("Old charger"),
            Old,
            Charger::default(),
            Transform::from_translation(at).with_rotation(turn),
            Visibility::default(),
            DrawDistance::of_size(1.6),
            props::standing(kind, 1.0),
            DespawnOnExit(AppState::InGame),
        ));
        if let Some(lamps) = carried_lamps::of_prop(kind) {
            charger.insert(lamps);
        }
    }
}

/// Draws the chargers that aren't yet.
fn fit(
    models: Res<TrainModels>,
    chargers: Query<(Entity, &Charger, Has<Old>), (With<Visibility>, Without<Dock>)>,
    mut commands: Commands,
) {
    if !models.are_ready() {
        return;
    }
    for (entity, charger, is_old) in &chargers {
        let is_ready = charger.left() > 0.0;
        commands
            .entity(entity)
            .insert(Dock {
                harness: f32::from(u8::from(is_ready)),
                plate: 0.0,
                coils: 0.0,
                charges: None,
                wakes: None,
                batteries: charger.batteries.map(|left| left.is_some()),
            })
            .with_children(|on| {
                // Its lamp goes out with it: children of its own (see `carried_lamps`).
                for (mesh, material, shining) in models.piece(Piece::Charger) {
                    let mut part = on.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(0.0, -MIDDLE, 0.0),
                    ));
                    if let Some(shining) = shining {
                        part.insert(shining.clone());
                    }
                }
                let mut part = |part, piece, at: Transform| {
                    on.spawn((part, at, Visibility::default()))
                        .with_children(|on| draw_parts(on, models.piece(piece)));
                };
                let at = Transform::from_translation;
                part(Part::Harness, Piece::Harness, at(HINGE));
                part(Part::Plate, Piece::Plate, at(PLATE));
                part(Part::Coils, Piece::Coils, at(COILS[0]));
                for index in 0..LAMPS {
                    for side in [1.0, -1.0] {
                        let place = LAMP + Vec3::Y * LAMPS_APART * index as f32;
                        let turn = Quat::from_rotation_y(if side > 0.0 { 0.0 } else { PI });
                        let place = at(place * Vec3::new(1.0, 1.0, side)).with_rotation(turn);
                        part(Part::Lamp(index), Piece::Lens, place);
                    }
                }
            });
        if is_old {
            commands.entity(entity).insert(SwitchedOff);
        }
    }
}

/// How far up the harness is, `since` seconds after one woke in it: it gives a little, sticks, then flies up.
fn pushed(since: f32) -> f32 {
    let eased = |from: f32, during: f32| {
        let t = ((since - from) / during).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    0.07 * eased(STRAINS, 0.1) + 0.93 * eased(THROWS, THROWN)
}

/// Moves `from` towards `to`, by `by` at most.
fn towards(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from).clamp(-by, by)
}

/// Follows what the server says of every charger, and who wakes in it: moves its parts, sounds and lights each moment.
#[allow(clippy::type_complexity)]
fn follow(
    time: Res<Time>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut chargers: Query<
        (
            Entity,
            &Charger,
            &Transform,
            &mut Dock,
            (Has<Grabbed>, Has<Old>, Has<SwitchedOff>, Option<&Supply>),
            &Children,
        ),
        Without<PlayerVisuals>,
    >,
    players: Query<(&PlayerId, &Traversal, &Life, &Transform), With<PlayerVisuals>>,
    parts: Query<&Part>,
    mut batteries: Query<&mut Charge, With<Part>>,
    (models, pieces): (Res<Models>, Res<Pieces>),
    (mut until_next, mut leap): (Local<f32>, Local<usize>),
    mut jolt: Jolt,
    mut effects: Effects,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    *until_next -= dt;
    let crackles = *until_next <= 0.0;
    if crackles {
        *until_next = CRACKLE;
        *leap += 1;
    }
    for (entity, charger, place, mut dock, (is_carried, is_old, is_off, supply), children) in
        &mut chargers
    {
        let at = place.translation;
        let mut sound = |effect, volume: f32, speed| {
            let volume = (listener.as_ref())
                .map_or(0.0, |ears| volume * distance_volume(ears.translation(), at));
            if volume > 0.0 {
                let sound = PlaySound::new(effect).at(at).with_volume(volume);
                commands.trigger(sound.with_speed(speed));
            }
        };
        let on = |local: Vec3| place.transform_point(local);
        let wakes = (players.iter())
            .filter(|(.., life, feet)| {
                life.is_alive() && is_at_charger((at, place.rotation), feet.translation)
            })
            .find_map(|(_, traversal, ..)| match traversal {
                Traversal::Undocking(ticks) => {
                    Some(f32::from(*ticks) * TICK_DURATION.as_secs_f32())
                }
                _ => None,
            });
        let was = dock.wakes.unwrap_or(-1.0);
        if let Some(since) = wakes {
            let is_due = |moment: f32| was < moment && since >= moment && was >= 0.0;
            if is_due(TWITCHES) {
                sound(SoundEffect::CouplerLatch, 0.35, 1.9);
                effects.sparks(on(Vec3::new(0.62, 0.3, 0.12)), 7);
                effects.light(on(Vec3::new(0.7, 0.4, 0.0)), GLARE, None);
            }
            for (go, moment) in LIFTS.into_iter().enumerate() {
                if is_due(moment) {
                    sound(SoundEffect::CouplerLatch, 0.25, 2.1 - 0.2 * go as f32);
                }
            }
            if is_due(STRAINS) {
                sound(SoundEffect::Lever, 0.6, 0.75);
                effects.sparks(on(HINGE + Vec3::Z * 0.2), 5);
            }
            if is_due(THROWS) {
                sound(SoundEffect::TrainAir, 0.6, 1.45);
                effects.steam(on(HINGE + Vec3::Z * 0.2));
                effects.steam(on(HINGE - Vec3::Z * 0.2));
            }
            if is_due(THROWS + THROWN) {
                sound(SoundEffect::CouplerLatch, 0.8, 0.8);
                jolt.feel(at, 0.12);
            }
        }
        dock.wakes = wakes;

        let had = dock.charges;
        dock.charges = charger.robot.map(|robot| match had {
            Some((same, since)) if same == robot => (robot, since + dt),
            _ => (robot, 0.0),
        });
        if had.map(|had| had.0) != charger.robot {
            // A breath of air either way, and what it throws off as it takes.
            sound(SoundEffect::TrainAir, 0.35, 1.6);
        }
        let is_folded = is_carried || (place.rotation * Vec3::Y).y < 0.85;
        let has_power = charger.left() > 0.0;
        let before = dock.harness;
        dock.harness = match wakes {
            Some(since) => pushed(since),
            _ if is_folded => towards(before, 0.0, FOLDS * dt),
            _ if charger.robot.is_some() => towards(before, 0.0, DOWN * dt),
            // Left as who woke in it left it.
            _ if is_old => before,
            _ if has_power => towards(before, 1.0, UP * dt),
            _ => towards(before, 0.0, DROOPS * dt),
        };
        if wakes.is_none() && before != dock.harness {
            if dock.harness == 0.0 && !is_folded {
                sound(SoundEffect::CouplerLatch, 0.7, 1.1);
                if charger.robot.is_some() {
                    effects.sparks(on(HINGE + Vec3::new(0.3, -0.2, 0.0)), 9);
                    jolt.feel(at, 0.1);
                }
            } else if dock.harness == 1.0 {
                sound(SoundEffect::CouplerLatch, 0.5, 0.85);
            }
        }
        dock.plate = towards(dock.plate, f32::from(u8::from(is_folded)), FOLDS * dt);
        let running = dock.charges.filter(|_| dock.harness == 0.0);
        dock.coils = match running {
            Some((_, since)) => 0.5 - 0.5 * ops::cos(TAU * since / RUN),
            None => towards(dock.coils, 0.0, dt),
        };
        if running.is_some() && crackles {
            // From one coil round its flank, from the other, then along the bar, where it sees it itself.
            let [from, to] = match *leap % 3 {
                2 => [-LEAP, LEAP].map(|across| HINGE + BAR + Vec3::new(0.02, 0.03, across)),
                side => {
                    let side = side as f32 * 2.0 - 1.0;
                    let coil = COILS[0].lerp(COILS[1], dock.coils);
                    let coil = coil + Vec3::new(0.03, 0.0, side * COIL);
                    [coil, coil + Vec3::new(0.36, 0.07, side * 0.1)]
                }
            };
            effects.arc(on(from), on(to));
            // Not each of them: it would flash the whole place for as long as it charges.
            if *leap % 4 == 0 {
                effects.light(on(to), GLARE, None);
            }
        }

        let clipped = charger.batteries.map(|left| left.is_some());
        if dock.batteries != clipped {
            dock.batteries = clipped;
            sound(SoundEffect::CouplerLatch, 0.8, 0.75);
        }

        // What is clipped on it.
        for (index, left) in charger.batteries.into_iter().enumerate() {
            let drawn = (children.iter()).find(|child| {
                parts
                    .get(*child)
                    .is_ok_and(|part| *part == Part::Battery(index))
            });
            match (left, drawn) {
                (Some(left), Some(battery)) => {
                    if let Ok(mut charge) = batteries.get_mut(battery) {
                        charge.set_if_neq(Charge(left));
                    }
                }
                (Some(left), None) => {
                    let battery = commands
                        .spawn((
                            ChildOf(entity),
                            Part::Battery(index),
                            Charge(left),
                            Transform::from_translation(Charger::PLACES[index]),
                            Visibility::default(),
                        ))
                        .id();
                    let style = ModelStyle::default();
                    models.attach(&mut commands, battery, PropKind::Battery, &style);
                    driving::fit_gauge(&mut commands, battery, &pieces);
                }
                (None, Some(battery)) => commands.entity(battery).despawn(),
                (None, None) => {}
            }
        }

        // Its lamp: what is left in it, or the last of an old one, for who wakes there.
        let left = match (is_old, wakes) {
            (true, Some(since)) if since > TWITCHES => 0.04,
            _ => charger.left().min(1.0),
        };
        if supply != Some(&Supply(left)) {
            commands.entity(entity).insert(Supply(left));
        }
        match left > 0.0 {
            true if is_off => commands.entity(entity).remove::<SwitchedOff>(),
            false if !is_off => commands.entity(entity).insert(SwitchedOff),
            _ => continue,
        };
    }
}

/// How the harness is turned, `up` that share of its way.
fn swung(up: f32) -> Quat {
    Quat::from_rotation_z(OPEN * up)
}

/// Puts the hands of whoever is in a harness on its bar, as long as they reach it.
#[allow(clippy::type_complexity)]
fn strap(
    chargers: Query<(&Dock, &Transform), Without<PlayerVisuals>>,
    players: Query<
        (
            Entity,
            &PlayerId,
            &Transform,
            &Life,
            &Traversal,
            (&Inventory, &SelectedSlot),
            Option<&Harnessed>,
            Has<Grips>,
        ),
        With<PlayerVisuals>,
    >,
    mut commands: Commands,
) {
    for (player, id, body, life, traversal, (carried, slot), was, pumps) in &players {
        let wakes = matches!(traversal, Traversal::Undocking(_));
        let held = chargers.iter().find_map(|(dock, place)| {
            let charges = dock.charges.is_some_and(|(robot, _)| robot == id.0);
            let at = (place.translation, place.rotation);
            let is_in = match dock.wakes {
                Some(since) => wakes && since > HOLD_ON && is_at_charger(at, body.translation),
                None => charges && carried.get(slot.0).is_none(),
            };
            // Its back to it.
            let faces = (body.rotation * Vec3::NEG_Z).dot(place.rotation * Vec3::X);
            let is_there = is_in && dock.harness < LET_GO && faces > 0.4 && life.is_alive();
            is_there.then(|| Harnessed {
                charges,
                hands: [HOLDS, -HOLDS].map(|across| {
                    let bar = HINGE + swung(dock.harness) * (BAR + Vec3::Z * across);
                    place.transform_point(bar) - body.translation
                }),
            })
        });
        let held = held.filter(|_| !pumps);
        if held.as_ref() != was {
            match held {
                Some(held) => commands.entity(player).insert(held),
                None => commands.entity(player).remove::<Harnessed>(),
            };
        }
    }
}

/// How many of its lamps are lit at `now`, in seconds, from the lowest: they fill with the battery of who charges,
/// the next one blinking; ready, the first one blinks slowly.
fn lit(charging: Option<Power>, has_power: bool, now: f32) -> usize {
    let blinks = |hertz: f32| usize::from((now * hertz).fract() < 0.5);
    match charging {
        Some(Power(power)) => ((power * LAMPS as f32) as usize + blinks(2.5)).min(LAMPS),
        None if has_power => blinks(0.6),
        None => 0,
    }
}

/// Stands every part of every charger as it is, and lights its lamps.
fn pose(
    time: Res<Time>,
    chargers: Query<(&Dock, &Charger, &Children)>,
    players: Query<(&PlayerId, &Power)>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility, &Children), Without<Dock>>,
    mut shining: Query<(&Shining, &mut MeshMaterial3d<RetroMaterial>)>,
) {
    let now = time.elapsed_secs_wrapped();
    for (dock, charger, children) in &chargers {
        let charging = dock.charges.map(|(robot, _)| {
            (players.iter())
                .find(|(id, _)| id.0 == robot)
                .map_or(Power(0.0), |(_, power)| *power)
        });
        let lit = lit(charging, charger.left() > 0.0, now);
        for &child in children {
            let Ok((part, mut at, mut visibility, drawn)) = parts.get_mut(child) else {
                continue;
            };
            let next = match *part {
                Part::Harness => at.with_rotation(swung(dock.harness)),
                Part::Plate => at.with_rotation(Quat::from_rotation_z(FOLDED * dock.plate)),
                Part::Coils => {
                    for &part in drawn {
                        if let Ok((shining, mut material)) = shining.get_mut(part) {
                            let look = match charging.is_some() {
                                true => &shining.on,
                                false => &shining.off,
                            };
                            if material.0 != *look {
                                material.0 = look.clone();
                            }
                        }
                    }
                    at.with_translation(COILS[0].lerp(COILS[1], dock.coils))
                }
                Part::Lamp(index) => {
                    visibility.set_if_neq(match index < lit {
                        true => Visibility::Inherited,
                        false => Visibility::Hidden,
                    });
                    continue;
                }
                Part::Battery(_) => continue,
            };
            at.set_if_neq(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harness_sticks_then_is_thrown_up_before_who_wakes_is_free() {
        let over = f32::from(player::UNDOCK_TICKS) * TICK_DURATION.as_secs_f32();
        assert_eq!(pushed(0.0), 0.0);
        assert_eq!(pushed(HOLD_ON), 0.0);
        assert!((0.05..0.1).contains(&pushed(THROWS)));
        assert!((pushed(over) - 1.0).abs() < 1e-6);
        let steps: Vec<f32> = (0..100).map(|i| pushed(over * i as f32 / 99.0)).collect();
        assert!(steps.is_sorted());
    }

    #[test]
    fn its_lamps_fill_with_the_robot_and_go_out_with_its_power() {
        let most = |charging, has_power| {
            let at = |i: u32| lit(charging, has_power, i as f32 * 0.05);
            (0..100).map(at).max().unwrap()
        };
        assert_eq!(most(None, false), 0);
        assert_eq!(most(None, true), 1);
        assert_eq!(most(Some(Power(0.0)), true), 1);
        assert_eq!(most(Some(Power(0.5)), true), 3);
        assert_eq!(most(Some(Power(1.0)), true), LAMPS);
    }
}
