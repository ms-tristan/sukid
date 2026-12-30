//! The art direction: every zone of the world is printed with its own inks, like a lithograph.
//!
//! A [`Mood`] is what a zone looks like: the inks its dark, its middle and its light lean to, how
//! hard they are printed, and, underground, the light and the air it has of its own. [`Zone`] is the
//! mood the camera is in, easing from one to the next. The world is drawn in HDR, its bulbs bloom,
//! then print.wesl prints it: mirrors on polished floors, shaded corners, the inks, the bands of
//! light and the dark lines around things.

use super::atmosphere::{Atmosphere, Depth};
use super::camera::Viewer;
use super::hall::{HallLight, closed};
use bevy::camera::Hdr;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::core_pipeline::{Core3dSystems, schedule::Core3d};
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::post_process::bloom::{Bloom, bloom};
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;
use bevy::transform::TransformSystems;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::ModuleKind;
use sukid_shared::city::tunnel::dressing::Line;
use sukid_shared::city::{Element, LampKind};
use sukid_shared::map::Map;

/// How long the camera takes to get most of the way into another zone's mood, in seconds.
const EASING: f32 = 0.9;

/// How a zone looks. The inks are linear colors, their alpha how much they cover the picture's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub dark: Vec4,
    pub middle: Vec4,
    pub light: Vec4,
    /// Exposure, contrast, saturation, how strong the bands of light are.
    pub tone: Vec4,
    /// Underground: the light without lamps, from above then from below, the air's color, and how
    /// far one sees and how much the air glows around the lamps.
    pub sky: Vec3,
    pub ground: Vec3,
    pub air: Vec3,
    pub haze: Vec2,
    /// Underground, the colours of its lamps: its tubes, its bulbs, and the lamps hidden to wash its
    /// walls and ceilings. Those of what is told in light (signals, flames) are theirs everywhere.
    pub gels: [Vec3; 3],
}

impl Mood {
    fn mix(&self, other: &Self, t: f32) -> Self {
        Self {
            dark: self.dark.lerp(other.dark, t),
            middle: self.middle.lerp(other.middle, t),
            light: self.light.lerp(other.light, t),
            tone: self.tone.lerp(other.tone, t),
            sky: self.sky.lerp(other.sky, t),
            ground: self.ground.lerp(other.ground, t),
            air: self.air.lerp(other.air, t),
            haze: self.haze.lerp(other.haze, t),
            gels: other.gels,
        }
    }

    /// The colour a lamp of this `kind` has there, if not its own.
    pub(super) fn gel(&self, kind: LampKind) -> Option<Vec3> {
        let [tube, bulb, hidden] = self.gels;
        match kind {
            LampKind::Tube => Some(tube),
            LampKind::Bulb => Some(bulb),
            LampKind::Sodium => Some(hidden),
            LampKind::Lantern | LampKind::Flame | LampKind::Signal => None,
        }
    }
}

/// A mood from its three inks (sRGB) with how much each covers, its tones, its air (sRGB) with how
/// far one sees and how much it glows, and the colours of its lamps. The light without lamps comes
/// from the inks: the dark is the zone's colour, never black. Each zone sets two colours against
/// each other, one for its shade and one for its lamps: a single one makes a picture flat.
const fn mood(
    inks: [[f32; 4]; 3],
    tone: [f32; 4],
    air: [f32; 3],
    haze: [f32; 2],
    gels: [[f32; 3]; 3],
) -> Mood {
    const fn square(c: [f32; 4]) -> Vec4 {
        Vec4::new(c[0] * c[0], c[1] * c[1], c[2] * c[2], c[3])
    }
    let [dark, middle, light] = inks;
    let (d, m) = (square(dark), square(middle));
    let [tube, bulb, hidden] = gels;
    Mood {
        dark: d,
        middle: m,
        light: square(light),
        tone: Vec4::from_array(tone),
        sky: Vec3::new(d.x * 0.5, d.y * 0.5, d.z * 0.5),
        ground: Vec3::new(
            d.x * 0.25 + m.x * 0.06,
            d.y * 0.25 + m.y * 0.06,
            d.z * 0.25 + m.z * 0.06,
        ),
        air: Vec3::new(air[0] * air[0], air[1] * air[1], air[2] * air[2]),
        haze: Vec2::from_array(haze),
        gels: [
            Vec3::from_array(tube),
            Vec3::from_array(bulb),
            Vec3::from_array(hidden),
        ],
    }
}

