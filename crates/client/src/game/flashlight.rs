//! The flashlight of whoever has one: held out ahead while it is in hand, on the shoulder when something else is, it
//! lights where they look. Its light is a lamp that something carries (see [`super::carried_lamps`]), on an entity of
//! its own beside each player.

use super::PresentationSystems;
use super::camera::PlayerCamera;
use super::carried_lamps::{self, Carries};
use super::models::{ModelStyle, Models, Shining};
use super::players::{GestureBones, Hand, PlayerVisuals};
use super::render::{Lamp, RetroMaterial};
use super::switches::play;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use lightyear::prelude::Controlled;
use sukid_shared::aim::Gaze;
use sukid_shared::city::LampKind;
use sukid_shared::inventory::{Carried, Inventory, SelectedSlot};
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Stance;
use sukid_shared::uses::SwitchedOff;

/// What it is, for the props it is one of.
const PROP: PropKind = PropKind::Item(ItemKind::Flashlight);
/// Its bulb behind its lens, from its middle, and its light: a filament's, a little yellow.
const LENS: Vec3 = Vec3::new(0.0, 0.0, -0.14);
const INTENSITY: f32 = 620_000.0;
const FILAMENT: Vec3 = Vec3::new(1.2, 1.06, 0.8);
/// Where its light comes from, from the eyes, as they look: in the hand held out, and on the shoulder.
const IN_HAND: Vec3 = Vec3::new(0.2, -0.2, -0.5);
const ON_SHOULDER: Vec3 = Vec3::new(0.14, -0.2, -0.2);
/// Where it is strapped there, from the bone of the chest, whose space is in centimetres.
const STRAPPED: Vec3 = Vec3::new(-13.5, 20.5, 5.0);
const BONES: f32 = 100.0;

/// The light of a player's flashlight.
#[derive(Component, Clone, Copy)]
struct Torch(Entity);

/// On a player: its flashlight on its shoulder.
#[derive(Component)]
struct Worn(Entity);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (light, wear, light_lenses).run_if(in_state(AppState::InGame)),
    )
    .add_systems(
        PostUpdate,
        point
            .after(PresentationSystems::SyncTransforms)
            .before(carried_lamps::carry_lamps),
    );
}

/// The lamp of one, in its frame.
pub(super) fn lamp() -> Lamp {
    Lamp {
        // Seen by what it lights: from behind, it has no glow.
        glow: None,
        aim: Vec3::NEG_Z,
        color: FILAMENT,
        underground: true,
        carried: true,
        beam: Some(ItemKind::Flashlight.definition().usage.range),
        ..Lamp::new(
            &Transform::from_translation(LENS),
            INTENSITY,
            ItemKind::Flashlight.definition().usage.range,
            LampKind::Bulb,
        )
    }
}

fn has_one(inventory: &Inventory) -> bool {
    let is_one = |carried: Carried| carried.item == ItemKind::Flashlight;
    inventory.items().any(is_one)
}

/// Gives each player who has a flashlight its light, on and off with it, with a click.
fn light(
    players: Query<(Entity, &Inventory, &Life, &Transform, Has<Controlled>), With<PlayerVisuals>>,
    torches: Query<(Entity, &Torch, Has<SwitchedOff>)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    for (torch, &Torch(of), is_off) in &torches {
        let Ok((_, inventory, life, at, is_ours)) = players.get(of) else {
            commands.entity(torch).despawn();
            continue;
        };
        if !has_one(inventory) {
            commands.entity(torch).despawn();
            continue;
        }
        let is_lit = inventory.is_lit() && life.is_alive();
        if is_lit != is_off {
            continue;
        }
        match is_lit {
            true => commands.entity(torch).remove::<SwitchedOff>(),
            false => commands.entity(torch).insert(SwitchedOff),
        };
        if is_ours {
            commands.trigger(PlaySound::new(SoundEffect::TorchClick));
        } else {
            let chest = at.translation + Vec3::Y * 1.3;
            play(
                &mut commands,
                &listener,
                SoundEffect::TorchClick,
                chest,
                1.0,
            );
        }
    }
    for (player, inventory, ..) in &players {
        if !has_one(inventory) || torches.iter().any(|(_, torch, _)| torch.0 == player) {
            continue;
        }
        let mut torch = commands.spawn((
            Name::new("Light of a flashlight"),
            Torch(player),
            Carries(vec![lamp()]),
            Transform::default(),
            DespawnOnExit(AppState::InGame),
        ));
        if !inventory.is_lit() {
            torch.insert(SwitchedOff);
        }
    }
}

