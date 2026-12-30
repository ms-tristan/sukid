//! The city builder: elements add shapes, models, colliders and lights to it. Shapes are placed in
//! groups (a house, a monument) sharing a transform, then handed to the canvas in world space.

use bevy::math::{Quat, Vec2, Vec3};
use bevy::transform::components::Transform;

use super::ParkedTrain;
use super::rng::Rng;
use super::tunnel::{self, Portal, Stretch};
use super::{
    AmbientSound, Canvas, HouseKind, LampKind, Mark, Material, Model, Paint, Shape, Swing, Water,
};
use crate::doors::Doorway;
use crate::glass::Pane;
use crate::relief::Relief;
use crate::terrain::{Hole, Terrain};

/// An obstacle. Those standing on the ground ([`Solid::Box`], [`Solid::Cylinder`]) are too high
/// to jump over. They stand on `base`, the height of the ground where they were built (0 on flat
/// ground): they're solid from the lowest ground up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Solid {
    /// A box on the ground, `half` its half size on the xz plane.
    Box {
        center: Vec2,
        half: Vec2,
        base: f32,
        /// How it is turned around the vertical axis, in radians (0 along the axes).
        yaw: f32,
        /// How high above the ground it floats: it is solid from there, not from the ground.
        float: f32,
    },
    Cylinder {
        center: Vec2,
        radius: f32,
        base: f32,
        /// How high above the ground it floats: it is solid from there, not from the ground.
        float: f32,
    },
    /// A box anywhere in space (the raised square, floors, galleries, steps).
    Block {
        center: Vec3,
        size: Vec3,
        /// How it is turned around the vertical axis, in radians (0 along the axes).
        yaw: f32,
    },
    /// A slab sloping along its own axis, anywhere in space: a flight of stairs as bodies walk it
    /// (smooth, where its steps would catch them), its underside parallel to its top so that the
    /// flight under it keeps its headroom. `center` is the middle of the slab, `half` its half size
    /// on the ground plane before its turn, its top rising by `rise` along its length (local x).
    Slope {
        center: Vec3,
        half: Vec2,
        yaw: f32,
        rise: f32,
        thickness: f32,
    },
    /// A ramp standing on the ground: a box whose top slopes from `low` to `high` meters up,
    /// rising towards `rises`, a unit vector along `x` or `z`.
    Ramp {
        center: Vec2,
        half: Vec2,
        low: f32,
        high: f32,
        rises: Vec2,
        base: f32,
        /// How high above the ground it floats (see [`Solid::Cylinder`]).
        float: f32,
    },
}

impl Solid {
    /// The same obstacle, moved by `by`: along the ground, and up or down.
    pub fn moved(self, by: Vec3) -> Self {
        let flat = Vec2::new(by.x, by.z);
        match self {
            Self::Box {
                center,
                half,
                base,
                yaw,
                float,
            } => Self::Box {
                center: center + flat,
                half,
                base: base + by.y,
                yaw,
                float: float + by.y,
            },
            Self::Cylinder {
                center,
                radius,
                base,
                float,
            } => Self::Cylinder {
                center: center + flat,
                radius,
                base: base + by.y,
                float: float + by.y,
            },
            Self::Block { center, size, yaw } => Self::Block {
                center: center + by,
                size,
                yaw,
            },
            Self::Slope {
                center,
                half,
                yaw,
                rise,
                thickness,
            } => Self::Slope {
                center: center + by,
                half,
                yaw,
                rise,
                thickness,
            },
            Self::Ramp {
                center,
                half,
                low,
                high,
                rises,
                base,
                float,
            } => Self::Ramp {
                center: center + flat,
                half,
                low,
                high,
                rises,
                base: base + by.y,
                float: float + by.y,
            },
        }
    }
}

/// The dimensions of a ramp, in meters (see [`CityBuilder::ramp`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampSize {
    pub length: f32,
    pub width: f32,
    pub low: f32,
    pub high: f32,
}

/// An index into the builder's groups: a shared transform for several shapes.
#[derive(Clone, Copy)]
pub struct Group(usize);

impl Group {
    /// The world itself.
    pub const WORLD: Group = Group(0);
}

