//! Which props the city contains when the server starts.

use crate::props::PropSpawn;
use crate::restock::Restocks;
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use sukid_shared::arena;
use sukid_shared::city::{DROP_LEDGE_TOP, DROP_TOWER_TOP};
use sukid_shared::items::ItemKind;
use sukid_shared::pickups::PickupKind;
use sukid_shared::props::PropKind;

/// A prop of the level.
struct Placement {
    kind: PropKind,
    /// Where its center is, relative to the place it's part of (see [`PLAYGROUND`], [`SPAWN_KIT`]).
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
            ItemKind::Pistol | ItemKind::Rifle => Pose::OnSide,
        };
        Self {
            kind: PropKind::Item(item),
            position,
            yaw,
            pose,
        }
    }

    /// Supplies, lying flat.
    const fn pickup(pickup: PickupKind, position: Vec3, yaw: f32) -> Self {
        Self::new(PropKind::Pickup(pickup), position, yaw)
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

/// In the middle of the square: every prop of the game.
const PLAYGROUND: &[Placement] = &[
    // In front of the center (-Z): a pyramid of crates to knock down.
    Placement::new(PropKind::Crate, Vec3::new(-0.9, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.0, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.9, 0.4, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(-0.45, 1.2, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.45, 1.2, -9.0), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(0.0, 2.0, -9.0), 0.0),
    // On the right (+X): red barrels, barely light enough to be lifted, that go off when shot.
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
    Placement::item(ItemKind::Pistol, Vec3::new(1.0, 0.03, -6.5), 1.0),
    Placement::item(ItemKind::Bat, Vec3::new(3.0, 0.06, -6.5), 0.8),
    Placement::item(ItemKind::Rifle, Vec3::new(5.0, 0.035, -6.5), 0.2),
    Placement::item(ItemKind::Pistol, Vec3::new(6.5, 0.03, 4.0), -0.5),
    Placement::item(ItemKind::Rifle, Vec3::new(6.5, 0.035, -4.0), 1.3),
    Placement::item(ItemKind::Hammer, Vec3::new(-6.5, 0.09, 4.0), 0.0),
    // On top of a heavy crate.
    Placement::item(ItemKind::Pistol, Vec3::new(0.0, 1.13, 10.0), 0.6),
    // Supplies: they come back a while after being taken.
    Placement::pickup(PickupKind::Ammo, Vec3::new(5.5, 0.11, 6.0), 0.3),
    Placement::pickup(PickupKind::Ammo, Vec3::new(-2.0, 0.11, -12.0), -0.2),
    Placement::pickup(PickupKind::FirstAid, Vec3::new(-5.5, 0.07, 6.0), -0.4),
    Placement::pickup(PickupKind::FirstAid, Vec3::new(2.0, 0.07, -12.0), 0.5),
];

/// On top of the drop tower (see `sukid_shared::city`), by its east edge: something to push onto
/// whoever stands on the dark stone below.
const DROP_TOWER: &[Placement] = &[
    Placement::new(PropKind::SteelBlock, Vec3::new(1.1, 0.45, 0.8), 0.0),
    Placement::new(PropKind::HeavyCrate, Vec3::new(1.3, 0.55, -0.9), 0.0),
    Placement::new(PropKind::Barrel, Vec3::new(-0.5, 0.5, -1.2), 0.0),
    Placement::item(ItemKind::Hammer, Vec3::new(-1.0, 0.09, 0.5), 0.3),
];

/// On the drop tower's ledge, by its east edge: a heavy crate to drag down onto oneself from below,
/// and a barrel to pull down.
const DROP_LEDGE: &[Placement] = &[
    Placement::new(PropKind::HeavyCrate, Vec3::new(0.8, 0.55, 0.3), 0.0),
    Placement::new(PropKind::Barrel, Vec3::new(0.9, 0.5, -1.0), 0.0),
];

/// Around each spawn point, to have something to play with before reaching the square. Nothing is
/// on the spawn point itself.
const SPAWN_KIT: &[Placement] = &[
    Placement::item(ItemKind::Bat, Vec3::new(-1.5, 0.06, -3.5), 0.4),
    Placement::item(ItemKind::Hammer, Vec3::new(0.0, 0.09, -3.5), -0.3),
    Placement::item(ItemKind::Pistol, Vec3::new(1.5, 0.03, -3.5), 1.0),
    Placement::pickup(PickupKind::Ammo, Vec3::new(-2.5, 0.11, 2.5), 0.4),
    Placement::pickup(PickupKind::FirstAid, Vec3::new(2.5, 0.07, 2.5), -0.3),
    Placement::new(PropKind::Crate, Vec3::new(3.5, 0.4, -4.5), 0.0),
    Placement::new(PropKind::Crate, Vec3::new(3.5, 1.2, -4.5), 0.3),
    Placement::new(PropKind::Barrel, Vec3::new(-3.5, 0.5, -4.5), 0.0),
    Placement::new(PropKind::Ball, Vec3::new(-4.5, 0.3, -2.0), 0.0),
    Placement::new(PropKind::HeavyCrate, Vec3::new(4.5, 0.55, 3.5), 0.0),
];

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands) {
    for (origin, placement) in placements() {
        let spawn = PropSpawn {
            orientation: placement.orientation(),
            ..PropSpawn::new(placement.kind, origin + placement.position)
        };
        let restocks = Restocks::of(&spawn);
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(restocks) = restocks {
            prop.insert(restocks);
        }
    }
}

/// Every prop of the level, and the place its position is relative to.
fn placements() -> impl Iterator<Item = (Vec3, &'static Placement)> {
    let square = Vec3::Y * arena::ground(Vec3::ZERO);
    let playground = PLAYGROUND.iter().map(move |placement| (square, placement));
    let kits = arena::spawn_points()
        .flat_map(|spawn| SPAWN_KIT.iter().map(move |placement| (spawn, placement)));
    let tower = DROP_TOWER
        .iter()
        .map(|placement| (DROP_TOWER_TOP, placement));
    let ledge = DROP_LEDGE
        .iter()
        .map(|placement| (DROP_LEDGE_TOP, placement));
    playground.chain(kits).chain(tower).chain(ledge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::inventory::SLOT_COUNT;
    use sukid_shared::player::RADIUS;

    #[test]
    fn props_are_reachable_and_above_the_ground() {
        for (origin, placement) in placements() {
            let kind = placement.kind;
            let position = origin + placement.position;
            // Where a player can stand, nothing of the city is in the way.
            let feet = position.with_y(arena::ground(position));
            assert_eq!(arena::clamp(feet), feet, "{kind:?} at {position}");
            assert!(position.y > feet.y, "{kind:?} at {position}");
        }
    }

    #[test]
    fn players_do_not_appear_inside_props() {
        for placement in SPAWN_KIT {
            let distance = Vec2::new(placement.position.x, placement.position.z).length();
            let radius = placement.kind.definition().shape.bounding_radius();
            assert!(distance > radius + 2.0 * RADIUS, "{:?}", placement.kind);
        }
    }

    #[test]
    fn every_prop_can_be_tested() {
        for kind in PropKind::all() {
            let placed = PLAYGROUND.iter().any(|placement| placement.kind == kind);
            assert!(placed, "{kind:?}");
        }
        let items = PLAYGROUND
            .iter()
            .filter(|placement| placement.kind.item().is_some());
        assert!(items.count() > SLOT_COUNT);
    }
}
