//! The network protocol: what the server replicates to the clients, and what the clients send.
//!
//! The server is the only authority. Clients never replicate anything: the only way they can act
//! on the world is by sending a [`PlayerInput`] every tick, which the server validates and applies.
//! Besides, they talk: chat messages, emote requests and voice packets, which the server checks
//! too before passing them on (see [`crate::chat`], [`crate::emotes`] and [`crate::voice`]).

use crate::aim::{Aim, Aiming, Gaze};
use crate::chat::{ChatChannel, ChatLine, SendChat};
use crate::doors::{Door, DoorSwing, DoorTries};
use crate::emotes::{Emote, PlayEmote};
use crate::explosions::{EventChannel, Explosion};
use crate::hits::HitConfirmed;
use crate::inventory::{HotbarSlot, Inventory, SelectedSlot};
use crate::items::{LastUse, Trigger};
use crate::life::Life;
use crate::names::PlayerName;
use crate::npc::{Activity, Npc, Pats};
use crate::player;
use crate::props::{Grabbed, PropKind, PropScale};
use crate::ragdoll::Corpse;
use crate::sky::Sky;
use crate::voice::{VoiceChannel, VoiceFrame, VoicePacket};
use bevy::curve::{Curve, Ease, FunctionCurve, Interval};
use bevy::ecs::entity::MapEntities;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::{PI, TAU};
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};

/// Registers every networked type. Must be added identically on the client and the server.
pub struct ProtocolPlugin;

