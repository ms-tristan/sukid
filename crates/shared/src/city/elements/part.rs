//! Parts: a fixture broken apart, piece by piece, for a map editor to move, turn and size each of
//! them on its own (a wall, a window's frame, a door, a lamp, the box that stops bodies around a
//! swing).
//!
//! A part stands where its middle is in the world, whatever the ground under it: the parts of a
//! building stay together on a slope. It is drawn and solid from the same numbers, as a fixture
//! is: a solid box is both what is seen and what stops bodies. What a fixture draws without
//! colliding (a tube, letters) and what collides without being drawn (the hull around a swing)
//! are parts of their own. Nothing of it is an entity: the server bakes the colliders into the
//! city's, the client merges what is drawn with the rest of the scenery.

use bevy::math::{Quat, Vec2, Vec3, Vec4};
use bevy::transform::components::Transform;
use serde::{Deserialize, Serialize};

use super::Build;
use crate::city::builder::{CityBuilder, Group};
use crate::city::tunnel::{self, Portal, Stretch};
use crate::city::{
    AmbientSound, FixtureKind, Hinge, LampKind, MAX_CHAIN, Mark, Material, Model, Swing, Water,
};
use crate::doors::DoorStyle;

/// The biggest a part can be along any side, in meters: a map is a few hundred meters wide.
pub const MAX_PART_SIZE: f32 = 1_000.0;

/// A piece of a map (see the module's documentation).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// The group it belongs to, by its place in the map's groups (see
    /// [`crate::map::Map::groups`]), counted from 1: 0 for none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub group: u16,
    /// Where its middle is in the world, in meters: for a door, the foot of its hinged edge.
    pub at: Vec3,
    /// How far it is turned around the vertical axis through `at`, in radians.
    #[serde(default)]
    pub yaw: f32,
    pub shape: PartShape,
}

/// What a part is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PartShape {
    /// A box of a material (some faces of another one, or hidden), tipped forward and rolled
    /// sideways by `tilt` (radians, before its yaw), solid if it says so and isn't tilted.
    Box {
        size: Vec3,
        material: Material,
        #[serde(default, skip_serializing_if = "Faces::are_plain")]
        faces: Faces,
        #[serde(default, skip_serializing_if = "is_zero_vec2")]
        tilt: Vec2,
        #[serde(default, skip_serializing_if = "is_false")]
        solid: bool,
    },
    /// What stops without being drawn: bodies, props and shots, or bodies alone (a clip).
    Collider {
        size: Vec3,
        #[serde(default, skip_serializing_if = "is_false")]
        clip: bool,
    },
    /// A flight of stairs as bodies walk it (see [`crate::city::Solid::Slope`]): `size` is its
    /// length (along its yaw, which it rises along by `rise`), thickness and width.
    Slope { size: Vec3, rise: f32 },
    /// One of a fixture's models of what isn't a box (a tube, a cylinder, letters), around its
    /// middle: `size` is the box around it, which `scale` stretches along each side.
    Model {
        fixture: FixtureKind,
        index: u16,
        size: Vec3,
        #[serde(default = "ones", skip_serializing_if = "is_ones")]
        scale: Vec3,
    },
    /// A door hung at `at` (the foot of its hinged edge), closed along the part's yaw.
    Door {
        style: DoorStyle,
        #[serde(default)]
        locked: bool,
        #[serde(default)]
        reverse: bool,
    },
    /// A lamp of the city (see [`crate::city::Canvas::light`]).
    Lamp {
        kind: LampKind,
        intensity: f32,
        range: f32,
        /// Failing: its light comes and goes (see [`crate::city::Canvas::flickering_light`]).
        #[serde(default, skip_serializing_if = "is_false")]
        flicker: bool,
    },
    /// Water flowing along the part's yaw, deadly (see [`Water`]): `size` is its length, depth
    /// and width, `at` the middle of its surface, which drops by `drop` along its length.
    Water { size: Vec3, drop: f32, speed: f32 },
    /// A seat hanging `length` below the part's place (the middle of its bar), its bar along the
    /// part's yaw: bodies push it (see [`Swing`]).
    Swing { length: f32, seat: Vec3 },
    /// Where a bird can land.
    Perch,
    /// A sound looping where it is.
    Sound(AmbientSound),
    /// The shell of a tunnel (see [`crate::city::tunnel`]): its profile swept from the part's
    /// place (the middle of its floor) along its yaw, `length` meters, turning by `bend` radians
    /// (to the left when positive) on its way.
    Bore {
        length: f32,
        #[serde(default)]
        bend: f32,
        lining: Material,
    },
    /// A rail: the path a train follows from the part's place (between the rails, on the floor)
    /// along its yaw, `length` meters, turning by `bend` radians, drawn as a track.
    Rail {
        length: f32,
        #[serde(default)]
        bend: f32,
    },
    /// Where a tunnel module meets the next: the middle of the opening on the floor, the part's
    /// yaw facing out of the module.
    Portal,
    /// Where a station opens onto the surface: a box (`size` along its yaw, the way out up its
    /// stairs) where there is no ground. The terrain over it is neither drawn nor collided, and
    /// bodies in it stand on what the city builds. Creatures go through it to follow their prey
    /// underground (see [`crate::arena::Arena::way`]).
    Opening { size: Vec3 },
    /// A great room above the ground, `size` around the part's place (see [`crate::hall`]): in it, the air and the
    /// light are its own, and its lamps wait for its breaker. `gap` is where its roof is gone, which the moon
    /// shows in the air: the least `x` and `z` then the greatest, from its middle; all 0 if it is whole.
    Interior {
        size: Vec3,
        #[serde(default, skip_serializing_if = "is_zero_vec4")]
        gap: Vec4,
    },
}

