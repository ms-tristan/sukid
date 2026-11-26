//! Proximity voice chat, as on the PS2's headsets: 8 kHz, through PS-ADPCM, push to talk.
//!
//! - While the push-to-talk key is held, the microphone's samples (see [`crate::microphone`]) are
//!   compressed and sent to the server, a packet every 28 ms. The microphone is opened the first
//!   time the key is pressed.
//! - The voices of the players around arrive from the server; each plays from its speaker's head,
//!   panned and fading with the distance like the other sounds of the world, with the street's
//!   echo.
//! - How loud each player talks is kept on it ([`Talking`]): the head moves with it (see
//!   [`super::gestures`]), and that's how the others see who speaks.

mod stream;

use super::GameState;
use super::camera::OrbitCamera;
use super::players::{LocalPlayer, PlayerVisuals};
use crate::AppState;
use crate::audio::{SPATIAL_SCALE, distance_volume};
use crate::microphone::{Microphone, loudness};
use crate::settings::{Action, AudioSettings, InputButton, Settings};
use bevy::audio::{AddAudioSource, AudioSinkPlayback, SpatialScale, Volume};
use bevy::prelude::*;
use lightyear::prelude::client::Client;
use lightyear::prelude::*;
use std::sync::PoisonError;
use stream::VoiceStream;
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::protocol::PlayerId;
use sukid_shared::voice::{
    BLOCK_SAMPLES, Decoder, Encoder, PACKET_SAMPLES, VoiceChannel, VoiceFrame, VoicePacket,
    is_newer,
};

/// Where a voice comes from: the mouth, a little under the top of the head.
const MOUTH_HEIGHT: f32 = player::HEIGHT - 0.15;
/// A voice not heard for this long, in seconds, is silent: the head stops moving.
const SILENCE_AFTER: f32 = 0.15;
/// Lost packets are replaced by silence, up to this many in a row; beyond, the voice just resumes.
const MAX_FILLED_GAP: u16 = 3;

