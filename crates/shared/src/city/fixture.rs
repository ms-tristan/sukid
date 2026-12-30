//! Fixtures: the buildings and street furniture modelled in Blender and built into the game.
//!
//! A fixture's model is drawn by the client (`models/fixtures/<name>.glb`). What the rules need of
//! it, its colliders, doors, lamps, perches and sounds, is its [`Layout`] (`fixtures/<name>.ron` in
//! this crate). Both files are written by the same Blender script (`tools/blender/fixtures/`),
//! from the same numbers: the walls players bump into are the walls they see.

use std::sync::LazyLock;

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use super::{AmbientSound, Fixture, LampKind, Part};
use crate::doors::DoorStyle;

/// How many times bigger than the numbers they were designed with the fixtures are built (the
/// kit's `SCALE`): their models and layouts are written at this size, and the doors' leaves
/// (see [`crate::doors::DoorStyle::size`]) follow it.
pub const FIXTURE_SCALE: f32 = 1.15;

/// What a fixture is used for: where the editor's drawer lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FixtureGroup {
    /// A building, often one to enter.
    Building,
    /// Furniture, most of it the streets': lamps, benches, signs, a mirror.
    Street,
    /// What stands in a yard: a playground, a car, a shed.
    Yard,
    /// Trees, rocks, snow.
    Nature,
    /// Scenery beyond the limits of a map, never reached.
    Backdrop,
    /// What a metro's tunnels are fitted with: lamps, signals, buffer stops.
    Metro,
}

macro_rules! fixtures {
    ($($kind:ident: $name:literal, $group:ident, $label:literal, $hint:literal;)*) => {
        /// A fixture of the game, by name (see the module's documentation).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum FixtureKind {
            $($kind,)*
        }

        impl FixtureKind {
            /// Every one, in the order of the editor's drawer.
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            /// The name of its files.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => $name,)*
                }
            }

            pub const fn group(self) -> FixtureGroup {
                match self {
                    $(Self::$kind => FixtureGroup::$group,)*
                }
            }

            /// What the editor calls it.
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$kind => $label,)*
                }
            }

            /// What the editor says of it.
            pub const fn hint(self) -> &'static str {
                match self {
                    $(Self::$kind => $hint,)*
                }
            }

            fn layout_file(self) -> &'static str {
                match self {
                    $(Self::$kind => include_str!(concat!("../../fixtures/", $name, ".ron")),)*
                }
            }

            fn pieces_file(self) -> &'static str {
                match self {
                    $(Self::$kind => include_str!(concat!("../../fixtures/", $name, ".parts.ron")),)*
                }
            }
        }
    };
}

fixtures! {
    PanelBlock: "panel_block", Building, "Panel block",
        "A four-storey block of 1962: entrance 1 climbs to the roof, three of its flats are open.";
    Garages: "garages", Building, "Garages",
        "Eight garages built into a slope, a shelter under it (through garage 3's pit). Put it on the terrain's grid.";
    BoilerHouse: "boiler_house", Building, "Boiler house",
        "The boiler house: its hall, a catwalk, the coal store, a fire escape to the roof, the 40 m chimney.";
    Shop: "shop", Building, "Shop",
        "\"Produkty\": a glass front under red neon, counters, the back store; its roof is reached from the dumpster.";
    MilitiaPost: "militia_post", Building, "Militia post",
        "The traffic militia's glazed post, the barrier across the road (south of it) and the closed road.";
    Univermag: "univermag", Building, "Department store",
        "The \"Zarya\": three floors of shops round a nave under a glass vault, a metro station's stairs in its floor.";
    Substation: "substation", Building, "Substation",
        "A humming brick transformer box, its doors locked.";
    Tunnel: "tunnel", Building, "Tunnel",
        "The road tunnel into the mountain, closed by a rockfall. Dig the ground under it, raise it beside.";
    StreetLamp: "street_lamp", Street, "Street lamp",
        "A concrete pole with a sodium lamp reaching over the road (its front).";
    BusStop: "bus_stop", Street, "Bus stop",
        "A concrete shelter with a mosaic, a bench and its sign.";
    Kiosk: "kiosk", Street, "Kiosk",
        "A newspaper kiosk, closed for the night.";
    PhoneBooth: "phone_booth", Street, "Phone booth",
        "A street telephone in a red booth.";
    Memorial: "memorial", Street, "War memorial",
        "An obelisk, its red star, the eternal flame.";
    PipeRun: "pipe_run", Street, "Heating pipes",
        "12 m of insulated heating pipes on posts, walked on by the bold.";
    PipeArch: "pipe_arch", Street, "Pipes over a road",
        "The heating pipes crossing a road 5 m up.";
    RoadSign: "road_sign", Street, "Road sign",
        "A speed limit and the settlement's name.";
    Bench: "bench", Street, "Bench",
        "A park bench, green slats on concrete feet.";
    ConcreteFence: "concrete_fence", Street, "Concrete fence",
        "Three panels of the patterned concrete fence, 12 m.";
    WoodenFence: "wooden_fence", Street, "Wooden fence",
        "8 m of grey planks, some missing.";
    FireBarrel: "fire_barrel", Street, "Fire barrel",
        "A fire burning in a steel drum.";
    Mirror: "mirror", Street, "Mirror",
        "A full-length mirror against the wall behind it, a lamp over it: it shows who looks in it, and breaks.";
    Rocket: "rocket", Yard, "Rocket",
        "The playground's climbing rocket.";
    Swings: "swings", Yard, "Swings",
        "Two swings on an A-frame.";
    PullUpBar: "pull_up_bar", Yard, "Pull-up bar",
        "A bar for pull-ups and a ladder of bars.";
    HockeyBox: "hockey_box", Yard, "Hockey box",
        "A rink of plank boards, 24 x 12 m, its nets.";
    Bins: "bins", Yard, "Rubbish bins",
        "Three containers on a concrete pad.";
    Clothesline: "clothesline", Yard, "Clothesline",
        "Laundry frozen stiff between two posts.";
    Snowman: "snowman", Yard, "Snowman",
        "A snowman with a bucket for a hat.";
    Pine: "pine", Nature, "Pine",
        "A tall pine of the taiga.";
    Fir: "fir", Nature, "Fir",
        "A young fir, dense to the ground.";
    Birch: "birch", Nature, "Birch",
        "A bare birch.";
    Rocks: "rocks", Nature, "Rocks",
        "Boulders in the snow.";
    FarBlocks: "far_blocks", Backdrop, "Far blocks",
        "The town's blocks down the valley, their windows lit: beyond the limits only.";
    Ridge: "ridge", Backdrop, "Mountain ridge",
        "A ridge of rock and snow, beyond the limits.";
    TunnelLamp: "tunnel_lamp", Metro, "Tunnel lamp",
        "A caged bulkhead lamp, its back on a wall, facing its front. True to size.";
    TunnelLampDead: "tunnel_lamp_dead", Metro, "Tunnel lamp (dead)",
        "A bulkhead lamp gone out: dark glass, no light.";
    TrackSignal: "track_signal", Metro, "Track signal",
        "A signal beside a track, its red lens towards the trains coming (its -x).";
    BufferStop: "buffer_stop", Metro, "Buffer stop",
        "A buffer stop across a track along its +x, braced back to the rails.";
}