fn is_zero(value: &u16) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_vec2(value: &Vec2) -> bool {
    *value == Vec2::ZERO
}

fn is_zero_vec4(value: &Vec4) -> bool {
    *value == Vec4::ZERO
}

fn ones() -> Vec3 {
    Vec3::ONE
}

fn is_ones(value: &Vec3) -> bool {
    *value == Vec3::ONE
}

/// How a face of a box part looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Face {
    /// Of the box's material.
    #[default]
    Same,
    /// Not drawn: nobody sees it.
    Hidden,
    /// Of another material (a lit window on a wall, the inside of a wall).
    Painted(Material),
}

impl Face {
    fn is_same(&self) -> bool {
        *self == Self::Same
    }
}

/// The faces of a box part, by the side they look to: west and east along `x`, bottom and top
/// along `y`, north and south along `z`, before the part's yaw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Faces {
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub west: Face,
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub east: Face,
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub bottom: Face,
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub top: Face,
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub north: Face,
    #[serde(default, skip_serializing_if = "Face::is_same")]
    pub south: Face,
}

impl Faces {
    /// Every face of the box's material.
    pub fn are_plain(&self) -> bool {
        *self == Self::default()
    }

    /// The faces in the order of [`BOX_FACES`].
    pub fn all(&self) -> [Face; 6] {
        [
            self.west,
            self.east,
            self.bottom,
            self.top,
            self.north,
            self.south,
        ]
    }
}

/// The faces of a box, as the fixtures' kit lists them (west, east, bottom, top, north, south),
/// each by its corners, counter-clockwise seen from outside (corner bits: 1 = +x, 2 = +y, 4 = +z).
const BOX_FACES: [[usize; 4]; 6] = [
    [0, 4, 6, 2],
    [5, 1, 3, 7],
    [0, 1, 5, 4],
    [6, 7, 3, 2],
    [1, 0, 2, 3],
    [4, 5, 7, 6],
];

/// The corners of a box of `size` around the origin, tipped forward by `tilt.x` (about `x`) then
/// rolled by `tilt.y` (about `z`), as the kit tilts its boxes.
fn box_corners(size: Vec3, tilt: Vec2) -> [Vec3; 8] {
    let half = size / 2.0;
    let (sp, cp) = tilt.x.sin_cos();
    let (sr, cr) = tilt.y.sin_cos();
    core::array::from_fn(|i| {
        let x = if i & 1 != 0 { half.x } else { -half.x };
        let y = if i & 2 != 0 { half.y } else { -half.y };
        let z = if i & 4 != 0 { half.z } else { -half.z };
        let (y, z) = (y * cp - z * sp, y * sp + z * cp);
        let (x, y) = (x * cr - y * sr, x * sr + y * cr);
        Vec3::new(x, y, z)
    })
}

