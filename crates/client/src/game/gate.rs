//! The sealed gate (see [`sukid_shared::gate`]): the light its fuses give, which goes from lamp to lamp away from
//! each and comes back to it as it is pulled, and the gate that rises, its winch turning, its siren and its beacons,
//! the light behind it coming in under its foot. The shader draws the light (`retro.wesl`), told by [`GateLight`].

use super::PresentationSystems;
use super::camera::CameraShake;
use super::carried_lamps::Carries;
use super::effects::{Effects, Glare};
use super::handcar::{Piece, piece};
use super::render::{Lamp, RetroWorld};
use super::switches::play;
use super::trains::{TrainModels, draw_parts, effects_gain};
use crate::AppState;
use crate::audio::{HOIST, POWER_HUM, SIREN, SoundEffect, WorldLoop};
use crate::settings::Settings;
use bevy::prelude::*;
use core::f32::consts::{PI, TAU};
use sukid_shared::arena::Arena;
use sukid_shared::city::LampKind;
use sukid_shared::city::tunnel::heading;
use sukid_shared::gate::{Circuit, JAWS, Site};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::uses::SwitchedOff;

/// What the fuses light, for everything lit.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct GateLight {
    site: Option<Site>,
    /// How far from its fuse the lamps of each circuit are lit, in meters.
    reached: [f32; Circuit::ALL.len()],
    /// How high the foot of the gate is, and how open it is, from 0 to 1.
    foot: f32,
    open: f32,
}

/// Until its boards say otherwise, all is lit and the gate up: an editor shows it so.
impl Default for GateLight {
    fn default() -> Self {
        Self {
            site: None,
            reached: [ALL; Circuit::ALL.len()],
            foot: ALL,
            open: 1.0,
        }
    }
}

/// Further than any circuit goes, in meters.
const ALL: f32 = 900.0;
/// How fast the lamps of a circuit come on, away from its fuse, and go out, back to it, in meters per second.
const LIGHTS: f32 = 16.0;
const DIES: f32 = 34.0;
/// How often a relay is heard at most, in seconds.
const RELAYS: f32 = 0.13;

impl GateLight {
    /// How lit what `circuit` feeds is `away` meters from its fuse, from 0 to 1 (`retro.wesl`'s `fed`).
    pub(super) fn at(&self, circuit: Circuit, away: f32) -> f32 {
        ((self.reached[circuit as usize] - away) / 2.0).clamp(0.0, 1.0)
    }

    /// The same of what is at `p`: 1 where the world has its own power.
    pub fn at_place(&self, p: Vec3) -> f32 {
        let site = self.site.as_ref();
        let fed = site.and_then(|site| Some((site, site.circuit_at(p)?)));
        fed.map_or(1.0, |(site, circuit)| {
            self.at(circuit, site.source(circuit).distance(p))
        })
    }

    /// The last members of retro.wesl's `World`.
    pub(super) fn data(&self) -> [Vec4; 3] {
        let [hut, camp, station, line, beyond] = self.reached;
        let gate = self.site.map_or(Vec4::ZERO, |site| {
            let (leaf, on) = (site.leaf(0, 0.0), heading(site.threshold().1));
            Vec4::new(leaf.x, leaf.z, on.x, on.z)
        });
        [
            Vec4::new(hut, camp, station, line),
            Vec4::new(beyond, self.foot, self.open, 0.0),
            gate,
        ]
    }
}

