//! Grandfather Frost, as clients show it: its staff in its right hand, tapped along as it goes, raised over its head and
//! brought down in ice; its left hand on the rope of its sack. The star of its staff is a lamp, which goes with it and
//! goes out with its eyes, and its cold hangs around its boots and comes out of its mouth.

use super::super::PresentationSystems;
use super::super::carried_lamps::Carries;
use super::super::effects::{Effects, Glare};
use super::super::held_items::{Arm, ArmPoseSystems};
use super::super::outfits::ICE;
use super::super::players::{ArmBones, GestureBones};
use super::super::render::Lamp;
use super::super::trains::Jolt;
use super::NpcVisuals;
use super::zombies::{Shamble, ShamblePoses, shielding};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use sukid_shared::arena::Arena;
use sukid_shared::city::LampKind;
use sukid_shared::life::Life;
use sukid_shared::npc::{FROST_BLOW, FROST_LANDS, Npc, NpcKind};
use sukid_shared::uses::SwitchedOff;

/// When the staff is up, in seconds from the start of the blow: held there a moment, for who is under it to move.
const RAISED: f32 = 0.65;
const HELD: f32 = 0.8;
/// How long it stays down, in seconds.
const STAYS: f32 = 0.35;
/// How far forward the staff leans, in radians: carried, raised over the shoulder, and down.
const CARRIED: f32 = 0.08;
const BACK: f32 = -1.0;
const DOWN: f32 = 1.75;
/// How far the back bends with it, in radians.
const LEANS_BACK: f32 = -0.22;
const LEANS_DOWN: f32 = 0.55;
/// Where the star is, in the space of the hand's bone (see `held_items`: `X` towards the thumb).
const STAR: Vec3 = Vec3::new(0.93, 0.08, 0.0);
/// What its light does: near enough to see who comes, dim enough to leave the store its own.
const STARLIGHT: f32 = 90_000.0;
const STAR_RANGE: f32 = 9.0;
/// How far ahead of its feet the staff lands, in meters, and the flash it makes there.
const LANDS_AT: f32 = 2.4;
const FLASH: Glare = Glare {
    brightness: 5.0,
    range: 11.0,
    burns: 0.05,
    dies: 0.4,
    white: true,
};
/// How long between two puffs of its cold, in seconds.
const PUFFS: f32 = 0.16;
const BREATHS: f32 = 2.6;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (light_stars, slam, chill).run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        (
            hold_staff.after(ShamblePoses).before(ArmPoseSystems),
            carry_stars
                .after(PresentationSystems::SyncTransforms)
                .after(hold_staff),
        )
            .run_if(in_state(AppState::InGame)),
    );
}

/// The lamp of a Grandfather Frost's star: an entity of its own, which goes where its hand does.
#[derive(Component)]
struct Star {
    of: Entity,
}

/// How far its back bends, `strike` seconds into a blow.
pub(super) fn stoop(strike: Option<f32>) -> f32 {
    strike.map_or(0.0, |elapsed| through(elapsed, 0.0, LEANS_BACK, LEANS_DOWN))
}

/// What goes from `rest` to `raised`, then `down` with the staff, and back, `elapsed` seconds into a blow.
fn through(elapsed: f32, rest: f32, raised: f32, down: f32) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let stays = FROST_LANDS + STAYS;
    if elapsed < HELD {
        rest.lerp(raised, smooth(elapsed / RAISED))
    } else if elapsed < FROST_LANDS {
        // It falls, faster and faster.
        let t = (elapsed - HELD) / (FROST_LANDS - HELD);
        raised.lerp(down, t * t)
    } else {
        down.lerp(rest, smooth((elapsed - stays) / (FROST_BLOW - stays)))
    }
}