pub struct CityBuilder<'a> {
    pub rng: Rng,
    canvas: &'a mut dyn Canvas,
    relief: Relief<'a>,
    /// How high what is being built stands, in meters: the ground under the element (or the house)
    /// being built, so that it sits on the relief instead of being buried in it or floating.
    lift: f32,
    /// How far along the ground plane what is being built is moved from where it is laid out, in
    /// meters: a monument is laid out at `x = 0`, and its element says where it really stands.
    shift: Vec2,
    /// How far, around the vertical axis, what is being built is turned from where it is laid
    /// out (radians), how many times bigger it is made, and around which point (in the layout's
    /// own coordinates, before `shift`).
    yaw: f32,
    scale: f32,
    pivot: Vec2,
    /// How high above the ground what is being built floats, in meters.
    elevation: f32,
    groups: Vec<Transform>,
    pub solids: Vec<Solid>,
    /// Walls for bodies alone (see [`CityBuilder::clip`]).
    pub clips: Vec<Solid>,
    /// Where birds land: high edges and rims, in world space.
    pub perches: Vec<Vec3>,
    pub doors: Vec<Doorway>,
    pub waters: Vec<Water>,
    /// Every pane of the map being built, and how many are drawn yet, in the same order.
    pub(super) panes: Vec<Pane>,
    glazed: usize,
    /// The paths trains follow, in world space (see [`crate::city::tunnel`]).
    pub rails: Vec<Stretch>,
    /// Where tunnel modules meet, in world space.
    pub portals: Vec<Portal>,
    /// Where the map stands trains, and how many cars each has (see [`crate::train`]).
    pub trains: Vec<ParkedTrain>,
    /// The middles of the stations' platforms, where trains stop, in world space.
    pub stops: Vec<Vec3>,
    /// Where the ground is open, which the terrain is drawn without (see [`super::openings`]).
    pub(super) holes: Vec<Hole>,
    /// Every path trains follow of the map being built, for each to know where it parts from another.
    pub(super) laid: Vec<Stretch>,
}

impl<'a> CityBuilder<'a> {
    pub fn new(canvas: &'a mut dyn Canvas, seed: u64, relief: Relief<'a>) -> Self {
        Self {
            rng: Rng::new(seed),
            canvas,
            relief,
            lift: 0.0,
            shift: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            pivot: Vec2::ZERO,
            elevation: 0.0,
            groups: vec![Transform::IDENTITY],
            solids: Vec::new(),
            clips: Vec::new(),
            perches: Vec::new(),
            doors: Vec::new(),
            waters: Vec::new(),
            panes: Vec::new(),
            glazed: 0,
            rails: Vec::new(),
            portals: Vec::new(),
            trains: Vec::new(),
            stops: Vec::new(),
            holes: Vec::new(),
            laid: Vec::new(),
        }
    }

    pub fn houses(&self) -> &[HouseKind] {
        self.canvas.houses()
    }

    /// What is built from now on floats `height` meters above the ground it stands on (call it
    /// before choosing where it stands).
    pub fn elevate(&mut self, height: f32) {
        self.elevation = height;
    }

    /// Half the size of the terrain's grid, around the origin, if the map has one.
    pub fn terrain_half_size(&self) -> Option<Vec2> {
        self.relief.terrain.map(Terrain::half_size)
    }

    /// The height of the ground at `at`, if the map has relief.
    pub fn ground_at(&self, at: Vec2) -> Option<f32> {
        self.relief.height_at(at)
    }

    /// What is built from now on stands on the ground at `at` (on flat ground, nothing changes).
    pub fn stand_on_ground_at(&mut self, at: Vec2) {
        let ground = self.relief.height_at(at).unwrap_or(0.0);
        self.lift = ground + self.elevation;
        self.shift = Vec2::ZERO;
        self.yaw = 0.0;
        self.scale = 1.0;
    }

    /// What is built from now on, laid out around the origin of the ground plane, is moved by
    /// `by` (until the next element, which starts unmoved).
    pub fn shift(&mut self, by: Vec2) {
        self.shift = by;
    }

    /// What is built from now on, as laid out, is turned by `yaw` radians and made `scale` times
    /// bigger, around `pivot` (a point of the layout, before the shift), until the next element:
    /// its models, its colliders and its perches follow.
    pub fn place(&mut self, yaw: f32, scale: f32, pivot: Vec2) {
        self.yaw = yaw;
        self.scale = scale;
        self.pivot = pivot;
    }

    /// What is built from now on stands on the lowest ground.
    pub fn stand_on_the_floor(&mut self) {
        self.lift = self.elevation;
        self.shift = Vec2::ZERO;
        self.yaw = 0.0;
        self.scale = 1.0;
    }

    /// A point of the ground plane as laid out, where it ends up once turned and scaled.
    fn placed(&self, p: Vec2) -> Vec2 {
        if self.yaw == 0.0 && self.scale == 1.0 {
            return p;
        }
        self.pivot + turn_by(p - self.pivot, self.yaw) * self.scale
    }

