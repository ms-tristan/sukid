//! The "dark medieval anime" look: cel shading in a few hard tones (the toon
//! shader), ink outlines, and a sun shadow pinned on the city.

use bevy::light::cascade::Cascade;
use bevy::light::{Cascades, DirectionalLightShadowMap, SimulationLightSystems};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{Face, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::light::NotShadowCaster;

/// Lighting is tuned so the shader knows what "full sunlight" means.
pub(super) const SUN_ILLUMINANCE: f32 = 10_000.0;
/// The camera exposure the toon shader is tuned for.
pub(super) const EV100: f32 = 9.7;
/// The color of ink outlines.
pub(super) const INK: Color = Color::srgb(0.04, 0.035, 0.045);

/// The scenery material: Bevy's StandardMaterial, whose shader turns lighting into hard tones.
pub(super) type ToonMaterial = ExtendedMaterial<StandardMaterial, Toon>;

/// The pattern the shader draws on a surface (see toon.wesl).
#[derive(Clone, Copy)]
#[repr(u32)]
pub(super) enum Pattern {
    Flat = 0,
    Stone = 1,
    Plaster = 2,
    Wood = 3,
    Slate = 4,
    Tile = 5,
    Cobbles = 6,
    Flagstones = 7,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(super) struct Toon {
    /// The lighting of a surface facing the sun, once exposure is applied.
    #[uniform(100)]
    pub full_sun: f32,
    /// A `Pattern`.
    #[uniform(100)]
    pub pattern: u32,
}

impl MaterialExtension for Toon {
    fn fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }
}

fn full_sun() -> f32 {
    let exposure = 1.0 / (2f32.powf(EV100) * 1.2);
    SUN_ILLUMINANCE * exposure / core::f32::consts::PI
}

/// A surface with a drawn pattern.
pub(super) fn patterned(colour: Color, pattern: Pattern) -> ToonMaterial {
    ToonMaterial {
        base: StandardMaterial {
            base_color: colour,
            perceptual_roughness: 1.0,
            reflectance: 0.05,
            ..default()
        },
        extension: Toon {
            full_sun: full_sun(),
            pattern: pattern as u32,
        },
    }
}

/// A flat-colored surface.
pub(super) fn flat(colour: Color) -> ToonMaterial {
    patterned(colour, Pattern::Flat)
}

/// A light source (window, lantern): it glows and is never shaded.
pub(super) fn emissive(colour: LinearRgba) -> ToonMaterial {
    ToonMaterial {
        base: StandardMaterial {
            base_color: Color::BLACK,
            emissive: colour,
            ..default()
        },
        extension: Toon {
            full_sun: full_sun(),
            pattern: Pattern::Flat as u32,
        },
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((
        MaterialPlugin::<ToonMaterial>::default(),
        MaterialPlugin::<Hull>::default(),
    ))
    .add_systems(Startup, |mut commands: Commands, mut hulls: ResMut<Assets<Hull>>| {
        commands.insert_resource(InkHull(hulls.add(Hull {
            colour: INK.into(),
            width: 2.0,
        })));
    })
    // One 8192 px sun shadow map over the whole city: about 7 cm per texel.
    .insert_resource(DirectionalLightShadowMap { size: 8192 })
    .add_systems(
        PostUpdate,
        fix_sun_shadow
            .after(SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(SimulationLightSystems::UpdateLightFrusta),
    );
}

/// The box the sun's shadow map covers (the city's shadow casters), set once the city is built.
#[derive(Resource)]
pub(super) struct ShadowArea {
    pub min: Vec3,
    pub max: Vec3,
}

/// Bevy fits the sun's shadow cascades to the camera's view, so shadows changed as one looked
/// around. Here the single cascade is replaced by a fixed one over the whole city, oriented by the
/// sun alone: the same shadows whatever the view.
fn fix_sun_shadow(
    area: Option<Res<ShadowArea>>,
    mut lights: Query<(&GlobalTransform, &mut Cascades), With<DirectionalLight>>,
    map: Res<DirectionalLightShadowMap>,
) {
    let Some(area) = area else { return };
    for (transform, mut cascades) in &mut lights {
        let world_from_light = Mat4::from_quat(transform.rotation());
        let light_from_world = world_from_light.transpose();
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { area.min.x } else { area.max.x },
                if i & 2 == 0 { area.min.y } else { area.max.y },
                if i & 4 == 0 { area.min.z } else { area.max.z },
            );
            let p = light_from_world.transform_point3(corner);
            min = min.min(p);
            max = max.max(p);
        }
        // The near plane, a little in front of the city towards the sun; x and y centered on it.
        let center = Vec3::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0, max.z + 5.0);
        let size = (max - min).truncate();
        let (lt, wl) = (light_from_world, world_from_light);
        let cascade_from_world =
            Mat4::from_cols(lt.x_axis, lt.y_axis, lt.z_axis, (-center).extend(1.0));
        let world_from_cascade =
            Mat4::from_cols(wl.x_axis, wl.y_axis, wl.z_axis, wl * center.extend(1.0));
        // Orthographic, reverse z (as Bevy's own cascades).
        let r = (center.z - min.z + 5.0).recip();
        let clip_from_cascade = Mat4::from_cols(
            Vec4::new(2.0 / size.x, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 / size.y, 0.0, 0.0),
            Vec4::new(0.0, 0.0, r, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 1.0),
        );
        let cascade = Cascade {
            world_from_cascade,
            clip_from_cascade,
            clip_from_world: clip_from_cascade * cascade_from_world,
            texel_size: size.max_element() / map.size as f32,
        };
        for view in cascades.cascades.values_mut() {
            *view = vec![cascade.clone()];
        }
    }
}

/// The ink outline material: see hull.wesl.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(super) struct Hull {
    #[uniform(0)]
    colour: LinearRgba,
    /// Half of the line's width, in pixels.
    #[uniform(0)]
    width: f32,
}

impl Material for Hull {
    fn vertex_shader() -> ShaderRef {
        "shaders/hull.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/hull.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Only the back of the shell is drawn: its rim shows around the model.
        descriptor.primitive.cull_mode = Some(Face::Front);
        Ok(())
    }
}

#[derive(Resource)]
pub(super) struct InkHull(Handle<Hull>);

impl InkHull {
    /// The components of an entity drawing the outline of `mesh`.
    pub(super) fn outline(&self, mesh: Handle<Mesh>) -> impl Bundle {
        (Mesh3d(mesh), MeshMaterial3d(self.0.clone()), NotShadowCaster)
    }
}