/// The faces drawn of a box part in its own frame (around its middle, before its yaw): each with
/// its material and corners, counter-clockwise seen from outside.
pub fn box_faces(
    size: Vec3,
    tilt: Vec2,
    material: Material,
    faces: &Faces,
) -> impl Iterator<Item = (Material, [Vec3; 4])> {
    let corners = box_corners(size, tilt);
    BOX_FACES
        .into_iter()
        .zip(faces.all())
        .filter_map(move |(face, look)| {
            let material = match look {
                Face::Same => material,
                Face::Hidden => return None,
                Face::Painted(other) => other,
            };
            Some((material, face.map(|corner| corners[corner])))
        })
}

impl PartShape {
    /// What the editor calls it.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Box { solid: true, .. } => "Solid box",
            Self::Box { .. } => "Box",
            Self::Collider { clip: false, .. } => "Collider",
            Self::Collider { clip: true, .. } => "Invisible wall",
            Self::Slope { .. } => "Stairs (as walked)",
            Self::Model { .. } => "Shape",
            Self::Water { drop, size, .. } if *drop > size.x * 0.6 => "Waterfall",
            Self::Water { .. } => "River",
            Self::Swing { .. } => "Swing",
            Self::Door { .. } => "Door",
            Self::Lamp { .. } => "Lamp",
            Self::Perch => "Perch",
            Self::Sound(_) => "Sound",
            Self::Bore { .. } => "Tunnel shell",
            Self::Rail { .. } => "Rail",
            Self::Portal => "Tunnel portal",
            Self::Opening { .. } => "Opening in the ground",
            Self::Interior { .. } => "Great room",
        }
    }

    /// Whether the game draws it (the others are marks only an editor shows).
    pub fn is_drawn(&self) -> bool {
        matches!(
            self,
            Self::Box { .. }
                | Self::Model { .. }
                | Self::Door { .. }
                | Self::Water { .. }
                | Self::Swing { .. }
                | Self::Bore { .. }
                | Self::Rail { .. }
        )
    }

    /// Its size along each of its sides, if it is sized that way.
    pub fn size(&self) -> Option<Vec3> {
        match *self {
            Self::Box { size, .. }
            | Self::Collider { size, .. }
            | Self::Slope { size, .. }
            | Self::Water { size, .. }
            | Self::Opening { size }
            | Self::Interior { size, .. } => Some(size),
            Self::Model { size, scale, .. } => Some(size * scale),
            _ => None,
        }
    }

    /// Sizes it along each of its sides, in meters, within what a map can hold.
    pub fn set_size(&mut self, new: Vec3) {
        let new = new.clamp(Vec3::splat(0.001), Vec3::splat(MAX_PART_SIZE));
        match self {
            Self::Box { size, .. }
            | Self::Collider { size, .. }
            | Self::Opening { size }
            | Self::Interior { size, .. } => *size = new,
            Self::Water { size, drop, .. } => {
                // It keeps its steepness.
                *drop *= new.x / size.x;
                *size = new;
            }
            Self::Slope { size, rise } => {
                // The flight keeps its steepness.
                *rise *= new.x / size.x;
                *size = new;
            }
            Self::Model { size, scale, .. } => *scale = new / *size,
            _ => {}
        }
    }
}