    /// A point in space as laid out, where it ends up once turned and scaled.
    fn placed_point(&self, p: Vec3) -> Vec3 {
        let flat = self.placed(Vec2::new(p.x, p.z));
        Vec3::new(flat.x, p.y * self.scale, flat.y)
    }

    /// Draws the relief of the ground, if the map has one: each of its grids.
    pub fn terrain(&mut self) {
        for grid in self.relief.grids(&self.holes) {
            self.canvas.terrain(&grid);
        }
    }

    /// A group of shapes placed together (a house, a monument).
    pub fn group(&mut self, t: Transform) -> Group {
        self.groups.push(t);
        Group(self.groups.len() - 1)
    }

    fn world(&self, group: Group, t: Transform) -> Transform {
        let mut world = self.groups[group.0].mul_transform(t);
        if self.yaw != 0.0 || self.scale != 1.0 {
            world.translation = self.placed_point(world.translation);
            world.rotation = Quat::from_rotation_y(self.yaw) * world.rotation;
            world.scale *= self.scale;
        }
        world.translation += Vec3::new(self.shift.x, self.lift, self.shift.y);
        world
    }

    /// A shape outlined in ink.
    pub fn shape(&mut self, group: Group, paint: Paint, shape: Shape, t: Transform) {
        let world = self.world(group, t);
        self.canvas.shape(paint, shape, world, true);
    }

    /// A shape with neither outline nor shadow (ground, water, far scenery).
    pub fn flat_shape(&mut self, group: Group, paint: Paint, shape: Shape, t: Transform) {
        let world = self.world(group, t);
        self.canvas.shape(paint, shape, world, false);
    }

    pub fn block(&mut self, group: Group, paint: Paint, center: Vec3, size: Vec3) {
        self.block_at(group, paint, Transform::from_translation(center), size);
    }

    pub fn block_at(&mut self, group: Group, paint: Paint, t: Transform, size: Vec3) {
        self.shape(group, paint, Shape::Cuboid(size), t);
    }

    /// A pointed-arch opening standing on `bottom`, on a facade (z pointing outwards).
    pub fn pointed_arch(
        &mut self,
        group: Group,
        paint: Paint,
        bottom: Vec3,
        width: f32,
        height: f32,
    ) {
        let shape = Shape::PointedArch { width, height };
        self.shape(group, paint, shape, Transform::from_translation(bottom));
    }

    /// A two-slope roof over a gable of base `width` and height `height`, laid at `y`, facade at `z`.
    pub fn roof(
        &mut self,
        group: Group,
        paint: Paint,
        y: f32,
        z: f32,
        width: f32,
        height: f32,
        depth: f32,
    ) {
        let a = height.atan2(width / 2.0);
        let slope = (width / 2.0).hypot(height) + 0.8;
        let thickness = 0.35;
        for s in [-1.0f32, 1.0] {
            let normal = Vec3::new(s * a.sin(), a.cos(), 0.0);
            let center = Vec3::new(s * width / 4.0, y + height / 2.0, z - depth / 2.0 + 0.3)
                + normal * thickness / 2.0;
            let t =
                Transform::from_translation(center).with_rotation(Quat::from_rotation_z(-s * a));
            self.block_at(group, paint, t, Vec3::new(slope, thickness, depth + 1.2));
        }
    }

    /// Places a model in a group, moved, turned and scaled by `t`.
    pub fn model_at(&mut self, group: Group, model: Model, t: Transform) {
        let world = self.world(group, t);
        self.canvas.model(model, world);
    }

    /// Places a Blender model in a group.
    pub fn model(&mut self, group: Group, model: Model) {
        let world = self.world(group, Transform::IDENTITY);
        self.canvas.model(model, world);
    }

    /// Places a street prop at `t`.
    pub fn prop(&mut self, name: &'static str, t: Transform) -> Group {
        let group = self.group(t);
        self.model(group, Model::Prop(name));
        group
    }

    /// A place where a bird can stand, `at` given in `group` coordinates: on a surface the models
    /// draw, as the colliders don't know their tops.
    pub fn perch(&mut self, group: Group, at: Vec3) {
        let world = self.placed_point(self.groups[group.0].transform_point(at))
            + Vec3::new(self.shift.x, self.lift, self.shift.y);
        self.perches.push(world);
    }

    pub fn solid(&mut self, center: Vec2, half: Vec2) {
        self.solids.push(Solid::Box {
            center: self.placed(center) + self.shift,
            half: half * self.scale,
            base: self.lift,
            yaw: self.yaw,
            float: self.elevation,
        });
    }