/// The running tunnels: petrol dark, sodium light.
const TUNNEL: Mood = mood(
    [
        [0.03, 0.25, 0.36, 0.55],
        [0.42, 0.42, 0.38, 0.12],
        [1.0, 0.8, 0.46, 0.22],
    ],
    [1.5, 1.14, 1.3, 0.35],
    [0.04, 0.14, 0.19],
    [70.0, 0.075],
    [[0.7, 1.0, 0.95], [1.5, 0.72, 0.2], [1.4, 0.6, 0.16]],
);
/// The old brick line: indigo shade, candles.
const BRICK: Mood = mood(
    [
        [0.13, 0.08, 0.32, 0.55],
        [0.6, 0.3, 0.26, 0.12],
        [1.0, 0.74, 0.4, 0.25],
    ],
    [1.5, 1.14, 1.3, 0.35],
    [0.12, 0.06, 0.17],
    [60.0, 0.08],
    [[1.2, 0.8, 0.5], [1.6, 0.56, 0.16], [1.6, 0.42, 0.12]],
);
/// The worn, drowned stretches: deep water, and lamps gone the colour of acid.
const DROWNED: Mood = mood(
    [
        [0.02, 0.17, 0.27, 0.58],
        [0.3, 0.44, 0.3, 0.14],
        [0.92, 1.0, 0.46, 0.28],
    ],
    [1.5, 1.14, 1.25, 0.35],
    [0.03, 0.14, 0.15],
    [50.0, 0.1],
    [[0.6, 1.1, 0.95], [1.35, 1.05, 0.2], [0.5, 1.2, 0.3]],
);
/// The shelter the players wake in: a clinic's green, an alarm's red. Its lamps show the way: they
/// lean to it less than the others'.
const SHELTER: Mood = mood(
    [
        [0.04, 0.24, 0.27, 0.5],
        [0.36, 0.5, 0.44, 0.15],
        [0.9, 1.0, 0.86, 0.25],
    ],
    [1.0, 1.18, 1.4, 0.3],
    [0.03, 0.11, 0.11],
    [70.0, 0.04],
    [[0.62, 1.0, 0.86], [1.4, 0.8, 0.34], [1.35, 0.66, 0.2]],
);
/// The abandoned station: violet, a cyan that has gone bad, magenta where a sign still burns.
const ABANDONED: Mood = mood(
    [
        [0.2, 0.06, 0.38, 0.6],
        [0.34, 0.34, 0.5, 0.18],
        [0.66, 1.0, 0.94, 0.3],
    ],
    [1.6, 1.15, 1.3, 0.4],
    [0.12, 0.06, 0.2],
    [55.0, 0.11],
    [[0.35, 1.2, 1.1], [1.4, 0.24, 0.8], [1.2, 0.16, 0.9]],
);
/// The stations' four lines (see [`Line`]): the tubes light the platform for who waits there, the
/// hidden lamps and those across the track answer in the other colour. Malachite: emerald halls,
/// gold lamps.
const MALACHITE: Mood = mood(
    [
        [0.02, 0.24, 0.27, 0.5],
        [0.3, 0.5, 0.42, 0.14],
        [1.0, 0.92, 0.66, 0.24],
    ],
    [1.3, 1.16, 1.35, 0.35],
    [0.04, 0.17, 0.17],
    [90.0, 0.05],
    [[1.25, 1.0, 0.6], [1.5, 0.8, 0.26], [0.16, 1.3, 0.72]],
);
/// Rose marble under crimson coves, and a cold blue across the track.
const RUBY: Mood = mood(
    [
        [0.2, 0.04, 0.26, 0.5],
        [0.6, 0.3, 0.32, 0.12],
        [1.0, 0.88, 0.76, 0.24],
    ],
    [1.3, 1.16, 1.35, 0.35],
    [0.16, 0.05, 0.14],
    [90.0, 0.05],
    [[1.2, 1.0, 0.86], [0.3, 0.75, 1.4], [1.7, 0.16, 0.24]],
);
/// Ultramarine vaults over a peach platform.
const COBALT: Mood = mood(
    [
        [0.05, 0.1, 0.4, 0.55],
        [0.4, 0.4, 0.56, 0.12],
        [1.0, 0.86, 0.7, 0.24],
    ],
    [1.3, 1.16, 1.35, 0.35],
    [0.05, 0.08, 0.24],
    [90.0, 0.05],
    [[1.3, 0.9, 0.62], [1.4, 0.62, 0.3], [0.16, 0.4, 1.9]],
);
/// Honey, over violet shade.
const AMBER: Mood = mood(
    [
        [0.17, 0.07, 0.33, 0.52],
        [0.6, 0.42, 0.28, 0.12],
        [1.0, 0.88, 0.52, 0.26],
    ],
    [1.3, 1.16, 1.35, 0.35],
    [0.12, 0.07, 0.19],
    [90.0, 0.05],
    [[1.2, 0.95, 0.72], [0.75, 0.35, 1.5], [1.7, 0.72, 0.1]],
);
/// A town by day or in the evening: teal in the shade, apricot in the sun. In the open, the light and
/// the air are the sky's.
const TOWN: Mood = mood(
    [
        [0.08, 0.2, 0.36, 0.45],
        [0.6, 0.46, 0.4, 0.08],
        [1.0, 0.88, 0.68, 0.22],
    ],
    [1.05, 1.16, 1.3, 0.25],
    [0.0, 0.0, 0.0],
    [0.0, 0.015],
    [[0.0; 3]; 3],
);
/// A town under the snow for good: an ultramarine night the lamps burn pink holes in.
const WINTER: Mood = mood(
    [
        [0.07, 0.1, 0.4, 0.58],
        [0.38, 0.34, 0.62, 0.2],
        [1.0, 0.82, 0.68, 0.26],
    ],
    [1.05, 1.16, 1.2, 0.35],
    [0.0, 0.0, 0.0],
    [0.0, 0.02],
    [[0.0; 3]; 3],
);
/// The great store (see [`super::hall`]) as it was left: the blue of a moon through dirty glass, its shade a
/// violet, for the snow and the signals' red alone to be warm.
const HALL_DARK: Mood = Mood {
    sky: Vec3::new(0.036, 0.072, 0.135),
    ground: Vec3::new(0.026, 0.05, 0.088),
    ..mood(
        [
            [0.06, 0.15, 0.31, 0.5],
            [0.24, 0.4, 0.52, 0.24],
            [0.8, 0.93, 1.0, 0.3],
        ],
        [2.2, 1.12, 0.92, 0.35],
        [0.05, 0.08, 0.19],
        [110.0, 0.05],
        HALL_GELS,
    )
};
/// The same once its breaker is thrown: a New Year's evening, honey and rose over aubergine shade.
const HALL_LIT: Mood = mood(
    [
        [0.2, 0.05, 0.28, 0.46],
        [0.62, 0.34, 0.3, 0.12],
        [1.0, 0.88, 0.6, 0.26],
    ],
    [0.95, 1.16, 1.22, 0.3],
    [0.2, 0.1, 0.17],
    [150.0, 0.035],
    HALL_GELS,
);
/// Its shops' tubes, cool against the honey of its globes, and the chandeliers' rose on its vault.
const HALL_GELS: [[f32; 3]; 3] = [[0.66, 1.0, 0.98], [1.5, 0.86, 0.34], [1.5, 0.5, 0.4]];
/// The mood the camera is in.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Zone(pub Mood);

