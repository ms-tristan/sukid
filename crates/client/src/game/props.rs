//! Shows the props where the server says they are.
//!
//! They're interpolated: [`Position`] and [`Orientation`] hold the value to display (see
//! [`super::players`]), slightly in the past.

use super::PresentationSystems;
use super::carried_lamps;
use super::draw_distance::DrawDistance;
use super::models::{ModelStyle, Models};
use super::npcs::CreatureModels;
use super::render::Stands;
use super::vehicles::VehicleLook;
use crate::audio::{PROP_SCRAPE, TROLLEY, WorldLoop, distance_volume};
use crate::settings::{AudioSettings, Settings};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::props::{Grabbed, PropKind, PropScale};
use sukid_shared::protocol::{Orientation, Position};
use sukid_shared::ragdoll::{BodyPart, Corpse, HumanPart, Remains};

/// Marks the props whose visuals were spawned.
#[derive(Component)]
struct PropVisuals;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Models>();
    app.add_systems(Update, spawn_visuals);
    app.add_systems(
        Update,
        (start_scraping, scrape)
            .chain()
            .run_if(resource_exists::<Arena>.and_then(resource_exists::<Settings>)),
    );
    app.add_systems(
        PostUpdate,
        sync_transforms.in_set(PresentationSystems::SyncTransforms),
    );
}

/// Gives props a model once their state is known (interpolated entities get their first state a
/// little after being spawned, when the interpolation timeline reaches it).
fn spawn_visuals(
    props: Query<
        (
            Entity,
            &PropKind,
            &Position,
            &Orientation,
            Option<&PropScale>,
            Option<&Corpse>,
        ),
        Without<PropVisuals>,
    >,
    models: Res<Models>,
    creatures: Res<CreatureModels>,
    mut commands: Commands,
) {
    for (entity, kind, position, orientation, scale, corpse) in &props {
        let scale = scale.map_or(1.0, |scale| scale.0);
        // The parts of an animal's body go at once, as far as the animal would.
        let size = match corpse {
            Some(Corpse {
                of: Remains::Npc(npc),
                ..
            }) => npc.kind.definition().body.height,
            _ => kind.definition().shape.size().max_element() * scale,
        };
        commands.entity(entity).insert((
            PropVisuals,
            DrawDistance::of_size(size),
            Transform::from_translation(position.0)
                .with_rotation(orientation.0)
                .with_scale(Vec3::splat(scale)),
            Visibility::default(),
        ));
        if let Some(lamps) = carried_lamps::of_prop(*kind) {
            commands.entity(entity).insert(lamps);
        }
        // A body gets one shadow, under its trunk, not one per limb.
        let shadowless = matches!(kind, PropKind::Body(part)
            if *part != part.skeleton().root() && *part != BodyPart::Human(HumanPart::Torso));
        if !shadowless {
            commands.entity(entity).insert(standing(*kind, scale));
        }
        // An animal's body is drawn part by part; a human one with the character's model (see
        // `super::corpses`).
        if let (
            PropKind::Body(part),
            Some(Corpse {
                of: Remains::Npc(npc),
                ..
            }),
        ) = (kind, corpse)
        {
            creatures.attach(&mut commands, entity, *part, *npc);
        } else if let PropKind::Vehicle(vehicle) = kind {
            // A Blender model (see `super::vehicles`).
            commands.entity(entity).insert(VehicleLook(*vehicle));
        } else {
            models.attach(&mut commands, entity, *kind, &ModelStyle::default());
        }
    }
}

/// How a prop stands in the light, around its middle: as wide as it is across, whatever its turn.
pub(super) fn standing(kind: PropKind, scale: f32) -> Stands {
    let size = kind.definition().shape.size() * scale;
    Stands {
        radius: size.x.min(size.z) * 0.5,
        height: size.y,
        middle: size.y / 2.0,
    }
}

