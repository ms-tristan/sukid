//! The swings of the map (see [`sukid_shared::city::Swing`]): a seat on two chains, pushed by the
//! bodies that walk into it, swinging and coming to rest like a pendulum. Only clients move them,
//! each from the bodies it sees: nothing of the rules depends on a swing, and the server knows
//! nothing of it.

use super::city::{CityPart, SurfaceMaker};
use super::materials::material_look;
use super::render::{Lighting, RetroMaterial};
use crate::AppState;
use bevy::prelude::*;
use sukid_shared::city::Swing;
use sukid_shared::player;
use sukid_shared::protocol::{Position, Stance};

/// What pulls a seat back down, in meters per second squared: the world's, not the game's
/// stronger one, which keeps jumps short.
const GRAVITY: f32 = 9.81;
/// How fast a swing slows down on its own, per second.
const DAMPING: f32 = 0.3;
/// How hard a body pushes a seat out of its way, in radians per second squared per meter it is
/// in it.
const PUSH: f32 = 70.0;
/// The furthest a seat swings from hanging straight, in radians.
const MAX_ANGLE: f32 = 1.35;
/// What a second of the simulation is cut into: a frame that took long doesn't throw the seat.
const STEP: f32 = 1.0 / 120.0;

/// A swing, and how it swings: its angle from hanging straight (radians, towards its local `+z`),
/// and how fast that changes.
#[derive(Component, Debug)]
pub(super) struct SwingSeat {
    swing: Swing,
    angle: f32,
    speed: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, swing.run_if(in_state(AppState::InGame)));
}

/// The swings, hanging straight: the seat and its chains, lit as they move.
pub(super) fn spawn(
    swings: &[Swing],
    maker: &mut SurfaceMaker,
    meshes: &mut Assets<Mesh>,
    commands: &mut Commands,
) {
    if swings.is_empty() {
        return;
    }
    let mut look = |name: &str| -> Handle<RetroMaterial> {
        let (tint, texture, _) =
            material_look(name).unwrap_or((Color::WHITE, None, Lighting::Dynamic));
        maker.make(tint, texture, Lighting::Dynamic).material
    };
    let (planks, chains) = (look("planks"), look("metal_grey"));
    for &swing in swings {
        let seat = meshes.add(Cuboid::from_size(swing.seat));
        let chain = meshes.add(Cuboid::new(0.025, swing.length, 0.025));
        let hanging = Transform::from_translation(swing.pivot)
            .with_rotation(Quat::from_rotation_y(swing.yaw));
        commands
            .spawn((
                Name::new("Swing"),
                CityPart,
                DespawnOnExit(AppState::InGame),
                SwingSeat {
                    swing,
                    angle: 0.0,
                    speed: 0.0,
                },
                hanging,
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(seat),
                    MeshMaterial3d(planks.clone()),
                    Transform::from_xyz(0.0, -swing.length, 0.0),
                ));
                for side in [-1.0, 1.0] {
                    let x = side * (swing.seat.x / 2.0 - 0.04).max(0.0);
                    parent.spawn((
                        Mesh3d(chain.clone()),
                        MeshMaterial3d(chains.clone()),
                        Transform::from_xyz(x, -swing.length / 2.0, 0.0),
                    ));
                }
            });
    }
}

/// How fast a seat's swing changes at `angle`, turning at `speed`, with `bodies` around: gravity
/// brings it back, it slows down, and the bodies in its way push it out.
fn acceleration(swing: &Swing, angle: f32, speed: f32, bodies: &[(Vec3, f32)]) -> f32 {
    let turn = Quat::from_rotation_y(swing.yaw);
    let forward = turn * Vec3::Z;
    let seat = swing.pivot
        + turn * Vec3::new(0.0, -swing.length * angle.cos(), swing.length * angle.sin());
    let mut acceleration = -(GRAVITY / swing.length) * angle.sin() - DAMPING * speed;
    for &(feet, height) in bodies {
        if seat.y < feet.y - 0.1 || seat.y > feet.y + height {
            continue;
        }
        let flat = (seat - feet).with_y(0.0);
        let along = flat.dot(forward);
        let across = (flat - forward * along).length();
        let reach = player::RADIUS + swing.seat.z / 2.0;
        if across > swing.seat.x / 2.0 + player::RADIUS || along.abs() > reach {
            continue;
        }
        // Out of the body's way, the side it is on.
        let away = if along >= 0.0 { 1.0 } else { -1.0 };
        acceleration += away * (reach - along.abs()) * PUSH;
    }
    acceleration
}