impl Part {
    /// The box around it, in the world: its middle, half its size along its sides, and its yaw.
    /// What has no size (a lamp, a perch, a sound) is a small cube around where it is.
    pub fn bounds(&self) -> (Vec3, Vec3, f32) {
        let turned = Quat::from_rotation_y(self.yaw);
        match self.shape {
            PartShape::Box { size, tilt, .. } => {
                let corners = box_corners(size, tilt);
                let extent = corners
                    .iter()
                    .fold(Vec3::ZERO, |extent, corner| extent.max(corner.abs()));
                (self.at, extent, self.yaw)
            }
            PartShape::Slope { size, rise } => {
                let half = Vec3::new(size.x, size.y + rise.abs(), size.z) / 2.0;
                (self.at, half, self.yaw)
            }
            PartShape::Water { size, drop, .. } => {
                let half = Vec3::new(size.x, size.y + drop.abs(), size.z) / 2.0;
                (self.at - Vec3::Y * size.y / 2.0, half, self.yaw)
            }
            PartShape::Door { style, .. } => {
                let size = style.size();
                let middle = self.at + turned * Vec3::new(size.x / 2.0, size.y / 2.0, 0.0);
                (middle, size / 2.0, self.yaw)
            }
            PartShape::Collider { .. }
            | PartShape::Model { .. }
            | PartShape::Opening { .. }
            | PartShape::Interior { .. } => {
                let half = self.shape.size().unwrap_or(Vec3::ONE) / 2.0;
                (self.at, half, self.yaw)
            }
            PartShape::Swing { length, seat } => {
                let half = Vec3::new(seat.x / 2.0, length / 2.0 + seat.y, seat.z / 2.0 + 0.3);
                (self.at - Vec3::Y * length / 2.0, half, self.yaw)
            }
            PartShape::Lamp { .. } | PartShape::Perch | PartShape::Sound(_) => {
                (self.at, Vec3::splat(0.25), self.yaw)
            }
            PartShape::Bore { .. } | PartShape::Rail { .. } => self.stretch_bounds(),
            PartShape::Portal => (
                self.at + Vec3::Y * (tunnel::HEIGHT / 2.0),
                Vec3::new(0.05, tunnel::HEIGHT / 2.0, tunnel::HALF_WIDTH),
                self.yaw,
            ),
        }
    }

    /// Whether every number of it is one a world can be made of.
    pub fn is_sound(&self) -> bool {
        let size_ok = |size: Vec3| {
            size.is_finite()
                && size.cmpgt(Vec3::ZERO).all()
                && size.cmple(Vec3::splat(MAX_PART_SIZE)).all()
        };
        let shape = match self.shape {
            PartShape::Box { size, tilt, .. } => size_ok(size) && tilt.is_finite(),
            PartShape::Collider { size, .. } | PartShape::Opening { size } => size_ok(size),
            PartShape::Interior { size, gap } => size_ok(size) && gap.is_finite(),
            PartShape::Slope { size, rise } => {
                size_ok(size) && rise.is_finite() && rise.abs() <= MAX_PART_SIZE
            }
            PartShape::Model { size, scale, .. } => size_ok(size) && size_ok(size * scale),
            PartShape::Water { size, drop, speed } => {
                size_ok(size)
                    && drop.is_finite()
                    && drop.abs() <= MAX_PART_SIZE
                    && speed.is_finite()
                    && speed.abs() <= 100.0
            }
            PartShape::Lamp {
                intensity, range, ..
            } => intensity.is_finite() && intensity > 0.0 && range.is_finite() && range > 0.0,
            PartShape::Swing { length, seat } => {
                length.is_finite() && length > 0.0 && length <= MAX_CHAIN && size_ok(seat)
            }
            PartShape::Bore { length, bend, .. } | PartShape::Rail { length, bend } => {
                length.is_finite()
                    && length > 0.0
                    && length <= MAX_PART_SIZE
                    && bend.is_finite()
                    && bend.abs() <= core::f32::consts::TAU
            }
            PartShape::Door { .. } | PartShape::Perch | PartShape::Sound(_) | PartShape::Portal => {
                true
            }
        };
        shape && self.at.is_finite() && self.yaw.is_finite()
    }

    /// The path of a rail or of a tunnel's shell, in the world.
    pub fn stretch(&self) -> Option<Stretch> {
        match self.shape {
            PartShape::Bore { length, bend, .. } | PartShape::Rail { length, bend } => {
                Some(Stretch {
                    start: self.at,
                    yaw: self.yaw,
                    length,
                    bend,
                })
            }
            _ => None,
        }
    }

    /// The path of a rail, in the world.
    pub fn rail(&self) -> Option<Stretch> {
        matches!(self.shape, PartShape::Rail { .. })
            .then(|| self.stretch())
            .flatten()
    }