/// Points each where its player looks: ours follows the view itself, not what the server heard of it.
fn point(
    camera: Option<Single<&PlayerCamera>>,
    players: Query<(
        &Transform,
        &Stance,
        &Inventory,
        &SelectedSlot,
        Option<&Gaze>,
        Has<Controlled>,
    )>,
    mut torches: Query<(&Torch, &mut Transform), Without<Stance>>,
) {
    for (&Torch(of), mut torch) in &mut torches {
        let Ok((feet, stance, inventory, selected, gaze, is_ours)) = players.get(of) else {
            continue;
        };
        let view = match &camera {
            Some(camera) if is_ours => camera.rotation(),
            _ => feet.rotation * Quat::from_rotation_x(gaze.map_or(0.0, |gaze| gaze.pitch())),
        };
        let is_held = inventory.get(selected.0) == Some(ItemKind::Flashlight);
        // The shoulders turn with the body, not with the head.
        let from = match is_held {
            true => view * IN_HAND,
            false => feet.rotation * ON_SHOULDER,
        };
        // Its lamp is before its middle.
        let at = player::eye_position(feet.translation, *stance) + from - view * LENS;
        torch.set_if_neq(Transform::from_translation(at).with_rotation(view));
    }
}

/// Straps a flashlight on the shoulder of who has one and something else in hand.
fn wear(
    players: Query<
        (
            Entity,
            &Inventory,
            &SelectedSlot,
            &GestureBones,
            Option<&Worn>,
        ),
        With<PlayerVisuals>,
    >,
    models: Res<Models>,
    mut commands: Commands,
) {
    for (player, inventory, selected, bones, worn) in &players {
        let is_held = inventory.get(selected.0) == Some(ItemKind::Flashlight);
        match (has_one(inventory) && !is_held, worn) {
            (true, None) => {
                let Some(&chest) = bones.neck.parents.last() else {
                    continue;
                };
                let strapped = Transform::from_translation(STRAPPED)
                    .with_rotation(Quat::from_rotation_y(core::f32::consts::PI))
                    .with_scale(Vec3::splat(BONES));
                let model = commands
                    .spawn((ChildOf(chest), strapped, Visibility::default()))
                    .id();
                models.attach(&mut commands, model, PROP, &ModelStyle::default());
                commands.entity(player).insert(Worn(model));
            }
            (false, Some(&Worn(model))) => {
                commands.entity(model).try_despawn();
                commands.entity(player).remove::<Worn>();
            }
            _ => {}
        }
    }
}

/// The lens of each, in a hand or on a shoulder, shines while it is on.
fn light_lenses(
    players: Query<(&Inventory, &Hand, Option<&Worn>)>,
    children: Query<&Children>,
    mut lenses: Query<(&Shining, &mut MeshMaterial3d<RetroMaterial>)>,
) {
    for (inventory, hand, worn) in &players {
        let places = [Some(hand.0), worn.map(|worn| worn.0)];
        for part in places
            .into_iter()
            .flatten()
            .flat_map(|at| children.iter_descendants(at))
        {
            let Ok((shining, mut material)) = lenses.get_mut(part) else {
                continue;
            };
            let look = match inventory.is_lit() {
                true => &shining.on,
                false => &shining.off,
            };
            if material.0 != *look {
                material.0 = look.clone();
            }
        }
    }
}
