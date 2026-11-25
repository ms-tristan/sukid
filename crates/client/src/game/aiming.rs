//! What the local player aims at.
//!
//! The crosshair is in the middle of the screen, but the camera is behind the player's shoulder:
//! the player aims from its eyes at whatever is under the crosshair. The server only gets that
//! direction, and looks from the player's eyes too, so it never depends on the client's camera.

use super::camera::OrbitCamera;
use super::players::LocalPlayer;
use crate::AppState;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::aim::Aim;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropCaster, PropHit};
use sukid_shared::protocol::{PlayerId, Position, Stance};

/// Where the player aims when there's nothing under the crosshair, in meters.
const MAX_AIM_DISTANCE: f32 = 100.0;

/// What the local player could act on, as the server would decide it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Target {
    #[default]
    Nothing,
    /// Within reach.
    Prop(PropHit),
    /// The player already holds a prop.
    Grabbing,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Target>();
    app.add_systems(Update, find_target.run_if(in_state(AppState::InGame)));
}

fn find_target(aiming: Aiming, mut target: ResMut<Target>) {
    target.set_if_neq(aiming.target());
}

/// Works out where the local player aims.
#[derive(SystemParam)]
pub(super) struct Aiming<'w, 's> {
    camera: Query<'w, 's, &'static Transform, With<OrbitCamera>>,
    player: Query<'w, 's, (&'static PlayerId, &'static Position, &'static Stance), LocalPlayer>,
    grabbed: Query<'w, 's, &'static Grabbed>,
    props: PropCaster<'w, 's>,
}

impl Aiming<'_, '_> {
    /// Where the local player aims, if it's in the game.
    pub fn aim(&self) -> Option<Aim> {
        let (camera, eye) = self.viewpoints()?;
        let crosshair = Crosshair::new(camera, eye);
        let point = match self.held_distance() {
            // The held prop follows the crosshair: it must not be what the player aims at.
            Some(distance) => crosshair.point_at_distance(distance),
            None => crosshair.point_on_surface(&self.props),
        };
        Some(Aim::from_direction(point - eye))
    }

    fn target(&self) -> Target {
        if self.held_distance().is_some() {
            return Target::Grabbing;
        }
        // Through the encoded aim: that's the only one the server knows.
        self.viewpoints()
            .zip(self.aim())
            .and_then(|((_, eye), aim)| self.props.target(eye, aim))
            .map_or(Target::Nothing, Target::Prop)
    }

    /// The camera, as it was when the player last saw the crosshair, and the player's eyes.
    fn viewpoints(&self) -> Option<(&Transform, Vec3)> {
        let camera = self.camera.single().ok()?;
        let (_, feet, stance) = self.player.single().ok()?;
        Some((camera, player::eye_position(feet.0, *stance)))
    }

    /// How far from its eyes the player holds a prop, if it does.
    fn held_distance(&self) -> Option<f32> {
        let (id, ..) = self.player.single().ok()?;
        self.grabbed
            .iter()
            .find(|grabbed| grabbed.by == id.0)
            .map(|grabbed| grabbed.distance)
    }
}

/// The line that the crosshair covers, starting next to the player's eyes: what is between the
/// camera and the player isn't aimed at.
struct Crosshair {
    start: Vec3,
    direction: Vec3,
    eye: Vec3,
}

impl Crosshair {
    fn new(camera: &Transform, eye: Vec3) -> Self {
        let direction = *camera.forward();
        let along = (eye - camera.translation).dot(direction).max(0.0);
        Self {
            start: camera.translation + direction * along,
            direction,
            eye,
        }
    }

    /// The first point of the line on a prop or on the floor.
    fn point_on_surface(&self, props: &PropCaster) -> Vec3 {
        let prop = props
            .cast(self.start, self.direction, MAX_AIM_DISTANCE, 0.0)
            .map(|hit| hit.distance);
        let floor = (self.direction.y < 0.0).then(|| -self.start.y / self.direction.y);
        let distance = [prop, floor]
            .into_iter()
            .flatten()
            .fold(MAX_AIM_DISTANCE, f32::min);
        self.start + self.direction * distance.max(0.0)
    }

    /// The point of the line at some distance from the eyes (or the closest to it).
    fn point_at_distance(&self, distance: f32) -> Vec3 {
        let gap = self.start.distance_squared(self.eye);
        let along = ops::sqrt((distance * distance - gap).max(0.0));
        self.start + self.direction * along
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera behind the right shoulder of a player looking towards `-Z`.
    fn crosshair() -> Crosshair {
        let eye = Vec3::Y * 1.6;
        let camera = Transform::from_xyz(0.6, 1.5, 4.0);
        Crosshair::new(&camera, eye)
    }

    #[test]
    fn the_line_starts_next_to_the_eyes() {
        let crosshair = crosshair();
        assert!(crosshair.start.distance(Vec3::new(0.6, 1.5, 0.0)) < 1e-5);
        // A camera ahead of the player doesn't look back.
        let ahead = Transform::from_xyz(0.0, 1.6, -2.0);
        let crosshair = Crosshair::new(&ahead, Vec3::Y * 1.6);
        assert_eq!(crosshair.start, ahead.translation);
    }

    #[test]
    fn held_props_stay_at_their_distance_under_the_crosshair() {
        let crosshair = crosshair();
        let point = crosshair.point_at_distance(2.5);
        assert!((point.distance(crosshair.eye) - 2.5).abs() < 1e-4);
        assert!((point.x - 0.6).abs() < 1e-5 && (point.y - 1.5).abs() < 1e-5);
        // Closer than the line gets: the closest point.
        assert_eq!(crosshair.point_at_distance(0.1), crosshair.start);
    }

    #[test]
    fn the_player_aims_at_the_prop_or_the_floor_under_the_crosshair() {
        use bevy::ecs::system::RunSystemOnce;
        use sukid_shared::props::{PropKind, PropPlugin};
        use sukid_shared::protocol::Orientation;

        let mut app = App::new();
        app.add_plugins(PropPlugin);
        app.world_mut().spawn((
            PropKind::Crate,
            Position(Vec3::new(0.6, 1.5, -5.0)),
            Orientation::default(),
        ));
        app.world_mut().flush();
        let mut point = |camera: Transform| {
            app.world_mut()
                .run_system_once(move |props: PropCaster| {
                    Crosshair::new(&camera, Vec3::Y * 1.6).point_on_surface(&props)
                })
                .unwrap()
        };
        let on_crate = point(Transform::from_xyz(0.6, 1.5, 4.0));
        assert!(
            on_crate.distance(Vec3::new(0.6, 1.5, -4.6)) < 1e-3,
            "{on_crate}"
        );
        let camera = Transform::from_xyz(0.6, 3.0, 4.0);
        let on_floor = point(camera.looking_at(Vec3::new(3.0, 0.0, -3.0), Vec3::Y));
        assert!(
            on_floor.distance(Vec3::new(3.0, 0.0, -3.0)) < 1e-3,
            "{on_floor}"
        );
        let nothing = point(camera.looking_at(Vec3::new(0.6, 9.0, 0.0), Vec3::Y));
        assert!(nothing.length() > 50.0, "{nothing}");
    }
}
