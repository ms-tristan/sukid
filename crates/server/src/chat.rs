//! The text chat: checks what players say and passes it on to everyone, and announces who joins
//! and leaves.

use crate::allowance::Allowance;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::chat::{ChatChannel, ChatLine, SendChat, clean_message};
use sukid_shared::names::PlayerName;
use sukid_shared::protocol::PlayerId;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, relay_messages);
    app.add_observer(announce_arrival);
    app.add_observer(announce_departure);
}

/// Sends a line to every connected client.
fn broadcast(
    senders: &mut Query<&mut MessageSender<ChatLine>, (With<ClientOf>, With<Connected>)>,
    line: &ChatLine,
) {
    for mut sender in senders.iter_mut() {
        sender.send::<ChatChannel>(line.clone());
    }
}

fn relay_messages(
    time: Res<Time>,
    mut links: Query<(Entity, &mut MessageReceiver<SendChat>, &mut Allowance), With<ClientOf>>,
    players: Query<(&PlayerId, &PlayerName, &ControlledBy)>,
    mut senders: Query<&mut MessageSender<ChatLine>, (With<ClientOf>, With<Connected>)>,
) {
    let now = time.elapsed_secs();
    for (link, mut receiver, mut allowance) in &mut links {
        let speaker = players.iter().find(|(_, _, owner)| owner.owner == link);
        for SendChat(text) in receiver.receive() {
            let Some((&PlayerId(peer), name, _)) = speaker else {
                continue; // Not in game yet.
            };
            let Some(text) = clean_message(&text) else {
                continue;
            };
            if !allowance.chat.take(now) {
                debug!("{peer} talks too much, dropping a message");
                continue;
            }
            info!("[chat] {name}: {text}");
            let line = ChatLine::Said {
                speaker: peer,
                name: name.clone(),
                text,
            };
            broadcast(&mut senders, &line);
        }
    }
}

fn announce_arrival(
    trigger: On<Add<PlayerName>>,
    players: Query<(&PlayerId, &PlayerName)>,
    mut senders: Query<&mut MessageSender<ChatLine>, (With<ClientOf>, With<Connected>)>,
) {
    if let Ok((&PlayerId(player), name)) = players.get(trigger.entity) {
        let name = name.clone();
        broadcast(&mut senders, &ChatLine::Joined { player, name });
    }
}

fn announce_departure(
    trigger: On<Remove<PlayerName>>,
    players: Query<(&PlayerId, &PlayerName)>,
    mut senders: Query<&mut MessageSender<ChatLine>, (With<ClientOf>, With<Connected>)>,
) {
    if let Ok((&PlayerId(player), name)) = players.get(trigger.entity) {
        let name = name.clone();
        broadcast(&mut senders, &ChatLine::Left { player, name });
    }
}
