//! Shows what players have in their hands, and what they do with it.

use super::camera::OrbitCamera;
use super::models::{ModelStyle, Models};
use super::players::{Hand, LocalPlayer, PlayerVisuals};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::PI;
use lightyear::prelude::Tick;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{ItemKind, LastUse, UseStyle};
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Position, Stance};

/// How long the uses of items are shown, in seconds.
const SWING_DURATION: f32 = 0.32;
const RECOIL_DURATION: f32 = 0.16;
const TRACER_DURATION: f32 = 0.09;
/// How far swings go down, in radians.
const SWING_ANGLE: f32 = 1.9;
/// How much shots push the item back (in meters) and up (in radians).
const RECOIL_DISTANCE: f32 = 0.12;
const RECOIL_ANGLE: f32 = 0.35;
const TRACER_COLOR: LinearRgba = LinearRgba::new(0.4, 1.0, 1.0, 1.0);
/// Items are held a little up and away from the hand of the (arms down) animations, so that the
/// body doesn't hide them from the camera behind it.
const HOLD_OFFSET: Vec3 = Vec3::new(0.14, 0.18, -0.22);
/// Where shots leave the hand, in front of it.
const MUZZLE: Vec3 = Vec3::new(0.0, 0.08, -0.45);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (show_held_items, show_uses, pose_hands)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        Update,
        (play_inventory_sounds, draw_tracers).run_if(in_state(AppState::InGame)),
    );
}

/// The item shown in a hand.
#[derive(Component, Default, PartialEq)]
struct ShownItem(Option<ItemKind>);

/// The last use of an item that was shown, and how long ago.
#[derive(Component)]
struct ShownUse {
    tick: Option<Tick>,
    animation: Option<UseAnimation>,
}

struct UseAnimation {
    style: UseStyle,
    /// Up or down, in radians.
    pitch: f32,
    elapsed: f32,
}

/// The trail of a shot.
#[derive(Component)]
struct Tracer {
    from: Vec3,
    to: Vec3,
    age: f32,
}

/// How an item is held: where its center is, relative to the hand.
fn grip(item: ItemKind) -> Transform {
    match item {
        // Upright, leaning forward, held by the handle.
        ItemKind::Bat => {
            Transform::from_rotation(Quat::from_rotation_x(-0.45))
                * Transform::from_xyz(0.0, 0.33, 0.0)
        }
        ItemKind::Hammer => {
            Transform::from_rotation(Quat::from_rotation_x(-0.35))
                * Transform::from_xyz(0.0, 0.3, 0.0)
        }
        ItemKind::Blaster => Transform::from_xyz(0.0, 0.05, -0.15),
    }
}

/// Puts the model of the held item in the hand of each player.
fn show_held_items(
    players: Query<
        (
            Entity,
            &Inventory,
            &SelectedSlot,
            &Hand,
            Option<&ShownUse>,
            &LastUse,
        ),
        With<PlayerVisuals>,
    >,
    mut hands: Query<&mut ShownItem>,
    models: Res<Models>,
    mut commands: Commands,
) {
    for (entity, inventory, selected, hand, shown_use, last_use) in &players {
        if shown_use.is_none() {
            // What happened before we could see the player isn't shown.
            commands.entity(entity).insert(ShownUse {
                tick: last_use.map(|last| last.tick),
                animation: None,
            });
            commands.entity(hand.entity).insert(ShownItem::default());
        }
        let Ok(mut shown) = hands.get_mut(hand.entity) else {
            continue; // Just inserted.
        };
        let held = inventory.get(selected.0);
        if !shown.set_if_neq(ShownItem(held)) {
            continue;
        }
        commands.entity(hand.entity).despawn_children();
        if let Some(item) = held {
            let model = commands
                .spawn((ChildOf(hand.entity), grip(item), Visibility::default()))
                .id();
            let style = ModelStyle::default();
            models.attach(&mut commands, model, PropKind::Item(item), &style);
        }
    }
}

