//! Passes players' voices on to those close enough to hear them.
//!
//! The server doesn't listen: it checks that a packet holds whole blocks, that its speaker isn't dead
//! and doesn't send faster than it can talk, and forwards it to the players within
//! [`VOICE_RANGE`], who play it from the speaker's mouth. The downed talk, and hear, from where
//! their body is. Creatures hear them as well: what hunts by ear comes for who talks near it.

use crate::allowance::Allowance;
use crate::npcs::Noise;
use crate::ragdolls::Bodies;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::life::Life;
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::voice::{VOICE_RANGE, VoiceChannel, VoiceFrame, VoicePacket};

/// How far creatures hear someone talk, in meters.
const OVERHEARD: f32 = 14.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, relay_voices);
}

fn relay_voices(
    time: Res<Time>,
    mut links: Query<(Entity, &mut MessageReceiver<VoicePacket>, &mut Allowance), With<ClientOf>>,
    players: Query<(&PlayerId, &Position, &Life, &ControlledBy)>,
    bodies: Bodies,
    mut noises: MessageWriter<Noise>,
    mut senders: Query<&mut MessageSender<VoiceFrame>, (With<ClientOf>, With<Connected>)>,
) {
    let now = time.elapsed_secs();
    for (link, mut receiver, mut allowance) in &mut links {
        let speaker = players.iter().find(|(.., owner)| owner.owner == link);
        for packet in receiver.receive() {
            let Some((&PlayerId(peer), speaker_at, life, _)) = speaker else {
                continue;
            };
            // The dead don't talk; their body lies elsewhere.
            if !packet.is_valid() || life.death().is_some() || !allowance.voice.take(now) {
                continue;
            }
            let frame = VoiceFrame {
                speaker: peer,
                sequence: packet.sequence,
                blocks: packet.blocks,
            };
            let speaker_at = bodies.whereabouts(life, speaker_at.0);
            noises.write(Noise {
                at: speaker_at,
                reach: OVERHEARD,
            });
            for (_, listener_at, listener, owner) in &players {
                let listener_at = bodies.whereabouts(listener, listener_at.0);
                if owner.owner == link || listener_at.distance(speaker_at) > VOICE_RANGE {
                    continue;
                }
                if let Ok(mut sender) = senders.get_mut(owner.owner) {
                    sender.send::<VoiceChannel>(frame.clone());
                }
            }
        }
    }
}
