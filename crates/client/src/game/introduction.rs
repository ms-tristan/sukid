//! The hoist of the introduction (see `sukid_shared::introduction`): four cables hold the car by its
//! sills, and pay out, rumbling, as it is set down; once it stands, they let it go and wind up.

use super::draw_distance::DrawDistance;
use super::models::{self, ModelStyle, PartAssets};
use super::trains::effects_gain;
use crate::AppState;
use crate::audio::{HOIST, SPATIAL_SCALE, distance_volume, play_loop};
use crate::settings::Settings;
use bevy::audio::{SpatialScale, Volume};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::{RAIL_TOP, car};
use sukid_shared::introduction::{BEAMS, CAR};
use sukid_shared::train::CarPlace;

/// Where the cables come down: along the car from its middle, and beside it.
const CABLES: [Vec2; 4] = [
    Vec2::new(-7.5, -1.62),
    Vec2::new(7.5, -1.62),
    Vec2::new(-7.5, 1.62),
    Vec2::new(7.5, 1.62),
];
/// How high up the car they hold it: under its floor, in meters.
const SILL: f32 = car::FLOOR - 0.1;
/// How far under the beams their hooks stay once wound up, and how fast they get there, in meters
/// and meters per second.
const WOUND: f32 = 0.8;
const WINDING: f32 = 0.7;
/// How long the hoist is still heard after the car last moved, in seconds.
const RUN_ON: f32 = 0.2;

/// The models of a hook, and of a cable a meter long, up from it.
#[derive(Resource)]
struct HoistModels([Vec<PartAssets>; 2]);

impl FromWorld for HoistModels {
    fn from_world(world: &mut World) -> Self {
        Self([models::hook(), models::cable()].map(|parts| models::prepare(parts, world)))
    }
}

/// The hoist: its sound, and how high its hooks are over the floor.
#[derive(Component)]
struct Hoist {
    hooks: f32,
    /// How long it has stood still, in seconds.
    still: f32,
}

#[derive(Component)]
struct Hook;

#[derive(Component)]
struct Cable;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<HoistModels>();
    app.add_systems(
        Update,
        (rig, wind)
            .chain()
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

fn rig(
    arena: Res<Arena>,
    old: Query<Entity, With<Hoist>>,
    models: Res<HoistModels>,
    assets: Res<AssetServer>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    if !arena.is_changed() && !old.is_empty() {
        return;
    }
    for old in &old {
        commands.entity(old).despawn();
    }
    let [hook_model, cable_model] = &models.0;
    let style = ModelStyle::default();
    let at = Transform::from_translation(site.at(Vec3::X * CAR))
        .with_rotation(Quat::from_rotation_y(site.yaw(0.0)));
    let hoist = commands
        .spawn((
            Name::new("Hoist"),
            Hoist {
                hooks: BEAMS - WOUND,
                still: RUN_ON,
            },
            DespawnOnExit(AppState::InGame),
            at,
            Visibility::default(),
            DrawDistance::of_size(4.0),
            AudioPlayer::<AudioSource>(assets.load(HOIST)),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(0.0))
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE)),
        ))
        .id();
    for cable in CABLES {
        let hook = commands
            .spawn((
                ChildOf(hoist),
                Hook,
                Transform::from_xyz(cable.x, BEAMS - WOUND, cable.y),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, hook, hook_model, &style);
        let cable = commands
            .spawn((
                ChildOf(hook),
                Cable,
                Transform::from_scale(Vec3::new(1.0, WOUND, 1.0)),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, cable, cable_model, &style);
    }
}

/// How high over its track the car hangs, `at` how far it is from standing there: not once it does.
fn hung(at: Vec3) -> Option<f32> {
    (at.xz().length() < 1.0 && at.y > 0.01).then_some(at.y)
}

/// Brings the hooks to the car while it hangs, or back up; heard while the car moves.
#[allow(clippy::type_complexity)]
fn wind(
    time: Res<Time>,
    arena: Res<Arena>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    cars: Query<&CarPlace>,
    mut hoist: Query<(&mut Hoist, Option<&mut AudioSink>)>,
    mut hooks: Query<&mut Transform, (With<Hook>, Without<Cable>)>,
    mut cables: Query<&mut Transform, With<Cable>>,
) {
    let (Some(site), Ok((mut hoist, sink))) = (arena.introduction(), hoist.single_mut()) else {
        return;
    };
    let stands = site.at(Vec3::new(CAR, RAIL_TOP, 0.0));
    let hanging = cars.iter().find_map(|place| hung(place.position - stands));
    let top = BEAMS - WOUND;
    let dt = time.delta_secs();
    let to = match hanging {
        Some(height) => RAIL_TOP + height + SILL,
        None => (hoist.hooks + WINDING * dt).min(top),
    };
    hoist.still = if (to - hoist.hooks).abs() > 1e-4 {
        0.0
    } else {
        hoist.still + dt
    };
    hoist.hooks = to;
    for mut hook in &mut hooks {
        hook.translation.y = to;
    }
    for mut cable in &mut cables {
        cable.scale.y = BEAMS - to;
    }
    if let (Some(mut sink), Some(listener)) = (sink, listener) {
        let heard = match hoist.still < RUN_ON {
            true => distance_volume(listener.translation(), stands),
            false => 0.0,
        };
        play_loop(&mut sink, effects_gain(&settings, &global) * heard, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hooks_hold_the_car_only_while_it_hangs() {
        assert_eq!(hung(Vec3::new(0.02, 2.0, 0.0)), Some(2.0));
        assert_eq!(hung(Vec3::ZERO), None);
        // Pushed away along its track, whatever the slope.
        assert_eq!(hung(Vec3::new(-6.0, 0.3, 0.0)), None);
    }
}