impl Default for Zone {
    fn default() -> Self {
        Self(TOWN)
    }
}

impl Zone {
    /// The mood at `eye`, without easing.
    pub fn at(map: &Map, arena: &Arena, eye: Vec3) -> Self {
        let module = map.elements.iter().find_map(|element| match element {
            Element::Module(module) if module.contains(eye) => Some(module),
            _ => None,
        });
        Self(match module {
            Some(module) if arena.is_underground(eye) => match module.kind {
                ModuleKind::StationSide | ModuleKind::StationExit | ModuleKind::StationExitEnd => {
                    match Line::of(map, module) {
                        Line::Malachite => MALACHITE,
                        Line::Ruby => RUBY,
                        Line::Cobalt => COBALT,
                        Line::Amber => AMBER,
                    }
                }
                ModuleKind::StationAbandoned => ABANDONED,
                ModuleKind::Introduction => SHELTER,
                ModuleKind::StraightBrick
                | ModuleKind::BendLeftBrick
                | ModuleKind::BendRightBrick
                | ModuleKind::DeadEndBricked => BRICK,
                ModuleKind::StraightWorn
                | ModuleKind::GentleLeftWorn
                | ModuleKind::GentleRightWorn
                | ModuleKind::JunctionLeftWorn
                | ModuleKind::JunctionRightWorn
                | ModuleKind::DeadEndRubble => DROWNED,
                _ => TUNNEL,
            },
            _ if arena.hall(eye).is_some() => HALL_DARK,
            _ if map.sky.permanent_snow => WINTER,
            _ => TOWN,
        })
    }