/// Where the shaft of its winch is, from the middle of the threshold: before its leaves, along `z`; how thick its drums
/// are (these are `gate.py`'s, in `tools/blender/fixtures/models/`).
const WINCH: Vec3 = Vec3::new(-0.8, 6.66, 0.0);
const DRUM: f32 = 0.16;
/// Where its cables pull the lower leaf: across, and over its middle.
const CABLES: [f32; 2] = [-1.9, 1.9];
const LUG: f32 = 0.9;
/// Where its two beacons are, and how many times a second each turns: what they sweep flashes no more often than
/// twice as much.
const BEACONS: [Vec3; 2] = [Vec3::new(-0.86, 4.85, -2.8), Vec3::new(-0.86, 4.85, 2.8)];
const TURNS: f32 = 0.7;
/// Its siren, and how far it is heard, in meters; how long it takes to run up and down, in seconds.
const HORN: Vec3 = Vec3::new(-1.0, 5.62, 2.8);
const HEARD: f32 = 90.0;
const RUNS_UP: f32 = 1.6;
const RUNS_DOWN: f32 = 3.2;
/// A fuse's knives closing or leaving their jaws.
const ARC: Glare = Glare {
    brightness: 1.1,
    range: 6.0,
    burns: 0.03,
    dies: 0.16,
    white: true,
};
/// How far the hum of a fuse is heard, in meters.
const HUMS: f32 = 9.0;

/// What is drawn of the gate but its leaves, which are props.
#[derive(Component)]
struct Works {
    /// How open the gate was shown.
    open: f32,
    /// How fast its siren turns, from 0 to 1.
    siren: f32,
    /// Since when nothing of it moves, in seconds.
    still: f32,
}

#[derive(Component)]
struct Winch;

/// A cable, from the leaf up to its drum.
#[derive(Component)]
struct Cable(f32);

/// A beacon, by which half of a turn it is ahead.
#[derive(Component)]
struct Beacon(f32);

#[derive(Component, Clone, Copy, PartialEq)]
enum Sound {
    Siren,
    Winch,
}

/// On a board: whether it had its fuse when it was last seen.
#[derive(Component)]
struct Fed(bool);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            feed,
            (heed_boards, hum),
            (build, (rise, sound).chain()).run_if(resource_exists::<Arena>),
        )
            .run_if(in_state(AppState::InGame)),
    )
    .add_systems(
        PostUpdate,
        pull.in_set(PresentationSystems::SyncTransforms)
            .run_if(in_state(AppState::InGame)),
    )
    .add_systems(OnExit(AppState::InGame), |mut light: ResMut<GateLight>| {
        *light = GateLight::default();
    });
}

/// The lamps a fuse feeds come on one after the other away from it. Pulled, they go out from the furthest to those
/// over who pulled it. Who comes later finds them as they are.
fn feed(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    props: Query<(&PropKind, &Position, Has<SwitchedOff>)>,
    world: Res<RetroWorld>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut last: Local<f32>,
    mut light: ResMut<GateLight>,
    mut commands: Commands,
) {
    let Some(site) = arena.as_deref().and_then(Arena::gate) else {
        light.set_if_neq(GateLight::default());
        return;
    };
    let leaf = props.iter().find_map(|(kind, at, _)| {
        (*kind == PropKind::GateLeaf && site.is_lower_leaf(at.0)).then_some(at.0)
    });
    let Some(leaf) = leaf else {
        return;
    };
    // What is lost in telling where a leaf at rest is isn't the gate rising.
    let open = (site.openness(leaf) * 2000.0).round() / 2000.0;
    let sources = site.sources();
    let mut next = GateLight {
        site: Some(site),
        foot: leaf.y - PropKind::GateLeaf.definition().shape.size().y / 2.0,
        open,
        ..*light
    };
    let is_new = light.site != next.site;
    let dt = time.delta_secs();
    *last += dt;
    for circuit in Circuit::ALL {
        let board = sources.iter().find(|(of, _)| *of == circuit);
        let fed = match board {
            None => open > 0.0,
            Some((_, board)) => {
                let is_it = |kind: PropKind, at: Vec3| {
                    kind == PropKind::FuseBoard && at.distance(board.pose.position) < 0.2
                };
                let found = props.iter().find(|(kind, at, _)| is_it(**kind, at.0));
                found.is_some_and(|(.., is_off)| !is_off)
            }
        };
        let reached = &mut next.reached[circuit as usize];
        let before = *reached;
        *reached = match fed {
            _ if is_new => ALL * f32::from(u8::from(fed)),
            true if circuit == Circuit::Beyond => ALL,
            true => (before + LIGHTS * dt).min(ALL),
            false if before == 0.0 => 0.0,
            // From the last of its lamps.
            false => {
                let away = |lamp: &Lamp| lamp.circuit.filter(|(of, _)| *of == circuit);
                let all = (world.lamps().iter().filter_map(away)).map(|(_, away)| away);
                (before.min(all.fold(0.0, f32::max) + 2.0) - DIES * dt).max(0.0)
            }
        };
        if is_new || *last < RELAYS || *reached == before {
            continue;
        }
        let passed = before.min(*reached)..before.max(*reached);
        let passes = |lamp: &&Lamp| {
            (lamp.circuit).is_some_and(|(of, away)| of == circuit && passed.contains(&away))
        };
        if let Some(lamp) = world.lamps().iter().find(passes) {
            *last = 0.0;
            let speed = if fed { 1.0 } else { 0.72 };
            play(
                &mut commands,
                &listener,
                SoundEffect::Relay,
                lamp.position,
                speed,
            );
        }
    }
    light.set_if_neq(next);
}

