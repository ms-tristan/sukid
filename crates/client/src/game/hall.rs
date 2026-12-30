//! The great rooms above the ground (see [`sukid_shared::hall`]): the air the camera comes into as it goes in, the
//! light their breaker gives them, which goes from lamp to lamp away from it, and the moon in what is gone of their
//! roof. The shader draws all of it (`retro.wesl`), told by [`HallLight`].

use super::atmosphere::Depth;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::audio::SpatialListener;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::props::PropKind;
use sukid_shared::uses::SwitchedOff;

/// The light of the halls, for everything lit.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HallLight {
    /// How far into a hall's air the camera is, from 0 to 1.
    pub inside: f32,
    /// Where the breaker is, and how far from it the lamps have come on, in meters.
    from: Vec3,
    reached: f32,
    /// Where its roof is gone: the middle and how much of the moon shows there, which way it is turned (cosine,
    /// sine) and half its size.
    gap: [Vec4; 2],
}

/// Until a breaker says otherwise, a hall has power: an editor shows it lit.
impl Default for HallLight {
    fn default() -> Self {
        Self {
            inside: 0.0,
            from: Vec3::ZERO,
            reached: ALL,
            gap: [Vec4::ZERO; 2],
        }
    }
}

/// Further than any hall is long, in meters.
const ALL: f32 = 200.0;
/// The lamps come on bank after bank: how deep each is, in meters, and how long until the next, in seconds.
const BANK: f32 = 11.0;
const RELAY: f32 = 0.62;
/// How long the camera takes to get most of the way into a hall's air, in seconds.
const EASING: f32 = 0.5;

impl HallLight {
    /// All of it dark.
    #[must_use]
    pub fn unlit(self) -> Self {
        Self {
            reached: 0.0,
            ..self
        }
    }

    /// Its air as it is at `at`, without easing.
    #[must_use]
    pub fn seen_from(self, arena: &Arena, at: Vec3) -> Self {
        let hall = arena.hall(at);
        let nearest = hall.or_else(|| arena.halls().first());
        Self {
            inside: f32::from(u8::from(hall.is_some())),
            gap: nearest
                .and_then(|hall| hall.gap())
                .map_or([Vec4::ZERO; 2], |(middle, half)| {
                    let (sin, cos) = nearest.map_or(0.0, |hall| hall.room.yaw).sin_cos();
                    [middle.extend(1.0), Vec4::new(cos, sin, half.x, half.y)]
                }),
            ..self
        }
    }

    /// How lit its lamps are at `at`, from 0 to 1 (`retro.wesl`'s `hall_power`).
    pub fn at(&self, at: Vec3) -> f32 {
        ((self.reached - self.from.distance(at)) / 2.0).clamp(0.0, 1.0)
    }

    /// Where the lamps are lit from, and how far.
    pub fn power(&self) -> Vec4 {
        self.from.extend(self.reached)
    }

    pub fn gap(&self) -> [Vec4; 2] {
        self.gap
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (enter, light_up).run_if(in_state(AppState::InGame)))
        .add_systems(OnExit(AppState::InGame), |mut light: ResMut<HallLight>| {
            *light = HallLight::default();
        });
}

fn enter(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    camera: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut light: ResMut<HallLight>,
) {
    let (Some(arena), Some(camera)) = (arena, camera) else {
        return;
    };
    let there = light.seen_from(&arena, camera.translation());
    let eased =
        light.inside + (there.inside - light.inside) * (1.0 - (-time.delta_secs() / EASING).exp());
    light.set_if_neq(HallLight {
        inside: if (eased - there.inside).abs() < 0.01 {
            there.inside
        } else {
            eased
        },
        ..there
    });
}

/// The breaker thrown, its relays close one after the other, further and further, and each lights its bank of
/// lamps. Shut off, all go out at once. Who comes later finds it as it is.
fn light_up(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    breakers: Query<(&PropKind, &GlobalTransform, Has<SwitchedOff>)>,
    mut thrown: Local<Option<f32>>,
    mut light: ResMut<HallLight>,
    mut commands: Commands,
) {
    let Some(arena) = arena else {
        return;
    };
    let breaker = breakers.iter().find_map(|(kind, place, is_off)| {
        let at = place.translation();
        (*kind == PropKind::Breaker)
            .then(|| arena.hall(at).map(|hall| (at, is_off, hall)))
            .flatten()
    });
    let Some((at, is_off, hall)) = breaker else {
        *thrown = None;
        return;
    };
    light.from = at;
    if is_off {
        light.reached = 0.0;
        *thrown = Some(0.0);
        return;
    }
    // On since before the player came, or all lit by now.
    let Some(since) = thrown.as_mut() else {
        light.reached = ALL;
        return;
    };
    let before = (*since / RELAY) as u32;
    *since += time.delta_secs();
    let banks = (*since / RELAY) as u32;
    if banks == before {
        return;
    }
    light.reached = BANK * banks as f32;
    let far = hall.room.center - at;
    let away = light.reached - BANK / 2.0;
    if away < 2.0 * far.length() {
        let there = at + far.normalize_or_zero() * away;
        commands.trigger(PlaySound::new(SoundEffect::Relay).at(there));
    } else {
        *thrown = None;
    }
}

/// How deep `depth` and a hall's air are together: how much of the open's air the camera isn't in.
pub(crate) fn closed(depth: Depth, light: &HallLight) -> f32 {
    depth.0.max(light.inside)
}