    /// The same once the lamps around `eye` are lit, in a hall: `light` says how much.
    #[must_use]
    pub fn powered(self, light: &HallLight, eye: Vec3) -> Self {
        match self.0 == HALL_DARK {
            true => Self(HALL_DARK.mix(&HALL_LIT, light.at(eye))),
            false => self,
        }
    }
}

fn enter_zones(
    time: Res<Time>,
    map: Option<Res<Map>>,
    arena: Option<Res<Arena>>,
    camera: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    light: Res<HallLight>,
    mut zone: ResMut<Zone>,
) {
    let (Some(map), Some(arena), Some(camera)) = (map, arena, camera) else {
        return;
    };
    let eye = camera.translation();
    let there = Zone::at(&map, &arena, eye).powered(&light, eye);
    if zone.0 != there.0 {
        let t = 1.0 - (-time.delta_secs() / EASING).exp();
        zone.0 = zone.0.mix(&there.0, t);
    }
}

/// What print.wesl reads: see it.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Debug, Default)]
#[extract_app(bevy::render::RenderApp)]
pub struct Print {
    clip_from_world: Mat4,
    eye: Vec4,
    forward: Vec4,
    right: Vec4,
    up: Vec4,
    dark: Vec4,
    middle: Vec4,
    light: Vec4,
    tone: Vec4,
    marks: Vec4,
}

impl FullscreenMaterial for Print {
    fn fragment_shader() -> ShaderRef {
        "shaders/print.wesl".into()
    }

    fn schedule() -> impl bevy::ecs::schedule::ScheduleLabel + Clone {
        Core3d
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core3dSystems::PostProcess)
            .after(bloom)
            .before(tonemapping)
    }
}

/// What a camera needs for the world it draws to be printed.
pub fn press() -> impl Bundle {
    (
        Hdr,
        Print::default(),
        Bloom {
            intensity: 0.16,
            ..Bloom::NATURAL
        },
    )
}

/// The lines, the grain, the corners' shade and the mirrors.
const MARKS: Vec4 = Vec4::new(0.8, 1.0, 1.0, 0.9);

/// How far things have lines around them, in meters: no further than one sees, or they would show
/// through the fog.
const LINED: f32 = 45.0;

fn set_the_press(
    zone: Res<Zone>,
    atmosphere: Res<Atmosphere>,
    (depth, hall): (Res<Depth>, Res<HallLight>),
    mut cameras: Query<(&GlobalTransform, &Projection, &mut Print), With<Viewer>>,
) {
    let lined = LINED
        .min(atmosphere.fog_end)
        .lerp(LINED, closed(*depth, &hall));
    for (place, projection, mut print) in &mut cameras {
        let Projection::Perspective(lens) = projection else {
            continue;
        };
        let high = (lens.fov / 2.0).tan();
        let Mood {
            dark,
            middle,
            light,
            tone,
            ..
        } = zone.0;
        *print = Print {
            clip_from_world: projection.get_clip_from_view() * place.affine().inverse(),
            eye: place.translation().extend(lined),
            forward: Vec3::from(place.forward()).extend(0.0),
            right: (Vec3::from(place.right()) * high * lens.aspect_ratio).extend(0.0),
            up: (Vec3::from(place.up()) * high).extend(0.0),
            dark,
            middle,
            light,
            tone,
            marks: MARKS,
        };
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Zone>()
        .add_plugins(FullscreenMaterialPlugin::<Print>::default())
        .add_systems(Update, enter_zones)
        .add_systems(PostUpdate, set_the_press.after(TransformSystems::Propagate));
}