/// A fuse pushed home, or pulled out: its arc, and the hum of what goes through it.
fn heed_boards(
    assets: Res<AssetServer>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut boards: Query<(
        Entity,
        &PropKind,
        &GlobalTransform,
        Has<SwitchedOff>,
        Option<&mut Fed>,
    )>,
    mut effects: Effects,
    mut commands: Commands,
) {
    for (board, kind, place, is_off, fed) in &mut boards {
        if *kind != PropKind::FuseBoard {
            continue;
        }
        let Some(mut fed) = fed else {
            commands.entity(board).insert(Fed(!is_off)).with_child((
                Name::new("Hum of a fuse"),
                Transform::from_translation(JAWS),
                WorldLoop::new(assets.load(POWER_HUM)),
            ));
            continue;
        };
        if fed.0 != is_off {
            continue;
        }
        fed.0 = !is_off;
        let jaws = place.transform_point(JAWS + Vec3::new(0.0, 0.3, -0.05));
        effects.light(jaws, ARC, None);
        effects.sparks(jaws, if is_off { 10 } else { 26 });
        let (sound, speed) = match is_off {
            true => (SoundEffect::FuseOut, 1.0),
            false => (SoundEffect::FuseIn, 1.0),
        };
        play(&mut commands, &listener, sound, jaws, speed);
    }
}

fn hum(
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    boards: Query<(&Fed, &GlobalTransform, &Children)>,
    mut loops: Query<&mut WorldLoop>,
) {
    let Some(ears) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    for (fed, place, children) in &boards {
        let away = place.translation().distance(ears.translation());
        let near = (1.0 - away / HUMS).max(0.0) * f32::from(u8::from(fed.0));
        for &child in children {
            if let Ok(mut hum) = loops.get_mut(child) {
                hum.set(gain * near * near, 0.8);
            }
        }
    }
}