fn sync_transforms(
    mut props: Query<
        (&Position, &Orientation, Option<&PropScale>, &mut Transform),
        With<PropVisuals>,
    >,
) {
    for (position, orientation, scale, mut transform) in &mut props {
        // Interpolation writes the state on every frame, even of props at rest. The scale may
        // arrive a little after the prop does.
        let scale = scale.map_or(1.0, |scale| scale.0);
        transform.set_if_neq(
            Transform::from_translation(position.0)
                .with_rotation(orientation.0)
                .with_scale(Vec3::splat(scale)),
        );
    }
}

/// The loop of a grabbed prop rubbing on the ground, a child of the prop: where the prop was last
/// frame, and how fast it slides.
#[derive(Component, Default)]
struct Scraping {
    last: Option<Vec3>,
    speed: f32,
}

/// How fast a dragged prop slides at full volume, in meters per second.
const SCRAPING_SPEED: f32 = 1.5;
/// How far over the ground a prop's underside rubs on it still, in meters.
const RUBBING: f32 = 0.12;
/// How long the measured speed takes to follow the prop, in seconds.
const SCRAPE_SMOOTHING: f32 = 0.12;

/// A prop just grabbed gets its scraping loop, silent until it slides on the ground.
fn start_scraping(
    assets: Res<AssetServer>,
    grabbed: Query<(Entity, &PropKind), Added<Grabbed>>,
    new: Query<(Entity, &PropKind), Added<PropKind>>,
    mut commands: Commands,
) {
    let on_wheels = |(_, kind): &(Entity, &PropKind)| **kind == PropKind::Trolley;
    let dragged = grabbed.iter().filter(|prop| !on_wheels(prop));
    // A trolley rattles whoever pushes it, and goes on by itself.
    let trolleys = new.iter().filter(on_wheels);
    for (prop, kind) in dragged.chain(trolleys) {
        let file = if *kind == PropKind::Trolley {
            TROLLEY
        } else {
            PROP_SCRAPE
        };
        commands.entity(prop).with_child((
            Name::new("Scraping"),
            Scraping::default(),
            Transform::default(),
            WorldLoop::new(assets.load(file)),
        ));
    }
}

/// A grabbed prop dragged over the ground scrapes on it, louder and higher the faster it goes;
/// let go, it falls silent.
#[allow(clippy::type_complexity)]
fn scrape(
    time: Res<Time>,
    arena: Res<Arena>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    props: Query<(
        &PropKind,
        &Position,
        &Orientation,
        Option<&PropScale>,
        Has<Grabbed>,
    )>,
    mut loops: Query<(Entity, &ChildOf, &mut Scraping, &mut WorldLoop)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, parent, mut scraping, mut world_loop) in &mut loops {
        let Ok((kind, position, orientation, scale, held)) = props.get(parent.parent()) else {
            continue;
        };
        if !held && *kind != PropKind::Trolley {
            commands.entity(entity).despawn();
            continue;
        }
        let at = position.0;
        if let Some(last) = scraping.last
            && dt > 0.0
        {
            let slid = (at - last).xz().length() / dt;
            scraping.speed += (slid - scraping.speed) * (1.0 - (-dt / SCRAPE_SMOOTHING).exp());
        }
        scraping.last = Some(at);
        let Some(listener) = listener.as_ref() else {
            continue;
        };
        // Its underside, as it lies, on the ground under it.
        let size = kind.definition().shape.size() * scale.map_or(1.0, |scale| scale.0);
        let half = (Mat3::from_quat(orientation.0).abs() * size).y / 2.0;
        let rubbing = at.y - half - arena.ground(at) < RUBBING;
        let sliding = (scraping.speed / SCRAPING_SPEED).min(1.0);
        let gain = global.volume.to_linear() * AudioSettings::gain(settings.audio.effects_volume);
        let volume = gain * distance_volume(listener.translation(), at) * sliding;
        let volume = if rubbing { volume } else { 0.0 };
        world_loop.set(volume, 0.85 + 0.3 * sliding);
    }
}