    /// A box obstacle anywhere in space, `center` given in `group` coordinates.
    pub fn solid_block(&mut self, group: Group, center: Vec3, size: Vec3) {
        self.turned_block(group, center, size, 0.0);
    }

    /// A box obstacle anywhere in space, `center` given in `group` coordinates, turned by `yaw`
    /// radians around the vertical axis in the element's own layout (a fixture's slanted wall).
    pub fn turned_block(&mut self, group: Group, center: Vec3, size: Vec3, yaw: f32) {
        let solid = self.block_solid(group, center, size, yaw);
        self.solids.push(solid);
    }

    /// A wall only bodies meet (an invisible wall at the edge of a map, a ramp smoothing steps):
    /// players and creatures are stopped by it like by any box, props and shots go through it.
    pub fn clip(&mut self, group: Group, center: Vec3, size: Vec3, yaw: f32) {
        let solid = self.block_solid(group, center, size, yaw);
        if let Solid::Block { center, size, yaw } = solid {
            let t = Transform::from_translation(center).with_rotation(Quat::from_rotation_y(yaw));
            self.canvas.mark(Mark::Clip, t, size);
        }
        self.clips.push(solid);
    }

    /// A face of a part, through `corners` in the world (see [`Canvas::quad`]).
    pub fn quad(&mut self, material: Material, corners: [Vec3; 4]) {
        self.canvas.quad(material, corners);
    }

    /// Water flowing, in the world (see [`Water`]).
    pub fn water(&mut self, water: Water) {
        self.canvas.water(&water);
        self.waters.push(water);
    }

    /// The next pane of glass, with its faces in the world (see [`Canvas::pane`]).
    pub fn pane(&mut self, faces: &[(Material, [Vec3; 4])]) {
        self.canvas.pane(self.glazed, faces);
        self.glazed += 1;
    }

    /// Draws a bar across a window with its pane, which it goes with. Returns whether the box
    /// (its middle, and half its size) is one.
    pub fn bar(&mut self, at: Vec3, half: Vec3, faces: &[(Material, [Vec3; 4])]) -> bool {
        let pane = self
            .panes
            .iter()
            .position(|pane| pane.is_barred_by(at, half));
        if let Some(pane) = pane {
            self.canvas.pane(pane, faces);
        }
        pane.is_some()
    }

    /// A swing, in the world.
    pub fn swing(&mut self, swing: Swing) {
        self.canvas.swing(&swing);
    }

    /// Whether what is built from now on is underground (see [`Canvas::underground`]).
    pub fn underground(&mut self, below: bool) {
        self.canvas.underground(below);
    }

    /// A train standing on the track nearest where it says, in the world: the server puts it there, nothing of
    /// it is built into the city.
    pub fn train(&mut self, train: ParkedTrain) {
        self.trains.push(train);
    }

    /// The middle of a station's platform, in the world: a train rolling in stops there.
    pub fn stop(&mut self, at: Vec3) {
        self.stops.push(at);
    }

    /// A path trains follow, in the world. Its track is drawn apart: nothing of it collides.
    pub fn rail(&mut self, stretch: Stretch) {
        self.rails.push(stretch);
    }

    /// Where a tunnel module meets the next, in the world: an editor shows its opening.
    pub fn portal(&mut self, portal: Portal) {
        let middle = portal.at + Vec3::Y * (tunnel::HEIGHT / 2.0);
        let t =
            Transform::from_translation(middle).with_rotation(Quat::from_rotation_y(portal.yaw));
        let size = Vec3::new(0.1, tunnel::HEIGHT, 2.0 * tunnel::HALF_WIDTH);
        self.canvas.mark(Mark::Portal, t, size);
        self.portals.push(portal);
    }

    /// What an editor shows of what the game doesn't draw, placed by `t` in the world.
    pub fn mark(&mut self, mark: Mark, t: Transform, size: Vec3) {
        self.canvas.mark(mark, t, size);
    }

    fn block_solid(&self, group: Group, center: Vec3, size: Vec3, yaw: f32) -> Solid {
        let world = self.placed_point(self.groups[group.0].transform_point(center))
            + Vec3::new(self.shift.x, self.lift, self.shift.y);
        Solid::Block {
            center: world,
            size: size * self.scale,
            yaw: self.yaw + yaw,
        }
    }