impl Plugin for ProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Client -> server: inputs, sent every tick with redundancy to survive packet loss. They
        // carry how far in the past the client shows the other players, so that the server judges
        // a shot against where the shooter saw its target (lag compensation).
        app.add_plugins(
            lightyear::prelude::input::native::InputPlugin::<PlayerInput> {
                config: lightyear::prelude::input::InputConfig {
                    lag_compensation: true,
                    ..default()
                },
            },
        );

        // Server -> clients. The owning client predicts its player (rolling back when the server
        // disagrees, with a smoothed visual correction); other clients interpolate between updates.
        app.component::<PlayerId>().replicate_once();
        // Chosen before joining, and sealed in the connect token: it never changes.
        app.component::<PlayerName>().replicate_once();
        // Server-authoritative: replicated as-is, never predicted nor written by a client.
        app.component::<Health>().replicate();
        // Also decided by the server alone. The owner predicts it all the same: it stops its
        // predicted movement and uses, so a rollback must replay each tick with the life the
        // player had then (nothing on the client changes it: the prediction is the server's
        // value). Others see a death and a respawn in step with where they see the player.
        app.component::<Life>()
            .replicate()
            .predict()
            .add_interpolation_with(Life::interpolate);
        // Where a player stands in its frame is what the owner predicts, and what players are drawn
        // from: the world position, worked out from it, moves with a car the client sees in the
        // past, which isn't a misprediction.
        app.component::<FramePosition>()
            .replicate()
            .predict()
            .with_rollback_condition(FramePosition::should_rollback)
            .add_linear_interpolation()
            .add_correction();
        app.component::<Position>()
            .replicate()
            .predict()
            .with_rollback_condition(|_, _| false)
            .add_linear_interpolation();
        app.component::<Heading>()
            .replicate()
            .predict()
            .with_rollback_condition(Heading::should_rollback)
            .add_linear_interpolation()
            .add_correction();
        // Only the owner needs it, to roll a jump back and replay it; nobody displays it.
        app.component::<VerticalVelocity>()
            .replicate()
            .predict()
            .with_rollback_condition(VerticalVelocity::should_rollback);
        // Like the vertical velocity: what carries a slide on, which nobody else needs to see.
        app.component::<HorizontalVelocity>()
            .replicate()
            .predict()
            .with_rollback_condition(HorizontalVelocity::should_rollback);
        // Like the horizontal velocity: what carries a player off a train.
        app.component::<Momentum>()
            .replicate()
            .predict()
            .with_rollback_condition(Momentum::should_rollback);
        app.component::<Stance>()
            .replicate()
            .predict()
            .add_interpolation_with(Stance::interpolate);
        // How the jump button was used, for coyote time, buffered jumps and variable heights: only
        // the owner needs it, to replay its jumps.
        app.component::<JumpTiming>().replicate().predict();
        // Others see a climb too, to play it: it switches like the stance, in step with the
        // interpolated position.
        app.component::<Traversal>()
            .replicate()
            .predict()
            .with_rollback_condition(Traversal::should_rollback)
            .add_interpolation_with(Traversal::interpolate);
        // Picking up and throwing items change them on the server alone, but what the owner does
        // with them is predicted: selecting, firing (the rounds it spends) and reloading.
        app.component::<Inventory>().replicate().predict();
        app.component::<SelectedSlot>().replicate().predict();
        app.component::<LastUse>()
            .replicate()
            .predict()
            .add_interpolation_with(LastUse::interpolate);
        // Like the jump timing: only the owner needs it, to replay its presses.
        app.component::<Trigger>().replicate().predict();
        // How others see a player aim, and the owner predicts it like its heading.
        app.component::<Aiming>()
            .replicate()
            .predict()
            .add_interpolation_with(Aiming::interpolate);
        // Others see players' heads look up and down, all the time; the owner predicts it too.
        app.component::<Gaze>()
            .replicate()
            .predict()
            .add_interpolation_with(Gaze::interpolate);

        // Props are simulated by the server alone: every client interpolates them.
        app.component::<PropKind>().replicate_once();
        app.component::<PropScale>().replicate_once();
        app.component::<Orientation>()
            .replicate()
            .add_linear_interpolation();
        app.component::<Grabbed>().replicate();
        app.component::<Corpse>().replicate_once();

        // Creatures are simulated by the server alone, like props: every client interpolates them.
        // What they are never changes; what they do switches in step with where they are shown.
        app.component::<Npc>().replicate_once();
        app.component::<Activity>()
            .replicate()
            .add_interpolation_with(Activity::interpolate);
        // Shown as they come, like emotes: each one plays a pat.
        app.component::<Pats>().replicate();

        // Doors are swung by the server alone: every client interpolates them, like props. Which
        // door it is never changes; a turn of its handle is shown as it comes, like a pat.
        app.component::<Door>().replicate_once();
        app.component::<DoorSwing>()
            .replicate()
            .add_linear_interpolation();
        app.component::<DoorTries>().replicate();
        // Trains' cars are placed and their doors slid by the server alone: every client
        // interpolates them, like doors. Which car it is never changes.
        app.component::<crate::train::Car>().replicate_once();
        app.component::<crate::train::CarPlace>()
            .replicate()
            .add_linear_interpolation();
        app.component::<crate::train::CarDoors>()
            .replicate()
            .add_linear_interpolation();
        // Where an engine's lever stands, what a driver worked and what a horn sounded, shown as it comes.
        app.component::<crate::train::Lever>().replicate();
        app.component::<crate::train::Bolted>().replicate();
        app.component::<crate::train::stall::Stall>().replicate();
        app.component::<crate::train::stall::Tone>().replicate();
        app.component::<crate::items::Loaded>().replicate();
        app.component::<crate::items::Salvage>().replicate();
        app.component::<crate::train::CarControls>().replicate();
        app.component::<crate::train::Blasts>().replicate();
        // What is left in the trains' batteries and the players' own, a second apart: only shown.
        app.component::<crate::battery::Charge>().replicate();
        app.component::<crate::battery::Charger>().replicate();
        app.component::<crate::battery::Supply>().replicate();
        app.component::<crate::battery::Power>().replicate();
        app.component::<crate::upgrades::Upgrades>().replicate();
        app.component::<crate::battery::Giving>().replicate();
        app.component::<crate::battery::Stranded>().replicate();
        // Which way the junctions' switches are set: one component for all of them.
        app.component::<crate::train::Points>().replicate();
        app.component::<crate::blackout::Blackout>().replicate();
        // Which panes of glass are broken: one component for all of them, shown as it comes.
        app.component::<crate::glass::BrokenPanes>().replicate();
        app.component::<crate::introduction::Levers>().replicate();
        app.component::<crate::introduction::Hooks>().replicate();
        // A vehicle that went off stays a wreck.
        app.component::<crate::vehicles::Wrecked>().replicate();
        app.component::<crate::vehicles::Alarm>().replicate();
        app.component::<crate::decorations::Calling>().replicate();
        app.component::<crate::uses::SwitchedOff>().replicate();
        // Splats of paint never change once made: each is sent once, mapped to what it's on.
        app.component::<crate::paint::Canvas>().replicate_once();
        app.component::<crate::paint::Splat>().replicate_once();

        // Gestures are decided by the server, and shown as they come: nobody predicts them.
        app.component::<Emote>().replicate();
        // Measured by the server, for the list of players.
        app.component::<Latency>().replicate();

        // What happens in the world besides the state of its entities.
        app.add_channel::<EventChannel>(ChannelSettings {
            mode: ChannelMode::UnorderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<Explosion>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<crate::train::Crash>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<HitConfirmed>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<crate::paint::PaintedEyes>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<Sky>()
            .add_direction(NetworkDirection::ServerToClient);

        // What players say to each other. Chat lines and emote requests must all arrive, in order.
        app.add_channel::<ChatChannel>(ChannelSettings {
            mode: ChannelMode::OrderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::Bidirectional);
        app.register_message::<SendChat>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<PlayEmote>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ChatLine>()
            .add_direction(NetworkDirection::ServerToClient);
        // Voice must arrive at once or not at all: a resent packet would come too late to play.
        app.add_channel::<VoiceChannel>(ChannelSettings {
            mode: ChannelMode::UnorderedUnreliable,
            // A packet left behind by the bandwidth limiter is stale by the next frame.
            retry_unsent_messages: false,
            ..default()
        })
        .add_direction(NetworkDirection::Bidirectional);
        app.register_message::<VoicePacket>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<VoiceFrame>()
            .add_direction(NetworkDirection::ServerToClient);
    }
}

/// Identifies the client controlling a player entity (its id is assigned by the server).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub struct PlayerId(pub PeerId);

/// A player's or a creature's remaining health, in health points.
///
/// The server is the only writer: the value is replicated but not predicted, and only its combat
/// systems mutate it. The field is private so that health stays within `0..=MAX_HEALTH`.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Health(f32);

impl Health {
    /// A freshly spawned player's health.
    pub fn full() -> Self {
        Self(player::MAX_HEALTH)
    }

    /// `points` of health, at most [`player::MAX_HEALTH`]: a creature's.
    pub fn new(points: f32) -> Self {
        Self(points.clamp(0.0, player::MAX_HEALTH))
    }

    /// The current health points, in `0..=MAX_HEALTH`.
    pub fn current(self) -> f32 {
        self.0
    }

    /// The remaining health as a fraction of the maximum, for the life bar.
    pub fn fraction(self) -> f32 {
        self.0 / player::MAX_HEALTH
    }

    /// Applies `amount` damage, ignoring non-positive or non-finite amounts and clamping at zero.
    pub fn damage(&mut self, amount: f32) {
        self.0 = (self.0 - amount.max(0.0)).clamp(0.0, player::MAX_HEALTH);
    }

    /// Gives back `amount` health, up to [`player::MAX_HEALTH`], ignoring non-positive or
    /// non-finite amounts.
    pub fn heal(&mut self, amount: f32) {
        self.0 = (self.0 + amount.max(0.0)).clamp(0.0, player::MAX_HEALTH);
    }

    /// Whether the player has all its health.
    pub fn is_full(self) -> bool {
        self.0 >= player::MAX_HEALTH
    }

    /// Whether the player has no health left.
    pub fn is_dead(self) -> bool {
        self.0 <= 0.0
    }
}

/// How long a message takes to go to a player's client and back, in milliseconds, as the server
/// measures it.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Deref,
)]
pub struct Latency(pub u16);