/// Starts showing the uses that players just made. Ours are predicted: they show right away.
fn show_uses(
    mut players: Query<(
        &LastUse,
        &mut ShownUse,
        &Position,
        &Stance,
        &Hand,
        Has<lightyear::prelude::Controlled>,
    )>,
    hands: Query<&GlobalTransform>,
    camera: Single<&Transform, With<OrbitCamera>>,
    props: PropCaster,
    mut commands: Commands,
) {
    for (last_use, mut shown, feet, stance, hand, is_local) in &mut players {
        let Some(item_use) = last_use.0 else {
            continue;
        };
        // A rollback may replay a use that was already shown.
        if shown.tick.is_some_and(|tick| tick >= item_use.tick) {
            continue;
        }
        shown.tick = Some(item_use.tick);
        let usage = item_use.item.definition().usage;
        let direction = item_use.aim.direction();
        shown.animation = Some(UseAnimation {
            style: usage.style,
            pitch: ops::asin(direction.y.clamp(-1.0, 1.0)),
            elapsed: 0.0,
        });

        let eye = player::eye_position(feet.0, *stance);
        let effect = match usage.style {
            UseStyle::Swing => SoundEffect::Swing,
            UseStyle::Shot => {
                let from = hands
                    .get(hand.entity)
                    .map_or(eye, |hand| hand.transform_point(MUZZLE));
                commands.spawn((
                    DespawnOnExit(AppState::InGame),
                    Tracer {
                        from,
                        to: eye + direction * props.line_length(eye, direction, usage.range),
                        age: 0.0,
                    },
                ));
                SoundEffect::Shot
            }
        };
        let volume = if is_local {
            1.0
        } else {
            distance_volume(camera.translation, feet.0)
        };
        if volume > 0.0 {
            let sound = PlaySound::new(effect).with_volume(volume);
            // Ours is heard from where we are; others' come from where they are.
            commands.trigger(if is_local { sound } else { sound.at(feet.0) });
        }
    }
}

/// Moves the hands of players: with their skeleton, and as they use items.
fn pose_hands(
    time: Res<Time>,
    mut players: Query<(&mut ShownUse, &Hand)>,
    mut hands: Query<&mut Transform>,
) {
    for (mut shown, hand) in &mut players {
        let (mut rotation, mut offset) = (Quat::IDENTITY, 0.0);
        if let Some(animation) = &mut shown.animation {
            animation.elapsed += time.delta_secs();
            match animation.pose() {
                Some(pose) => (rotation, offset) = pose,
                None => shown.animation = None,
            }
        }
        if let Ok(mut transform) = hands.get_mut(hand.entity) {
            transform.rotation = rotation;
            transform.translation = hand.position + HOLD_OFFSET + Vec3::Z * offset;
        }
    }
}

impl UseAnimation {
    /// The rotation of the hand, and how far back it is; `None` once the animation is over.
    fn pose(&self) -> Option<(Quat, f32)> {
        let duration = match self.style {
            UseStyle::Swing => SWING_DURATION,
            UseStyle::Shot => RECOIL_DURATION,
        };
        let progress = self.elapsed / duration;
        if progress >= 1.0 {
            return None;
        }
        Some(match self.style {
            UseStyle::Swing => {
                // Fast down, slower back up.
                let swing = ops::sin(ops::sqrt(progress) * PI);
                let angle = -swing * SWING_ANGLE + self.pitch * swing;
                (Quat::from_rotation_x(angle), -0.2 * swing)
            }
            UseStyle::Shot => {
                let recoil = 1.0 - progress;
                let angle = self.pitch + recoil * RECOIL_ANGLE;
                (Quat::from_rotation_x(angle), recoil * RECOIL_DISTANCE)
            }
        })
    }
}

fn draw_tracers(
    time: Res<Time>,
    mut tracers: Query<(Entity, &mut Tracer)>,
    mut gizmos: Gizmos,
    mut commands: Commands,
) {
    for (entity, mut tracer) in &mut tracers {
        let fade = 1.0 - tracer.age / TRACER_DURATION;
        if fade <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        gizmos.line(tracer.from, tracer.to, TRACER_COLOR.with_alpha(fade));
        tracer.age += time.delta_secs();
    }
}

/// Sounds of the local player's inventory changing, as the server confirms it.
fn play_inventory_sounds(
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    mut last: Local<Option<(usize, SelectedSlot)>>,
    mut commands: Commands,
) {
    let current = player
        .single()
        .ok()
        .map(|(inventory, selected)| (inventory.items().count(), *selected));
    if let (Some((count, selected)), Some((last_count, last_selected))) = (current, *last) {
        let effect = if count > last_count {
            Some(SoundEffect::PickUp)
        } else if count < last_count {
            Some(SoundEffect::Throw)
        } else if selected != last_selected {
            Some(SoundEffect::Select)
        } else {
            None
        };
        if let Some(effect) = effect {
            commands.trigger(PlaySound::new(effect));
        }
    }
    *last = current;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(style: UseStyle, elapsed: f32) -> UseAnimation {
        UseAnimation {
            style,
            pitch: 0.0,
            elapsed,
        }
    }

    #[test]
    fn animations_end() {
        for (style, duration) in [
            (UseStyle::Swing, SWING_DURATION),
            (UseStyle::Shot, RECOIL_DURATION),
        ] {
            assert!(animation(style, duration * 0.99).pose().is_some());
            assert!(animation(style, duration).pose().is_none());
        }
    }

    #[test]
    fn swings_go_down_and_shots_kick_up() {
        let forward = |style| {
            let (rotation, _) = animation(style, 0.06).pose().unwrap();
            rotation * Vec3::NEG_Z
        };
        assert!(forward(UseStyle::Swing).y < -0.5);
        assert!(forward(UseStyle::Shot).y > 0.1);
    }
}