    /// The box around a rail or a tunnel's shell, turned with its start: its curve, as wide as
    /// the shell or the track, as high.
    fn stretch_bounds(&self) -> (Vec3, Vec3, f32) {
        let (side, bottom, top) = match self.shape {
            PartShape::Bore { .. } => (
                tunnel::HALF_WIDTH + tunnel::LINING,
                -tunnel::LINING,
                tunnel::HEIGHT + tunnel::LINING,
            ),
            _ => (tunnel::GAUGE / 2.0 + 0.5, 0.0, tunnel::RAIL_TOP),
        };
        let local = Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            ..self.stretch().unwrap_or(Stretch {
                start: Vec3::ZERO,
                yaw: 0.0,
                length: 1.0,
                bend: 0.0,
            })
        };
        let pieces = local.pieces(tunnel::MAX_TURN);
        let (mut min, mut max) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for i in 0..=pieces {
            let s = local.length * i as f32 / pieces as f32;
            for side in [-side, side] {
                let p = local.beside(s, side, 0.0);
                min = min.min(Vec2::new(p.x, p.z));
                max = max.max(Vec2::new(p.x, p.z));
            }
        }
        let middle = (min + max) / 2.0;
        let half = (max - min) / 2.0;
        let center = Vec3::new(middle.x, (bottom + top) / 2.0, middle.y);
        (
            self.at + Quat::from_rotation_y(self.yaw) * center,
            Vec3::new(half.x, (top - bottom) / 2.0, half.y),
            self.yaw,
        )
    }

    /// What it is made of, if it is what shines in a lamp, a fire or a sign (a lamp's glass, for a model's).
    pub fn shines(&self) -> Option<Material> {
        match self.shape {
            PartShape::Box { material, .. } => material.shines().then_some(material),
            PartShape::Model { fixture, index, .. } => {
                (fixture.shining_model() == Some(index)).then_some(Material::Bulb)
            }
            _ => None,
        }
    }

    /// The part moved by `by` and turned by `yaw` around `pivot` on the ground plane: how a
    /// fixture's parts stand where the fixture does.
    pub fn placed(&self, pivot: Vec3, yaw: f32) -> Self {
        let flat = super::super::turn_by(Vec2::new(self.at.x, self.at.z), yaw);
        Self {
            at: Vec3::new(flat.x, self.at.y, flat.y) + pivot,
            yaw: self.yaw + yaw,
            ..*self
        }
    }
}

