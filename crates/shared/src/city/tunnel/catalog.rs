//! The modules of the game, by name: their files are built into both binaries, so a network made
//! of them is the same on every machine.

use std::sync::LazyLock;

use bevy::math::{Quat, Vec2, Vec3};
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use serde::{Deserialize, Serialize};

use super::{Portal, Stretch};
use crate::city::{Element, Part, PartShape};
use crate::map::Map;

/// How far a junction's branch is from its main line when it leaves the module: two shells and a
/// pillar of earth between them.
pub const BRANCH_OFFSET: f32 = 9.0;

/// Where a module's track leads, which its portals say: what a network can join it to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Course {
    /// Straight on.
    Straight,
    /// A bend of 45°, wide, to the left (a quarter turn in two).
    GentleLeft,
    GentleRight,
    /// A quarter turn, tight.
    BendLeft,
    BendRight,
    /// Straight on, and a branch that leaves it to the left and goes on beside it,
    /// [`BRANCH_OFFSET`] meters aside, also straight on: a network bends it away from there.
    JunctionLeft,
    JunctionRight,
    /// The track ends at a buffer stop: no way out. A rail that ends inside a module ends where
    /// a train's front stops.
    DeadEnd,
    /// Straight on, past a platform.
    Station,
    /// Straight on, under a gate that has to be opened (see [`crate::gate`]).
    Gate,
    /// Where a network begins: the track ends in a depot, whose players wake under it (see
    /// [`crate::introduction`]).
    Introduction,
}

impl Course {
    /// The yaws its exits face (out of the module), its entry facing `-x`, in no order.
    pub fn exits(self) -> &'static [f32] {
        match self {
            Self::Straight | Self::Station | Self::Gate => &[0.0],
            Self::GentleLeft => &[FRAC_PI_4],
            Self::GentleRight => &[-FRAC_PI_4],
            Self::BendLeft => &[FRAC_PI_2],
            Self::BendRight => &[-FRAC_PI_2],
            Self::JunctionLeft | Self::JunctionRight => &[0.0, 0.0],
            Self::DeadEnd | Self::Introduction => &[],
        }
    }

    /// What the editor calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Straight => "Straight",
            Self::GentleLeft => "Gentle bend, left",
            Self::GentleRight => "Gentle bend, right",
            Self::BendLeft => "Bend, left",
            Self::BendRight => "Bend, right",
            Self::JunctionLeft => "Junction, left",
            Self::JunctionRight => "Junction, right",
            Self::DeadEnd => "Dead end",
            Self::Station => "Station",
            Self::Gate => "Gate",
            Self::Introduction => "Introduction",
        }
    }
}

macro_rules! modules {
    ($($kind:ident: $name:literal, $course:ident, $label:literal;)*) => {
        /// A tunnel module of the game, by name (see [`super`]).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum ModuleKind {
            $($kind,)*
        }

        impl ModuleKind {
            /// Every one, in the order of the editor's drawer.
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            /// The name of its file, `tunnels/<name>.ron`.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => $name,)*
                }
            }

            /// Where its track leads.
            pub const fn course(self) -> Course {
                match self {
                    $(Self::$kind => Course::$course,)*
                }
            }

            /// What the editor calls it.
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$kind => $label,)*
                }
            }

            pub(super) fn file(self) -> &'static str {
                Self::FILES[self as usize]
            }

            /// Every module's file, in the order of [`Self::ALL`]: what the protocol's identity
            /// is made of, as a client and a server must build the same tunnels from them.
            pub const FILES: &[&str] = &[
                $(include_str!(concat!("../../../tunnels/", $name, ".ron")),)*
            ];
        }
    };
}

