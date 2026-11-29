//! What players say: names the server tells apart, chat it cleans and rate-limits, emotes it
//! starts and stops, and voice it forwards to those within earshot.

use bevy::prelude::*;
use core::time::Duration;
use sukid_client::connection::LeaveServer;
use sukid_shared::chat::{ChatChannel, ChatLine, SendChat};
use sukid_shared::emotes::{Emote, EmoteKind, PlayEmote};
use sukid_shared::names::PlayerName;
use sukid_shared::voice::{BLOCK_BYTES, MAX_PACKET_BYTES, VOICE_RANGE, VoiceChannel, VoicePacket};

use crate::harness::Harness;

#[test]
fn players_have_names_and_talk_emote_and_speak() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join_as("Carl");
    // The same name again: the server tells them apart.
    let (b, peer_b) = harness.join_as(" Carl ");
    let name = |h: &mut Harness, client, peer| {
        h.player::<PlayerName>(client, peer)
            .map(|name| name.as_str().to_owned())
    };
    assert_eq!(name(&mut harness, None, peer_a).as_deref(), Some("Carl"));
    assert_eq!(name(&mut harness, None, peer_b).as_deref(), Some("Carl 2"));
    harness.run_until("B to see A's name, and A B's", |h| {
        name(h, Some(b), peer_a).as_deref() == Some("Carl")
            && name(h, Some(a), peer_b).as_deref() == Some("Carl 2")
    });
    harness.run_until("A to hear that B joined", |h| {
        h.chat(a).iter().any(|line| {
            matches!(line, ChatLine::Joined { player, name } if *player == peer_b && name.as_str() == "Carl 2")
        })
    });

    // Chat: the server cleans the text, and says who spoke, whatever the client claims.
    harness.send_message::<_, ChatChannel>(a, SendChat("  hello\u{202e}   world ".into()));
    let said_by_a = |line: &ChatLine| match line {
        ChatLine::Said {
            speaker,
            name,
            text,
        } if *speaker == peer_a => {
            assert_eq!(name.as_str(), "Carl");
            Some(text.clone())
        }
        _ => None,
    };
    harness.run_until("B to read A's message", |h| {
        h.chat(b).iter().filter_map(said_by_a).count() == 1
    });
    assert_eq!(
        harness.chat(b).iter().find_map(said_by_a).as_deref(),
        Some("hello world")
    );
    // A flood is cut short.
    for i in 0..20 {
        harness.send_message::<_, ChatChannel>(a, SendChat(format!("spam {i}")));
    }
    harness.run_for(Duration::from_millis(500));
    let said = harness.chat(b).iter().filter_map(said_by_a).count();
    assert!((3..10).contains(&said), "{said} messages got through");

    // Emotes: the server starts them for everyone to see, and moving ends them.
    let emote = |h: &mut Harness, client| h.player::<Emote>(client, peer_a).map(|emote| emote.0);
    harness.send_message::<_, ChatChannel>(a, PlayEmote(EmoteKind::Wave));
    harness.run_until("B to see A wave", |h| {
        emote(h, Some(b)) == Some(Some(EmoteKind::Wave))
    });
    harness.set_input(a, Vec2::X);
    harness.run_until("A's wave to stop as A walks", |h| {
        emote(h, None) == Some(None) && emote(h, Some(b)) == Some(None)
    });
    // A moving player can't start one.
    harness.run_for(Duration::from_secs(1));
    harness.send_message::<_, ChatChannel>(a, PlayEmote(EmoteKind::Dance));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(emote(&mut harness, None), Some(None));
    harness.set_input(a, Vec2::ZERO);

    // Voice: forwarded to those close enough, tagged with the speaker, never back to it.
    let (_, at_a) = harness.server_player(peer_a).unwrap();
    harness.teleport(b, peer_b, at_a + Vec3::X);
    let packet = |sequence| VoicePacket {
        sequence,
        blocks: (0..MAX_PACKET_BYTES).map(|i| i as u8).collect(),
    };
    harness.send_message::<_, VoiceChannel>(a, packet(7));
    // Not whole blocks: dropped.
    let mut broken = packet(8);
    broken.blocks.truncate(BLOCK_BYTES + 1);
    harness.send_message::<_, VoiceChannel>(a, broken);
    harness.run_until("B to hear A", |h| !h.voices(b).is_empty());
    harness.run_for(Duration::from_millis(200));
    let frame = &harness.voices(b)[0];
    assert_eq!(frame.speaker, peer_a);
    assert_eq!((frame.sequence, &frame.blocks), (7, &packet(7).blocks));
    assert_eq!(
        harness.voices(b).len(),
        1,
        "the broken packet was forwarded"
    );
    assert!(harness.voices(a).is_empty(), "A heard itself");

    // Out of earshot, B hears nothing.
    let side = Vec3::X * harness.arena().half_extent().x * 0.8;
    harness.teleport(a, peer_a, -side);
    harness.teleport(b, peer_b, side);
    assert!(2.0 * side.length() > VOICE_RANGE);
    harness.send_message::<_, VoiceChannel>(a, packet(9));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(harness.voices(b).len(), 1, "B heard A from afar");

    // Leaving is announced.
    harness.clients[b].world_mut().trigger(LeaveServer);
    harness.run_until("A to hear that B left", |h| {
        h.chat(a)
            .iter()
            .any(|line| matches!(line, ChatLine::Left { player, .. } if *player == peer_b))
    });
}
