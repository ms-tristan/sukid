//! Spray where water falls: puffs of mist thrown up at the foot of a waterfall (see
//! [`sukid_shared::city::Water`]), sprites of [`super::effects`] like smoke. The river's rapids
//! themselves flow in their texture.

use super::camera::Viewer;
use super::effects::Effects;
use crate::AppState;
use bevy::prelude::*;
use sukid_shared::arena::Arena;

/// How many puffs a fall throws up a second, for each 10 m of its width.
const PUFFS_PER_SECOND: f32 = 9.0;
/// Farther than this from the camera, nobody sees the spray, in meters.
const SEEN: f32 = 260.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        spray
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

/// Throws up the puffs each fall owes since the last frame.
fn spray(
    time: Res<Time>,
    arena: Res<Arena>,
    camera: Option<Single<&GlobalTransform, With<Viewer>>>,
    mut owed: Local<Vec<f32>>,
    mut effects: Effects,
) {
    let Some(camera) = camera else {
        return;
    };
    let eye = camera.translation();
    let falls: Vec<_> = arena
        .waters()
        .iter()
        .filter(|water| water.falls())
        .collect();
    owed.resize(falls.len(), 0.0);
    for (water, owed) in falls.into_iter().zip(owed.iter_mut()) {
        let foot = water.outlet();
        if foot.distance(eye) > SEEN {
            *owed = 0.0;
            continue;
        }
        *owed += time.delta_secs() * PUFFS_PER_SECOND * (water.size.z / 10.0).max(1.0);
        let side = Quat::from_rotation_y(water.yaw) * Vec3::Z;
        while *owed >= 1.0 {
            *owed -= 1.0;
            effects.mist(foot, side, water.size.z / 2.0);
        }
    }
}
