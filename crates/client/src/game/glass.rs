//! The glass of the map breaking (see [`sukid_shared::glass`]): each pane is drawn on its own
//! (see `city`), hidden once the server says it is broken, and shown shattering: shards falling
//! and the crash of it, for panes that break while the player is there.

use super::effects::Effects;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::glass::BrokenPanes;

/// A pane of glass of the city, by its place among the arena's.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct PaneVisual(pub usize);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        show_breaks
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

/// Hides the broken panes; those that break now shatter. What was broken before the player came
/// is only hidden.
fn show_breaks(
    glazing: Query<&BrokenPanes>,
    mut panes: Query<(&PaneVisual, &mut Visibility)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    arena: Res<Arena>,
    mut seen: Local<Option<BrokenPanes>>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let broken = glazing.iter().next().cloned().unwrap_or_default();
    if seen.as_ref() == Some(&broken) {
        return;
    }
    let first = seen.is_none();
    let before = seen.take().unwrap_or_default();
    for (pane, mut visibility) in &mut panes {
        let hidden = broken.is_broken(pane.0);
        visibility.set_if_neq(if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    if !first {
        for index in broken.broken().filter(|&index| !before.is_broken(index)) {
            let Some(pane) = arena.panes().get(index) else {
                continue;
            };
            effects.shatter(pane.center, pane.half, pane.yaw);
            let volume = listener
                .as_ref()
                .map_or(1.0, |at| distance_volume(at.translation(), pane.center));
            if volume > 0.0 {
                commands.trigger(
                    PlaySound::new(SoundEffect::GlassBreak)
                        .at(pane.center)
                        .with_volume(volume),
                );
            }
        }
    }
    *seen = Some(broken);
}
