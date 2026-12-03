//! Keeps what is drawn in step with the document: the city (through the game's own drawing, which
//! follows the `Map` resource), and the props, creatures and ghost of what is being placed.

use bevy::prelude::*;
use std::sync::Arc;
use sukid_client::scene::{Looks, SkyPreview};
use sukid_shared::map::Map;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::pack::MapAssets;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Heading;

use crate::catalog::Entry;
use crate::document::Document;
use crate::state::{Cursor, Tool, Turn, UiState};

/// How often the city is drawn again while the mouse button is held (a brush painting, a building
/// dragged), in seconds: it takes a moment.
const CITY_REFRESH: f64 = 0.15;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shown>().init_resource::<Ghost>();
    app.add_systems(PreUpdate, sync_city);
    app.add_systems(Update, (sync_objects, update_ghost, sync_sky));
}

/// Gives the game's scenery the map to draw, when the document changed it. While the mouse button
/// is held, it waits a little between two pictures: the last one is drawn once it is released.
fn sync_city(
    mut document: ResMut<Document>,
    mut map: ResMut<Map>,
    mut assets: ResMut<MapAssets>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time<Real>>,
    mut last: Local<f64>,
) {
    if !document.city_dirty {
        return;
    }
    let now = time.elapsed_secs_f64();
    let dragging = mouse.pressed(MouseButton::Left);
    if dragging && now - *last < CITY_REFRESH {
        return;
    }
    *last = now;
    document.city_dirty = false;
    map.clone_from(&document.map);
    // The files are shared, not copied: the game draws from the very ones the document holds.
    if !Arc::ptr_eq(&assets.0, &document.assets) {
        assets.0 = document.assets.clone();
    }
}

/// Shows the sky the document's map starts with.
fn sync_sky(document: Res<Document>, mut preview: ResMut<SkyPreview>) {
    if preview.0 != document.map.sky {
        preview.0 = document.map.sky;
    }
}

/// What is on screen for the document's props and creatures, in the order of the document's lists.
#[derive(Resource, Default)]
struct Shown {
    props: Vec<(PropKind, Entity)>,
    creatures: Vec<(NpcKind, Entity)>,
    objects: u64,
    city: u64,
}

/// Makes `shown` match `wanted`, one entry per thing: a thing of the same kind only moves, a
/// different one is spawned again, and what is left over is despawned.
fn reconcile<K: PartialEq + Copy>(
    shown: &mut Vec<(K, Entity)>,
    wanted: impl ExactSizeIterator<Item = (K, Transform)>,
    transforms: &mut Query<&mut Transform>,
    commands: &mut Commands,
    mut spawn: impl FnMut(&mut Commands, K, usize, Transform) -> Entity,
) {
    let count = wanted.len();
    for (i, (kind, transform)) in wanted.enumerate() {
        match shown.get(i).copied() {
            Some((shown_kind, entity)) if shown_kind == kind => {
                if let Ok(mut current) = transforms.get_mut(entity) {
                    current.set_if_neq(transform);
                }
            }
            old => {
                if let Some((_, entity)) = old {
                    commands.entity(entity).despawn();
                }
                let entity = spawn(commands, kind, i, transform);
                match shown.get_mut(i) {
                    Some(slot) => *slot = (kind, entity),
                    None => shown.push((kind, entity)),
                }
            }
        }
    }
    for (_, entity) in shown.drain(count.min(shown.len())..) {
        commands.entity(entity).despawn();
    }
}

fn sync_objects(
    document: Res<Document>,
    mut shown: ResMut<Shown>,
    looks: Looks,
    mut transforms: Query<&mut Transform>,
    mut commands: Commands,
) {
    if shown.objects == document.objects_version && shown.city == document.city_version {
        return;
    }
    let shown = &mut *shown;
    shown.objects = document.objects_version;
    shown.city = document.city_version;

    let props = document.map.props.iter().map(|prop| {
        let transform = Transform::from_translation(prop.pose.position)
            .with_rotation(prop.orientation())
            .with_scale(Vec3::splat(prop.pose.scale));
        (prop.kind, transform)
    });
    reconcile(
        &mut shown.props,
        props,
        &mut transforms,
        &mut commands,
        |commands, kind, _, transform| {
            let entity = commands
                .spawn((
                    Name::new(kind.definition().label),
                    transform,
                    Visibility::default(),
                ))
                .id();
            looks.prop(commands, entity, kind);
            entity
        },
    );

    let creatures = document.map.creatures.iter().map(|creature| {
        let feet = document.on_ground(creature.at());
        let transform =
            Transform::from_translation(feet).with_rotation(creature.pose.heading().to_quat());
        (creature.kind, transform)
    });
    reconcile(
        &mut shown.creatures,
        creatures,
        &mut transforms,
        &mut commands,
        |commands, kind, index, transform| {
            let entity = commands
                .spawn((
                    Name::new(kind.definition().label),
                    transform,
                    Visibility::default(),
                ))
                .id();
            spawn_creature(&looks, commands, entity, kind, index);
            entity
        },
    );
}

/// Gives a creature its model, in one of its looks.
fn spawn_creature(
    looks: &Looks,
    commands: &mut Commands,
    entity: Entity,
    kind: NpcKind,
    index: usize,
) {
    let variants = kind.definition().variants.max(1);
    let npc = Npc {
        kind,
        variant: (index % usize::from(variants)) as u8,
    };
    looks.creature(commands, entity, npc);
}

/// The model that follows the mouse while a prop or a creature is being placed.
#[derive(Resource, Default)]
struct Ghost {
    entry: Option<Entry>,
    entity: Option<Entity>,
}

fn update_ghost(
    tool: Res<Tool>,
    cursor: Res<Cursor>,
    ui: Res<UiState>,
    turn: Res<Turn>,
    mut ghost: ResMut<Ghost>,
    looks: Looks,
    mut commands: Commands,
) {
    let entry = match *tool {
        Tool::Place(entry @ (Entry::Prop(_) | Entry::Creature(_))) => Some(entry),
        _ => None,
    };
    if ghost.entry != entry {
        if let Some(entity) = ghost.entity.take() {
            commands.entity(entity).despawn();
        }
        ghost.entry = entry;
        if let Some(entry) = entry {
            let entity = commands
                .spawn((Name::new("Ghost"), Transform::default(), Visibility::Hidden))
                .id();
            match entry {
                Entry::Prop(kind) => looks.prop(&mut commands, entity, kind),
                Entry::Creature(kind) => spawn_creature(&looks, &mut commands, entity, kind, 0),
                _ => {}
            }
            ghost.entity = Some(entity);
        }
        return;
    }
    let (Some(entry), Some(entity)) = (ghost.entry, ghost.entity) else {
        return;
    };
    let yaw = turn.yaw;
    let shown = cursor.snapped.filter(|_| !ui.over_ui);
    commands.queue(move |world: &mut World| {
        let Ok(mut entity) = world.get_entity_mut(entity) else {
            return;
        };
        let Some(ground) = shown else {
            entity.insert(Visibility::Hidden);
            return;
        };
        let transform = match entry {
            Entry::Prop(kind) => {
                let mut placement = sukid_shared::map::Placement::new(kind, ground, yaw);
                placement.pose.position.y += crate::document::rest_height(&placement);
                Transform::from_translation(placement.pose.position)
                    .with_rotation(placement.orientation())
            }
            _ => Transform::from_translation(ground).with_rotation(Heading::new(yaw).to_quat()),
        };
        entity.insert((transform, Visibility::Inherited));
    });
}
