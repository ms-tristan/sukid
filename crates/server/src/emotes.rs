//! Starts and ends the gestures players ask for.
//!
//! Requests arrive as messages, read every frame; they're applied on the next tick, with the
//! player's input of that tick: a moving or busy player doesn't start a gesture, and one that starts
//! moving or acting ends it.

use crate::allowance::Allowance;
use crate::players::PlayerActionSystems;
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::emotes::{self, Emote, EmoteKind, PlayEmote};
use sukid_shared::life::Life;
use sukid_shared::protocol::PlayerInput;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, receive_requests);
    app.add_systems(FixedUpdate, play_emotes.in_set(PlayerActionSystems));
}

/// The server's side of a player's [`Emote`].
#[derive(Component, Debug, Default)]
pub(crate) struct Gesturing {
    /// Asked for, to start on the next tick.
    wanted: Option<EmoteKind>,
    /// When the gesture playing ends.
    ends: Option<Tick>,
}

fn receive_requests(
    time: Res<Time>,
    mut links: Query<(Entity, &mut MessageReceiver<PlayEmote>, &mut Allowance), With<ClientOf>>,
    mut players: Query<(&mut Gesturing, &ControlledBy)>,
) {
    let now = time.elapsed_secs();
    for (link, mut receiver, mut allowance) in &mut links {
        for PlayEmote(kind) in receiver.receive() {
            if !allowance.emotes.take(now) {
                continue;
            }
            for (mut gesturing, owner) in &mut players {
                if owner.owner == link {
                    gesturing.wanted = Some(kind);
                }
            }
        }
    }
}

fn play_emotes(
    timeline: Res<LocalTimeline>,
    mut players: Query<(&ActionState<PlayerInput>, &Life, &mut Emote, &mut Gesturing)>,
) {
    let now = timeline.tick();
    for (input, life, mut emote, mut gesturing) in &mut players {
        let interrupted = !life.is_alive() || emotes::interrupts(input.0);
        if let Some(kind) = gesturing.wanted.take()
            && !interrupted
        {
            emote.set_if_neq(Emote(Some(kind)));
            gesturing.ends = Some(now + i32::from(kind.duration_ticks()));
            continue;
        }
        let over = gesturing.ends.is_some_and(|ends| now - ends >= 0);
        if emote.0.is_some() && (interrupted || over) {
            emote.0 = None;
            gesturing.ends = None;
        }
    }
}
