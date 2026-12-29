//! The hoist of the introduction (see `sukid_shared::introduction`): four hooks at the end of their cables, which
//! the server moves to what they take, by its corners; heard, rumbling, while they move.

use super::draw_distance::DrawDistance;
use super::models::{self, ModelStyle, PartAssets};
use super::trains::effects_gain;
use crate::AppState;
use crate::audio::{HOIST, WorldLoop, distance_volume};
use crate::settings::Settings;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::introduction::{BEAMS, HOIST as MIDDLE, Hooks};

/// Which side of the middle each cable comes down on: along the track, and across it.
const CABLES: [Vec2; 4] = [
    Vec2::new(-1.0, -1.0),
    Vec2::new(1.0, -1.0),
    Vec2::new(-1.0, 1.0),
    Vec2::new(1.0, 1.0),
];
/// How quickly the hooks shown catch up with the server's, and open or close on what they take, per second.
const FOLLOWS: f32 = 12.0;
const CLOSES: f32 = 2.5;
/// How long the hoist is still heard after its hooks last moved, in seconds.
const RUN_ON: f32 = 0.2;

/// The models of a hook, and of a cable a meter long, up from it.
#[derive(Resource)]
struct HoistModels([Vec<PartAssets>; 2]);

impl FromWorld for HoistModels {
    fn from_world(world: &mut World) -> Self {
        Self([models::hook(), models::cable()].map(|parts| models::prepare(parts, world)))
    }
}

/// The hoist: its sound, and its hooks as they are shown.
#[derive(Component, Default)]
struct Hoist {
    hooks: Hooks,
    /// How long it has stood still, in seconds.
    still: f32,
}

/// A hook, and which side of the middle it is on (see [`CABLES`]).
#[derive(Component)]
struct Hook(Vec2);

#[derive(Component)]
struct Cable(Vec2);

/// Where the cable or the hook on a side is, from the middle, its hooks held apart by `arms`.
fn corner(side: Vec2, arms: [Vec2; 2]) -> Vec2 {
    arms[0] * side.x + arms[1] * side.y
}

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
    let at = Transform::from_translation(site.at(Vec3::X * MIDDLE))
        .with_rotation(Quat::from_rotation_y(site.yaw(0.0)));
    let hoist = commands
        .spawn((
            Name::new("Hoist"),
            Hoist {
                still: RUN_ON,
                ..default()
            },
            DespawnOnExit(AppState::InGame),
            at,
            Visibility::default(),
            DrawDistance::of_size(4.0),
            WorldLoop::new(assets.load(HOIST)),
        ))
        .id();
    for side in CABLES {
        let hook = commands
            .spawn((
                ChildOf(hoist),
                Hook(side),
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, hook, hook_model, &style);
        let cable = commands
            .spawn((
                ChildOf(hook),
                Cable(side),
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, cable, cable_model, &style);
    }
}

/// Shows the hooks where the server has them, each at the end of its cable; heard while they move.
#[allow(clippy::type_complexity)]
fn wind(
    time: Res<Time>,
    arena: Res<Arena>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    moved: Query<&Hooks>,
    mut hoist: Query<(&mut Hoist, &mut WorldLoop)>,
    mut hooks: Query<(&Hook, &mut Transform), Without<Cable>>,
    mut cables: Query<(&Cable, &mut Transform)>,
) {
    let (Some(site), Ok((mut hoist, mut world_loop)), Some(to)) = (
        arena.introduction(),
        hoist.single_mut(),
        moved.iter().next(),
    ) else {
        return;
    };
    let dt = time.delta_secs();
    let left = to.at.distance(hoist.hooks.at);
    hoist.still = if left > 1e-3 { 0.0 } else { hoist.still + dt };
    let at = hoist.hooks.at.lerp(to.at, 1.0 - (-FOLLOWS * dt).exp());
    let closer = 1.0 - (-CLOSES * dt).exp();
    let arms = [0, 1].map(|arm| hoist.hooks.arms[arm].lerp(to.arms[arm], closer));
    hoist.hooks = Hooks { at, arms };
    let middle = at - Vec3::X * MIDDLE;
    let hook = |side: Vec2| middle + corner(side, arms).extend(0.0).xzy();
    for (&Hook(side), mut transform) in &mut hooks {
        transform.translation = hook(side);
    }
    for (&Cable(side), mut transform) in &mut cables {
        // From where it comes out of the beams, whatever its hook leans to.
        let up = corner(side, Hooks::default().arms).extend(BEAMS).xzy() - hook(side);
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, up.normalize_or(Vec3::Y));
        transform.scale.y = up.length();
    }
    if let Some(listener) = listener {
        let heard = match hoist.still < RUN_ON {
            true => distance_volume(listener.translation(), site.at(at)),
            false => 0.0,
        };
        world_loop.set(effects_gain(&settings, &global) * heard, 1.0);
    }
}