/// Where an entity is, in meters: the feet of a player, the center of a prop.
#[derive(
    Component,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Reflect,
    Deref,
    DerefMut,
)]
pub struct Position(pub Vec3);

impl Position {
    /// Predicted and authoritative positions closer than this are considered identical, so that
    /// floating-point noise between platforms never triggers a rollback.
    const TOLERANCE: f32 = 1e-3;

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        confirmed.distance_squared(predicted.0) > Self::TOLERANCE * Self::TOLERANCE
    }
}

impl Ease for Position {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self(start.lerp(end.0, t)))
    }
}

/// Where a player stands in its frame: the car it rides and its feet in the car's frame (see
/// [`crate::train`]), or no car and its feet in the world, as [`Position`] says.
///
/// It is what the owner predicts and the server checks: a car moving under a passenger never
/// changes it, so where its client sees the car (in the past, interpolated) can't make it
/// mispredict. [`Position`] stays in the world for every other rule, worked out from it.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct FramePosition {
    pub car: Option<crate::train::Car>,
    pub feet: Vec3,
}

impl FramePosition {
    /// On foot in the world, at `feet`.
    pub fn world(feet: Vec3) -> Self {
        Self { car: None, feet }
    }

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        confirmed.car != predicted.car
            || Position::should_rollback(&Position(confirmed.feet), &Position(predicted.feet))
    }
}

impl Ease for FramePosition {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        // Between two frames there's nothing to blend: the step in or out of a car is a jump from
        // one frame to the other, not a move.
        FunctionCurve::new(Interval::EVERYWHERE, move |t| {
            if start.car == end.car {
                Self {
                    feet: start.feet.lerp(end.feet, t),
                    ..end
                }
            } else if t < 1.0 {
                start
            } else {
                end
            }
        })
    }
}

