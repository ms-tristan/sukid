//! A light that passes a train's car in the mist, as the lamp of a way out of the tunnel does: it comes in by the
//! windows alone, crosses the car in beams, and who hangs on at a window stands in them. `retro.wesl` works it out
//! for every pixel, what it lands on as what it crosses. There is one at most, and only the main menu has it (see
//! `title`): nothing of it is paid for in game.

use bevy::prelude::*;
use sukid_shared::city::tunnel::car;
use sukid_shared::train::{self, CarDoors, CarPlace};

/// How many panes a side of a car has, its windows' and its doors'.
const PANES: usize = 12;

#[derive(Resource)]
pub(super) struct Beam {
    /// The car it passes, its doors shut.
    pub car: CarPlace,
    /// Where it is, in the car's frame: on its right.
    pub at: Vec3,
    pub color: Vec3,
    /// How wide it shines along the car: the tangent of the angle where it ends.
    pub spread: f32,
    /// How thick the mist is: how much of the light it shows, per meter.
    pub mist: f32,
}

/// It as retro.wesl's `Beam`.
pub(super) fn data(beam: Option<&Beam>) -> [Vec4; 4 + PANES] {
    let mut data = [Vec4::ZERO; 4 + PANES];
    let Some(Beam {
        car: place,
        at,
        color,
        spread,
        mist,
    }) = beam
    else {
        return data;
    };
    let right = train::panes(CarDoors::default())
        .map(|(_, pane)| pane)
        .filter(|pane| pane.center.z > 0.0 && pane.size.z < pane.size.x);
    let mut wall = f32::MAX;
    for (to, pane) in data[4..].iter_mut().zip(right) {
        let (middle, half) = (pane.center.truncate(), pane.size.truncate() / 2.0);
        *to = middle.extend(half.x).extend(half.y);
        wall = wall.min(pane.center.z);
    }
    let (sin, cos) = place.yaw.sin_cos();
    data[0] = place.to_world(*at).extend(*spread);
    data[1] = color.extend(*mist);
    data[2] = place.position.extend(wall);
    data[3] = Vec4::new(cos, sin, car::LENGTH / 2.0, car::HEIGHT);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_in_by_every_window_of_the_side() {
        let beam = Beam {
            car: CarPlace::default(),
            at: Vec3::new(0.0, 3.0, 3.0),
            color: Vec3::ONE,
            spread: 1.0,
            mist: 0.1,
        };
        let data = data(Some(&beam));
        assert!(data[4..].iter().all(|pane| pane.z > 0.0 && pane.w > 0.0));
        let windows = train::panes(CarDoors::default())
            .filter(|(_, pane)| pane.center.z > 0.0 && pane.size.z < pane.size.x);
        assert_eq!(windows.count(), PANES);
        assert!(data[2].w > 1.0 && data[2].w < car::WIDTH / 2.0);
    }
}
