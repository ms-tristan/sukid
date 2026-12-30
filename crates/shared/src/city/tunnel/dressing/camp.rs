//! Where the track ends, someone camped: a bunk along the wall, crates, a lantern left on, and what they
//! didn't take along. It is what a branch is worth the trip for.

use super::*;
use crate::city::tunnel::HALF_WIDTH;
use crate::decorations::DecorationKind;

/// How far along a dead end its bunk is, its lantern, what it lights, and its crates: before where a train
/// stops, beside it.
const BUNK: f32 = 3.6;
const LANTERN: f32 = 5.2;
const HAUL: f32 = 6.3;
const SUPPLY: f32 = 7.2;
const CRATES: f32 = 8.6;

/// What is worth the trip, one of these a camp: never a battery, which are where a crew can count on them.
const HAULS: [PropKind; 5] = [
    PropKind::Barrel,
    PropKind::Item(ItemKind::Pistol),
    PropKind::Item(ItemKind::Rifle),
    PropKind::Decoration(DecorationKind::TeddyBear),
    PropKind::Decoration(DecorationKind::StandingLamp),
];

impl Dressing {
    /// `gates`: the one whose power the sealed gate needs, whose string of bulbs leads there (see [`super::gate`]).
    pub(super) fn of_a_dead_end(seed: u64, gates: bool) -> Self {
        let mut dressing = Self::bare(true, seed);
        dressing.camp(gates);
        dressing
    }

    /// Along the wall its lamps are on, clear of the track.
    fn camp(&mut self, gates: bool) {
        let at = |x: f32, out: f32| Vec3::new(x, 0.0, out - HALF_WIDTH);
        let bunk = at(BUNK, 0.6);
        self.furniture(FixtureKind::Garages, "shelter/bunk 1", bunk, FRAC_PI_2);
        let crates = at(CRATES, 0.75);
        let group = self.one_of(&["crate stack 1", "crate stack 5", "crate stack 2"]);
        self.furniture(FixtureKind::Shop, group, crates, 0.0);
        // On a box.
        let stand = at(LANTERN, 0.4);
        self.block(stand + Vec3::Y * 0.2, Vec3::splat(0.4), Material::Planks);
        let lantern = stand + Vec3::Y * 0.51;
        self.boxed(lantern, Vec3::new(0.12, 0.18, 0.12), Material::Bulb);
        for up in [-0.1, 0.1] {
            let plate = lantern + Vec3::Y * up;
            self.boxed(plate, Vec3::new(0.16, 0.03, 0.16), Material::MetalDark);
        }
        self.lamp(
            lantern + Vec3::new(0.0, 0.25, 0.25),
            LampKind::Bulb,
            60_000.0,
            4.0,
        );
        if gates {
            // A radio, which still plays, beside it.
            let radio = at(LANTERN + 0.45, 0.4);
            self.block(radio + Vec3::Y * 0.2, Vec3::splat(0.4), Material::Planks);
            let radio = radio + Vec3::Y * 0.5;
            self.boxed(radio, Vec3::new(0.34, 0.2, 0.16), Material::WoodDark);
            self.boxed(
                radio + Vec3::new(0.05, 0.0, 0.085),
                Vec3::new(0.16, 0.12, 0.01),
                Material::Fabric,
            );
            self.part(radio, 0.0, PartShape::Sound(AmbientSound::Radio));
            // What is worth the dark behind the gate.
            self.find(PropKind::Item(ItemKind::Pistol), at(HAUL, 0.8), 0.4);
            self.find(PropKind::Pickup(PickupKind::Ammo), at(SUPPLY, 0.6), 1.1);
            return;
        }
        let haul = self.one_of(&HAULS);
        self.find(haul, at(HAUL, 0.8), 0.4);
        let supply = self.one_of(&[PickupKind::Ammo, PickupKind::FirstAid]);
        self.find(PropKind::Pickup(supply), at(SUPPLY, 0.6), 1.1);
    }
}