/// Builds what is only seen of the gate, where the map has one.
fn build(
    arena: Res<Arena>,
    models: Res<TrainModels>,
    assets: Res<AssetServer>,
    built: Query<Entity, With<Works>>,
    mut done: Local<bool>,
    mut commands: Commands,
) {
    if arena.is_changed() {
        *done = false;
    }
    if *done || !models.are_ready() {
        return;
    }
    *done = true;
    for works in &built {
        commands.entity(works).despawn();
    }
    let Some(site) = arena.gate() else {
        return;
    };
    let (at, yaw) = site.threshold();
    let works = Works {
        open: -1.0,
        siren: 0.0,
        still: f32::MAX,
    };
    let place = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
    commands
        .spawn((
            Name::new("Works of the sealed gate"),
            DespawnOnExit(AppState::InGame),
            (works, place, Visibility::default()),
        ))
        .with_children(|on| {
            piece(on, &models, Piece::GateFrame, Transform::IDENTITY);
            on.spawn((
                Winch,
                Transform::from_translation(WINCH),
                Visibility::default(),
            ))
            .with_children(|on| draw_parts(on, models.piece(Piece::Winch)));
            for z in CABLES {
                on.spawn((Cable(z), Transform::default(), Visibility::default()))
                    .with_children(|on| draw_parts(on, models.piece(Piece::Cable)));
            }
            for (sound, at, file) in [(Sound::Siren, HORN, SIREN), (Sound::Winch, WINCH, HOIST)] {
                let at = Transform::from_translation(at);
                on.spawn((sound, at, WorldLoop::new(assets.load(file))));
            }
        });
    // On their own: what carries lamps is placed in the world.
    for (i, beacon) in BEACONS.into_iter().enumerate() {
        let lamp = Lamp {
            aim: Vec3::X,
            underground: true,
            carried: true,
            ..Lamp::new(&Transform::IDENTITY, 420_000.0, 15.0, LampKind::Signal)
        };
        commands
            .spawn((
                Name::new("Beacon of the sealed gate"),
                DespawnOnExit(AppState::InGame),
                (Beacon(i as f32 * PI), Carries(vec![lamp]), SwitchedOff),
                (place.mul_transform(Transform::from_translation(beacon))),
                Visibility::default(),
            ))
            .with_children(|on| draw_parts(on, models.piece(Piece::Beacon)));
    }
}

/// The gate going up is felt, and its beacons turn.
fn rise(
    time: Res<Time>,
    light: Res<GateLight>,
    mut works: Single<(&mut Works, &GlobalTransform)>,
    mut beacons: Query<(Entity, &Beacon, &mut Transform, Has<SwitchedOff>)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut shake: ResMut<CameraShake>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let (works, place) = &mut *works;
    let before = works.open;
    works.open = light.open;
    let dt = time.delta_secs();
    let moved = before >= 0.0 && light.open > before;
    works.still = if moved { 0.0 } else { works.still + dt };
    // The server tells its place less often than it is drawn.
    let is_rising = works.still < 0.4 && light.open < 1.0;
    let ear = listener.as_ref().map(|ear| ear.translation());
    let near = |at: Vec3| ear.map_or(0.0, |ear| (1.0 - ear.distance(at) / 22.0).max(0.0));
    let sill = place.translation();
    let starts = moved && before == 0.0;
    let ends = moved && light.open == 1.0;
    if starts || ends {
        let (sound, speed, at) = match ends {
            true => (SoundEffect::GateSlam, 1.0, sill + Vec3::Y * 4.5),
            false => (SoundEffect::GateSlam, 0.8, sill + Vec3::Y * 0.5),
        };
        play(&mut commands, &listener, sound, at, speed);
        shake.add(0.7 * near(sill));
    }
    if moved {
        shake.add(0.05 * near(sill));
        // Years of dirt come off its foot, most of all as it leaves the ground.
        let puffs = if starts {
            26
        } else {
            usize::from(light.open < 0.5)
        };
        for i in 0..puffs {
            let z = -2.2 + 4.4 * ((i as f32 * 0.618 + time.elapsed_secs() * 7.3) % 1.0);
            let foot = Vec3::new(-0.5, light.foot - sill.y + 0.05, z);
            let out = place.rotation() * Vec3::new(0.6, 0.5, 0.0);
            effects.dust(place.transform_point(foot), out);
        }
    }
    for (beacon, ahead, mut turned, is_off) in &mut beacons {
        if is_off == is_rising {
            match is_rising {
                true => commands.entity(beacon).remove::<SwitchedOff>(),
                false => commands.entity(beacon).insert(SwitchedOff),
            };
        }
        if is_rising {
            let turn = TAU * TURNS * time.elapsed_secs_wrapped() + ahead.0;
            turned.rotation = place.rotation() * Quat::from_rotation_y(turn);
        }
    }
}

