//! Shows what players have in their hands, and what they do with it.
//!
//! The held item is in the character's right hand: it follows the hand's bone as the clips move
//! it. While a player aims or uses something, its arm leaves the clip: it raises a club, ready to
//! strike, swings it, or reaches out for what it grabs. A gun is held in both hands: the right one
//! brings it up to the eyes (bending the elbow, by inverse kinematics), just under the line of
//! sight, so that its owner, who sees through its eyes (see [`super::camera`]), sees it below the
//! crosshair while it aims, and only then; the left one holds it underneath; during a reload, the left hand pulls the magazine, slaps a new one in and racks the
//! gun. The arms are posed after the clips, before the transforms are propagated, so the item and
//! the hands never lag behind each other.
//!
//! An item lying in the world that a blow sets off shows its use the same way, without a hand.
//!
//! Shots are seen (see [`shots`]) and heard. A can of paint is held out like a pistol, in one hand, and
//! hisses a mist of its colour at each splat. Blows are in [`super::melee`].

use super::GameState;
use super::aiming::{Bodies, first_body};
use super::camera::{self, CameraShake, PlayerCamera};
use super::charger::Harnessed;
use super::effects::{Effects, Glare};
use super::grips;
use super::handcar::Grips;
use super::melee::{Blow, Pose, Striking};
use super::models::{ModelStyle, Models, NOZZLE};
use super::players::{ArmBones, GestureBones, Hand, LocalPlayer, PlayerVisuals};
use super::rumble::Rumble;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use crate::settings::{Action, InputButton, Settings};
use bevy::app::AnimationSystems;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use core::f32::consts::FRAC_PI_2;
use lightyear::prelude::{Controlled, LocalTimeline, Tick};
use sukid_shared::aim::Aiming;
use sukid_shared::config::{TICK_DURATION, TICK_RATE_HZ};
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{AmmoKind, ItemKind, LastUse, UseKind, UseStyle};
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Health, Position, Stance};

mod shots;
use shots::Shot;

/// How much a throat shakes the hand as it screams, in radians, and for how long, in seconds; how
/// much it shakes the camera, and how far, in meters.
const SCREAM: (f32, f32) = (0.3, 0.9);
const SCREAM_SHAKE: f32 = 0.6;
/// The same of a camera's flash, a finger pressed; its light, for a moment the only one of a dark hall; and how
/// far before the eyes it is, in meters.
const FLASH: (f32, f32) = (0.05, 0.25);
const FLASHLIGHT: Glare = Glare {
    brightness: 0.8,
    range: 30.0,
    burns: 0.07,
    dies: 0.5,
    white: true,
};
const AHEAD: f32 = 0.45;
const SCREAM_FELT: f32 = 14.0;
/// How high a club is held, ready, while aiming with it, in radians above the horizon.
const READY: f32 = 0.9;
/// How much of its length an arm stretches to, at most, to hold a gun up: never quite straight.
const ARM_STRETCH: f32 = 0.97;
/// How fast the arm reaches its pose and goes back to the clip's, per second.
const ARM_SPEED: f32 = 18.0;
/// The same for a blow, which can't wait.
const STRIKE_SPEED: f32 = 50.0;
/// Where a handle is in the hand, from the wrist, in meters, in the space of the hand's bone: its
/// `Y` axis runs along the fingers, `X` towards the thumb, and `Z` out of the palm.
const PALM: Vec3 = Vec3::new(0.0, 0.08, 0.03);
/// Where the right wrist holds a camera up to the eye, as [`Gun::sight`] does a gun, and the left one under its lens, as
/// [`Gun::support`].
const VIEWFINDER: Vec3 = Vec3::new(0.12, -0.2, -0.3);
const UNDER_LENS: Vec3 = Vec3::new(-0.09, -0.1, 0.05);
/// Where the elbows point while holding a gun, in the space of the player (which faces `-Z`, its
/// right is `+X`): down and outwards.
const RIGHT_ELBOW: Vec3 = Vec3::new(1.0, -1.0, 0.3);
const LEFT_ELBOW: Vec3 = Vec3::new(-0.8, -1.0, 0.2);
/// How a hand's bone is turned in a view when its fist strikes along it: its fingers ahead, its palm
/// down.
const FIST: Quat = Quat::from_xyzw(
    -core::f32::consts::FRAC_1_SQRT_2,
    0.0,
    0.0,
    core::f32::consts::FRAC_1_SQRT_2,
);
/// During a reload, the gun is held before the chest, its muzzle to the left and a little up, and
/// canted so that its magazine faces the left hand: around its barrel, in radians.
const RELOAD_DIRECTION: Vec3 = Vec3::new(-0.35, 0.12, -1.0);
const RELOAD_CANT: f32 = -0.55;
/// How long the reload's sound is when played as recorded, in seconds: a pistol's reload. Longer
/// reloads play it slower (and lower).
const RELOAD_SOUND: f32 = 1.125;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (show_held_items, watch_items, shots::fire, show_uses)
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
        (play_inventory_sounds, play_supply_sounds).run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PreUpdate,
        click_empty_guns
            .after(crate::settings::InputButtonSystems)
            .run_if(in_state(GameState::Playing)),
    );
}

