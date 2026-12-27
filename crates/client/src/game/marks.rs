//! What shots leave on whatever they hit: the hole of a bullet in a wall or a car's side, and the blood
//! or the oil of who was hit on the wall behind.
//!
//! What stops a shot is simpler than what is drawn: a mark is put on what is drawn, found by a ray from a
//! little before where the shot was stopped. On a prop or a train's car, it goes where that goes.

use super::city::CityPart;
use super::coronas::Corona;
use super::decals::{Decal, DecalMesh};
use super::effects::Effects;
use super::glass::PaneVisual;
use super::paint::{self, Spray};
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use bevy::camera::visibility::VisibilityRange;
use bevy::ecs::system::SystemParam;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::city::rng::Rng;
use sukid_shared::props::PropKind;
use sukid_shared::train::Car;

/// How far before and after where a shot was stopped what is drawn there is looked for, in meters.
const DEPTH: f32 = 0.6;
/// How far off its surface a mark is drawn, in meters, against z-fighting.
const LIFT: f32 = 0.005;
/// How wide the hole of a bullet is, in meters, in a wall and in sheet metal, and how long it stays,
/// in seconds.
const HOLE: (f32, f32) = (0.12, 0.2);
const DENT: (f32, f32) = (0.06, 0.09);
const HOLE_LIFETIME: f32 = 60.0;
/// How far behind who is hit its blood or oil reaches a wall, in meters, how wide its mark is there, and how
/// long it stays, in seconds.
const THROWN: f32 = 4.0;
const SPATTER: (f32, f32) = (0.7, 1.3);
const SPATTER_LIFETIME: f32 = 45.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<MarkMaterials>();
}

#[derive(Resource)]
struct MarkMaterials {
    hole: Handle<RetroMaterial>,
    dent: Handle<RetroMaterial>,
    blood: Handle<RetroMaterial>,
    oil: Handle<RetroMaterial>,
}

impl FromWorld for MarkMaterials {
    fn from_world(world: &mut World) -> Self {
        let mut material = |texture, color| {
            let texture = world.resource::<TextureLibrary>().get(texture);
            let material = (world.resource::<RetroWorld>())
                .material(color, Lighting::Moving)
                .with_texture(Some(texture))
                .with_alpha_mode(AlphaMode::Mask(0.5));
            world.resource_mut::<Assets<RetroMaterial>>().add(material)
        };
        Self {
            hole: material(Texture::BulletHole, Color::WHITE),
            dent: material(Texture::Dent, Color::WHITE),
            blood: material(Texture::Spatter, super::wounds::RED),
            oil: material(Texture::Spatter, super::wounds::OIL),
        }
    }
}

/// Where a line meets what is drawn.
struct Met {
    at: Vec3,
    normal: Vec3,
    /// The mesh.
    on: Entity,
    /// Whether it is a part of what moves, a car or a prop.
    moves: bool,
}

/// Leaves marks on what is drawn.
#[derive(SystemParam)]
pub(super) struct Marks<'w, 's> {
    cast: MeshRayCast<'w, 's>,
    /// The city's meshes, near (the far ones are cut coarser), but its glass and its lamps' coronas.
    scenery: Query<
        'w,
        's,
        Option<&'static VisibilityRange>,
        (With<CityPart>, Without<PaneVisual>, Without<Corona>),
    >,
    parents: Query<'w, 's, &'static ChildOf>,
    moving: Query<'w, 's, (), Or<(With<PropKind>, With<Car>)>>,
    /// What isn't marked: bodies, and marks themselves.
    others: Query<'w, 's, (), Or<(With<SkinnedMesh>, With<Decal>)>>,
    places: Query<'w, 's, (&'static Mesh3d, &'static GlobalTransform)>,
    decals: Res<'w, DecalMesh>,
    materials: Res<'w, MarkMaterials>,
    rng: Local<'s, Option<Rng>>,
}