impl Diffable for FramePosition {
    fn base_value() -> Self {
        Self::default()
    }

    /// How far its feet moved in their frame; nothing from one frame to another, which are apart.
    fn diff(&self, new: &Self) -> Self {
        Self {
            car: new.car,
            feet: if new.car == self.car {
                new.feet - self.feet
            } else {
                Vec3::ZERO
            },
        }
    }

    fn apply_diff(&mut self, delta: &Self) {
        self.feet += delta.feet;
    }
}

/// Which way an entity faces: a rotation around the vertical axis, in radians, kept in `[-π, π)`.
///
/// `0` faces Bevy's forward direction (`-Z`).
#[derive(
    Component,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Reflect,
    Deref,
    DerefMut,
)]
pub struct Heading(pub f32);

impl Heading {
    const TOLERANCE: f32 = 1e-3;

    /// Creates a heading from any angle in radians.
    pub fn new(radians: f32) -> Self {
        Self(wrap_angle(radians))
    }

    /// The heading that faces `direction`, a vector on the ground plane (`x`, `z`).
    pub fn facing(direction: Vec2) -> Self {
        Self::new(ops::atan2(-direction.x, -direction.y))
    }

    /// Turns towards `target` along the shortest arc, by at most `max_delta` radians.
    pub fn rotated_towards(self, target: Self, max_delta: f32) -> Self {
        let delta = wrap_angle(target.0 - self.0);
        if delta.abs() <= max_delta {
            target
        } else {
            Self::new(self.0 + max_delta.copysign(delta))
        }
    }

    /// The world-space rotation corresponding to this heading.
    pub fn to_quat(self) -> Quat {
        Quat::from_rotation_y(self.0)
    }

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        wrap_angle(confirmed.0 - predicted.0).abs() > Self::TOLERANCE
    }
}

impl Ease for Heading {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        // Interpolate along the shortest arc, so that turning across ±π doesn't spin the long way.
        let delta = wrap_angle(end.0 - start.0);
        FunctionCurve::new(Interval::EVERYWHERE, move |t| {
            Self::new(start.0 + delta * t)
        })
    }
}

impl Diffable for Heading {
    fn base_value() -> Self {
        Self::default()
    }

    fn diff(&self, new: &Self) -> Self {
        Self::new(new.0 - self.0)
    }

    fn apply_diff(&mut self, delta: &Self) {
        *self = Self::new(self.0 + delta.0);
    }
}

/// How a prop is oriented. Players only turn around the vertical axis: see [`Heading`].
///
/// It takes 6 bytes on the network, precise to about 0.01°: the largest component of a unit
/// quaternion can be deduced from the three others, which are quantized to 15 bits each.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect, Deref,
)]
#[serde(from = "[u8; 6]", into = "[u8; 6]")]
pub struct Orientation(pub Quat);

impl Orientation {
    const BITS: u32 = 15;
    const MAX: f32 = ((1 << Self::BITS) - 1) as f32;
    /// The other components can't exceed this without being the largest one.
    const RANGE: f32 = core::f32::consts::FRAC_1_SQRT_2;
}

impl From<Orientation> for [u8; 6] {
    fn from(orientation: Orientation) -> Self {
        let components = orientation.0.to_array();
        let largest = (0..4)
            .max_by(|a, b| components[*a].abs().total_cmp(&components[*b].abs()))
            .unwrap_or_default();
        // `q` and `-q` are the same orientation: send the one whose largest component is positive.
        let sign = 1.0_f32.copysign(components[largest]);
        let mut packed = largest as u64;
        for (index, component) in components.into_iter().enumerate() {
            if index != largest {
                let unit = (component * sign / Orientation::RANGE + 1.0) / 2.0;
                // `as` saturates and maps NaN to 0.
                let quantized = (unit * Orientation::MAX).round() as u64;
                let quantized = quantized.min(Orientation::MAX as u64);
                packed = (packed << Orientation::BITS) | quantized;
            }
        }
        let [a, b, c, d, e, f, _, _] = packed.to_le_bytes();
        [a, b, c, d, e, f]
    }
}