/// The item shown in a hand.
#[derive(Component, Default, PartialEq)]
struct ShownItem(Option<ItemKind>);

/// The last use of an item that was shown, and how the arm is posed.
#[derive(Component)]
pub(super) struct ShownUse {
    tick: Option<Tick>,
    animation: Option<UseAnimation>,
    /// How much the arm follows its pose rather than the clip, from 0 to 1.
    weight: f32,
    /// Where the arm last pointed, in the space of the player: it goes back to the clip from there.
    direction: Vec3,
    /// Where a blow last had a wrist, and how high it looked, in radians: the same.
    pose: Option<(Pose, f32)>,
    /// How many blows were shown.
    struck: u32,
    /// A shot whose fire is still to be shown.
    fired: Option<Shot>,
}

impl ShownUse {
    /// `before`: what happened before we could see it isn't shown.
    fn new(before: Option<Tick>) -> Self {
        Self {
            tick: before,
            animation: None,
            weight: 0.0,
            direction: Vec3::NEG_Z,
            pose: None,
            struck: 0,
            fired: None,
        }
    }
}

struct UseAnimation {
    motion: UseMotion,
    /// Up or down, in radians.
    pitch: f32,
    elapsed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum UseMotion {
    Strike(Blow),
    /// A gun kicking up this far, in radians, for this long, in seconds.
    Recoil {
        angle: f32,
        duration: f32,
    },
    /// A reload, lasting this long, in seconds.
    Reload {
        duration: f32,
    },
}

/// The places of a gun the hands go to, in the space of its model (its barrel along `-Z`): where
/// the left wrist is to hold it, to pull its magazine, and to rack it. Also where its muzzle is,
/// for its shots.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gun {
    muzzle: Vec3,
    support: Vec3,
    magazine: Vec3,
    rack: Vec3,
    /// Where its spent cases fly out, to its right.
    port: Vec3,
    /// Where the right wrist holds it while aiming, from the eyes, in the space of the view (its
    /// `-Z` is where the player looks, `+X` its right): on the right of the line of sight and low
    /// enough for the top of the gun to stay under the crosshair, a rifle closer than a pistol.
    sight: Vec3,
    /// During a reload, how far in front of the shoulder the right wrist holds it, in meters, and
    /// how far towards the middle of the body.
    reach: f32,
    inwards: f32,
    /// How much a shot kicks it up, in radians, and for how long, in seconds.
    recoil: (f32, f32),
    /// How wide its muzzle flash is, in meters.
    flash: f32,
    sound: SoundEffect,
}

fn gun(item: Option<ItemKind>) -> Option<Gun> {
    match item? {
        ItemKind::Bat
        | ItemKind::Hammer
        | ItemKind::Spray(_)
        | ItemKind::Throat
        | ItemKind::Part
        | ItemKind::Camera
        | ItemKind::Flashlight => None,
        ItemKind::Pistol => Some(Gun {
            muzzle: Vec3::new(0.0, 0.05, -0.125),
            support: Vec3::new(-0.06, -0.09, 0.09),
            magazine: Vec3::new(-0.02, -0.13, 0.1),
            rack: Vec3::new(-0.04, 0.06, 0.1),
            port: Vec3::new(0.02, 0.062, -0.01),
            sight: Vec3::new(0.07, -0.18, -0.42),
            reach: 0.45,
            inwards: 0.1,
            recoil: (0.35, 0.16),
            flash: 0.34,
            sound: SoundEffect::PistolShot,
        }),
        ItemKind::Rifle => Some(Gun {
            muzzle: Vec3::new(0.0, 0.045, -0.455),
            support: Vec3::new(-0.04, -0.04, -0.17),
            magazine: Vec3::new(-0.02, -0.15, -0.06),
            rack: Vec3::new(-0.06, 0.07, 0.05),
            port: Vec3::new(0.025, 0.075, -0.02),
            sight: Vec3::new(0.1, -0.2, -0.36),
            reach: 0.24,
            inwards: 0.04,
            recoil: (0.12, 0.09),
            flash: 0.5,
            sound: SoundEffect::RifleShot,
        }),
    }
}

