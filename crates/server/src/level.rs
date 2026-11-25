//! What the arena contains when the server starts.

use crate::props::PropSpawn;
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use sukid_shared::items::ItemKind;
use sukid_shared::props::PropKind;

/// A prop of the level.
struct Placement {
    kind: PropKind,
    /// Where its center is.
    position: Vec3,
    /// How it's turned around the vertical axis, in radians.
    yaw: f32,
    /// How it lies, before being turned.
    pose: Pose,
}

enum Pose {
    Upright,
    /// Fallen forwards.
    OnFront,
    /// Fallen sideways.
    OnSide,
}

impl Placement {
    const fn new(kind: PropKind, position: Vec3, yaw: f32) -> Self {
        Self {
            kind,
            position,
            yaw,
            pose: Pose::Upright,
        }
    }

    /// An item, lying on its largest side.
    const fn item(item: ItemKind, position: Vec3, yaw: f32) -> Self {
        let pose = match item {
            ItemKind::Bat | ItemKind::Hammer => Pose::OnFront,
            ItemKind::Blaster => Pose::OnSide,
        };
        Self {
            kind: PropKind::Item(item),
            position,
            yaw,
            pose,
        }
    }

    fn orientation(&self) -> Quat {
        let pose = match self.pose {
            Pose::Upright => Quat::IDENTITY,
            Pose::OnFront => Quat::from_rotation_x(-FRAC_PI_2),
            Pose::OnSide => Quat::from_rotation_z(FRAC_PI_2),
        };
        Quat::from_rotation_y(self.yaw) * pose
    }
}

/// Players appear on a 4 m circle around the center: the props are placed further away.
const PLACEMENTS: &[Placement] = &[
    // In front of the center (-Z): a pyramid of crates to knock down.
    Placement::new(PropKind::Crate, Vec3::new(-0.9, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.0, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.9, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(-0.45, 1.2, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.45, 1.2, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.0, 2.0, -9.0), 0.0),
    // On the right (+X): barrels, barely light enough to be lifted.
    Placement::new(PropKind::Barrel, Vec3::new(9.0, 0.5, -1.5), 0.0),
    Placement::new(PropKind::Barrel, Vec3::new(9.0, 0.5, 0.0), 0.0),
    Placement::new(PropKind::Barrel, Vec3::new(9.0, 0.5, 1.5), 0.0),
    Placement::new(PropKind::Barrel, Vec3::new(10.2, 0.5, 0.0), 0.0),
    // On the left (-X): balls and planks.
    Placement::new(PropKind::Ball, Vec3::new(-8.0, 0.3, -2.0), 0.0),
    Placement::new(PropKind::Ball, Vec3::new(-8.0, 0.3, 0.0), 0.0),
    Placement::new(PropKind::Ball, Vec3::new(-8.0, 0.3, 2.0), 0.0),
    Placement::new(PropKind::Plank, Vec3::new(-10.0, 0.04, -1.0), 0.3),
    Placement::new(PropKind::Plank, Vec3::new(-10.0, 0.04, 1.5), FRAC_PI_2),
    // Behind (+Z): heavy crates, to drag or to climb on, and a block too heavy to move by hand.
    Placement::new(PropKind::HeavyCrate, Vec3::new(-3.0, 0.55, 10.0), FRAC_PI_4),
    Placement::new(PropKind::HeavyCrate, Vec3::new(0.0, 0.55, 10.0), 0.0),
    Placement::new(PropKind::SteelBlock, Vec3::new(4.0, 0.45, 10.0), 0.2),
    // Items: more than an inventory can hold.
    Placement::item(ItemKind::Bat, Vec3::new(-3.0, 0.06, -6.5), 0.4),
    Placement::item(ItemKind::Hammer, Vec3::new(-1.0, 0.09, -6.5), -0.3),
    Placement::item(ItemKind::Blaster, Vec3::new(1.0, 0.06, -6.5), 1.0),
    Placement::item(ItemKind::Bat, Vec3::new(3.0, 0.06, -6.5), 0.8),
    Placement::item(ItemKind::Blaster, Vec3::new(6.5, 0.06, 4.0), -0.5),
    Placement::item(ItemKind::Hammer, Vec3::new(-6.5, 0.09, 4.0), 0.0),
    // On top of a heavy crate.
    Placement::item(ItemKind::Blaster, Vec3::new(0.0, 1.17, 10.0), 0.6),
];

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands) {
    for placement in PLACEMENTS {
        let spawn = PropSpawn {
            orientation: placement.orientation(),
            ..PropSpawn::new(placement.kind, placement.position)
        };
        commands.spawn(spawn.bundle());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::arena::HALF_EXTENT;
    use sukid_shared::inventory::SLOT_COUNT;

    #[test]
    fn props_are_inside_the_arena_and_above_the_floor() {
        for Placement { kind, position, .. } in PLACEMENTS {
            let limit = HALF_EXTENT - kind.definition().shape.bounding_radius();
            assert!(position.x.abs() < limit && position.z.abs() < limit);
            assert!(position.y > 0.0, "{kind:?}");
        }
    }

    #[test]
    fn every_prop_can_be_tested() {
        for kind in PropKind::all() {
            let placed = PLACEMENTS.iter().any(|placement| placement.kind == kind);
            assert!(placed, "{kind:?}");
        }
        let items = PLACEMENTS
            .iter()
            .filter(|placement| placement.kind.item().is_some());
        assert!(items.count() > SLOT_COUNT);
    }
}
