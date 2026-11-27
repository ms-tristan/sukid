//! Shows what players have in their hands, and what they do with it.
//!
//! The held item is in the character's right hand: it follows the hand's bone as the clips move
//! it. While a player aims or uses something, its arm leaves the clip: it points the item where
//! the player aims (a gun), raises it (a club, ready to strike), swings it, or reaches out for
//! what it grabs. The arm is posed after the clips, before the transforms are propagated, so
//! the item and the hand never lag behind each other.

use super::aiming::{Bodies, first_body};
use super::camera::OrbitCamera;
use super::models::{ModelStyle, Models};
use super::players::{ArmBones, Hand, LocalPlayer, PlayerVisuals};
use super::rumble::Rumble;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::app::AnimationSystems;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use core::f32::consts::FRAC_PI_2;
use lightyear::prelude::Tick;
use sukid_shared::aim::Aiming;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{ItemKind, LastUse, UseStyle};
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Heading, Position, Stance};

/// How long the uses of items are shown, in seconds.
const SWING_DURATION: f32 = 0.32;
const RECOIL_DURATION: f32 = 0.16;
const TRACER_DURATION: f32 = 0.09;
/// How high a club is raised before a swing, and where the swing ends, in radians above the aim.
const SWING_RAISED: f32 = 2.2;
const SWING_STRUCK: f32 = -0.6;
/// How high a club is held, ready, while aiming with it, in radians above the horizon.
const READY: f32 = 0.9;
/// How much shots kick the gun up, in radians.
const RECOIL_ANGLE: f32 = 0.35;
/// How fast the arm reaches its pose and goes back to the clip's, per second.
const ARM_SPEED: f32 = 18.0;
const TRACER_COLOR: LinearRgba = LinearRgba::new(0.4, 1.0, 1.0, 1.0);
/// Where shots leave the hand, in front of it.
const MUZZLE: Vec3 = Vec3::new(0.0, 0.12, -0.44);
/// Where a handle is in the hand, from the wrist, in meters, in the space of the hand's bone: its
/// `Y` axis runs along the fingers, `X` towards the thumb, and `Z` out of the palm.
const PALM: Vec3 = Vec3::new(0.0, 0.08, 0.03);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (show_held_items, show_uses)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        pose_arms
            .in_set(ArmPoseSystems)
            .after(AnimationSystems)
            .before(TransformSystems::Propagate)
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

/// The last use of an item that was shown, and how the arm is posed.
#[derive(Component)]
struct ShownUse {
    tick: Option<Tick>,
    animation: Option<UseAnimation>,
    /// How much the arm follows its pose rather than the clip, from 0 to 1.
    weight: f32,
    /// Where the arm last pointed, in the space of the player: it goes back to the clip from there.
    direction: Vec3,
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

/// How an item sits in a closed hand: a handle lies across the palm, along the thumb, and a gun's
/// barrel goes along the fingers. Maps the item's axes into the space of the hand's bone.
fn carry(item: Option<ItemKind>) -> Quat {
    match item {
        // The item's long axis (`Y`) along the thumb.
        Some(ItemKind::Bat | ItemKind::Hammer) => {
            Quat::from_mat3(&Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y))
        }
        // The barrel (`-Z`) along the fingers, the grip (`-Y`) along the thumb.
        Some(ItemKind::Blaster) => Quat::from_mat3(&Mat3::from_cols(-Vec3::Z, Vec3::X, -Vec3::Y)),
        None => Quat::IDENTITY,
    }
}

/// How an item is turned when the arm points it: a gun's barrel (`-Z`) where the arm points, a
/// club's head (`Y`) too, and an empty hand's fingers. Relative to a view looking that way.
fn pointing(item: Option<ItemKind>) -> Quat {
    match item {
        Some(ItemKind::Blaster) => Quat::IDENTITY,
        Some(ItemKind::Bat | ItemKind::Hammer) => Quat::from_rotation_x(-FRAC_PI_2),
        None => Quat::from_rotation_x(-FRAC_PI_2) * carry(None).inverse(),
    }
}

/// Where the handle of an item is, from its center: the model is put that far from the palm.
fn handle(item: ItemKind) -> Vec3 {
    match item {
        ItemKind::Bat => Vec3::new(0.0, 0.33, 0.0),
        ItemKind::Hammer => Vec3::new(0.0, 0.3, 0.0),
        ItemKind::Blaster => Vec3::new(0.0, 0.05, -0.15),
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
                weight: 0.0,
                direction: Vec3::NEG_Z,
            });
            commands.entity(hand.0).insert(ShownItem::default());
        }
        let Ok(mut shown) = hands.get_mut(hand.0) else {
            continue; // Just inserted.
        };
        let held = inventory.get(selected.0);
        if !shown.set_if_neq(ShownItem(held)) {
            continue;
        }
        commands.entity(hand.0).despawn_children();
        if let Some(item) = held {
            let model = commands
                .spawn((
                    ChildOf(hand.0),
                    Transform::from_translation(handle(item)),
                    Visibility::default(),
                ))
                .id();
            let style = ModelStyle::default();
            models.attach(&mut commands, model, PropKind::Item(item), &style);
        }
    }
}