impl From<[u8; 6]> for Orientation {
    fn from([a, b, c, d, e, f]: [u8; 6]) -> Self {
        let packed = u64::from_le_bytes([a, b, c, d, e, f, 0, 0]);
        let largest = ((packed >> (3 * Self::BITS)) & 0b11) as usize;
        let mut components = [0.0; 4];
        let mut shift = 3 * Self::BITS;
        for (index, component) in components.iter_mut().enumerate() {
            if index != largest {
                shift -= Self::BITS;
                let quantized = (packed >> shift) & ((1 << Self::BITS) - 1);
                *component = (quantized as f32 / Self::MAX * 2.0 - 1.0) * Self::RANGE;
            }
        }
        let sum: f32 = components
            .iter()
            .map(|component| component * component)
            .sum();
        components[largest] = ops::sqrt((1.0 - sum).max(0.0));
        // Never zero: at least one component is larger than the quantization step.
        Self(Quat::from_array(components).normalize())
    }
}

impl Ease for Orientation {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self(start.slerp(end.0, t)))
    }
}

/// How fast an entity moves up (positive) or down, in meters per second. Zero on the ground.
#[derive(
    Component,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Reflect,
    Deref,
    DerefMut,
)]
pub struct VerticalVelocity(pub f32);

impl VerticalVelocity {
    const TOLERANCE: f32 = 1e-3;

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        (confirmed.0 - predicted.0).abs() > Self::TOLERANCE
    }
}

/// How fast a player moves on the ground plane (`x`, `z`), in meters per second, in its frame (see
/// [`FramePosition`]): in the car it rides, or in the world.
///
/// Walking and running follow the input at once; a slide carries on with this velocity, slowed by
/// friction and pushed by slopes (see [`crate::slide`]).
#[derive(
    Component,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Reflect,
    Deref,
    DerefMut,
)]
pub struct HorizontalVelocity(pub Vec2);

impl HorizontalVelocity {
    const TOLERANCE: f32 = 1e-3;

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        confirmed.distance_squared(predicted.0) > Self::TOLERANCE * Self::TOLERANCE
    }
}

/// What a player carries on with besides its own steps, in its frame (see [`FramePosition`]),
/// meters per second on the ground plane: the speed of a train it stepped off, kept in the air,
/// worn down on the ground, stopped by what it runs into.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Momentum {
    pub velocity: Vec2,
    /// How much of it went into something this tick: what hurts it (see `server::combat`).
    pub struck: f32,
}

impl Momentum {
    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        HorizontalVelocity::should_rollback(
            &HorizontalVelocity(confirmed.velocity),
            &HorizontalVelocity(predicted.velocity),
        )
    }
}

/// The posture of a player's body: its hitbox, where its eyes are, and its clips.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect,
)]
pub enum Stance {
    #[default]
    Standing,
    Crouching,
    /// Sliding on the ground, feet first, leaning back.
    Sliding,
}

impl Stance {
    /// A stance can't be blended: it switches when the interpolation timeline reaches the tick of
    /// the change, in step with the interpolated position.
    fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }
}

/// When a player may jump, from what it did with the jump button (see [`crate::jump`]).
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect,
)]
pub struct JumpTiming {
    /// Ticks left to jump after walking off an edge (coyote time).
    pub coyote: u8,
    /// Ticks left for a press in the air to jump on landing (jump buffering).
    pub buffer: u8,
    /// Whether the button was held during the last tick: a press is a new hold, a release cuts a
    /// jump short.
    pub held: bool,
}

/// A move that takes over the player's body for a while, along a path decided when it starts.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Traversal {
    /// Moving on its own: walking, running, sliding, jumping or falling.
    #[default]
    Free,
    /// Climbing onto a ledge (see [`crate::climb`]).
    Climb(Climb),
    /// Getting up from the floor, as a player wakes: the ticks spent so far, until
    /// [`GET_UP_TICKS`](crate::player::GET_UP_TICKS).
    Waking(u8),
    /// Coming to in a charger, standing, and pushing its harness up to get out: the ticks spent so far, until
    /// [`UNDOCK_TICKS`](crate::player::UNDOCK_TICKS).
    Undocking(u8),
    /// Flying through everything, hurt by nothing, for as long as the server's console lets it.
    Flying,
}

/// A climb onto a ledge: from where, to where, and how far along it the player is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Climb {
    /// Where the feet were when the climb started.
    pub from: Vec3,
    /// Where they end up, on the ledge.
    pub to: Vec3,
    /// The ticks spent climbing so far.
    pub ticks: u8,
    /// Whether it ends crouching: on a window's sill, too low to stand on.
    pub crouching: bool,
}

impl Traversal {
    /// How long since a player started waking, on the floor or in a charger, in ticks, if it does.
    pub fn waking(&self) -> Option<u8> {
        match self {
            Self::Waking(ticks) | Self::Undocking(ticks) => Some(*ticks),
            Self::Free | Self::Climb(_) | Self::Flying => None,
        }
    }