    /// A sloping slab (see [`Solid::Slope`]), `center` given in `group` coordinates, `size` its
    /// length (along local x, which it rises along), thickness and width, turned by `yaw` in the
    /// element's layout.
    pub fn slope(&mut self, group: Group, center: Vec3, size: Vec3, yaw: f32, rise: f32) {
        let world = self.placed_point(self.groups[group.0].transform_point(center))
            + Vec3::new(self.shift.x, self.lift, self.shift.y);
        self.solids.push(Solid::Slope {
            center: world,
            half: Vec2::new(size.x, size.z) * self.scale / 2.0,
            yaw: self.yaw + yaw,
            rise: rise * self.scale,
            thickness: size.y * self.scale,
        });
    }

    /// A door hung at `hinge` (in `group` coordinates, at the foot of its hinged edge), closed
    /// along `yaw` in the element's layout (see [`Doorway`]).
    pub fn door(&mut self, group: Group, hinge: &crate::city::Hinge) {
        let world = self.placed_point(self.groups[group.0].transform_point(hinge.hinge))
            + Vec3::new(self.shift.x, self.lift, self.shift.y);
        self.doors.push(Doorway {
            hinge: world,
            yaw: self.yaw + hinge.yaw,
            style: hinge.style,
            locked: hinge.locked,
            reverse: hinge.reverse,
        });
    }

    /// A sound looping at `at`, in `group` coordinates.
    pub fn sound(&mut self, group: Group, at: Vec3, sound: AmbientSound) {
        let world = self.placed_point(self.groups[group.0].transform_point(at))
            + Vec3::new(self.shift.x, self.lift, self.shift.y);
        self.canvas.sound(world, sound);
    }

    /// A ramp in the world (see [`Solid::Ramp`]): it rises from `low` to `high` meters over
    /// `length`, towards `rises` (along `x` or `z`), and is `width` wide. `center` is its middle,
    /// on the ground.
    pub fn ramp(&mut self, paint: Paint, center: Vec2, rises: Vec2, size: RampSize) {
        let RampSize {
            length,
            width,
            low,
            high,
        } = size;
        debug_assert!(rises.x == 0.0 || rises.y == 0.0, "ramps rise along an axis");
        debug_assert!(
            self.yaw == 0.0 && self.scale == 1.0,
            "a ramp can't be turned or scaled with its element"
        );
        let shape = Shape::Ramp {
            length,
            width,
            low,
            high,
        };
        // The shape rises towards +x.
        let turn = Quat::from_rotation_y(f32::atan2(-rises.y, rises.x));
        let t = Transform::from_translation(Vec3::new(center.x, 0.0, center.y)).with_rotation(turn);
        self.shape(Group::WORLD, paint, shape, t);
        let along = rises.abs();
        let half = (along * length + along.perp().abs() * width) / 2.0;
        self.solids.push(Solid::Ramp {
            center: center + self.shift,
            half,
            low,
            high,
            rises,
            base: self.lift,
            float: self.elevation,
        });
    }

    /// A round obstacle (fountain basin, tree trunk, lamp post).
    pub fn round_solid(&mut self, center: Vec2, radius: f32) {
        self.solids.push(Solid::Cylinder {
            center: self.placed(center) + self.shift,
            radius: radius * self.scale,
            base: self.lift,
            float: self.elevation,
        });
    }

    /// A lamp of the town square's warm kind.
    pub fn light(&mut self, group: Group, intensity: f32, range: f32, t: Transform) {
        self.glow(group, t.translation, Material::Sodium);
        self.lamp(group, intensity, range, t, LampKind::Lantern);
    }

    /// Something `of` a material that shines, `at` its middle (see [`Canvas::glow`]).
    pub fn glow(&mut self, group: Group, at: Vec3, of: Material) {
        let world = self.world(group, Transform::from_translation(at));
        self.canvas.glow(world.translation, of);
    }

    /// A failing lamp, in the world, whose light comes and goes (see
    /// [`Canvas::flickering_light`]).
    pub fn flickering_lamp(&mut self, intensity: f32, range: f32, at: Vec3, kind: LampKind) {
        let t = Transform::from_translation(at);
        self.canvas.flickering_light(t, intensity, range, kind);
    }

    /// A lamp of any kind.
    pub fn lamp(&mut self, group: Group, intensity: f32, range: f32, t: Transform, kind: LampKind) {
        let world = self.world(group, t);
        self.canvas.light(world, intensity, range, kind);
    }
}

/// A vector of the ground plane (x, z) turned by `yaw` radians around the vertical axis, the way
/// `Quat::from_rotation_y(yaw)` turns it.
pub fn turn_by(v: Vec2, yaw: f32) -> Vec2 {
    let (sin, cos) = yaw.sin_cos();
    Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos)
}