/// How the right arm holds the staff `strike` seconds into a blow: where its upper arm and its forearm point, in the
/// space of who holds it (which faces `-Z`), and how far forward the staff leans.
fn holding(strike: Option<f32>) -> (Vec3, Vec3, f32) {
    let rest = (Vec3::new(0.3, -1.0, -0.1), Vec3::new(0.12, -0.05, -1.0));
    let raised = (Vec3::new(0.35, 0.8, -0.35), Vec3::new(-0.1, 0.8, 0.5));
    let down = (Vec3::new(-0.05, -0.35, -1.0), Vec3::new(-0.15, -0.5, -1.0));
    let elapsed = strike.unwrap_or(0.0);
    // How far up, then how far down.
    let (up, fallen) = (
        through(elapsed, 0.0, 1.0, 0.0),
        through(elapsed, 0.0, 0.0, 1.0),
    );
    let still = 1.0 - up - fallen;
    let blend = |a: Vec3, b: Vec3, c: Vec3| (a * still + b * up + c * fallen).normalize();
    (
        blend(rest.0, raised.0, down.0),
        blend(rest.1, raised.1, down.1),
        through(elapsed, CARRIED, BACK, DOWN),
    )
}

fn hold_staff(
    frosts: Query<(&Npc, &Shamble, &ArmBones, &GestureBones)>,
    mut transforms: Query<&mut Transform>,
) {
    for (_, shamble, right_arm, bones) in (&frosts)
        .into_iter()
        .filter(|(npc, ..)| npc.kind == NpcKind::Frost)
    {
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let (upper, forearm, lean) = holding(shamble.strike);
        if let Some(shoulder) = arm.compose(&right_arm.chain)
            && let Some(elbow) = arm.point(&shoulder, right_arm.upper_arm, upper, 1.0)
            && let Some(wrist) = arm.point(&elbow, right_arm.forearm, forearm, 1.0)
        {
            // Its thumb up along the staff, its palm inwards.
            let hand = Quat::from_rotation_x(-lean)
                * Quat::from_mat3(&Mat3::from_cols(Vec3::Y, Vec3::NEG_Z, Vec3::NEG_X));
            arm.turn(&wrist, right_arm.hand, |_| hand, 1.0);
        }
        // The other hand at its shoulder, on the rope; or before its eyes.
        let left_arm = &bones.left_arm;
        let shielding = shielding(-1.0);
        let upper = Vec3::new(-0.45, -0.75, -0.45).lerp(shielding.0, shamble.dazzled);
        let forearm = Vec3::new(0.4, 0.9, -0.25).lerp(shielding.1, shamble.dazzled);
        if let Some(shoulder) = arm.compose(&left_arm.chain)
            && let Some(elbow) = arm.point(&shoulder, left_arm.upper_arm, upper.normalize(), 1.0)
        {
            arm.point(&elbow, left_arm.forearm, forearm.normalize(), 1.0);
        }
    }
}

/// Gives each its star, and puts it out with its eyes and its life.
fn light_stars(
    frosts: Query<(Entity, &Npc, &Shamble, &Life)>,
    stars: Query<(Entity, &Star, Has<SwitchedOff>)>,
    mut commands: Commands,
) {
    for (star, &Star { of }, off) in &stars {
        match frosts.get(of) {
            Ok((_, _, shamble, life)) => {
                let lit = life.is_alive() && shamble.is_lit();
                if off && lit {
                    commands.entity(star).remove::<SwitchedOff>();
                } else if !off && !lit {
                    commands.entity(star).insert(SwitchedOff);
                }
            }
            Err(_) => commands.entity(star).despawn(),
        }
    }
    for (frost, npc, ..) in &frosts {
        if npc.kind != NpcKind::Frost || stars.iter().any(|(_, star, _)| star.of == frost) {
            continue;
        }
        let ice = ICE.to_linear();
        commands.spawn((
            Name::new("Star of Grandfather Frost"),
            Star { of: frost },
            Carries(vec![Lamp {
                underground: true,
                carried: true,
                color: Vec3::new(ice.red, ice.green, ice.blue),
                ..Lamp::new(&Transform::IDENTITY, STARLIGHT, STAR_RANGE, LampKind::Bulb)
            }]),
            Transform::default(),
            SwitchedOff,
            DespawnOnExit(AppState::InGame),
        ));
    }
}