impl Marks<'_, '_> {
    fn meet(&mut self, from: Vec3, direction: Vec3, reach: f32) -> Option<Met> {
        let moves = |mesh: Entity| {
            !self.others.contains(mesh)
                && (self.parents.iter_ancestors(mesh)).any(|thing| self.moving.contains(thing))
        };
        let near = |mesh: Entity| match self.scenery.get(mesh) {
            Ok(range) => range.is_none_or(|range| range.start_margin.start <= 0.0),
            Err(_) => moves(mesh),
        };
        let settings = MeshRayCastSettings::default()
            .with_visibility(RayCastVisibility::Visible)
            .with_filter(&near);
        let ray = Ray3d::new(from, Dir3::new(direction).ok()?);
        let (on, hit) = self.cast.cast_ray(ray, &settings).first()?;
        (hit.distance <= reach).then(|| Met {
            at: hit.point,
            normal: hit.normal.normalize_or(-direction),
            on: *on,
            moves: !self.scenery.contains(*on),
        })
    }

    /// A bullet flying from `from` stopped at `at`: its hole, and what it throws out of it. It also leaves
    /// one in the first thing it went through (a car's side), if any.
    pub fn bullet(&mut self, from: Vec3, at: Vec3, effects: &mut Effects) {
        let (direction, length) = (at - from).normalize_and_length();
        if let Some(through) = self.meet(from, direction, length - DEPTH) {
            self.hole(through, effects);
        }
        match self.meet(at - direction * DEPTH, direction, 2.0 * DEPTH) {
            Some(met) => self.hole(met, effects),
            // Something that isn't rigid: a body.
            None => effects.dust(at, direction),
        }
    }

    fn hole(&mut self, met: Met, effects: &mut Effects) {
        effects.impact(met.at, met.normal, met.moves);
        let rng = self.rng.get_or_insert_with(|| Rng::new(0xb011));
        let (material, (least, most)) = if met.moves {
            (&self.materials.dent, DENT)
        } else {
            (&self.materials.hole, HOLE)
        };
        let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
        let place = Transform::from_translation(met.at + met.normal * LIFT)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, met.normal) * turn);
        let size = rng.range(least, most);
        let mut mark = effects.commands.spawn((
            Name::new("Bullet hole"),
            Mesh3d(self.decals.mesh()),
            MeshMaterial3d(material.clone()),
            DespawnOnExit(crate::AppState::InGame),
        ));
        if met.moves
            && let Ok((_, frame)) = self.places.get(met.on)
        {
            let local = GlobalTransform::from(place).reparented_to(frame);
            mark.insert((
                ChildOf(met.on),
                local,
                Decal::new(size * local.scale.x, HOLE_LIFETIME),
            ));
        } else {
            mark.insert((place, Decal::new(size, HOLE_LIFETIME)));
        }
    }

    /// Blood, or `oil`, thrown out of `from` along `direction`: what of it reaches the wall behind.
    pub fn splash(&mut self, from: Vec3, direction: Vec3, oil: bool, commands: &mut Commands) {
        let met = self.meet(from, direction, THROWN);
        let Some(met) = met.filter(|met| !met.moves) else {
            return;
        };
        let Ok((mesh, place)) = self.places.get(met.on) else {
            return;
        };
        let rng = self.rng.get_or_insert_with(|| Rng::new(0xb011));
        // Upright on a wall, for it to run down.
        let right = Vec3::Y.cross(met.normal).normalize_or(Vec3::X);
        let mark = Spray {
            center: met.at,
            direction: -met.normal,
            across: (right, right.cross(met.normal).normalize_or(Vec3::NEG_Y)),
            size: rng.range(SPATTER.0, SPATTER.1),
        };
        let cut =
            (self.cast.meshes.get(&mesh.0)).and_then(|mesh| paint::cut(mesh, place, &mark, LIFT));
        let Some(cut) = cut else {
            return;
        };
        let material = if oil {
            self.materials.oil.clone()
        } else {
            self.materials.blood.clone()
        };
        commands.queue(move |world: &mut World| {
            let mesh = world.resource_mut::<Assets<Mesh>>().add(cut);
            world.spawn((
                Name::new("Splash on a wall"),
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_translation(met.at),
                Decal::new(1.0, SPATTER_LIFETIME),
                DespawnOnExit(crate::AppState::InGame),
            ));
        });
    }
}
