//! What moves is drawn up to a distance that depends on its size: past it, it would cover less than
//! two of the picture's 448 lines even through the narrowest aim, or stand where the haze is at its
//! thickest. Drawing it there costs as much as drawing it close. The city has levels of detail of
//! its own (see `super::city`).

use bevy::camera::visibility::{VisibilityRange, VisibilitySystems};
use bevy::prelude::*;

/// The farthest anything is drawn, in meters: past where the haze ends at any time of day (520 m at
/// noon, see `super::atmosphere`), so that it only shows through the last tenth of the haze.
const HAZE_LIMIT: f32 = 560.0;
/// How far a thing a meter across is drawn: there, it covers two lines through the narrowest field
/// of view the settings allow (35°), narrowed by aiming (to 21°).
const PER_METER: f32 = 600.0;
/// The last share of its distance over which a thing dithers out (see `retro.wesl`).
const FADE: f32 = 0.1;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        give_ranges.before(VisibilitySystems::CheckVisibility),
    );
}

/// How far an entity, and whatever is drawn below it, is drawn.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct DrawDistance {
    meters: f32,
    /// Measured from the middle of its meshes' bounds rather than from their origin: for models
    /// that stay at the origin while their bones move (the bodies of the dead). Those vanish at
    /// once: the shader's dither can only measure from the origin.
    from_bounds: bool,
}

impl DrawDistance {
    /// For something `size` meters across at most.
    pub fn of_size(size: f32) -> Self {
        Self {
            meters: (size * PER_METER).min(HAZE_LIMIT),
            from_bounds: false,
        }
    }

    /// The same distance, measured from the middle of the meshes' bounds.
    pub fn measured_from_bounds(self) -> Self {
        Self {
            from_bounds: true,
            ..self
        }
    }

    fn range(self) -> VisibilityRange {
        let fade = if self.from_bounds { 0.0 } else { FADE };
        VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: self.meters * (1.0 - fade)..self.meters,
            use_aabb: self.from_bounds,
        }
    }
}

/// Gives each new mesh the range of the nearest of itself and its ancestors with a
/// [`DrawDistance`]: models are spawned piece by piece, under the entity they show, and ranges
/// don't pass down to children.
fn give_ranges(
    meshes: Query<Entity, Added<Mesh3d>>,
    distances: Query<&DrawDistance>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    for mesh in &meshes {
        let distance = core::iter::once(mesh)
            .chain(parents.iter_ancestors(mesh))
            .find_map(|entity| distances.get(entity).ok());
        if let Some(distance) = distance {
            commands.entity(mesh).insert(distance.range());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_things_go_before_big_ones_and_nothing_past_the_haze() {
        let pigeon = DrawDistance::of_size(0.3).range();
        let crate_ = DrawDistance::of_size(0.6).range();
        let player = DrawDistance::of_size(1.8).range();
        assert!(pigeon.end_margin.end < crate_.end_margin.end);
        assert!(crate_.end_margin.end < player.end_margin.end);
        assert_eq!(player.end_margin.end, HAZE_LIMIT);
        // Dithered out over the end of its distance.
        assert!(player.end_margin.start < player.end_margin.end);
        assert!(!player.use_aabb);
    }

    #[test]
    fn bodies_measured_from_their_bounds_vanish_at_once() {
        let body = DrawDistance::of_size(1.8).measured_from_bounds().range();
        assert!(body.use_aabb);
        assert_eq!(body.end_margin.start, body.end_margin.end);
    }

    #[test]
    fn ranges_reach_the_meshes_below() {
        let mut app = App::new();
        app.add_systems(Update, give_ranges);
        let root = app.world_mut().spawn(DrawDistance::of_size(0.5)).id();
        let middle = app.world_mut().spawn(ChildOf(root)).id();
        let mesh = app
            .world_mut()
            .spawn((ChildOf(middle), Mesh3d::default()))
            .id();
        let unrelated = app.world_mut().spawn(Mesh3d::default()).id();
        app.update();
        let range = app.world().get::<VisibilityRange>(mesh);
        assert!(range == Some(&DrawDistance::of_size(0.5).range()));
        assert!(app.world().get::<VisibilityRange>(unrelated).is_none());
    }
}