/// Its siren runs up as it starts and down once it is open, its winch grinds meanwhile.
fn sound(
    time: Res<Time>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut works: Single<&mut Works>,
    mut loops: Query<(&Sound, &GlobalTransform, &mut WorldLoop)>,
) {
    let is_rising = works.still < 0.4 && works.open < 1.0;
    let dt = time.delta_secs();
    works.siren = match is_rising {
        true => (works.siren + dt / RUNS_UP).min(1.0),
        false => (works.siren - dt / RUNS_DOWN).max(0.0),
    };
    let Some(ears) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    for (sound, at, mut world_loop) in &mut loops {
        let away = at.translation().distance(ears.translation());
        let near = (1.0 - away / HEARD).max(0.0);
        match sound {
            // As a motor does, its note goes with how fast it turns.
            Sound::Siren => {
                let loud = works.siren * near * near;
                world_loop.set(gain * loud, 0.45 + 0.55 * works.siren);
            }
            Sound::Winch => {
                let loud = f32::from(u8::from(is_rising)) * near * near;
                world_loop.set(gain * loud, 0.8);
            }
        }
    }
}

/// The winch turns as its cables pull the leaf up.
fn pull(
    works: Query<(&Works, &Transform), (Without<Winch>, Without<Cable>)>,
    leaves: Query<(&PropKind, &Transform), (Without<Winch>, Without<Cable>, Without<Works>)>,
    light: Res<GateLight>,
    mut winches: Query<&mut Transform, With<Winch>>,
    mut cables: Query<(&Cable, &mut Transform), Without<Winch>>,
) {
    let (Ok((_, place)), Some(site)) = (works.single(), light.site) else {
        return;
    };
    let leaf = leaves
        .iter()
        .find(|(kind, at)| **kind == PropKind::GateLeaf && site.is_lower_leaf(at.translation));
    let Some((_, leaf)) = leaf else {
        return;
    };
    let lug = leaf.translation.y + LUG - place.translation.y;
    for (&Cable(z), mut cable) in &mut cables {
        let next = Transform::from_xyz(WINCH.x + DRUM, lug, z).with_scale(Vec3::new(
            1.0,
            (WINCH.y - lug).max(0.01),
            1.0,
        ));
        cable.set_if_neq(next);
    }
    for mut winch in &mut winches {
        let next = winch.with_rotation(Quat::from_rotation_z(lug / DRUM));
        winch.set_if_neq(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::render::city_lamps;
    use sukid_shared::city::tunnel::network::{NetworkParams, generate};

    #[test]
    fn every_lamp_of_the_dead_stretch_has_its_fuse_and_none_elsewhere() {
        let map = generate(1, &NetworkParams::JOURNEY).map();
        let site = Site::of(&map).unwrap();
        let mut found = [0; Circuit::ALL.len()];
        for lamp in city_lamps(&map) {
            assert_eq!(
                lamp.circuit.map(|(of, _)| of),
                site.circuit(lamp.position, lamp.kind)
            );
            if let Some((circuit, away)) = lamp.circuit {
                found[circuit as usize] += 1;
                assert!(away < ALL, "{away}");
            }
        }
        assert!(found.iter().all(|lamps| *lamps > 0), "{found:?}");
    }

    #[test]
    fn lamps_are_as_lit_as_the_power_that_reached_them() {
        let light = GateLight {
            reached: [0.0, 10.0, ALL, 0.0, ALL],
            ..default()
        };
        assert_eq!(light.at(Circuit::Hut, 0.5), 0.0);
        assert_eq!(light.at(Circuit::Camp, 5.0), 1.0);
        assert_eq!(light.at(Circuit::Camp, 9.0), 0.5);
        assert_eq!(light.at(Circuit::Camp, 12.0), 0.0);
        assert_eq!(light.at_place(Vec3::ZERO), 1.0);
    }
}
