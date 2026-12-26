//! Names above the other players' heads, in their color, as the multiplayer games of the time drew
//! them. Nobody's health shows above its head: only the HUD tells a player its own. A tag only
//! shows within [`SHOWN_WITHIN`], and not through the city's walls. A downed player's floats over its
//! body, and says so.

use super::PresentationSystems;
use super::camera::PlayerCamera;
use super::players::{BodyHeight, PlayerVisuals, name_color};
use crate::AppState;
use crate::ui::palette;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use lightyear::prelude::Controlled;
use sukid_shared::arena::Arena;
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::protocol::PlayerId;

/// How far names can be read from, in meters.
const SHOWN_WITHIN: f32 = 30.0;
/// How high above the body the tag floats, in meters.
const ABOVE_HEAD: f32 = 0.45;
/// How high above the middle of a downed player's body, in meters.
const ABOVE_BODY: f32 = 0.5;
/// The width of a tag, in pixels: names are centered in it.
const TAG_WIDTH: f32 = 140.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (spawn_tags, name_tags, despawn_orphans).run_if(in_state(AppState::InGame)),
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
        commands.spawn((
            Name::new(format!("Name tag of {name}")),
            NameTag { player },
            DespawnOnExit(AppState::InGame),
            Node {
                position_type: PositionType::Absolute,
                width: px(TAG_WIDTH),
                justify_content: JustifyContent::Center,
                ..default()
            },
            // Under the rest of the interface.
            GlobalZIndex(-1),
            // Until placed.
            Visibility::Hidden,
            children![(
                Text::new(name.as_str()),
                TextFont::from_font_size(13.0),
                TextColor(name_color(id.0)),
                TextLayout::linebreak(LineBreak::NoWrap),
                Node {
                    padding: UiRect::horizontal(px(6)),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(palette::PLATE),
            )],
        ));
        commands.entity(player).insert(Tagged);
    }
}

/// Writes what each tag says: the name, and whether its player is down.
fn name_tags(
    players: Query<(&PlayerName, &Life)>,
    tags: Query<(&NameTag, &Children)>,
    mut texts: Query<&mut Text>,
) {
    for (tag, children) in &tags {
        let Ok((name, life)) = players.get(tag.player) else {
            continue;
        };
        let text = match life.down() {
            Some(_) => format!("{name} - DOWN"),
            None => name.to_string(),
        };
        let mut texts = texts.iter_many_mut(children);
        while let Some(Ok(mut shown)) = texts.fetch_next() {
            shown.set_if_neq(Text(text.clone()));
        }
    }
}

/// Tags of players who left.
fn despawn_orphans(
    tags: Query<(Entity, &NameTag)>,
    players: Query<(), With<Tagged>>,
    mut commands: Commands,
) {
    for (tag, NameTag { player }) in &tags {
        if !players.contains(*player) {
            commands.entity(tag).despawn();
        }
    }
}

/// Puts each tag where its player's head is on screen, once the camera has moved.
fn place_tags(
    arena: Res<Arena>,
    camera: Single<(&Camera, &Transform), With<PlayerCamera>>,
    ui_scale: Res<UiScale>,
    players: Query<(&Transform, &BodyHeight, &Life)>,
    mut tags: Query<(&NameTag, &mut Node, &mut Visibility)>,
) {
    let (camera, camera_transform) = *camera;
    // The camera has no parent: its transform is where it is, before propagation.
    let view = GlobalTransform::from(*camera_transform);
    let eye = camera_transform.translation;
    for (tag, mut node, mut visibility) in &mut tags {
        let Ok((transform, height, life)) = players.get(tag.player) else {
            continue;
        };
        let above = match life.down() {
            Some(_) => ABOVE_BODY,
            None => height.0 + ABOVE_HEAD,
        };
        let head = transform.translation + Vec3::Y * above;
        let to_head = head - eye;
        let distance = to_head.length();
        let seen = life.death().is_none()
            && distance < SHOWN_WITHIN
            && arena
                .raycast(eye, to_head / distance.max(f32::EPSILON), distance)
                .is_none();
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
        // The bottom of the name at the point.
        node.top = px(point.y - 16.0);
    }
}
