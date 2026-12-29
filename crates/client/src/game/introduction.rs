//! The hoist of the introduction (see `sukid_shared::introduction`): four cables hold the pallet by its
//! edges, and pay out, rumbling, as it is set down; once it lies, they let it go and wind up.

use super::draw_distance::DrawDistance;
use super::models::{self, ModelStyle, PartAssets};
use super::trains::effects_gain;
use crate::AppState;
use crate::audio::{HOIST, WorldLoop, distance_volume};
use crate::settings::Settings;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::RAIL_TOP;
use sukid_shared::introduction::{BEAMS, CAR, Levers};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;

/// Where the cables come down: along the pallet from its middle, and beside it.
const CABLES: [Vec2; 4] = [
    Vec2::new(-1.2, -1.26),
    Vec2::new(1.2, -1.26),
    Vec2::new(-1.2, 1.26),
    Vec2::new(1.2, 1.26),
];
/// How far under its middle they hold it, in meters.
const SILL: f32 = -0.08;
/// How far from where their hooks are a pallet is still in them, in meters: not one carried by under them.
const HELD: f32 = 0.3;
/// How far under the beams their hooks stay once wound up, and how fast they get there, in meters
/// and meters per second.
const WOUND: f32 = 0.8;
const WINDING: f32 = 0.7;
/// How long the hoist is still heard after the pallet last moved, in seconds.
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
            WorldLoop::new(assets.load(HOIST)),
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

/// How high over the rails the pallet hangs, `at` how far its middle is from them there: not once it lies.
fn hung(at: Vec3) -> Option<f32> {
    (at.xz().length() < 1.0 && at.y > 0.01).then_some(at.y)
}

/// Brings the hooks to the pallet while it hangs, or back up; heard while it moves.
#[allow(clippy::type_complexity)]
fn wind(
    time: Res<Time>,
    arena: Res<Arena>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    pallets: Query<(&PropKind, &Position)>,
    levers: Query<&Levers>,
    mut hoist: Query<(&mut Hoist, &mut WorldLoop)>,
    mut hooks: Query<&mut Transform, (With<Hook>, Without<Cable>)>,
    mut cables: Query<&mut Transform, With<Cable>>,
) {
    let (Some(site), Ok((mut hoist, mut world_loop))) = (arena.introduction(), hoist.single_mut())
    else {
        return;
    };
    let stands = site.at(Vec3::new(CAR, RAIL_TOP, 0.0));
    let is_let_down = levers.iter().any(|levers| levers.is_pulled(1));
    let hanging = (pallets.iter())
        .filter(|(kind, _)| **kind == PropKind::Pallet)
        .find_map(|(_, at)| hung(at.0 - stands))
        .filter(|height| !is_let_down || (RAIL_TOP + height + SILL - hoist.hooks).abs() < HELD);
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
    if let Some(listener) = listener {
        let heard = match hoist.still < RUN_ON {
            true => distance_volume(listener.translation(), stands),
            false => 0.0,
        };
        world_loop.set(effects_gain(&settings, &global) * heard, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hooks_hold_the_pallet_only_while_it_hangs() {
        assert_eq!(hung(Vec3::new(0.02, 2.0, 0.0)), Some(2.0));
        assert_eq!(hung(Vec3::ZERO), None);
        // Taken away along the track.
        assert_eq!(hung(Vec3::new(-6.0, 0.3, 0.0)), None);
    }
}