/// How an item sits in a closed hand: a handle lies across the palm, along the thumb, and a gun's
/// barrel goes along the fingers. Maps the item's axes into the space of the hand's bone.
fn carry(item: Option<ItemKind>) -> Quat {
    match item {
        // The item's long axis (`Y`) along the thumb.
        Some(ItemKind::Bat | ItemKind::Hammer) => {
            Quat::from_mat3(&Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y))
        }
        // The barrel (`-Z`) along the fingers, the grip (`-Y`) along the thumb: a can's nozzle and
        // its bottom, a throat's open end and its underside.
        Some(
            ItemKind::Pistol
            | ItemKind::Rifle
            | ItemKind::Spray(_)
            | ItemKind::Throat
            | ItemKind::Part
            | ItemKind::Camera
            | ItemKind::Flashlight,
        ) => Quat::from_mat3(&Mat3::from_cols(-Vec3::Z, Vec3::X, -Vec3::Y)),
        None => Quat::IDENTITY,
    }
}

/// How an item is turned when the arm points it: a gun's barrel (`-Z`) where the arm points, a
/// club's head (`Y`) too, and an empty hand's fingers. Relative to a view looking that way.
fn pointing(item: Option<ItemKind>) -> Quat {
    match item {
        // A can upright, its nozzle (`-Z`) where the arm points.
        Some(
            ItemKind::Pistol
            | ItemKind::Rifle
            | ItemKind::Spray(_)
            | ItemKind::Throat
            | ItemKind::Part
            | ItemKind::Camera
            | ItemKind::Flashlight,
        ) => Quat::IDENTITY,
        Some(ItemKind::Bat | ItemKind::Hammer) => Quat::from_rotation_x(-FRAC_PI_2),
        None => Quat::from_rotation_x(-FRAC_PI_2) * carry(None).inverse(),
    }
}

/// Where the handle of an item is, from its center: the model is put that far from the palm.
fn handle(item: ItemKind) -> Vec3 {
    match item {
        ItemKind::Bat => Vec3::new(0.0, 0.33, 0.0),
        ItemKind::Hammer => Vec3::new(0.0, 0.3, 0.0),
        ItemKind::Pistol => Vec3::new(0.0, 0.035, -0.075),
        ItemKind::Rifle => Vec3::new(0.0, 0.05, -0.1),
        ItemKind::Spray(_) => Vec3::ZERO,
        ItemKind::Throat => Vec3::new(0.0, 0.0, -0.06),
        ItemKind::Part => Vec3::new(0.0, 0.0, -0.05),
        // By the right end of its body.
        ItemKind::Camera => Vec3::new(-0.05, 0.05, -0.05),
        // Its barrel in the palm, behind its head.
        ItemKind::Flashlight => Vec3::new(0.0, 0.01, -0.05),
    }
}

/// What `item` is fixed to, and where its middle is from there: a hand, or itself as it lies in the world.
fn held_by(entity: Entity, hand: Option<&Hand>, item: ItemKind) -> (Entity, Vec3) {
    hand.map_or((entity, Vec3::ZERO), |hand| (hand.0, handle(item)))
}