pub(super) fn plugin(app: &mut App) {
    app.add_audio_source::<VoiceStream>();
    app.init_resource::<Transmitter>();
    app.add_systems(OnExit(AppState::InGame), close_microphone);
    app.add_systems(
        Update,
        (transmit, receive_voices, quiet_down, set_voice_volumes)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// How loud a player talks, from 0 to 1.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct Talking {
    pub level: f32,
    /// When the voice was last heard, in seconds of the clock.
    heard: f32,
}

/// Our side of the voice chat.
#[derive(Resource, Default)]
struct Transmitter {
    encoder: Encoder,
    sequence: u16,
    /// Recorded, not sent yet: less than a packet.
    pending: Vec<i16>,
    talking: bool,
}

/// Leaving the game closes the microphone.
fn close_microphone(mut transmitter: ResMut<Transmitter>, mut microphone: ResMut<Microphone>) {
    *transmitter = Transmitter::default();
    microphone.close();
}

fn transmit(
    time: Res<Time>,
    settings: Res<Settings>,
    buttons: Res<ButtonInput<InputButton>>,
    state: Res<State<GameState>>,
    player: Query<(Entity, &Life), LocalPlayer>,
    mut transmitter: ResMut<Transmitter>,
    mut microphone: ResMut<Microphone>,
    mut senders: Query<&mut MessageSender<VoicePacket>, With<Client>>,
    mut commands: Commands,
) {
    // Turned off, the microphone closes itself.
    if !settings.audio.voice_chat {
        return;
    }
    // Typing `v` in the chat isn't talking.
    let can_talk = matches!(state.get(), GameState::Playing | GameState::ChoosingEmote);
    let held = can_talk && settings.bindings.pressed(Action::PushToTalk, &buttons);
    if !held && !microphone.is_open() {
        return;
    }
    // Once open, it's drained even when not talking: what was said before the key was pressed
    // isn't sent, and it stays open for the next time.
    let recorded = microphone.record(&settings.audio);
    let Ok((entity, life)) = player.single() else {
        return;
    };
    let Transmitter {
        encoder,
        sequence,
        pending,
        talking,
        ..
    } = &mut *transmitter;
    if !held || !life.is_alive() {
        if *talking {
            // The next time starts afresh.
            (*talking, *encoder) = (false, Encoder::default());
            pending.clear();
        }
        return;
    }
    *talking = true;
    pending.extend(recorded);
    let mut loudest = None::<f32>;
    while pending.len() >= PACKET_SAMPLES {
        let samples: Vec<i16> = pending.drain(..PACKET_SAMPLES).collect();
        let blocks = samples
            .as_chunks::<BLOCK_SAMPLES>()
            .0
            .iter()
            .flat_map(|block| encoder.encode(block))
            .collect();
        for mut sender in &mut senders {
            sender.send::<VoiceChannel>(VoicePacket {
                sequence: *sequence,
                blocks: Vec::clone(&blocks),
            });
        }
        *sequence = sequence.wrapping_add(1);
        loudest = Some(loudest.unwrap_or_default().max(loudness(&samples)));
    }
    if let Some(level) = loudest {
        commands.entity(entity).insert(Talking {
            level,
            heard: time.elapsed_secs(),
        });
    }
}

/// Plays a player's voice.
#[derive(Component)]
struct VoicePlayback {
    stream: VoiceStream,
    decoder: Decoder,
    last_sequence: u16,
    /// Plays the stream, at the player's mouth.
    emitter: Entity,
}

fn receive_voices(
    time: Res<Time>,
    settings: Res<Settings>,
    mut receivers: Query<&mut MessageReceiver<VoiceFrame>, With<Client>>,
    mut players: Query<(Entity, &PlayerId, Option<&mut VoicePlayback>), With<PlayerVisuals>>,
    mut streams: ResMut<Assets<VoiceStream>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    for mut receiver in &mut receivers {
        for frame in receiver.receive() {
            if !settings.audio.voice_chat {
                continue;
            }
            let Some((entity, _, playback)) =
                players.iter_mut().find(|(_, id, _)| id.0 == frame.speaker)
            else {
                continue;
            };
            let samples = match playback {
                Some(mut playback) => {
                    if !is_newer(frame.sequence, playback.last_sequence) {
                        continue; // Came after a newer one.
                    }
                    let lost = frame
                        .sequence
                        .wrapping_sub(playback.last_sequence)
                        .saturating_sub(1);
                    playback.last_sequence = frame.sequence;
                    let samples = playback.decoder.decode_packet(&frame.blocks);
                    let mut buffer = playback
                        .stream
                        .buffer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if lost <= MAX_FILLED_GAP {
                        let silence = usize::from(lost) * PACKET_SAMPLES;
                        buffer.push(core::iter::repeat_n(0.0, silence));
                    }
                    buffer.push(samples.iter().map(|&s| f32::from(s) / 32_768.0));
                    samples
                }
                None => {
                    let stream = VoiceStream::default();
                    let mut decoder = Decoder::default();
                    let samples = decoder.decode_packet(&frame.blocks);
                    stream
                        .buffer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(samples.iter().map(|&s| f32::from(s) / 32_768.0));
                    let emitter = commands
                        .spawn((
                            Name::new("Voice"),
                            ChildOf(entity),
                            Transform::from_xyz(0.0, MOUTH_HEIGHT, 0.0),
                            Visibility::default(),
                            AudioPlayer(streams.add(stream.clone())),
                            // Silent until `set_voice_volumes` sets it.
                            PlaybackSettings::ONCE
                                .with_volume(Volume::Linear(0.0))
                                .with_spatial(true)
                                .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE)),
                        ))
                        .id();
                    commands.entity(entity).insert(VoicePlayback {
                        stream,
                        decoder,
                        last_sequence: frame.sequence,
                        emitter,
                    });
                    samples
                }
            };
            commands.entity(entity).insert(Talking {
                level: loudness(&samples),
                heard: now,
            });
        }
    }
}

/// Voices that stopped are silent.
fn quiet_down(time: Res<Time>, mut talking: Query<&mut Talking>) {
    let now = time.elapsed_secs();
    for mut talking in &mut talking {
        if talking.level > 0.0 && now - talking.heard > SILENCE_AFTER {
            talking.level = 0.0;
        }
    }
}

/// A voice is as loud as the settings and the distance make it, like the sounds of the world.
fn set_voice_volumes(
    settings: Res<Settings>,
    global_volume: Res<GlobalVolume>,
    camera: Single<&Transform, With<OrbitCamera>>,
    players: Query<(&Transform, &VoicePlayback)>,
    mut sinks: Query<&mut SpatialAudioSink>,
) {
    let audio = &settings.audio;
    let gain = if audio.voice_chat {
        global_volume.volume.to_linear() * AudioSettings::gain(audio.voice_volume)
    } else {
        0.0
    };
    for (transform, playback) in &players {
        let Ok(mut sink) = sinks.get_mut(playback.emitter) else {
            continue; // Not started yet.
        };
        let mouth = transform.translation + Vec3::Y * MOUTH_HEIGHT;
        let volume = gain * distance_volume(camera.translation, mouth);
        if (sink.volume().to_linear() - volume).abs() > 1e-3 {
            sink.set_volume(Volume::Linear(volume));
        }
    }
}