impl Build for Part {
    fn build(&self, b: &mut CityBuilder) {
        let w = Group::WORLD;
        if let Some(material) = self.shines() {
            b.glow(w, self.at, material);
        }
        let turned = Quat::from_rotation_y(self.yaw);
        match self.shape {
            PartShape::Box {
                size,
                material,
                faces,
                tilt,
                solid,
            } => {
                let faces: Vec<_> = box_faces(size, tilt, material, &faces)
                    .map(|(material, corners)| (material, corners.map(|c| self.at + turned * c)))
                    .collect();
                // Glass is drawn on its own, with the bars across it: it breaks.
                if material.is_glass() {
                    b.pane(&faces);
                } else if solid || !b.bar(self.at, size / 2.0, &faces) {
                    for (material, corners) in faces {
                        b.quad(material, corners);
                    }
                }
                if solid && tilt == Vec2::ZERO {
                    b.turned_block(w, self.at, size, self.yaw);
                }
            }
            PartShape::Collider { size, clip: true } => b.clip(w, self.at, size, self.yaw),
            PartShape::Collider { size, clip: false } => {
                b.turned_block(w, self.at, size, self.yaw);
                let t = Transform::from_translation(self.at).with_rotation(turned);
                b.mark(Mark::Solid, t, size);
            }
            PartShape::Slope { size, rise } => {
                b.slope(w, self.at, size, self.yaw, rise);
                let pitch = Quat::from_rotation_z(rise.atan2(size.x));
                let t = Transform::from_translation(self.at).with_rotation(turned * pitch);
                b.mark(
                    Mark::Slope,
                    t,
                    Vec3::new(size.x.hypot(rise), size.y, size.z),
                );
            }
            PartShape::Model {
                fixture,
                index,
                scale,
                ..
            } => {
                let t = Transform::from_translation(self.at)
                    .with_rotation(turned)
                    .with_scale(scale);
                b.model_at(w, Model::Part { fixture, index }, t);
            }
            PartShape::Door {
                style,
                locked,
                reverse,
            } => b.door(
                w,
                &Hinge {
                    hinge: self.at,
                    yaw: self.yaw,
                    style,
                    locked,
                    reverse,
                },
            ),
            PartShape::Lamp {
                kind,
                intensity,
                range,
                flicker: false,
            } => b.lamp(
                w,
                intensity,
                range,
                Transform::from_translation(self.at),
                kind,
            ),
            PartShape::Lamp {
                kind,
                intensity,
                range,
                flicker: true,
            } => b.flickering_lamp(intensity, range, self.at, kind),
            PartShape::Water { size, drop, speed } => b.water(Water {
                at: self.at,
                yaw: self.yaw,
                size,
                drop,
                speed,
            }),
            PartShape::Swing { length, seat } => b.swing(Swing {
                pivot: self.at,
                yaw: self.yaw,
                length,
                seat,
            }),
            PartShape::Perch => b.perch(w, self.at),
            PartShape::Sound(sound) => b.sound(w, self.at, sound),
            PartShape::Bore { lining, .. } => {
                let Some(stretch) = self.stretch() else {
                    return;
                };
                let shell = tunnel::shell(&stretch, lining);
                for (material, corners) in shell.faces {
                    b.quad(material, corners);
                }
                for block in shell.blocks {
                    b.turned_block(w, block.center, block.size, block.yaw);
                }
            }
            PartShape::Rail { .. } => {
                let Some(stretch) = self.stretch() else {
                    return;
                };
                let parting = tunnel::parting(&stretch, &b.laid);
                for (material, corners) in tunnel::track(&stretch, parting) {
                    b.quad(material, corners);
                }
                b.rail(stretch);
            }
            PartShape::Portal => b.portal(Portal {
                at: self.at,
                yaw: self.yaw,
            }),
            // The arena and the terrain read them from the map (see `city::openings` and `city::halls`).
            PartShape::Opening { .. } | PartShape::Interior { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_box_has_six_faces_looking_outwards() {
        let faces: Vec<_> = box_faces(
            Vec3::new(2.0, 1.0, 4.0),
            Vec2::ZERO,
            Material::Concrete,
            &Faces::default(),
        )
        .collect();
        assert_eq!(faces.len(), 6);
        for (material, [a, b, c, _]) in faces {
            assert_eq!(material, Material::Concrete);
            let normal = (b - a).cross(c - a).normalize();
            let middle = (a + c) / 2.0;
            // Counter-clockwise from outside: the normal points away from the middle.
            assert!(normal.dot(middle) > 0.0, "{normal} at {middle}");
        }
    }

    #[test]
    fn hidden_faces_are_not_drawn_and_painted_ones_change_material() {
        let faces = Faces {
            bottom: Face::Hidden,
            south: Face::Painted(Material::LitWindow),
            ..Faces::default()
        };
        let drawn: Vec<_> = box_faces(Vec3::ONE, Vec2::ZERO, Material::Brick, &faces).collect();
        assert_eq!(drawn.len(), 5);
        let lit: Vec<_> = drawn
            .iter()
            .filter(|(material, _)| *material == Material::LitWindow)
            .collect();
        assert_eq!(lit.len(), 1);
        // The south face looks along +z.
        assert!(lit[0].1.iter().all(|corner| corner.z == 0.5));
    }

    #[test]
    fn parts_round_trip_in_text() {
        let parts = [
            Part {
                group: 3,
                at: Vec3::new(1.0, 2.0, 3.0),
                yaw: 0.5,
                shape: PartShape::Box {
                    size: Vec3::new(4.0, 0.3, 2.0),
                    material: Material::ConcreteDark,
                    faces: Faces {
                        top: Face::Hidden,
                        ..Faces::default()
                    },
                    tilt: Vec2::new(0.2, 0.0),
                    solid: true,
                },
            },
            Part {
                group: 0,
                at: Vec3::ZERO,
                yaw: 0.0,
                shape: PartShape::Sound(AmbientSound::Hum),
            },
        ];
        for part in parts {
            let text = ron::to_string(&part).unwrap();
            assert_eq!(ron::from_str::<Part>(&text).unwrap(), part, "{text}");
        }
    }

    #[test]
    fn sizing_a_flight_keeps_its_steepness() {
        let mut shape = PartShape::Slope {
            size: Vec3::new(3.0, 0.3, 1.2),
            rise: 1.5,
        };
        shape.set_size(Vec3::new(6.0, 0.3, 1.2));
        assert_eq!(
            shape,
            PartShape::Slope {
                size: Vec3::new(6.0, 0.3, 1.2),
                rise: 3.0
            }
        );
    }
}