    /// Paths computed from positions that agree within their tolerance agree as well.
    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        match (confirmed, predicted) {
            (Self::Free, Self::Free) | (Self::Flying, Self::Flying) => false,
            (Self::Waking(a), Self::Waking(b)) | (Self::Undocking(a), Self::Undocking(b)) => a != b,
            (Self::Climb(a), Self::Climb(b)) => {
                a.ticks != b.ticks
                    || a.from.distance_squared(b.from) > Position::TOLERANCE * Position::TOLERANCE
                    || a.to.distance_squared(b.to) > Position::TOLERANCE * Position::TOLERANCE
            }
            _ => true,
        }
    }

    /// Like [`Stance`], a traversal switches when the interpolation timeline reaches its tick.
    fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }
}

/// Wraps an angle into `[-π, π)`.
fn wrap_angle(radians: f32) -> f32 {
    (radians + PI).rem_euclid(TAU) - PI
}

/// What a player wants to do during one tick. This is the only data clients send to the server.
///
/// It takes 8 or 9 bytes. The movement intent is a world-space direction on the ground plane, quantized
/// to one byte per axis; the held buttons take one bit each (a second byte only while the last ones
/// are held); the selected hotbar slot takes one
/// byte, and the aimed direction 4 (see [`Aim`]). Besides being compact (and therefore cheap to send
/// redundantly every tick), integers make non-finite values unrepresentable, and
/// [`PlayerInput::direction`] clamps the decoded vector to the unit disc: no input, however crafted,
/// can move a player faster than allowed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub struct PlayerInput {
    move_x: i8,
    move_z: i8,
    actions: Actions,
    slot: HotbarSlot,
    aim: Aim,
}

impl PlayerInput {
    const SCALE: f32 = i8::MAX as f32;

    /// Encodes a movement direction on the ground plane (`x`, `z`), clamped to a length of 1, and
    /// the held buttons.
    pub fn new(direction: Vec2, actions: Actions) -> Self {
        let scaled = direction.clamp_length_max(1.0) * Self::SCALE;
        // `as` saturates and maps NaN to 0, so this never panics or wraps.
        Self {
            move_x: scaled.x.round() as i8,
            move_z: scaled.y.round() as i8,
            actions,
            ..default()
        }
    }

    /// The same input, with another selected hotbar slot.
    pub fn with_slot(self, slot: HotbarSlot) -> Self {
        Self { slot, ..self }
    }

    /// The same input, aiming somewhere else.
    pub fn with_aim(self, aim: Aim) -> Self {
        Self { aim, ..self }
    }

    /// Encodes a movement direction, without any button held.
    pub fn from_direction(direction: Vec2) -> Self {
        Self::new(direction, Actions::NONE)
    }

    /// The requested movement direction (`x`, `z`), with a length of at most 1.
    pub fn direction(self) -> Vec2 {
        (Vec2::new(self.move_x.into(), self.move_z.into()) / Self::SCALE).clamp_length_max(1.0)
    }

    /// The buttons held during the tick.
    pub fn actions(self) -> Actions {
        self.actions
    }

    /// The hotbar slot the player wants in its hands.
    pub fn slot(self) -> HotbarSlot {
        self.slot
    }

    /// Where the player aims.
    pub fn aim(self) -> Aim {
        self.aim
    }
}

/// A set of buttons held during a tick, one bit each.
///
/// Decoding rejects the bits that are no action: only a modified client would send them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[serde(try_from = "u16", into = "u16")]
pub struct Actions(u16);

impl Actions {
    pub const NONE: Self = Self(0);
    pub const RUN: Self = Self(1);
    pub const JUMP: Self = Self(1 << 1);
    pub const CROUCH: Self = Self(1 << 2);
    /// Use the held item. With empty hands: hold the prop aimed at.
    pub const USE: Self = Self(1 << 3);
    /// Put the item aimed at in the inventory.
    pub const PICK_UP: Self = Self(1 << 4);
    /// Throw the held item.
    pub const THROW: Self = Self(1 << 5);
    /// Aim: the body faces where the camera looks, and raises what it holds.
    pub const AIM: Self = Self(1 << 6);
    /// Reload the gun in hand.
    pub const RELOAD: Self = Self(1 << 7);
    /// Strike with whatever is in hand, or with bare hands.
    pub const STRIKE: Self = Self(1 << 8);
    /// Every button there is.
    const ALL: u16 = (1 << 9) - 1;

    /// Whether every button of `actions` is held.
    pub const fn contains(self, actions: Self) -> bool {
        self.0 & actions.0 == actions.0
    }

    /// These buttons, plus `actions` if `held`.
    pub const fn with(self, actions: Self, held: bool) -> Self {
        if held { Self(self.0 | actions.0) } else { self }
    }