modules! {
    StraightShort: "straight_short", Straight, "Straight, 20 m";
    StraightLong: "straight_long", Straight, "Straight, 40 m, a relay cabinet";
    StraightWorn: "straight_worn", Straight, "Straight, 20 m, worn and wet";
    StraightBrick: "straight_brick", Straight, "Straight, 40 m, old brick";
    GentleLeft: "gentle_left", GentleLeft, "Gentle bend left";
    GentleLeftWorn: "gentle_left_worn", GentleLeft, "Gentle bend left, worn";
    GentleRight: "gentle_right", GentleRight, "Gentle bend right";
    GentleRightWorn: "gentle_right_worn", GentleRight, "Gentle bend right, worn";
    BendLeft: "bend_left", BendLeft, "Bend left";
    BendLeftBrick: "bend_left_brick", BendLeft, "Bend left, old brick";
    BendRight: "bend_right", BendRight, "Bend right";
    BendRightBrick: "bend_right_brick", BendRight, "Bend right, old brick";
    JunctionLeft: "junction_left", JunctionLeft, "Junction, branch left";
    JunctionLeftWorn: "junction_left_worn", JunctionLeft, "Junction, branch left, worn";
    JunctionRight: "junction_right", JunctionRight, "Junction, branch right";
    JunctionRightWorn: "junction_right_worn", JunctionRight, "Junction, branch right, worn";
    DeadEndBuffer: "dead_end_buffer", DeadEnd, "Dead end, buffer stop";
    DeadEndRubble: "dead_end_rubble", DeadEnd, "Dead end, caved in";
    DeadEndBricked: "dead_end_bricked", DeadEnd, "Dead end, bricked up";
    StationSide: "station_side", Station, "Station, side platform";
    StationAbandoned: "station_abandoned", Station, "Station, abandoned";
    StationExit: "station_exit", Station, "Station, stairs to the surface";
    StationExitEnd: "station_exit_end", Station, "Station, stairs at its east end, a canopy";
    Gate: "gate", Gate, "Gate, a keeper's hut";
    Introduction: "introduction", Introduction, "Introduction, a depot over a shelter";
}

impl ModuleKind {
    /// Its file, as a map: what the editor opens.
    pub fn map(self) -> &'static Map {
        static MAPS: LazyLock<Vec<Map>> = LazyLock::new(|| {
            ModuleKind::ALL
                .iter()
                .map(|kind| {
                    Map::from_ron(kind.file()).unwrap_or_else(|error| {
                        // The tests read every module: this is a build that skipped them.
                        bevy::log::error!("the tunnel module {} is broken: {error}", kind.name());
                        Map::empty(Vec2::splat(10.0))
                    })
                })
                .collect()
        });
        &MAPS[self as usize]
    }

    /// What it is made of, in its own coordinates: its entry portal at the origin, facing `-x`.
    pub fn parts(self) -> impl Iterator<Item = &'static Part> {
        self.map()
            .elements
            .iter()
            .filter_map(|element| match element {
                Element::Part(part) => Some(part),
                _ => None,
            })
    }

    /// Where it meets other modules, in its own coordinates.
    pub fn portals(self) -> Vec<Portal> {
        self.parts()
            .filter(|part| part.shape == PartShape::Portal)
            .map(|part| Portal {
                at: part.at,
                yaw: part.yaw,
            })
            .collect()
    }

    /// The box around everything it is made of, in its own coordinates: its least and greatest
    /// corners.
    pub fn extent(self) -> (Vec3, Vec3) {
        static EXTENTS: LazyLock<Vec<(Vec3, Vec3)>> = LazyLock::new(|| {
            ModuleKind::ALL
                .iter()
                .map(|kind| {
                    kind.parts()
                        .flat_map(|part| {
                            let (center, half, yaw) = part.bounds();
                            let turned = Quat::from_rotation_y(yaw);
                            (0..8).map(move |i| {
                                let corner = Vec3::new(
                                    if i & 1 == 0 { -half.x } else { half.x },
                                    if i & 2 == 0 { -half.y } else { half.y },
                                    if i & 4 == 0 { -half.z } else { half.z },
                                );
                                center + turned * corner
                            })
                        })
                        .fold((Vec3::MAX, Vec3::MIN), |(min, max), p| {
                            (min.min(p), max.max(p))
                        })
                })
                .collect()
        });
        EXTENTS[self as usize]
    }

    /// Whether stairs lead from it up to the surface, through an opening of the ground (see
    /// [`PartShape::Opening`]): it must lie under a terrain, as deep as they rise.
    pub fn reaches_the_surface(self) -> bool {
        self.parts()
            .any(|part| matches!(part.shape, PartShape::Opening { .. }))
    }

    /// The paths of its track, in its own coordinates.
    pub fn rails(self) -> Vec<Stretch> {
        self.parts().filter_map(Part::rail).collect()
    }
}