/// Starts showing the uses that players just made. Ours are predicted: they show right away.
fn show_uses(
    mut players: Query<(
        Entity,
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
    bodies: Bodies,
    mut commands: Commands,
) {
    for (entity, last_use, mut shown, feet, stance, hand, is_local) in &mut players {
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
                    .get(hand.0)
                    .map_or(eye, |hand| hand.transform_point(MUZZLE));
                // As far as the server would judge it: the first prop, player or wall.
                let length = props.line_length(eye, direction, usage.range);
                let length = first_body(&bodies, entity, eye, direction, length).unwrap_or(length);
                commands.spawn((
                    DespawnOnExit(AppState::InGame),
                    Tracer {
                        from,
                        to: eye + direction * length,
                        age: 0.0,
                    },
                ));
                if is_local {
                    commands.trigger(Rumble::Shot);
                }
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

/// `forward` (`-Z`, the way players face) turned up by `angle` radians.
fn raised(angle: f32) -> Vec3 {
    let (sin, cos) = ops::sin_cos(angle);
    Vec3::new(0.0, sin, -cos)
}

impl UseAnimation {
    /// Where the arm points, in the space of the player; `None` once the animation is over.
    fn direction(&self) -> Option<Vec3> {
        let duration = match self.style {
            UseStyle::Swing => SWING_DURATION,
            UseStyle::Shot => RECOIL_DURATION,
        };
        let progress = self.elapsed / duration;
        if progress >= 1.0 {
            return None;
        }
        Some(match self.style {
            // Raised high, then struck down: fast at first, slower at the end.
            UseStyle::Swing => {
                let strike = ops::sqrt(progress);
                raised(self.pitch + SWING_RAISED + (SWING_STRUCK - SWING_RAISED) * strike)
            }
            UseStyle::Shot => raised(self.pitch + (1.0 - progress) * RECOIL_ANGLE),
        })
    }
}

/// Where a player's arm points, in its space, if it leaves the clip: what it uses, what it aims.
fn arm_target(shown: &ShownUse, item: Option<ItemKind>, aim: Option<Vec3>) -> Option<Vec3> {
    if let Some(direction) = shown.animation.as_ref().and_then(UseAnimation::direction) {
        return Some(direction);
    }
    let aim = aim?;
    match item.map(|item| item.definition().usage.style) {
        // A club is held up, ready to strike.
        Some(UseStyle::Swing) => Some(raised(READY + ops::asin(aim.y.clamp(-1.0, 1.0)) * 0.5)),
        // A gun points where the player aims, an empty hand reaches out for what it grabs.
        Some(UseStyle::Shot) | None => Some(aim),
    }
}

/// The bones of a player's arm, in the space of the player, as the clip and then this pose them.
pub(super) struct Arm<'a, 'w, 's, 't> {
    pub transforms: &'a mut Query<'w, 's, &'t mut Transform>,
}

impl Arm<'_, '_, '_, '_> {
    /// Where `chain`'s last entity is, in the space of the player (each one is the child of the
    /// previous one, and the first one a child of the player).
    pub fn compose(&self, chain: &[Entity]) -> Option<Transform> {
        chain.iter().try_fold(Transform::IDENTITY, |space, entity| {
            Some(space.mul_transform(*self.transforms.get(*entity).ok()?))
        })
    }

    /// Turns `bone` (a child of `parent`, in the space of the player) towards `rotation`, by
    /// `weight`. Returns where it ends up.
    pub fn turn(
        &mut self,
        parent: &Transform,
        bone: Entity,
        rotation: impl FnOnce(Quat) -> Quat,
        weight: f32,
    ) -> Option<Transform> {
        let mut local = self.transforms.get_mut(bone).ok()?;
        let current = parent.rotation * local.rotation;
        let posed = current.slerp(rotation(current), weight);
        local.rotation = (parent.rotation.inverse() * posed).normalize();
        Some(parent.mul_transform(*local))
    }

    /// Points a bone (its `Y` axis, which runs along it) in `direction`.
    pub fn point(
        &mut self,
        parent: &Transform,
        bone: Entity,
        direction: Vec3,
        weight: f32,
    ) -> Option<Transform> {
        let along = |current: Quat| {
            Quat::from_rotation_arc((current * Vec3::Y).normalize(), direction) * current
        };
        self.turn(parent, bone, along, weight)
    }
}

/// Where the arm holding an item is posed, over the clips and gestures.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ArmPoseSystems;

/// Poses the arm of each player over its clip (and its gesture), and puts its hand (what it holds)
/// at the end.
fn pose_arms(
    time: Res<Time>,
    mut players: Query<(&Hand, &ArmBones, &mut ShownUse, &Aiming, &Heading)>,
    items: Query<&ShownItem>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs();
    for (hand, bones, mut shown, aiming, heading) in &mut players {
        if let Some(animation) = &mut shown.animation {
            animation.elapsed += dt;
            if animation.direction().is_none() {
                shown.animation = None;
            }
        }
        let item = items.get(hand.0).ok().and_then(|shown| shown.0);
        let to_player = heading.to_quat().inverse();
        let aim = aiming.0.map(|aim| to_player * aim.direction());
        let target = arm_target(&shown, item, aim);
        let wanted = if target.is_some() { 1.0 } else { 0.0 };
        shown.weight += (wanted - shown.weight) * (1.0 - ops::exp(-ARM_SPEED * dt));
        if let Some(direction) = target {
            shown.direction = direction;
        }
        let (weight, direction) = (shown.weight, shown.direction.normalize_or(Vec3::NEG_Z));
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let Some(shoulder) = arm.compose(&bones.chain) else {
            continue;
        };
        let Some(upper_arm) = arm.point(&shoulder, bones.upper_arm, direction, weight) else {
            continue;
        };
        let Some(forearm) = arm.point(&upper_arm, bones.forearm, direction, weight) else {
            continue;
        };
        let look = Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation;
        let held = look * pointing(item) * carry(item).inverse();
        let Some(wrist) = arm.turn(&forearm, bones.hand, |_| held, weight) else {
            continue;
        };
        if let Ok(mut transform) = transforms.get_mut(hand.0) {
            *transform = Transform {
                translation: wrist.translation + wrist.rotation * PALM,
                rotation: wrist.rotation * carry(item),
                scale: Vec3::ONE,
            };
        }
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
            assert!(animation(style, duration * 0.99).direction().is_some());
            assert!(animation(style, duration).direction().is_none());
        }
    }

    #[test]
    fn swings_come_down_from_high_and_shots_kick_up() {
        let start = animation(UseStyle::Swing, 0.0).direction().unwrap();
        let end = animation(UseStyle::Swing, SWING_DURATION * 0.99)
            .direction()
            .unwrap();
        assert!(start.y > 0.5, "{start}");
        assert!(end.y < -0.4 && end.z < 0.0, "{end}");
        let shot = animation(UseStyle::Shot, 0.02).direction().unwrap();
        assert!(shot.y > 0.1 && shot.z < 0.0, "{shot}");
    }

    #[test]
    fn items_lie_in_the_hand_and_point_where_the_arm_does() {
        for item in ItemKind::ALL {
            // In the hand, a club's length runs along the thumb, a gun's barrel along the fingers.
            let (axis, hand_axis) = match item {
                ItemKind::Blaster => (Vec3::NEG_Z, Vec3::Y),
                ItemKind::Bat | ItemKind::Hammer => (Vec3::Y, Vec3::X),
            };
            assert!(
                (carry(Some(item)) * axis).distance(hand_axis) < 1e-5,
                "{item:?}"
            );
            // Pointed somewhere, what the item points with goes there.
            let direction = Vec3::new(0.3, 0.4, -1.0).normalize();
            let look = Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation;
            let held = look * pointing(Some(item));
            assert!((held * axis).distance(direction) < 1e-5, "{item:?}");
        }
        // An empty hand reaches out with its fingers.
        let look = Transform::IDENTITY.looking_to(Vec3::X, Vec3::Y).rotation;
        let fingers = look * pointing(None) * carry(None).inverse() * Vec3::Y;
        assert!(fingers.distance(Vec3::X) < 1e-5, "{fingers}");
    }

    #[test]
    fn clubs_are_raised_and_guns_aimed() {
        let shown = ShownUse {
            tick: None,
            animation: None,
            weight: 0.0,
            direction: Vec3::NEG_Z,
        };
        let aim = Vec3::new(0.0, -0.2, -1.0).normalize();
        assert_eq!(
            arm_target(&shown, Some(ItemKind::Blaster), Some(aim)),
            Some(aim)
        );
        let ready = arm_target(&shown, Some(ItemKind::Bat), Some(aim)).unwrap();
        assert!(ready.y > 0.4, "{ready}");
        assert_eq!(arm_target(&shown, Some(ItemKind::Bat), None), None);
    }
}