    /// Whether any button of `actions` is held.
    pub const fn intersects(self, actions: Self) -> bool {
        self.0 & actions.0 != 0
    }

    /// These buttons, except those of `actions`.
    pub const fn without(self, actions: Self) -> Self {
        Self(self.0 & !actions.0)
    }
}

impl core::ops::BitOr for Actions {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl TryFrom<u16> for Actions {
    type Error = &'static str;

    fn try_from(bits: u16) -> Result<Self, Self::Error> {
        match bits & !Self::ALL {
            0 => Ok(Self(bits)),
            _ => Err("unknown buttons"),
        }
    }
}

impl From<Actions> for u16 {
    fn from(actions: Actions) -> Self {
        actions.0
    }
}

// Inputs must support entity mapping; this one doesn't reference any entity.
impl MapEntities for PlayerInput {
    fn map_entities<E: EntityMapper>(&mut self, _entity_mapper: &mut E) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_round_trips_directions() {
        for direction in [Vec2::ZERO, Vec2::X, Vec2::NEG_Y, Vec2::new(0.6, -0.8)] {
            let decoded = PlayerInput::from_direction(direction).direction();
            assert!(
                decoded.distance(direction) < 0.01,
                "{direction} -> {decoded}"
            );
        }
    }

    #[test]
    fn input_can_never_exceed_unit_length() {
        // Saturated diagonal: what a malicious client could send.
        let crafted = PlayerInput {
            move_x: i8::MIN,
            move_z: i8::MIN,
            ..default()
        };
        assert!(crafted.direction().length() <= 1.0 + f32::EPSILON);
        assert!(
            PlayerInput::from_direction(Vec2::splat(1e9))
                .direction()
                .length()
                <= 1.0 + 1e-6
        );
        assert_eq!(
            PlayerInput::from_direction(Vec2::NAN),
            PlayerInput::default()
        );
    }

    #[test]
    fn input_takes_a_few_bytes_and_round_trips() {
        let slot = HotbarSlot::new(4).unwrap();
        let aim = Aim::from_direction(Vec3::new(1.0, -2.0, 3.0));
        let input = PlayerInput::new(Vec2::new(-0.6, 0.8), Actions::RUN | Actions::THROW)
            .with_slot(slot)
            .with_aim(aim);
        let bytes = postcard::to_stdvec(&input).unwrap();
        assert_eq!(bytes.len(), 8);
        let strikes = PlayerInput::new(Vec2::X, Actions(Actions::ALL)).with_aim(aim);
        assert_eq!(postcard::to_stdvec(&strikes).unwrap().len(), 9);
        let decoded: PlayerInput = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded, input);
        assert!(decoded.actions().contains(Actions::RUN));
        assert!(!decoded.actions().contains(Actions::CROUCH));
        assert_eq!(decoded.slot(), slot);
        assert_eq!(decoded.aim(), aim);
    }

    #[test]
    fn malformed_inputs_are_rejected() {
        // The buttons take two bytes, 7 bits in each.
        let decode =
            |more, slot| postcard::from_bytes::<PlayerInput>(&[0, 0, 0xff, more, slot, 0, 0, 0, 0]);
        assert!(decode(0b11, 4).is_ok());
        assert!(decode(0b100, 4).is_err());
        assert!(decode(0, 5).is_err());
        assert!(decode(0, 0xff).is_err());
    }

    #[test]
    fn action_sets() {
        assert_eq!(
            Actions::try_from(0b111),
            Ok(Actions::RUN | Actions::JUMP | Actions::CROUCH)
        );
        let pressed = (Actions::RUN | Actions::USE).without(Actions::RUN | Actions::JUMP);
        assert_eq!(pressed, Actions::USE);
    }

    #[test]
    fn orientations_round_trip_in_six_bytes() {
        for orientation in [
            Quat::IDENTITY,
            -Quat::IDENTITY,
            Quat::from_rotation_x(PI),
            Quat::from_rotation_y(-1.0),
            Quat::from_rotation_z(PI / 2.0),
            Quat::from_euler(EulerRot::YXZ, 2.0, -0.7, 0.3),
            Quat::from_xyzw(0.5, -0.5, 0.5, -0.5),
        ] {
            let bytes = postcard::to_stdvec(&Orientation(orientation)).unwrap();
            assert_eq!(bytes.len(), 6);
            let decoded: Orientation = postcard::from_bytes(&bytes).unwrap();
            let angle = decoded.0.angle_between(orientation);
            assert!(angle < 2e-3, "{orientation}: {angle} rad");
        }
    }

