//! Passes players' voices on to those close enough to hear them.
//!
//! The server doesn't listen: it checks that a packet holds whole blocks, that its speaker is alive
//! and doesn't send faster than it can talk, and forwards it to the players within
//! [`VOICE_RANGE`], who play it from the speaker's mouth.

use crate::allowance::Allowance;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::life::Life;
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::voice::{VOICE_RANGE, VoiceChannel, VoiceFrame, VoicePacket};

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, relay_voices);
}

fn relay_voices(
    time: Res<Time>,
    mut links: Query<(Entity, &mut MessageReceiver<VoicePacket>, &mut Allowance), With<ClientOf>>,
    players: Query<(&PlayerId, &Position, &Life, &ControlledBy)>,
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
            if !packet.is_valid() || !life.is_alive() || !allowance.voice.take(now) {
                continue;
            }
            let frame = VoiceFrame {
                speaker: peer,
                sequence: packet.sequence,
                blocks: packet.blocks,
            };
            for (_, listener_at, _, owner) in &players {
                if owner.owner == link || listener_at.distance(speaker_at.0) > VOICE_RANGE {
                    continue;
                }
                if let Ok(mut sender) = senders.get_mut(owner.owner) {
                    sender.send::<VoiceChannel>(frame.clone());
                }
            }
        }
    }
}