/// Swings the seats, pushed by the bodies around them (players, creatures, props).
fn swing(
    time: Res<Time>,
    bodies: Query<(&Position, Option<&Stance>)>,
    mut seats: Query<(&mut SwingSeat, &mut Transform)>,
) {
    let left = time.delta_secs().min(0.25);
    let near: Vec<(Vec3, f32)> = bodies
        .iter()
        .map(|(feet, stance)| {
            let height = stance.map_or(player::HEIGHT, |stance| player::body_height(*stance));
            (feet.0, height)
        })
        .collect();
    for (mut seat, mut transform) in &mut seats {
        let around: Vec<(Vec3, f32)> = near
            .iter()
            .copied()
            .filter(|(feet, _)| feet.distance(seat.swing.pivot) < seat.swing.length + 3.0)
            .collect();
        if around.is_empty() && seat.angle.abs() < 1e-3 && seat.speed.abs() < 1e-3 {
            continue;
        }
        let mut remaining = left;
        while remaining > 0.0 {
            let dt = remaining.min(STEP);
            remaining -= dt;
            let swing = seat.swing;
            let a = acceleration(&swing, seat.angle, seat.speed, &around);
            seat.speed += a * dt;
            seat.angle = (seat.angle + seat.speed * dt).clamp(-MAX_ANGLE, MAX_ANGLE);
            if seat.angle.abs() >= MAX_ANGLE {
                seat.speed *= -0.3;
            }
        }
        transform.rotation =
            Quat::from_rotation_y(seat.swing.yaw) * Quat::from_rotation_x(-seat.angle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swing() -> Swing {
        Swing {
            pivot: Vec3::new(0.0, 2.4, 0.0),
            yaw: 0.0,
            length: 1.8,
            seat: Vec3::new(0.5, 0.05, 0.25),
        }
    }

    /// Where a swing is after `seconds`, from rest, with a body standing at `feet`.
    fn after(seconds: f32, feet: Option<Vec3>) -> (f32, f32) {
        let swing = swing();
        let bodies: Vec<(Vec3, f32)> = feet.map(|f| (f, player::HEIGHT)).into_iter().collect();
        let (mut angle, mut speed) = (0.0_f32, 0.0_f32);
        for _ in 0..(seconds / STEP) as usize {
            speed += acceleration(&swing, angle, speed, &bodies) * STEP;
            angle = (angle + speed * STEP).clamp(-MAX_ANGLE, MAX_ANGLE);
        }
        (angle, speed)
    }

    #[test]
    fn a_swing_alone_hangs_still() {
        assert_eq!(after(2.0, None), (0.0, 0.0));
    }

    #[test]
    fn a_body_in_its_way_pushes_the_seat_out_of_it() {
        // Standing just behind the seat (towards -z): the seat goes forward, towards +z.
        let (angle, _) = after(0.3, Some(Vec3::new(0.0, 0.0, -0.3)));
        assert!(angle > 0.1, "{angle}");
        // In front of it: backwards.
        let (angle, _) = after(0.3, Some(Vec3::new(0.0, 0.0, 0.3)));
        assert!(angle < -0.1, "{angle}");
    }

    #[test]
    fn a_pushed_swing_comes_back_to_rest() {
        let swing = swing();
        let (mut angle, mut speed) = (0.8_f32, 0.0_f32);
        for _ in 0..(30.0 / STEP) as usize {
            speed += acceleration(&swing, angle, speed, &[]) * STEP;
            angle += speed * STEP;
        }
        assert!(angle.abs() < 0.01 && speed.abs() < 0.01, "{angle} {speed}");
    }
}
