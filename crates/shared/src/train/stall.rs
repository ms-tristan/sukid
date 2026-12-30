//! The merchant's car (see [`super::CarKind::Merchant`]): what is for sale behind its windows, which one a
//! player aims at, and what a government telephone answers.
//!
//! The goods aren't props yet: they're a list on the car ([`Stall`]), standing where its layout says
//! ([`StallLayout`]), so nothing takes them through the glass. Bought with robots' parts, one is a prop once the
//! merchant has handed it over (see the server's `trains/merchant.rs`).

use super::{Block, CarDoors, CarPlace, Side};
use crate::arena::Arena;
use crate::items::ItemKind;
use crate::player;
use crate::props::PropKind;
use crate::upgrades::Upgrade;
use avian3d::prelude::Collider;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

/// How long the merchant takes to hand over what it sold, in seconds.
pub const HANDOVER: f32 = 3.2;
/// How long the end of it takes, for what is set on the platform: it waits before that while someone stands there.
pub const SET_DOWN: f32 = 1.1;
/// How far from where it is set nobody may stand, in meters.
const CLEAR: f32 = 1.0;
/// How many goods stand on the floor of its freight bay, the first of all: the others are on shelves.
pub const FREIGHT: usize = 2;
/// How much bigger than itself a good is to who aims at it, in meters.
const MARGIN: f32 = 0.06;
/// Items taller than this don't stand on a shelf, in meters.
const LONG: f32 = 0.5;

/// Where things are in the merchant's car, in its frame. Its windows are on its right side.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StallLayout {
    /// The feet of its goods, those of its freight bay first (see [`FREIGHT`]).
    pub stands: Vec<Vec3>,
    /// Where it sets what it hands over, on its foot: what was on a shelf on its tray, the rest on the platform
    /// in front of where it stood, as far out as this.
    pub tray: Vec3,
    pub apron: f32,
    /// The merchant itself, for who shoots at it.
    pub keeper: Block,
}

/// What the merchant is at.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Stage {
    /// It brings its car up, pumping, its shutters shut.
    #[default]
    Coming,
    Open,
    Leaving,
    /// Shot: its car shuts and leaves by itself.
    Broken,
}

/// Something for sale, and how many robots' parts it costs.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct Good {
    pub kind: PropKind,
    pub price: u16,
}

/// On the merchant's car.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Reflect)]
pub struct Stall {
    /// Which merchant it is: one is repaired, or replaced, after each that was shot.
    pub look: u8,
    pub stage: Stage,
    /// What is on each of its stands (see [`StallLayout::stands`]).
    pub goods: Vec<Option<Good>>,
    /// The stand of the one it is handing over.
    pub handing: Option<u8>,
    /// How many times it refused who hadn't enough parts, wrapping: each is seen and heard.
    pub refused: u8,
    /// And how many times it was shot.
    pub hits: u8,
}

/// Which way a prop of `kind` is turned for sale: what is long lies along the car.
fn turn(kind: PropKind) -> Quat {
    let size = kind.definition().shape.size();
    if kind.item().is_some() && size.y > LONG {
        Quat::from_rotation_z(FRAC_PI_2)
    } else if size.z > size.x {
        Quat::from_rotation_y(FRAC_PI_2)
    } else {
        Quat::IDENTITY
    }
}

/// The place of the middle of a prop of `kind` standing at `foot`, turned as it is for sale.
fn standing(kind: PropKind, foot: Vec3) -> Transform {
    let turn = turn(kind);
    let size = (turn * kind.definition().shape.size()).abs();
    Transform::from_translation(foot + Vec3::Y * size.y / 2.0).with_rotation(turn)
}

impl Stall {
    /// What is on the `stand`th stand, and its place in the car's frame.
    pub fn good(&self, layout: &StallLayout, stand: usize) -> Option<(Good, Transform)> {
        let good = (*self.goods.get(stand)?)?;
        Some((good, standing(good.kind, *layout.stands.get(stand)?)))
    }

    /// The place, in the car's frame, where what is on the `stand`th stand is handed over.
    pub fn given(&self, layout: &StallLayout, stand: usize) -> Option<(Good, Transform)> {
        let good = (*self.goods.get(stand)?)?;
        let foot = match stand < FREIGHT {
            true => layout.stands.get(stand)?.with_z(layout.apron),
            false => layout.tray,
        };
        Some((good, standing(good.kind, foot)))
    }

