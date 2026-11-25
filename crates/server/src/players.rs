//! Spawns a player for each connected client and enforces who controls what.

use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use lightyear::prelude::input::native::NativeStateSequence;
use lightyear::prelude::server::input::{InputValidationAppExt, authorize_controlled_targets};
use lightyear::prelude::server::*;
use lightyear::prelude::*;
use sukid_shared::protocol::{
    Heading, Health, PlayerId, PlayerInput, Position, Stance, VerticalVelocity,
};

pub(crate) fn plugin(app: &mut App) {
    // Lightyear applies inputs to whatever entity a message targets: without this validator, a
    // modified client could drive other players. Only keep inputs for entities the sender controls.
    app.add_input_validator(authorize_controlled_targets::<NativeStateSequence<PlayerInput>>);
    app.add_observer(spawn_player);
    app.add_observer(log_disconnection);
}

/// Spawns the player of a client once netcode has authenticated it.
fn spawn_player(
    trigger: On<Add<Connected>>,
    clients: Query<&RemoteId, With<ClientOf>>,
    mut commands: Commands,
) {
    let Ok(&RemoteId(peer)) = clients.get(trigger.entity) else {
        return;
    };
    let player = commands
        .spawn((
            Name::new(format!("Player {peer}")),
            PlayerId(peer),
            Position(spawn_point(peer.to_bits())),
            Heading::default(),
            VerticalVelocity::default(),
            Stance::default(),
            Health::full(),
            Replicate::to_clients(NetworkTarget::All),
            // The owner predicts its player to hide latency; others see it interpolated.
            PredictionTarget::to_clients(NetworkTarget::Single(peer)),
            InterpolationTarget::to_clients(NetworkTarget::AllExceptSingle(peer)),
            // Gives the client the right to send inputs for it (see `authorize_controlled_targets`),
            // and despawns the player when the client disconnects.
            ControlledBy {
                owner: trigger.entity,
                lifetime: Lifetime::SessionBased,
            },
        ))
        .id();
    info!("{peer} joined (player {player})");
}

fn log_disconnection(
    trigger: On<Add<Disconnected>>,
    clients: Query<(&RemoteId, &Disconnected), With<ClientOf>>,
) {
    if let Ok((RemoteId(peer), disconnected)) = clients.get(trigger.entity) {
        info!("{peer} left: {}", disconnected.reason);
    }
}

/// Where a player appears: on a circle around the center, at an angle derived from `seed`.
fn spawn_point(seed: u64) -> Vec3 {
    const RADIUS: f32 = 4.0;
    // Fibonacci hashing spreads any kind of id evenly around the circle.
    let turns = (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1 << 24) as f32;
    let (sin, cos) = ops::sin_cos(turns * TAU);
    Vec3::new(cos * RADIUS, 0.0, sin * RADIUS)
}