/// An item lying in the world has a use to show once a blow set it off: lately, or it was before we came.
fn watch_items(
    timeline: Res<LocalTimeline>,
    items: Query<(Entity, &LastUse), (With<PropKind>, Without<ShownUse>)>,
    mut commands: Commands,
) {
    for (item, last_use) in &items {
        let before = (last_use.map(|last| last.tick))
            .filter(|&tick| timeline.tick() - tick > TICK_RATE_HZ as i32);
        commands.entity(item).insert(ShownUse::new(before));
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
            let before = last_use.map(|last| last.tick);
            commands.entity(entity).insert(ShownUse::new(before));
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
pub(super) fn show_uses(
    mut players: Query<(
        Entity,
        &LastUse,
        &mut ShownUse,
        &Position,
        Option<&Stance>,
        Option<&Hand>,
        Has<Controlled>,
    )>,
    places: Query<&GlobalTransform>,
    camera: Single<&Transform, With<PlayerCamera>>,
    props: PropCaster,
    bodies: Bodies,
    mut shake: ResMut<CameraShake>,
    mut effects: Effects,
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
        let usage = item_use.usage();
        let direction = item_use.aim.direction();
        let eye = stance.map_or(feet.0, |stance| player::eye_position(feet.0, *stance));
        let volume = if is_local {
            1.0
        } else {
            distance_volume(camera.translation, feet.0)
        };
        // Ours is heard from where we are; others' come from where they are.
        let play = |commands: &mut Commands, sound: PlaySound| {
            if volume > 0.0 {
                let sound = sound.with_volume(volume);
                commands.trigger(if is_local { sound } else { sound.at(feet.0) });
            }
        };
        if let (Some(item @ ItemKind::Spray(paint)), UseKind::Use) = (item_use.item, item_use.kind)
        {
            // The arm keeps pointing it: a splat isn't a motion of its own.
            let (holder, middle) = held_by(entity, hand, item);
            let from = (places.get(holder)).map_or(eye, |at| at.transform_point(middle + NOZZLE));
            effects.spray(from, direction, paint);
            play(&mut commands, PlaySound::new(SoundEffect::Spray));
            continue;
        }
        // A thumb on a switch: its light says it, and its click (see `flashlight`).
        if usage.style == UseStyle::Switch {
            continue;
        }
        let gun = item_use.item.zip(gun(item_use.item));
        let motion = match (item_use.kind, gun) {
            (UseKind::Reload, _) => UseMotion::Reload {
                duration: item_use.duration() as f32 * TICK_DURATION.as_secs_f32(),
            },
            (UseKind::Use, Some((_, gun))) => UseMotion::Recoil {
                angle: gun.recoil.0,
                duration: gun.recoil.1,
            },
            _ if usage.style == UseStyle::Scream => UseMotion::Recoil {
                angle: SCREAM.0,
                duration: SCREAM.1,
            },
            _ if usage.style == UseStyle::Flash => UseMotion::Recoil {
                angle: FLASH.0,
                duration: FLASH.1,
            },
            _ => {
                let blow = Blow::with(item_use.item, shown.struck);
                shown.struck = shown.struck.wrapping_add(1);
                let striking = Striking::new(blow, usage, direction);
                commands.entity(entity).insert(striking);
                UseMotion::Strike(blow)
            }
        };
        shown.animation = Some(UseAnimation {
            motion,
            pitch: ops::asin(direction.y.clamp(-1.0, 1.0)),
            elapsed: 0.0,
        });

        let sound = match (motion, gun) {
            (UseMotion::Reload { duration }, _) => {
                PlaySound::new(SoundEffect::Reload).with_speed(RELOAD_SOUND / duration)
            }
            (UseMotion::Recoil { .. }, Some((item, gun))) => {
                // As far as the server would judge it: the first prop, player or wall.
                let length = props.shot_length(entity, eye, direction, usage.range);
                let body = first_body(&bodies, entity, eye, direction, length);
                shown.fired = Some(Shot {
                    item,
                    gun,
                    eye,
                    to: eye + direction * body.unwrap_or(length),
                    // Bodies bleed or leak instead (see `wounds`); a shot into the sky hits nothing.
                    marks: body.is_none() && length < usage.range,
                });
                // Up at once, even from the hip: its fire is seen where it is.
                shown.weight = 1.0;
                if is_local {
                    commands.trigger(Rumble::Shot);
                }
                PlaySound::new(gun.sound)
            }
            (UseMotion::Strike(blow), _) => blow.whoosh(),
            (UseMotion::Recoil { .. }, None) if usage.style == UseStyle::Flash => {
                effects.light(eye + direction * AHEAD, FLASHLIGHT, None);
                PlaySound::new(SoundEffect::Flash)
            }
            (UseMotion::Recoil { .. }, None) => {
                let felt = 1.0 - camera.translation.distance(eye) / SCREAM_FELT;
                shake.add(SCREAM_SHAKE * felt.max(0.0));
                PlaySound::new(SoundEffect::ListenerScream)
            }
        };
        play(&mut commands, sound);
    }
}

/// `forward` (`-Z`, the way players face) turned up by `angle` radians.
fn raised(angle: f32) -> Vec3 {
    let (sin, cos) = ops::sin_cos(angle);
    Vec3::new(0.0, sin, -cos)
}

impl UseAnimation {
    fn duration(&self) -> f32 {
        match self.motion {
            UseMotion::Strike(blow) => blow.duration(),
            UseMotion::Recoil { duration, .. } | UseMotion::Reload { duration } => duration,
        }
    }

    fn progress(&self) -> Option<f32> {
        let progress = self.elapsed / self.duration();
        (progress < 1.0).then_some(progress)
    }

    /// Where a blow has its wrist, if one is going on.
    fn pose(&self) -> Option<Pose> {
        match self.motion {
            UseMotion::Strike(blow) => Some(blow.pose(self.progress()?)),
            _ => None,
        }
    }

    /// Where the arm points, in the space of the player; `None` once the animation is over, and for
    /// a blow (see [`Self::pose`]).
    fn direction(&self) -> Option<Vec3> {
        let progress = self.progress()?;
        match self.motion {
            UseMotion::Strike(_) => None,
            UseMotion::Recoil { angle, .. } => Some(raised(self.pitch + (1.0 - progress) * angle)),
            UseMotion::Reload { .. } => Some(RELOAD_DIRECTION.normalize()),
        }
    }

    /// How far a reload went, if one is going on.
    fn reload(&self) -> Option<f32> {
        matches!(self.motion, UseMotion::Reload { .. })
            .then(|| self.progress())
            .flatten()
    }
}

/// Where the left wrist goes during a reload, in the space of the gun, and how much the arm follows
/// that rather than its clip, at `progress` (0 to 1) along it: in step with its sound, it leaves
/// where it holds the gun, takes the magazine, pulls it down and away, brings a new one up and
/// slaps it in, racks the gun, and holds it again.
fn reload_hand(gun: &Gun, progress: f32) -> (Vec3, f32) {
    let down = |meters: f32| gun.magazine + Vec3::NEG_Y * meters;
    let keys = [
        (0.0, gun.support, 1.0),
        (0.1, gun.magazine, 1.0),
        (0.22, down(0.14), 1.0),
        (0.3, down(0.3) + Vec3::NEG_X * 0.1, 0.7),
        (0.38, down(0.14), 1.0),
        (0.44, gun.magazine, 1.0),
        (0.56, gun.magazine, 1.0),
        (0.68, gun.rack, 1.0),
        (0.76, gun.rack + Vec3::Z * 0.07, 1.0),
        (0.86, gun.rack, 1.0),
        (1.0, gun.support, 1.0),
    ];
    let next = keys
        .iter()
        .position(|(at, ..)| *at > progress)
        .unwrap_or(keys.len() - 1)
        .max(1);
    let (from, to) = (keys[next - 1], keys[next]);
    let t = ((progress - from.0) / (to.0 - from.0)).clamp(0.0, 1.0);
    // Eased: the hand slows down where it arrives.
    let t = t * t * (3.0 - 2.0 * t);
    (from.1.lerp(to.1, t), from.2 + (to.2 - from.2) * t)
}

/// Where a player's arm points, in its space, if it leaves the clip: what it uses, what it aims.
fn arm_target(shown: &ShownUse, item: Option<ItemKind>, aim: Option<Vec3>) -> Option<Vec3> {
    if let Some(direction) = shown.animation.as_ref().and_then(UseAnimation::direction) {
        return Some(direction);
    }
    let aim = aim?;
    match item
        .filter(|item| !item.stacks())
        .map(|item| item.definition().usage.style)
    {
        // A club is held up, ready to strike.
        Some(UseStyle::Swing) => Some(raised(READY + ops::asin(aim.y.clamp(-1.0, 1.0)) * 0.5)),
        // A gun, a can or a throat points where the player aims, a hand empty or with parts in it reaches out
        // for what it grabs.
        Some(
            UseStyle::Shot
            | UseStyle::Spray
            | UseStyle::Scream
            | UseStyle::Flash
            | UseStyle::Switch,
        )
        | None => Some(aim),
    }
}

/// Where the right wrist holds a gun aimed `direction` (in the space of the player), its sight being
/// `sight` (see [`Gun::sight`]), for a player whose head's bone is at `head`, and whose arm, from
/// its shoulder, reaches `reach` meters. Out of reach (looking high up), the gun comes closer to
/// the eyes, along the same line from them: it stays where the player sees it.
fn sighted_wrist(head: Vec3, direction: Vec3, sight: Vec3, shoulder: Vec3, reach: f32) -> Vec3 {
    let pitch = ops::asin(direction.y.clamp(-1.0, 1.0));
    let eye = head + camera::eye_offset(pitch);
    let view = Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation;
    let wrist = eye + view * sight;
    if wrist.distance_squared(shoulder) <= reach * reach {
        return wrist;
    }
    // The furthest point of the line from the eyes to the wrist within reach: `|o + t d| = reach`.
    let (d, o) = (wrist - eye, eye - shoulder);
    let (a, b, c) = (d.dot(d), 2.0 * o.dot(d), o.dot(o) - reach * reach);
    let discriminant = b * b - 4.0 * a * c;
    if c > 0.0 || discriminant < 0.0 {
        // Even the eyes are out of reach: the arm stretches towards the wrist.
        return wrist;
    }
    let t = (-b + ops::sqrt(discriminant)) / (2.0 * a);
    eye + d * t.clamp(0.0, 1.0)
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

    /// Where the joints of an arm are: its shoulder, upper arm and forearm.
    pub fn joints(&self, bones: &ArmBones) -> Option<[Transform; 3]> {
        let shoulder = self.compose(&bones.chain)?;
        let upper_arm = shoulder.mul_transform(*self.transforms.get(bones.upper_arm).ok()?);
        let forearm = upper_arm.mul_transform(*self.transforms.get(bones.forearm).ok()?);
        Some([shoulder, upper_arm, forearm])
    }
}

/// Where the arm holding an item is posed, over the clips and gestures.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ArmPoseSystems;

/// Poses the arms of each player over its clip (and its gesture), and puts its hand (what it
/// holds) at the end.
///
/// The local player's arms aim where its camera looks, from its body as shown (see
/// [`super::first_person`]): the replicated aim changes only at the simulation's ticks.
fn pose_arms(
    time: Res<Time>,
    camera: Option<Single<&PlayerCamera>>,
    mut players: Query<(
        Entity,
        &Hand,
        &ArmBones,
        Option<&GestureBones>,
        &mut ShownUse,
        &Aiming,
        Has<Controlled>,
        (Has<Grips>, Has<Harnessed>),
        &Inventory,
    )>,
    items: Query<&ShownItem>,
    mut transforms: Query<&mut Transform>,
) {
    let dt = time.delta_secs();
    for (player, hand, bones, gesture_bones, mut shown, aiming, is_local, holds, inventory) in
        &mut players
    {
        if let Some(animation) = &mut shown.animation {
            animation.elapsed += dt;
            if animation.progress().is_none() {
                shown.animation = None;
            }
        }
        let item = items.get(hand.0).ok().and_then(|shown| shown.0);
        let Ok(facing) = transforms.get(player).map(|player| player.rotation) else {
            continue;
        };
        // Its hands are on the pump's handle, or the harness's (see `gestures`).
        // A flashlight that is on is held out ahead all the time.
        let ahead = (item == Some(ItemKind::Flashlight) && inventory.is_lit())
            .then_some(facing * Vec3::NEG_Z);
        let aim = (aiming.0.map(|aim| aim.direction()).or(ahead))
            .filter(|_| holds == (false, false))
            .map(|aim| match &camera {
                Some(camera) if is_local => camera.rotation() * Vec3::NEG_Z,
                _ => aim,
            });
        let aim = aim.map(|aim| facing.inverse() * aim);
        let blow = (shown.animation.as_ref())
            .and_then(|animation| animation.pose().map(|pose| (pose, animation.pitch)));
        let (wanted, speed) = if let Some((pose, pitch)) = blow {
            // Ours follows the view, where the camera looks now.
            let pitch = match &camera {
                Some(camera) if is_local => camera.pitch,
                _ => pitch,
            };
            shown.pose = Some((pose, pitch));
            (1.0, STRIKE_SPEED)
        } else if let Some(direction) = arm_target(&shown, item, aim) {
            if shown.pose.take().is_some() && gun(item).is_none() {
                // From where the clip has the arm, low, as the blow's end does. A gun's butt ends
                // where it aims.
                shown.weight = 0.0;
            }
            shown.direction = direction;
            (1.0, ARM_SPEED)
        } else {
            (0.0, ARM_SPEED)
        };
        shown.weight += (wanted - shown.weight) * (1.0 - ops::exp(-speed * dt));
        let (weight, direction) = (shown.weight, shown.direction.normalize_or(Vec3::NEG_Z));
        let gun = gun(item);
        let reload = shown.animation.as_ref().and_then(UseAnimation::reload);
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let head = gesture_bones.and_then(|bones| {
            let chain = [bones.neck.bone, bones.head];
            arm.compose(&[bones.neck.parents.as_slice(), &chain].concat())
        });
        // A blow, or where it left the arm: from the eyes.
        let struck = shown.pose.zip(head).map(|((pose, pitch), head)| {
            let view = Quat::from_rotation_x(pitch);
            let eye = head.translation + camera::eye_offset(pitch);
            let look = view * Quat::from_rotation_arc(Vec3::NEG_Z, pose.points);
            (pose.left, eye + view * pose.wrist, look)
        });
        // The left fist's leaves the right arm to its clip.
        let left_fist = struck.is_some_and(|(left, ..)| left);
        if let (Some((true, wrist, look)), Some(left)) = (struck, gesture_bones) {
            let bones = &left.left_arm;
            grips::reach(&mut arm, bones, wrist, LEFT_ELBOW, weight);
            if let Some([_, _, forearm]) = arm.joints(bones) {
                arm.turn(&forearm, bones.hand, |_| look * FIST, weight);
            }
        }
        let weight = if left_fist { 0.0 } else { weight };
        if let Some((false, wrist, _)) = struck {
            grips::reach(&mut arm, bones, wrist, RIGHT_ELBOW, weight);
        } else if let Some(gun) = gun {
            // The wrist comes up to the eyes, the elbow bent; during a reload, before the chest.
            let Some([_, upper_arm, forearm]) = arm.joints(bones) else {
                continue;
            };
            let hand = arm
                .transforms
                .get(bones.hand)
                .map_or(0.0, |hand| (forearm.scale * hand.translation).length());
            let length = upper_arm.translation.distance(forearm.translation) + hand;
            let wrist = match head {
                Some(head) if reload.is_none() => sighted_wrist(
                    head.translation,
                    direction,
                    gun.sight,
                    upper_arm.translation,
                    length * ARM_STRETCH,
                ),
                _ => {
                    upper_arm.translation
                        + direction * gun.reach
                        + Vec3::NEG_X * gun.inwards
                        + Vec3::NEG_Y * 0.04
                }
            };
            grips::reach(&mut arm, bones, wrist, RIGHT_ELBOW, weight);
        } else if let (Some(ItemKind::Camera), Some(head)) = (item, head) {
            let wrist = sighted_wrist(
                head.translation,
                direction,
                VIEWFINDER,
                Vec3::ZERO,
                f32::MAX,
            );
            grips::reach(&mut arm, bones, wrist, RIGHT_ELBOW, weight);
        } else {
            let Some(shoulder) = arm.compose(&bones.chain) else {
                continue;
            };
            let Some(upper_arm) = arm.point(&shoulder, bones.upper_arm, direction, weight) else {
                continue;
            };
            arm.point(&upper_arm, bones.forearm, direction, weight);
        }
        let Some([_, _, forearm]) = arm.joints(bones) else {
            continue;
        };
        let cant = reload.map_or(Quat::IDENTITY, |_| Quat::from_rotation_z(RELOAD_CANT));
        let look = match struck {
            Some((_, _, look)) => look,
            None => Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation * cant,
        };
        let held = match (struck, item) {
            (Some(_), None) => look * FIST,
            _ => look * pointing(item) * carry(item).inverse(),
        };
        let Some(wrist) = arm.turn(&forearm, bones.hand, |_| held, weight) else {
            continue;
        };
        let in_hand = Transform {
            translation: wrist.translation + wrist.rotation * (wrist.scale * PALM),
            rotation: wrist.rotation * carry(item),
            scale: Vec3::ONE,
        };
        if let Ok(mut transform) = arm.transforms.get_mut(hand.0) {
            *transform = in_hand;
        }
        // The other hand holds the gun, or reloads it, or the camera.
        let (Some(item), Some(left)) = (item, gesture_bones) else {
            continue;
        };
        let (point, left_weight) = match (gun, reload) {
            (Some(gun), Some(progress)) => {
                let (point, hold) = reload_hand(&gun, progress);
                (point, hold * weight)
            }
            (Some(gun), None) => (gun.support, weight),
            (None, _) if item == ItemKind::Camera => (UNDER_LENS, weight),
            (None, _) => continue,
        };
        if left_weight > 0.0 {
            let target = in_hand.transform_point(handle(item) + point);
            grips::reach(&mut arm, &left.left_arm, target, LEFT_ELBOW, left_weight);
        }
    }
}

/// Sounds of the local player's inventory changing, as the server confirms it.
fn play_inventory_sounds(
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    mut last: Local<Option<(usize, SelectedSlot, bool)>>,
    mut commands: Commands,
) {
    let current = player.single().ok().map(|(inventory, selected)| {
        let can = matches!(inventory.get(selected.0), Some(ItemKind::Spray(_)));
        (inventory.items().count(), *selected, can)
    });
    if let (Some((count, selected, can)), Some((last_count, last_selected, _))) = (current, *last) {
        let effect = if count > last_count {
            Some(SoundEffect::PickUp)
        } else if count < last_count {
            Some(SoundEffect::Throw)
        } else if selected != last_selected {
            // A can taken in hand rattles.
            Some(if can {
                SoundEffect::SprayRattle
            } else {
                SoundEffect::Select
            })
        } else {
            None
        };
        if let Some(effect) = effect {
            commands.trigger(PlaySound::new(effect));
        }
    }
    *last = current;
}

/// The local player's supplies, as the server gives them: more rounds than it had, or more
/// health while alive (coming back to life isn't first aid).
fn play_supply_sounds(
    player: Query<(&Inventory, &Health), LocalPlayer>,
    mut last: Local<Option<(u32, f32)>>,
    mut commands: Commands,
) {
    let current = player.single().ok().map(|(inventory, health)| {
        let rounds = AmmoKind::ALL
            .into_iter()
            .map(|kind| u32::from(inventory.ammunition().rounds(kind)))
            .sum();
        (rounds, health.current())
    });
    if let (Some((rounds, health)), Some((last_rounds, last_health))) = (current, *last) {
        if rounds > last_rounds {
            commands.trigger(PlaySound::new(SoundEffect::AmmoPickUp));
        }
        if health > last_health && last_health > 0.0 {
            commands.trigger(PlaySound::new(SoundEffect::FirstAid));
        }
    }
    *last = current;
}

/// Pulling the trigger of a gun that's empty, with nothing to reload it with, clicks: only the
/// player hears it, from what its client knows.
fn click_empty_guns(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    player: Query<(&Inventory, &SelectedSlot), LocalPlayer>,
    mut commands: Commands,
) {
    if !settings.bindings.just_pressed(Action::Use, &buttons) {
        return;
    }
    let Ok((inventory, selected)) = player.single() else {
        return;
    };
    let Some(carried) = inventory.carried(selected.0) else {
        return;
    };
    if let Some(magazine) = carried.item.magazine()
        && carried.loaded == 0
        && inventory.ammunition().rounds(magazine.ammo) == 0
    {
        commands.trigger(PlaySound::new(SoundEffect::Empty));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(motion: UseMotion, elapsed: f32) -> UseAnimation {
        UseAnimation {
            motion,
            pitch: 0.0,
            elapsed,
        }
    }

    const RECOIL: UseMotion = UseMotion::Recoil {
        angle: 0.35,
        duration: 0.16,
    };

    #[test]
    fn animations_end() {
        for (motion, duration) in [(RECOIL, 0.16), (UseMotion::Reload { duration: 1.5 }, 1.5)] {
            assert!(animation(motion, duration * 0.99).direction().is_some());
            assert!(animation(motion, duration).direction().is_none());
        }
    }

    #[test]
    fn blows_have_a_pose_until_they_end_and_shots_kick_up() {
        let blow = Blow::Slash { back: false };
        let at = |elapsed| animation(UseMotion::Strike(blow), elapsed);
        assert!(at(0.1).pose().is_some() && at(0.1).direction().is_none());
        assert!(at(blow.duration()).pose().is_none());
        let shot = animation(RECOIL, 0.02).direction().unwrap();
        assert!(shot.y > 0.1 && shot.z < 0.0, "{shot}");
    }

    #[test]
    fn items_lie_in_the_hand_and_point_where_the_arm_does() {
        for item in ItemKind::ALL {
            // In the hand, a club's length runs along the thumb, a gun's barrel along the fingers.
            let (axis, hand_axis) = match item {
                ItemKind::Pistol
                | ItemKind::Rifle
                | ItemKind::Spray(_)
                | ItemKind::Throat
                | ItemKind::Part
                | ItemKind::Camera
                | ItemKind::Flashlight => (Vec3::NEG_Z, Vec3::Y),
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
            pose: None,
            struck: 0,
            fired: None,
        };
        let aim = Vec3::new(0.0, -0.2, -1.0).normalize();
        assert_eq!(
            arm_target(&shown, Some(ItemKind::Pistol), Some(aim)),
            Some(aim)
        );
        let ready = arm_target(&shown, Some(ItemKind::Bat), Some(aim)).unwrap();
        assert!(ready.y > 0.4, "{ready}");
        assert_eq!(arm_target(&shown, Some(ItemKind::Bat), None), None);
    }

    #[test]
    fn guns_have_their_places_and_clubs_none() {
        for item in ItemKind::ALL {
            let is_gun = item.magazine().is_some();
            assert_eq!(gun(Some(item)).is_some(), is_gun, "{item:?}");
            if let Some(gun) = gun(Some(item)) {
                // The muzzle is at the front of the model, inside its box.
                let size = item.definition().prop.shape.size();
                assert!(gun.muzzle.z < -size.z * 0.4, "{item:?}");
                assert!(gun.muzzle.abs().cmple(size / 2.0 + 0.01).all(), "{item:?}");
            }
        }
    }

    #[test]
    fn aimed_guns_are_seen_below_the_crosshair_and_held_within_reach() {
        // The rest pose, from the head's bone: the right shoulder, and the arm's length.
        let head = Vec3::new(0.0, 1.69, 0.04);
        let shoulder = head + Vec3::new(0.175, -0.15, 0.0);
        let reach = 0.56 * ARM_STRETCH;
        for item in [ItemKind::Pistol, ItemKind::Rifle] {
            let gun = gun(Some(item)).unwrap();
            for step in 0..=20 {
                let pitch = -1.2 + 2.4 * step as f32 / 20.0;
                let direction = Vec3::new(0.0, ops::sin(pitch), -ops::cos(pitch));
                let wrist = sighted_wrist(head, direction, gun.sight, shoulder, reach);
                assert!(wrist.distance(shoulder) <= reach + 1e-3, "{item:?} {pitch}");
                // From the eyes, the wrist is well under the line of sight, about where the narrowest
                // view ends (24° down, aiming with the default 60°): the gun is over it.
                let eye = head + camera::eye_offset(pitch);
                let angle = (wrist - eye).angle_between(direction).to_degrees();
                assert!(angle > 20.0 && angle < 35.0, "{item:?} {pitch}: {angle}°");
                let view = Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation;
                let seen = view.inverse() * (wrist - eye);
                assert!(
                    seen.y < 0.0 && seen.x > 0.0 && seen.z < 0.0,
                    "{item:?} {seen}"
                );
            }
        }
    }

    #[test]
    fn the_left_hand_reloads_then_holds_the_gun_again() {
        let gun = gun(Some(ItemKind::Rifle)).unwrap();
        let (start, _) = reload_hand(&gun, 0.0);
        assert!(start.distance(gun.support) < 1e-5);
        // It holds the magazine, pulls it down, slaps the new one in, racks the gun.
        let (point, hold) = reload_hand(&gun, 0.1);
        assert!(point.distance(gun.magazine) < 1e-5 && hold == 1.0);
        let (pulled, _) = reload_hand(&gun, 0.22);
        assert!(pulled.y < gun.magazine.y - 0.1, "{pulled}");
        let (inserted, _) = reload_hand(&gun, 0.5);
        assert!(inserted.distance(gun.magazine) < 1e-5);
        let (racked, _) = reload_hand(&gun, 0.76);
        assert!(racked.z > gun.rack.z, "{racked}");
        let (end, hold) = reload_hand(&gun, 0.9999);
        assert!(end.distance(gun.support) < 1e-3 && hold == 1.0, "{end}");
    }
}
