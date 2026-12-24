//! The horde, before it is there (see [`sukid_shared::horde`]): the longer the train stays, the more
//! often its groans come up the tunnel and the lamps lose power; as a wave comes, they all falter and
//! it is heard close. No other sign counts it down.

use super::render::{LampPower, hash};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::horde::Horde;
use sukid_shared::train::rail;

/// It isn't heard nor seen before it is this stirred.
const FAINT: u8 = 4;
/// How far down the tunnel it is heard, in meters.
const DOWN_THE_TUNNEL: f32 = 30.0;
/// How loud it still is up in the streets, far from a station's stairs.
const THROUGH_THE_STREETS: f32 = 0.3;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (falter, groan.run_if(resource_exists::<Arena>)).run_if(in_state(AppState::InGame)),
    );
    app.add_systems(OnExit(AppState::InGame), |mut power: ResMut<LampPower>| {
        *power = LampPower::default();
    });
}

/// How much power the city's lamps get at `time` seconds: in some windows of two seconds, it comes
/// and goes; in all of them as a wave comes.
fn power(horde: Horde, time: f32) -> f32 {
    let window = (time * 0.5) as u32;
    // The whole picture flashes with them: under three times a second, for photosensitive players.
    let step = (time * 5.0) as u32;
    let often = u32::from(horde.dread / FAINT);
    let falters = horde.coming || hash(window ^ 0x5eed) % 16 < often;
    match falters && hash(step ^ 0xdead) & 1 == 1 {
        true if horde.coming => 0.1,
        true => 0.4,
        false => 1.0,
    }
}

fn falter(time: Res<Time>, horde: Query<&Horde>, mut lamps: ResMut<LampPower>) {
    let horde = horde.iter().next().copied().unwrap_or_default();
    lamps.set_if_neq(LampPower(power(horde, time.elapsed_secs_wrapped())));
}

/// Its groans, each time it stirs more, louder and louder: from down the tunnel, or, up in the
/// streets, from a station's stairs.
fn groan(
    arena: Res<Arena>,
    horde: Query<Ref<Horde>>,
    ear: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut heard: Local<Horde>,
    mut commands: Commands,
) {
    let (Some(horde), Some(ear)) = (horde.iter().next(), ear) else {
        return;
    };
    let before = core::mem::replace(&mut *heard, *horde);
    let nearer = horde.dread > before.dread || (horde.coming && !before.coming);
    if horde.is_added() || !nearer || horde.dread < FAINT {
        return;
    }
    let ear = ear.translation();
    let rails = arena.rails();
    let Some(near) = rail::snap(rails, ear, f32::INFINITY) else {
        return;
    };
    let tunnel = rail::point(rails, rail::moved(rails, near, DOWN_THE_TUNNEL));
    let from = arena.way(ear, tunnel);
    let near = match arena.is_underground(ear) {
        true => 1.0,
        false => distance_volume(ear, from).max(THROUGH_THE_STREETS),
    };
    let strength = match horde.coming {
        true => 1.0,
        false => 0.15 + 0.35 * f32::from(horde.dread) / f32::from(Horde::MAX_DREAD),
    };
    commands.trigger(
        // Only where it comes from: how far it is, its volume says.
        PlaySound::new(SoundEffect::Horde)
            .at(ear + (from - ear).clamp_length_max(4.0))
            .with_volume(near * strength),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_falter_more_and_more_until_the_wave() {
        let dark = |dread, coming| {
            let horde = Horde { dread, coming };
            (0..6000)
                .filter(|i| power(horde, *i as f32 / 60.0) < 1.0)
                .count()
        };
        assert_eq!(dark(FAINT - 1, false), 0);
        let (some, more) = (dark(FAINT, false), dark(Horde::MAX_DREAD, false));
        assert!(0 < some && some < more && more < dark(FAINT, true) / 2);
    }
}