impl FixtureKind {
    /// What the rules need of it.
    pub fn layout(self) -> &'static Layout {
        static LAYOUTS: LazyLock<Vec<Layout>> = LazyLock::new(|| {
            FixtureKind::ALL
                .iter()
                .map(|kind| {
                    ron::from_str(kind.layout_file()).unwrap_or_else(|error| {
                        // The tests read every layout: this is a build that skipped them.
                        bevy::log::error!("the layout of {} is broken: {error}", kind.name());
                        Layout::default()
                    })
                })
                .collect()
        });
        &LAYOUTS[self as usize]
    }

    /// Which of the models of its parts is what shines in it, if it isn't a box: the client's tests
    /// check it against their materials.
    pub const fn shining_model(self) -> Option<u16> {
        match self {
            Self::Shop => Some(0),
            Self::TunnelLamp => Some(3),
            Self::BufferStop => Some(4),
            Self::TrackSignal => Some(6),
            _ => None,
        }
    }

    /// The fixture piece by piece, in its own coordinates (see [`Part`]).
    pub fn pieces(self) -> &'static Pieces {
        static PIECES: LazyLock<Vec<Pieces>> = LazyLock::new(|| {
            FixtureKind::ALL
                .iter()
                .map(|kind| {
                    ron::from_str(kind.pieces_file()).unwrap_or_else(|error| {
                        // The tests read every file: this is a build that skipped them.
                        bevy::log::error!("the parts of {} are broken: {error}", kind.name());
                        Pieces::default()
                    })
                })
                .collect()
        });
        &PIECES[self as usize]
    }

    /// Whether some of its parts are models (see [`crate::city::PartShape::Model`]): the
    /// client then has a file of them.
    pub fn has_part_models(self) -> bool {
        self.pieces()
            .parts
            .iter()
            .any(|part| matches!(part.shape, crate::city::PartShape::Model { .. }))
    }
}

/// A fixture piece by piece (`fixtures/<name>.parts.ron`, written with its layout): its parts in
/// its own coordinates, and the groups they are in, as paths of the model's functions that made
/// them (`flat 2/sofa`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Pieces {
    pub groups: Vec<String>,
    pub parts: Vec<Part>,
}

