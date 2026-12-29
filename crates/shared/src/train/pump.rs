//! The pump a crew drives its train with until it has an engine, a part set on a handcar's deck or on a metro
//! car's floor as an engine is on its mount: whoever stands at an end of it, holding its handle, pushes the car the
//! way it faces, towards the other end. A second one, across from the first, adds its strength to the way the car
//! goes: the pump is geared to the wheels.

use avian3d::prelude::Collider;
use bevy::math::Vec3;

use super::CarPlace;

/// Where its handles are, either side of its pivot along the car, in meters.
const HANDLES: f32 = 0.8;
/// What is reached of a handle, as it goes up and down.
const HANDLE: Vec3 = Vec3::new(0.5, 0.9, 1.1);
/// How far a hand reaches it, in meters: from beside it, not from the other end of the deck.
const REACH: f32 = 1.7;
/// How far from the pivot, along the car, one stands at an end of it, in meters.
const STANDS: f32 = 0.6;

/// Which way a player aboard the car at `place` pushes it by its pump, if one is there and within reach: towards
/// its front (1) or its rear (-1). It stands at `feet`, in the car's frame, its eyes at `eye`, aiming along
/// `direction` (a unit vector), both in the world.
///
/// The server decides with this, and clients show with it what can be done.
pub fn pushes(place: &CarPlace, feet: Vec3, eye: Vec3, direction: Vec3) -> Option<f32> {
    let pivot = place.kind.layout().pump?;
    let along = feet.x - pivot.x;
    if along.abs() < STANDS {
        return None;
    }
    let handle = place.to_world(pivot + Vec3::X * HANDLES * along.signum());
    Collider::cuboid(HANDLE.x, HANDLE.y, HANDLE.z)
        .cast_ray(handle, place.rotation(), eye, direction, REACH, true)
        .map(|_| -along.signum())
}
