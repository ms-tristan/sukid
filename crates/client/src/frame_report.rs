//! Logs how long frames take, every few seconds (the client's `--diagnostics`). An average hides
//! what players feel: with vertical sync, a frame a little longer than the screen's refresh is
//! shown a whole refresh later, so a few slow frames halve the frame rate.
//!
//! Less often, it also counts what the world holds (entities by kind, assets): a game that slows
//! down the longer it runs is keeping something it should let go, and the count that keeps growing
//! names it.

use crate::game::RetroMaterial;
use bevy::audio::AudioSource;
use bevy::prelude::*;
use core::time::Duration;

/// How often the report is logged.
const PERIOD: Duration = Duration::from_secs(2);
/// How often the census is logged.
const CENSUS_PERIOD: Duration = Duration::from_secs(10);
/// How many kinds of entities the census lists, the most numerous first.
const CENSUS_KINDS: usize = 8;
/// A frame longer than this missed a 60 Hz screen's refresh (16.7 ms), with room for the jitter of
/// frames paced by vertical sync, which last 16.7 ms give or take a little.
const MISSED: Duration = Duration::from_millis(20);

pub struct FrameReportPlugin;

impl Plugin for FrameReportPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, (report, census));
    }
}

/// The frames of a period.
#[derive(Debug, PartialEq)]
struct Summary {
    frames: usize,
    median: Duration,
    p95: Duration,
    worst: Duration,
    /// How many took longer than [`MISSED`].
    missed: usize,
}

fn summarize(mut frames: Vec<Duration>) -> Option<Summary> {
    if frames.is_empty() {
        return None;
    }
    frames.sort_unstable();
    let at = |share: f32| frames[((frames.len() - 1) as f32 * share).round() as usize];
    Some(Summary {
        frames: frames.len(),
        median: at(0.5),
        p95: at(0.95),
        worst: frames[frames.len() - 1],
        missed: frames.iter().filter(|frame| **frame > MISSED).count(),
    })
}

fn report(time: Res<Time<Real>>, mut frames: Local<Vec<Duration>>, mut since: Local<Duration>) {
    frames.push(time.delta());
    *since += time.delta();
    if *since < PERIOD {
        return;
    }
    *since = Duration::ZERO;
    if let Some(summary) = summarize(core::mem::take(&mut *frames)) {
        let ms = |duration: Duration| duration.as_secs_f32() * 1000.0;
        info!(
            "frames: {} in {:?}, median {:.1} ms, 95% under {:.1} ms, worst {:.1} ms, {} missed a 60 Hz refresh",
            summary.frames,
            PERIOD,
            ms(summary.median),
            ms(summary.p95),
            ms(summary.worst),
            summary.missed,
        );
    }
}

/// Logs how many entities there are, the most numerous kinds (entities with the same components),
/// and how many assets of the kinds the game makes while it runs.
fn census(world: &mut World, mut since: Local<Duration>) {
    *since += world.resource::<Time<Real>>().delta();
    if *since < CENSUS_PERIOD {
        return;
    }
    *since = Duration::ZERO;
    let mut kinds: Vec<_> = world
        .archetypes()
        .iter()
        .filter(|archetype| !archetype.is_empty())
        .collect();
    kinds.sort_by_key(|archetype| core::cmp::Reverse(archetype.len()));
    let assets = format!(
        "meshes {}, materials {}, images {}, sounds {}, animation graphs {}",
        world.resource::<Assets<Mesh>>().len(),
        world.resource::<Assets<RetroMaterial>>().len(),
        world.resource::<Assets<Image>>().len(),
        world.resource::<Assets<AudioSource>>().len(),
        world.resource::<Assets<AnimationGraph>>().len(),
    );
    info!(
        "census: {} entities; {assets}",
        world.entities().count_spawned()
    );
    for archetype in kinds.into_iter().take(CENSUS_KINDS) {
        let components: Vec<String> = archetype
            .components()
            .iter()
            .filter_map(|id| world.components().get_name(*id))
            .map(|name| name.shortname().to_string())
            .collect();
        info!("census: {:>6} x {}", archetype.len(), components.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_frames_show_in_the_tail_not_in_the_median() {
        let mut frames = vec![Duration::from_millis(10); 95];
        frames.extend([Duration::from_millis(40); 5]);
        let summary = summarize(frames).unwrap();
        assert_eq!(summary.frames, 100);
        assert_eq!(summary.median, Duration::from_millis(10));
        assert_eq!(summary.worst, Duration::from_millis(40));
        assert_eq!(summary.missed, 5);
        assert!(summarize(Vec::new()).is_none());
    }
}
