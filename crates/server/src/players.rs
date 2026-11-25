//! Spawns a player for each connected client and enforces who controls what.

use bevy::prelude::*;
use lightyear::prelude::input::native::NativeStateSequence;
use lightyear::prelude::server::input::{InputValidationAppExt, authorize_controlled_targets};
use lightyear::prelude::server::*;
use lightyear::prelude::*;
use sukid_shared::protocol::{
    Heading, Health, PlayerId, PlayerInput, Position, Stance, VerticalVelocity,
};
use sukid_shared::arena;
use sukid_shared::protocol::{Heading, PlayerId, PlayerInput, Position, Stance, VerticalVelocity};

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

/// Where a player appears: one of the map's spawn points, picked from `seed`.
fn spawn_point(seed: u64) -> Vec3 {
    let spawns: Vec<Vec3> = arena::spawn_points().collect();
    // Fibonacci hashing spreads any kind of id evenly over the spawn points.
    let index = (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize % spawns.len();
    spawns[index]
}