    #[test]
    fn any_bytes_decode_to_a_unit_orientation() {
        for bytes in [[0; 6], [0xff; 6], [0x12, 0x80, 0xfe, 0x01, 0x77, 0xc3]] {
            let orientation: Orientation = postcard::from_bytes(&bytes).unwrap();
            assert!((orientation.length() - 1.0).abs() < 1e-5, "{orientation:?}");
        }
    }

    #[test]
    fn stance_switches_at_the_end_of_interpolation() {
        let (start, end) = (Stance::Standing, Stance::Crouching);
        assert_eq!(Stance::interpolate(start, end, 0.99), start);
        assert_eq!(Stance::interpolate(start, end, 1.0), end);
    }

    #[test]
    fn heading_faces_movement_direction() {
        for direction in [
            Vec2::X,
            Vec2::NEG_X,
            Vec2::Y,
            Vec2::NEG_Y,
            Vec2::new(1.0, 1.0),
        ] {
            let forward = Heading::facing(direction).to_quat() * Vec3::NEG_Z;
            let expected = direction.normalize();
            let forward_on_ground = Vec2::new(forward.x, forward.z);
            assert!(
                forward_on_ground.distance(expected) < 1e-5,
                "{direction}: {forward}"
            );
        }
    }

    #[test]
    fn heading_rotates_along_shortest_arc() {
        let start = Heading::new(PI - 0.1);
        let target = Heading::new(-PI + 0.1);
        // The short way crosses ±π: 0.2 rad.
        assert_eq!(start.rotated_towards(target, 0.5), target);
        let halfway = start.rotated_towards(target, 0.1);
        assert!(wrap_angle(halfway.0 - PI).abs() < 1e-5);
    }

    #[test]
    fn heading_interpolation_crosses_pi() {
        let curve = Heading::interpolating_curve_unbounded(Heading::new(3.0), Heading::new(-3.0));
        let midpoint = curve.sample_unchecked(0.5);
        assert!(wrap_angle(midpoint.0 - PI).abs() < 1e-5, "{midpoint:?}");
    }

    #[test]
    fn health_is_clamped_and_damage_is_safe() {
        let mut health = Health::full();
        assert_eq!(health.current(), player::MAX_HEALTH);
        assert_eq!(health.fraction(), 1.0);
        assert!(!health.is_dead());

        health.damage(30.0);
        assert_eq!(health.current(), 70.0);
        assert_eq!(health.fraction(), 0.7);

        // Healing is not damage, and non-finite input must not corrupt the value.
        health.damage(-5.0);
        health.damage(f32::NAN);
        assert_eq!(health.current(), 70.0);

        health.heal(20.0);
        assert_eq!(health.current(), 90.0);
        health.heal(f32::NAN);
        health.heal(-40.0);
        assert_eq!(health.current(), 90.0);
        health.heal(500.0);
        assert!(health.is_full());

        health.damage(f32::INFINITY);
        assert_eq!(health.current(), 0.0);
        assert_eq!(health.fraction(), 0.0);
        assert!(health.is_dead());
    }

    #[test]
    fn rollback_ignores_float_noise() {
        let a = Position(Vec3::new(1.0, 0.0, 2.0));
        let b = Position(a.0 + Vec3::splat(1e-5));
        assert!(!Position::should_rollback(&a, &b));
        assert!(Position::should_rollback(&a, &Position(a.0 + Vec3::X)));
        assert!(!Heading::should_rollback(
            &Heading::new(PI - 1e-5),
            &Heading::new(-PI)
        ));
        assert!(!VerticalVelocity::should_rollback(
            &VerticalVelocity(2.0),
            &VerticalVelocity(2.0 + 1e-5)
        ));
        assert!(VerticalVelocity::should_rollback(
            &VerticalVelocity(2.0),
            &VerticalVelocity(2.1)
        ));
        let climb = Climb {
            from: Vec3::ZERO,
            to: Vec3::new(0.6, 1.2, 0.0),
            ticks: 3,
            crouching: false,
        };
        let noisy = Climb {
            to: climb.to + Vec3::splat(1e-5),
            ..climb
        };
        let later = Climb { ticks: 4, ..climb };
        let (climbing, free) = (Traversal::Climb(climb), Traversal::Free);
        assert!(!Traversal::should_rollback(
            &climbing,
            &Traversal::Climb(noisy)
        ));
        assert!(Traversal::should_rollback(
            &climbing,
            &Traversal::Climb(later)
        ));
        assert!(Traversal::should_rollback(&climbing, &free));
        assert!(!Traversal::should_rollback(&free, &free));
    }
}