impl Fixture {
    /// The fixture broken apart: its parts where they stand once it stands where it does, on
    /// ground `ground` meters high. Each part is in the group named `name` (the fixture itself)
    /// or in one of its groups under it (`Shop/wall 3`), which `groups`, the map's, gains if it
    /// doesn't have them.
    pub fn broken_apart(&self, ground: f32, name: &str, groups: &mut Vec<String>) -> Vec<Part> {
        let pieces = self.kind.pieces();
        let mut number = |path: String| {
            let index = match groups.iter().position(|group| *group == path) {
                Some(index) => index,
                None => {
                    groups.push(path);
                    groups.len() - 1
                }
            };
            u16::try_from(index + 1).unwrap_or(0)
        };
        let root = number(name.to_owned());
        let inner: Vec<u16> = pieces
            .groups
            .iter()
            .map(|group| number(format!("{name}/{group}")))
            .collect();
        let pivot = Vec3::new(self.at.x, ground + self.height, self.at.y);
        pieces
            .parts
            .iter()
            .map(|part| {
                let group = match part.group {
                    0 => root,
                    n => inner.get(usize::from(n) - 1).copied().unwrap_or(root),
                };
                Part {
                    group,
                    ..part.placed(pivot, self.yaw)
                }
            })
            .collect()
    }
}

/// A box of a fixture's layout, in its own coordinates (meters, y up, its origin where the map
/// places it), turned by `yaw` around the vertical axis.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Piece {
    pub center: Vec3,
    pub size: Vec3,
    #[serde(default)]
    pub yaw: f32,
}

/// A sloping slab of a fixture's layout (see [`crate::city::Solid::Slope`]): `size` is its length
/// (along local x, which it rises along by `rise`), thickness and width.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Slope {
    pub center: Vec3,
    pub size: Vec3,
    #[serde(default)]
    pub yaw: f32,
    pub rise: f32,
}

/// A lamp of a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Lamp {
    pub at: Vec3,
    pub kind: LampKind,
    /// As bright as a street lamp at 350,000.
    pub intensity: f32,
    /// It lights nothing further, in meters.
    pub range: f32,
}

/// A door of a fixture: where it hangs (see [`crate::doors::Doorway`]).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Hinge {
    pub hinge: Vec3,
    pub yaw: f32,
    pub style: DoorStyle,
    #[serde(default)]
    pub locked: bool,
    /// Hung the other way round (see [`crate::doors::Doorway::reverse`]).
    #[serde(default)]
    pub reverse: bool,
}

/// A sound a fixture makes, where it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Emitter {
    pub at: Vec3,
    pub sound: AmbientSound,
}

/// What the rules need of a fixture, in its own coordinates.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Layout {
    /// The box around everything it draws.
    pub min: Vec3,
    pub max: Vec3,
    /// What stops bodies, props and shots.
    #[serde(default)]
    pub solids: Vec<Piece>,
    /// What stops bodies alone (see [`super::Frame::clips`]).
    #[serde(default)]
    pub clips: Vec<Piece>,
    /// Flights of stairs, as bodies walk them.
    #[serde(default)]
    pub slopes: Vec<Slope>,
    #[serde(default)]
    pub lamps: Vec<Lamp>,
    #[serde(default)]
    pub doors: Vec<Hinge>,
    #[serde(default)]
    pub perches: Vec<Vec3>,
    #[serde(default)]
    pub sounds: Vec<Emitter>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player;

    #[test]
    fn every_layout_is_read_and_sound() {
        for &kind in FixtureKind::ALL {
            let layout: Layout = ron::from_str(kind.layout_file())
                .unwrap_or_else(|error| panic!("{}: {error}", kind.name()));
            assert!(layout.min.cmple(layout.max).all(), "{kind:?}");
            assert!(layout.max.y > 0.0, "{kind:?} stands on the ground, upwards");
            for piece in layout.solids.iter().chain(&layout.clips) {
                assert!(piece.size.cmpgt(Vec3::ZERO).all(), "{kind:?}: {piece:?}");
                assert!(piece.center.is_finite() && piece.yaw.is_finite());
            }
            for lamp in &layout.lamps {
                assert!(lamp.intensity > 0.0 && lamp.range > 0.0, "{kind:?}");
            }
            assert_eq!(FixtureKind::ALL[kind as usize], kind);
        }
    }

    #[test]
    fn every_fixture_has_its_parts() {
        for &kind in FixtureKind::ALL {
            let pieces: Pieces = ron::from_str(kind.pieces_file())
                .unwrap_or_else(|error| panic!("{}: {error}", kind.name()));
            assert!(!pieces.parts.is_empty(), "{kind:?}");
            for part in &pieces.parts {
                assert!(part.is_sound(), "{kind:?}: {part:?}");
                assert!(usize::from(part.group) <= pieces.groups.len(), "{kind:?}");
                if let crate::city::PartShape::Model { fixture, .. } = part.shape {
                    assert_eq!(fixture, kind, "a model of another fixture");
                }
            }
        }
    }

    #[test]
    fn doors_hang_inside_their_fixture() {
        for &kind in FixtureKind::ALL {
            let layout = kind.layout();
            for door in &layout.doors {
                let size = door.style.size();
                let top = door.hinge.y + size.y;
                assert!(top <= layout.max.y + 1e-3, "{kind:?}: {door:?}");
                assert!(door.hinge.y >= layout.min.y - player::HEIGHT);
            }
        }
    }
}
