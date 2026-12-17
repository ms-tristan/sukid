//! Plays a player's voice as it arrives: an endless audio source fed from the network.
//!
//! Packets come at an uneven pace, so a little is buffered before playing (a jitter buffer); when
//! too much piles up, the oldest is dropped to keep the delay down. What plays passes through the
//! street's short reverb, like every sound of the world, and echoes more down a tunnel.

use bevy::audio::{ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use core::num::NonZero;
use core::time::Duration;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use sukid_shared::voice::{PACKET_SAMPLES, SAMPLE_RATE};

/// How much is buffered before playing starts again: two packets, 56 ms.
const START_AFTER: usize = 2 * PACKET_SAMPLES;
/// Beyond this much (a quarter of a second), the oldest samples are dropped.
const MAX_BUFFERED: usize = 9 * PACKET_SAMPLES;
/// How much of the street's echo is mixed in: as much as for footsteps.
const REVERB_WET: f32 = 0.12;
/// How much of it is mixed in down a tunnel, as for the world's sounds there.
const TUNNEL_WET: f32 = 0.35;
/// How many samples the audio thread takes at a time.
const CHUNK: usize = 64;

/// The samples waiting to be played.
#[derive(Debug, Default)]
pub(super) struct StreamBuffer {
    samples: VecDeque<f32>,
    playing: bool,
    /// How far underground the listener is (see `atmosphere::Depth`): the voice echoes the more.
    pub depth: f32,
}

impl StreamBuffer {
    pub fn push(&mut self, samples: impl IntoIterator<Item = f32>) {
        self.samples.extend(samples);
        if self.samples.len() > MAX_BUFFERED {
            let excess = self.samples.len() - START_AFTER;
            self.samples.drain(..excess);
        }
    }

    /// Fills `output` with what's next, or silence while buffering.
    fn pull(&mut self, output: &mut [f32]) {
        if !self.playing && self.samples.len() >= START_AFTER {
            self.playing = true;
        }
        for sample in output {
            let next = if self.playing {
                self.samples.pop_front()
            } else {
                None
            };
            // Ran out: wait for a little buffer again.
            self.playing &= next.is_some();
            *sample = next.unwrap_or(0.0);
        }
    }
}

/// A player's voice, as an audio asset: playing it plays what arrives in its buffer.
#[derive(Asset, TypePath, Clone, Debug, Default)]
pub(super) struct VoiceStream {
    pub buffer: Arc<Mutex<StreamBuffer>>,
}

impl Decodable for VoiceStream {
    type Decoder = VoiceSource;

    fn decoder(&self) -> Self::Decoder {
        VoiceSource {
            buffer: self.buffer.clone(),
            chunk: [0.0; CHUNK],
            next: CHUNK,
            wet: REVERB_WET,
            reverb: StreetReverb::default(),
        }
    }
}

/// The audio thread's side of a [`VoiceStream`]: it never ends.
pub(super) struct VoiceSource {
    buffer: Arc<Mutex<StreamBuffer>>,
    chunk: [f32; CHUNK],
    next: usize,
    /// How much echo the current chunk gets.
    wet: f32,
    reverb: StreetReverb,
}

impl Iterator for VoiceSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.next == CHUNK {
            let mut buffer = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
            buffer.pull(&mut self.chunk);
            self.wet = REVERB_WET + (TUNNEL_WET - REVERB_WET) * buffer.depth;
            self.next = 0;
        }
        let dry = self.chunk[self.next];
        self.next += 1;
        Some(self.reverb.process(dry, self.wet))
    }
}

impl Source for VoiceSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::<u16>::MIN
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(SAMPLE_RATE).unwrap_or(NonZero::<u32>::MIN)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// The small Schroeder reverb of `tools/generate_sounds.py` (four combs, two all-passes), as from a
/// stone street, with its delays brought to the voice's sample rate.
struct StreetReverb {
    combs: [(DelayLine, f32); 4],
    all_passes: [(DelayLine, DelayLine); 2],
}

impl Default for StreetReverb {
    fn default() -> Self {
        // In samples at 44.1 kHz, as in the script.
        let at_voice_rate = |delay: usize| delay * SAMPLE_RATE as usize / 44_100;
        let comb = |delay, feedback| (DelayLine::new(at_voice_rate(delay)), feedback);
        let all_pass = |delay| {
            let delay = at_voice_rate(delay);
            (DelayLine::new(delay), DelayLine::new(delay))
        };
        Self {
            combs: [
                comb(1116, 0.78),
                comb(1188, 0.76),
                comb(1277, 0.74),
                comb(1356, 0.72),
            ],
            all_passes: [all_pass(556), all_pass(441)],
        }
    }
}

impl StreetReverb {
    const ALL_PASS_GAIN: f32 = 0.5;

    fn process(&mut self, dry: f32, wet: f32) -> f32 {
        let mut tail = 0.0;
        for (line, feedback) in &mut self.combs {
            let echo = line.oldest();
            line.push(dry + echo * *feedback);
            tail += echo / 4.0;
        }
        for (inputs, outputs) in &mut self.all_passes {
            let source = inputs.oldest();
            let delayed = outputs.oldest();
            let out = -Self::ALL_PASS_GAIN * tail + source + Self::ALL_PASS_GAIN * delayed;
            inputs.push(tail);
            outputs.push(out);
            tail = out;
        }
        dry + wet * tail
    }
}

/// The last `len` samples of a signal.
struct DelayLine {
    samples: Vec<f32>,
    at: usize,
}

impl DelayLine {
    fn new(len: usize) -> Self {
        Self {
            samples: vec![0.0; len.max(1)],
            at: 0,
        }
    }

    /// The sample pushed `len` samples ago.
    fn oldest(&self) -> f32 {
        self.samples[self.at]
    }

    fn push(&mut self, sample: f32) {
        self.samples[self.at] = sample;
        self.at = (self.at + 1) % self.samples.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_waits_for_a_little_buffer_and_stops_when_empty() {
        let mut buffer = StreamBuffer::default();
        let mut output = [1.0; 8];
        buffer.push([0.5; PACKET_SAMPLES]);
        buffer.pull(&mut output);
        assert_eq!(output, [0.0; 8], "plays before it has enough");
        buffer.push([0.5; PACKET_SAMPLES]);
        buffer.pull(&mut output);
        assert_eq!(output, [0.5; 8]);
        let mut rest = vec![0.0; START_AFTER];
        buffer.pull(&mut rest);
        assert!(!buffer.playing && rest.last() == Some(&0.0));
    }

    #[test]
    fn the_delay_stays_short() {
        let mut buffer = StreamBuffer::default();
        for _ in 0..50 {
            buffer.push([0.1; PACKET_SAMPLES]);
        }
        assert!(buffer.samples.len() <= MAX_BUFFERED);
    }

    #[test]
    fn the_reverb_echoes_then_dies_out() {
        let mut reverb = StreetReverb::default();
        assert_eq!(reverb.process(1.0, REVERB_WET), 1.0);
        let tail: Vec<f32> = (0..SAMPLE_RATE * 3)
            .map(|_| reverb.process(0.0, REVERB_WET))
            .collect();
        let echo = tail[..SAMPLE_RATE as usize / 4]
            .iter()
            .fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!(echo > 0.005, "{echo}");
        assert!(tail.last().unwrap().abs() < 1e-4);
    }
}