fn carry_stars(
    mut stars: Query<(&Star, &mut Transform)>,
    frosts: Query<(&Transform, &ArmBones), Without<Star>>,
    bones: Query<&Transform, Without<Star>>,
) {
    for (star, mut place) in &mut stars {
        let Ok((feet, arm)) = frosts.get(star.of) else {
            continue;
        };
        let joints = [arm.upper_arm, arm.forearm, arm.hand];
        let hand = (arm.chain.iter().chain(&joints)).try_fold(*feet, |space, bone| {
            Some(space.mul_transform(*bones.get(*bone).ok()?))
        });
        if let Some(hand) = hand {
            place.translation = hand.transform_point(STAR);
        }
    }
}

/// Its staff lands: ice cracks, and whoever is near feels it.
fn slam(
    frosts: Query<(Entity, &Npc, &Shamble, &Transform), With<NpcVisuals>>,
    camera: Option<Single<&Transform, With<super::super::camera::PlayerCamera>>>,
    arena: Option<Res<Arena>>,
    mut landed: Local<Vec<Entity>>,
    mut effects: Effects,
    mut jolt: Jolt,
    mut commands: Commands,
) {
    for (entity, npc, shamble, transform) in &frosts {
        if npc.kind != NpcKind::Frost {
            continue;
        }
        let down = shamble.strike.is_some_and(|elapsed| elapsed > FROST_LANDS);
        if !down {
            landed.retain(|other| *other != entity);
            continue;
        }
        if landed.contains(&entity) {
            continue;
        }
        landed.push(entity);
        let mut at = transform.translation + transform.forward() * LANDS_AT;
        if let Some(arena) = &arena {
            at.y = arena.ground(at + Vec3::Y * 0.5);
        }
        effects.light(at + Vec3::Y * 0.6, FLASH, None);
        effects.sparks(at + Vec3::Y * 0.1, 14);
        for k in 0..9 {
            let out = Quat::from_rotation_y(k as f32 * FRAC_PI_2 * 0.45) * Vec3::X;
            effects.dust(
                at + Vec3::Y * 0.15,
                -(out * 3.0 + Vec3::Y * 0.6).normalize(),
            );
        }
        for k in 0..6 {
            let around = Quat::from_rotation_y(k as f32) * Vec3::X * 0.5;
            effects.steam(at + around + Vec3::Y * 0.1);
        }
        jolt.feel(at, 0.55);
        let volume = camera
            .as_ref()
            .map_or(0.0, |ears| distance_volume(ears.translation, at));
        commands.trigger(
            PlaySound::new(SoundEffect::FrostStrike)
                .with_volume(volume)
                .at(at),
        );
    }
}

/// Its cold, while it is awake: around its boots, and out of its mouth.
fn chill(
    time: Res<Time>,
    frosts: Query<(&Npc, &Shamble, &Transform, &Life), With<NpcVisuals>>,
    mut effects: Effects,
) {
    let now = time.elapsed_secs_wrapped();
    let every =
        |period: f32| (now / period).floor() != ((now - time.delta_secs()) / period).floor();
    for (npc, shamble, transform, life) in &frosts {
        if npc.kind != NpcKind::Frost || !shamble.is_lit() || !life.is_alive() {
            continue;
        }
        if every(PUFFS) {
            let turn = Quat::from_rotation_y(now * 7.3);
            effects.steam(transform.translation + turn * Vec3::X * 0.7 + Vec3::Y * 0.15);
        }
        let puffing = (now / BREATHS).fract() * BREATHS < 0.3;
        if puffing && shamble.strike.is_none() {
            let mouth = transform.transform_point(Vec3::new(0.0, 2.05, -0.35));
            effects.breath(mouth, *transform.forward());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_staff_is_up_before_it_lands_when_the_server_says() {
        assert_eq!(holding(None), holding(Some(0.0)));
        let (upper, _, lean) = holding(Some(HELD));
        assert!(upper.y > 0.7 && (lean - BACK).abs() < 1e-4);
        let (upper, _, lean) = holding(Some(FROST_LANDS));
        assert!(upper.z < -0.8 && (lean - DOWN).abs() < 1e-3);
        let (upper, _, lean) = holding(Some(FROST_BLOW));
        assert!(upper.y < -0.9 && (lean - CARRIED).abs() < 1e-4);
    }
}
