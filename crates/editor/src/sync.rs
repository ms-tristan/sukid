//! Keeps what is drawn in step with the document: the city (through the game's own drawing, which
//! follows the `Map` resource), and the props, creatures and ghost of what is being placed.

use bevy::prelude::*;
use sukid_client::scene::Looks;
use sukid_shared::map::Map;
use sukid_shared::npc::Npc;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Heading;

use crate::catalog::Entry;
use crate::document::Document;
use crate::state::{Cursor, Tool, Turn, UiState};

/// How often the city is drawn again while a brush paints, in seconds: it takes a moment.
const CITY_REFRESH: f64 = 0.15;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shown>().init_resource::<Ghost>();
    app.add_systems(PreUpdate, sync_city);
    app.add_systems(Update, (sync_objects, update_ghost));
}

/// Gives the game's scenery the map to draw, when the document changed it. While a brush paints,
/// it waits a little between two pictures.
fn sync_city(
    mut document: ResMut<Document>,
    mut map: ResMut<Map>,
    mouse: Res<ButtonInput<MouseButton>>,
    tool: Res<Tool>,
    time: Res<Time<Real>>,
    mut last: Local<f64>,
) {
    if !document.city_dirty {
        return;
    }
    let now = time.elapsed_secs_f64();
    let painting = *tool == Tool::Terrain && mouse.pressed(MouseButton::Left);
    if painting && now - *last < CITY_REFRESH {
        return;
    }
    *last = now;
    document.city_dirty = false;
    map.clone_from(&document.map);
}

#[derive(Component)]
struct PropVisual;

#[derive(Component)]
struct CreatureVisual;

/// What is on screen for the document's props and creatures, in the order of the document's lists.
#[derive(Resource, Default)]
struct Shown {
    props: Vec<(PropKind, Entity)>,
    creatures: Vec<(sukid_shared::npc::NpcKind, Entity)>,
    objects: u64,
    city: u64,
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

    let props = &document.map.props;
    for (i, prop) in props.iter().enumerate() {
        let transform =
            Transform::from_translation(prop.position).with_rotation(prop.orientation());
        match shown.props.get(i).copied() {
            Some((kind, entity)) if kind == prop.kind => {
                if let Ok(mut current) = transforms.get_mut(entity) {
                    current.set_if_neq(transform);
                }
            }
            old => {
                if let Some((_, entity)) = old {
                    commands.entity(entity).despawn();
                }
                let entity = commands
                    .spawn((
                        Name::new(prop.kind.definition().label),
                        PropVisual,
                        transform,
                        Visibility::default(),
                    ))
                    .id();
                looks.prop(&mut commands, entity, prop.kind);
                if i < shown.props.len() {
                    shown.props[i] = (prop.kind, entity);
                } else {
                    shown.props.push((prop.kind, entity));
                }
            }
        }
    }
    for (_, entity) in shown.props.drain(props.len().min(shown.props.len())..) {
        commands.entity(entity).despawn();
    }

    let creatures = &document.map.creatures;
    for (i, creature) in creatures.iter().enumerate() {
        let feet = Vec3::new(creature.at.x, document.ground(creature.at), creature.at.y);
        let transform =
            Transform::from_translation(feet).with_rotation(Heading::new(creature.yaw).to_quat());
        match shown.creatures.get(i).copied() {
            Some((kind, entity)) if kind == creature.kind => {
                if let Ok(mut current) = transforms.get_mut(entity) {
                    current.set_if_neq(transform);
                }
            }
            old => {
                if let Some((_, entity)) = old {
                    commands.entity(entity).despawn();
                }
                let entity = commands
                    .spawn((
                        Name::new(creature.kind.definition().label),
                        CreatureVisual,
                        transform,
                        Visibility::default(),
                    ))
                    .id();
                spawn_creature(&looks, &mut commands, entity, creature.kind, i);
                if i < shown.creatures.len() {
                    shown.creatures[i] = (creature.kind, entity);
                } else {
                    shown.creatures.push((creature.kind, entity));
                }
            }
        }
    }
    for (_, entity) in shown
        .creatures
        .drain(creatures.len().min(shown.creatures.len())..)
    {
        commands.entity(entity).despawn();
    }
}

/// Gives a creature its model, in one of its looks.
fn spawn_creature(
    looks: &Looks,
    commands: &mut Commands,
    entity: Entity,
    kind: sukid_shared::npc::NpcKind,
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
                let lifted = ground + Vec3::Y * crate::document::rest_height(kind, yaw);
                let placement = sukid_shared::map::Placement {
                    kind,
                    position: lifted,
                    yaw,
                };
                Transform::from_translation(lifted).with_rotation(placement.orientation())
            }
            _ => Transform::from_translation(ground).with_rotation(Heading::new(yaw).to_quat()),
        };
        entity.insert((transform, Visibility::Inherited));
    });
}
