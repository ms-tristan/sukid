//! Names above the other players' heads, in their color, with their life bar under it, as the
//! multiplayer games of the time drew them. A tag only shows within [`SHOWN_WITHIN`], and not
//! through the city's walls.

use super::PresentationSystems;
use super::camera::OrbitCamera;
use super::players::{BodyHeight, PlayerVisuals, name_color};
use crate::AppState;
use crate::ui::{self, palette};
use bevy::prelude::*;
use bevy::ui::UiSystems;
use lightyear::prelude::Controlled;
use sukid_shared::arena;
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::protocol::{Health, PlayerId};

/// How far names can be read from, in meters.
const SHOWN_WITHIN: f32 = 30.0;
/// How high above the body the tag floats, in meters.
const ABOVE_HEAD: f32 = 0.45;
/// The width of a tag, in pixels: names are centered in it.
const TAG_WIDTH: f32 = 140.0;
const BAR_WIDTH: f32 = 36.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (spawn_tags, despawn_orphans).run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        place_tags
            .after(PresentationSystems::Camera)
            .before(UiSystems::Layout)
            .run_if(in_state(AppState::InGame)),
    );
}

/// The tag of a player: a node of the interface.
#[derive(Component)]
struct NameTag {
    player: Entity,
    bar: Entity,
}

/// Marks the players that have a tag.
#[derive(Component)]
struct Tagged;

fn spawn_tags(
    players: Query<
        (Entity, &PlayerId, &PlayerName),
        (With<PlayerVisuals>, Without<Controlled>, Without<Tagged>),
    >,
    mut commands: Commands,
) {
    for (player, id, name) in &players {
        let bar = commands
            .spawn((
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                ui::raised(palette::HEALTH).0,
            ))
            .id();
        let frame = commands
            .spawn((
                Node {
                    width: px(BAR_WIDTH),
                    height: px(5),
                    padding: px(1).all(),
                    ..default()
                },
                BackgroundColor(Color::BLACK),
                ui::hard_shadow(1.0),
            ))
            .add_child(bar)
            .id();
        commands
            .spawn((
                Name::new(format!("Name tag of {name}")),
                NameTag { player, bar },
                DespawnOnExit(AppState::InGame),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(TAG_WIDTH),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(1),
                    ..default()
                },
                // Until placed.
                Visibility::Hidden,
                children![(
                    Text::new(name.as_str()),
                    TextFont::from_font_size(13.0),
                    TextColor(name_color(id.0)),
                    TextLayout::justify(Justify::Center),
                )],
            ))
            .add_child(frame);
        commands.entity(player).insert(Tagged);
    }
}

/// Tags of players who left.
fn despawn_orphans(
    tags: Query<(Entity, &NameTag)>,
    players: Query<(), With<Tagged>>,
    mut commands: Commands,
) {
    for (tag, NameTag { player, .. }) in &tags {
        if !players.contains(*player) {
            commands.entity(tag).despawn();
        }
    }
}

/// Puts each tag where its player's head is on screen, once the camera has moved.
fn place_tags(
    camera: Single<(&Camera, &Transform), With<OrbitCamera>>,
    ui_scale: Res<UiScale>,
    players: Query<(&Transform, &BodyHeight, &Life, &Health)>,
    mut tags: Query<(&NameTag, &mut Node, &mut Visibility)>,
    mut bars: Query<&mut Node, Without<NameTag>>,
) {
    let (camera, camera_transform) = *camera;
    // The camera has no parent: its transform is where it is, before propagation.
    let view = GlobalTransform::from(*camera_transform);
    let eye = camera_transform.translation;
    for (tag, mut node, mut visibility) in &mut tags {
        let Ok((transform, height, life, health)) = players.get(tag.player) else {
            continue;
        };
        let head = transform.translation + Vec3::Y * (height.0 + ABOVE_HEAD);
        let to_head = head - eye;
        let distance = to_head.length();
        let seen = life.is_alive()
            && distance < SHOWN_WITHIN
            && arena::raycast(eye, to_head / distance.max(f32::EPSILON), distance).is_none();
        let on_screen = camera.world_to_viewport(&view, head).ok().filter(|_| seen);
        visibility.set_if_neq(if on_screen.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let Some(point) = on_screen else {
            continue;
        };
        // The interface is scaled; the viewport is in lines of the picture.
        let point = point / ui_scale.0;
        node.left = px(point.x - TAG_WIDTH / 2.0);
        // The tag's bottom (its life bar) at the point.
        node.top = px(point.y - 20.0);
        if let Ok(mut bar) = bars.get_mut(tag.bar) {
            bar.width = percent(health.fraction().clamp(0.0, 1.0) * 100.0);
        }
    }
}
