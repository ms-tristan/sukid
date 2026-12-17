//! Spawns a player for each connected client and enforces who controls what.

use crate::combat::{PoseHistory, Vitals};
use crate::emotes::Gesturing;
use crate::npcs::NpcSystems;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use core::time::Duration;
use lightyear::netcode::TokenUserData;
use lightyear::prelude::input::native::{ActionState, NativeStateSequence};
use lightyear::prelude::server::input::{InputValidationAppExt, authorize_controlled_targets};
use lightyear::prelude::server::*;
use lightyear::prelude::*;
use sukid_shared::aim::{Aiming, Gaze};
use sukid_shared::arena::Arena;
use sukid_shared::emotes::Emote;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{LastUse, Trigger};
use sukid_shared::life::Life;
use sukid_shared::names::PlayerName;
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::protocol::{
    Actions, FramePosition, Heading, Health, HorizontalVelocity, JumpTiming, Latency, Momentum,
    PlayerId, PlayerInput, Position, Stance, Traversal, VerticalVelocity,
};

/// The system set where players act on the world, once they moved.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PlayerActionSystems;

pub(crate) fn plugin(app: &mut App) {
    // Lightyear applies inputs to whatever entity a message targets: without this validator, a
    // modified client could drive other players. Only keep inputs for entities the sender controls.
    app.add_input_validator(authorize_controlled_targets::<NativeStateSequence<PlayerInput>>);
    app.add_observer(spawn_player);
    app.add_observer(log_disconnection);
    app.configure_sets(
        FixedUpdate,
        PlayerActionSystems.after(PlayerMovementSystems),
    );
    app.add_systems(
        FixedUpdate,
        (detect_presses, measure_motion)
            .after(PlayerMovementSystems)
            .after(NpcSystems)
            .before(PlayerActionSystems),
    );
    app.add_systems(Update, measure_latencies.run_if(on_timer(LATENCY_INTERVAL)));
}

/// How often the latencies of the players are measured for their list: seldom, as they're sent
/// to everyone.
const LATENCY_INTERVAL: Duration = Duration::from_secs(2);

/// The buttons a player pressed on this tick: actions that happen once per press react to these.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct JustPressed {
    pressed: Actions,
    /// The buttons held on the last tick.
    held: Actions,
}

impl JustPressed {
    pub fn contains(&self, actions: Actions) -> bool {
        self.pressed.contains(actions)
    }
}

fn detect_presses(mut players: Query<(&ActionState<PlayerInput>, &mut JustPressed)>) {
    for (input, mut buttons) in &mut players {
        let held = input.0.actions();
        buttons.pressed = held.without(buttons.held);
        buttons.held = held;
    }
}

/// How a player or a creature moves, as measured from one tick to the next.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Motion {
    /// In meters per second.
    pub velocity: Vec3,
    last_position: Vec3,
}

impl Motion {
    /// Standing still at `position`.
    pub fn at(position: Vec3) -> Self {
        Self {
            velocity: Vec3::ZERO,
            last_position: position,
        }
    }

    /// The player was moved there, rather than moving: it has no speed.
    pub fn reset(&mut self, position: Vec3) {
        self.velocity = Vec3::ZERO;
        self.last_position = position;
    }
}

fn measure_motion(time: Res<Time<Fixed>>, mut players: Query<(&Position, &mut Motion)>) {
    for (position, mut motion) in &mut players {
        motion.velocity = (position.0 - motion.last_position) / time.delta_secs();
        motion.last_position = position.0;
    }
}

/// Writes how long each client's messages take to come back, from what Lightyear measures.
fn measure_latencies(
    links: Query<&PingManager, With<ClientOf>>,
    mut players: Query<(&ControlledBy, &mut Latency)>,
) {
    for (controller, mut latency) in &mut players {
        if let Ok(ping) = links.get(controller.owner) {
            let millis = u16::try_from(ping.rtt().as_millis()).unwrap_or(u16::MAX);
            latency.set_if_neq(Latency(millis));
        }
    }
}

/// Spawns the player of a client once netcode has authenticated it.
fn spawn_player(
    trigger: On<Add<Connected>>,
    clients: Query<(&RemoteId, Option<&TokenUserData>), With<ClientOf>>,
    names: Query<&PlayerName>,
    arena: Res<Arena>,
    mut commands: Commands,
) {
    let Ok((&RemoteId(peer), user_data)) = clients.get(trigger.entity) else {
        return;
    };
    // Our tokens always carry a valid name; one issued elsewhere may not.
    let chosen = user_data
        .and_then(|data| PlayerName::from_user_data(&data.0))
        .unwrap_or_default();
    let name = unique_name(chosen, &names);
    let position = spawn_point(&arena, peer.to_bits());
    let player = commands
        .spawn((
            Name::new(format!("Player {peer} ({name})")),
            PlayerId(peer),
            name,
            (
                Position(position),
                FramePosition::world(position),
                Heading::default(),
                VerticalVelocity::default(),
                HorizontalVelocity::default(),
                Momentum::default(),
                Stance::default(),
                Traversal::default(),
                JumpTiming::default(),
            ),
            (
                Health::full(),
                Life::Alive,
                Inventory::default(),
                SelectedSlot::default(),
                LastUse::default(),
                Trigger::default(),
                Aiming::default(),
                Gaze::default(),
                Emote::default(),
                Latency::default(),
            ),
            (
                JustPressed::default(),
                Motion::at(position),
                Vitals::default(),
                PoseHistory::default(),
                Gesturing::default(),
            ),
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

/// `name`, or the same with the first number that no player uses: players must be told apart.
fn unique_name(name: PlayerName, names: &Query<&PlayerName>) -> PlayerName {
    let taken = |candidate: &PlayerName| names.iter().any(|name| name == candidate);
    if !taken(&name) {
        return name;
    }
    (2..)
        .map(|number| name.numbered(number))
        .find(|candidate| !taken(candidate))
        .unwrap_or(name)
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
pub(crate) fn spawn_point(arena: &Arena, seed: u64) -> Vec3 {
    let spawns: Vec<Vec3> = arena.spawn_points().collect();
    // Fibonacci hashing spreads any kind of id evenly over the spawn points.
    let hash = (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize;
    hash.checked_rem(spawns.len())
        .and_then(|index| spawns.get(index))
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holding_a_button_is_a_single_press() {
        let mut app = App::new();
        app.add_systems(Update, detect_presses);
        let player = app
            .world_mut()
            .spawn((
                ActionState::<PlayerInput>::default(),
                JustPressed::default(),
            ))
            .id();
        let mut presses = |actions: Actions| {
            let mut entity = app.world_mut().entity_mut(player);
            entity.get_mut::<ActionState<PlayerInput>>().unwrap().0 =
                PlayerInput::new(Vec2::ZERO, actions);
            app.update();
            let pressed = app.world().entity(player).get::<JustPressed>().unwrap();
            pressed.pressed
        };
        assert_eq!(presses(Actions::USE), Actions::USE);
        assert_eq!(presses(Actions::USE), Actions::NONE);
        assert_eq!(presses(Actions::USE | Actions::THROW), Actions::THROW);
        assert_eq!(presses(Actions::NONE), Actions::NONE);
        assert_eq!(presses(Actions::USE), Actions::USE);
    }
}