    /// Whether what is handed over by the car at `place`, bought `since` seconds ago, waits for whoever stands where
    /// it is set down (`feet`, in the world).
    ///
    /// The server's clock stops for it, and clients' too: they show it come out.
    pub fn is_waiting(
        &self,
        place: CarPlace,
        since: f32,
        mut feet: impl Iterator<Item = Vec3>,
    ) -> bool {
        let Some(stand) = self.handing.map(usize::from) else {
            return false;
        };
        let layout = place.kind.layout().stall.as_ref();
        let to = layout.and_then(|layout| self.given(layout, stand));
        stand < FREIGHT
            && since >= HANDOVER - SET_DOWN
            && to.is_some_and(|(_, to)| {
                let to = place.to_world(to.translation).xz();
                feet.any(|feet| feet.xz().distance(to) < CLEAR)
            })
    }

    /// The good a player whose eyes are at `eye`, aiming along `direction` (a unit vector), would buy, and how
    /// far it is: through the open windows of the car at `place`, within reach.
    ///
    /// The server decides with this, and clients show the player what it would decide.
    pub fn aimed(
        &self,
        arena: &Arena,
        (place, doors): (CarPlace, CarDoors),
        eye: Vec3,
        direction: Vec3,
    ) -> Option<(usize, f32)> {
        let layout = place.kind.layout().stall.as_ref()?;
        if self.stage != Stage::Open || doors.side(Side::Right) < 1.0 {
            return None;
        }
        // Who stands on its roof sees nothing of it.
        let outside = place.to_local(eye).z > layout.tray.z;
        let wall = arena.raycast(eye, direction, player::REACH);
        (0..self.goods.len())
            .filter(|&stand| outside && self.handing != Some(stand as u8))
            .filter_map(|stand| {
                let (good, at) = self.good(layout, stand)?;
                let size = good.kind.definition().shape.size() + 2.0 * MARGIN;
                let (distance, _) = Collider::cuboid(size.x, size.y, size.z).cast_ray(
                    place.to_world(at.translation),
                    place.rotation() * at.rotation,
                    eye,
                    direction,
                    player::REACH,
                    true,
                )?;
                Some((stand, distance))
            })
            .filter(|&(_, distance)| wall.is_none_or(|wall| distance < wall))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    }
}

/// How far a shot from `origin` along `direction` (a unit vector) goes before it hits the merchant of the car
/// at `place`, within `range`: through its window, and through its shutters.
pub fn hits_keeper(place: CarPlace, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
    let Block { center, size } = place.kind.layout().stall.as_ref()?.keeper;
    Collider::cuboid(size.x, size.y, size.z)
        .cast_ray(
            place.to_world(center),
            place.rotation(),
            origin,
            direction,
            range,
            true,
        )
        .map(|(distance, _)| distance)
}

/// How many robots' parts what the merchant sells costs. None of what it never has.
// shortcut: guesses, until the user has played with them; a zombie leaves one part.
pub const fn price(kind: PropKind) -> Option<u16> {
    use crate::pickups::PickupKind;
    Some(match kind {
        PropKind::Item(ItemKind::Spray(_)) => 1,
        PropKind::Pickup(PickupKind::Ammo | PickupKind::FirstAid) => 2,
        PropKind::Item(ItemKind::Hammer) => 3,
        PropKind::Horn => 5,
        PropKind::Headlamp | PropKind::Side => 6,
        PropKind::Item(ItemKind::Pistol) => 8,
        PropKind::Pump => 10,
        PropKind::Battery => 24,
        PropKind::Item(ItemKind::Rifle) => 15,
        PropKind::Engine => 30,
        PropKind::Upgrade(Upgrade::QuietFeet) => 8,
        PropKind::Upgrade(Upgrade::StrongArms) => 10,
        PropKind::Upgrade(Upgrade::BigBattery) => 12,
        PropKind::Upgrade(Upgrade::Armour) => 15,
        _ => return None,
    })
}

/// What is heard in a government telephone off its hook; hung up, it has none.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Tone {
    Ringing,
    /// The merchant is on its way.
    Answered,
    Busy,
}
