//! Proximity voice chat: what travels, and how it's compressed.
//!
//! Voice is what a PS2 headset gave: 8 kHz mono, compressed with PS-ADPCM, the console's own 4-bit
//! format (blocks of 28 samples in 16 bytes, about 37 kbit/s). Clients send packets of a few blocks
//! while their push-to-talk key is held ([`VoicePacket`]). The server checks them, and forwards
//! them only to the players close enough to hear, tagged with who spoke ([`VoiceFrame`]): the
//! voice is heard from the speaker's mouth, and fades with the distance like any sound of the
//! world.

use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// Samples per second.
pub const SAMPLE_RATE: u32 = 8_000;
/// Samples in a block of PS-ADPCM.
pub const BLOCK_SAMPLES: usize = 28;
/// Bytes in a block: a header (filter and shift), a flags byte, then 28 four-bit steps.
pub const BLOCK_BYTES: usize = 16;
/// Blocks in a packet: 28 ms of voice, short enough to keep the delay down, long enough that
/// headers don't cost much.
pub const PACKET_BLOCKS: usize = 8;
pub const PACKET_SAMPLES: usize = BLOCK_SAMPLES * PACKET_BLOCKS;
pub const MAX_PACKET_BYTES: usize = BLOCK_BYTES * PACKET_BLOCKS;
/// How far a voice carries, in meters: as far as the other sounds of the world.
pub const VOICE_RANGE: f32 = 40.0;
/// How many packets per second a player may send: real time, with a margin for jitter.
pub const MAX_PACKETS_PER_SECOND: f32 = 1.25 * SAMPLE_RATE as f32 / PACKET_SAMPLES as f32;

/// Voice packets: unreliable (a late packet is worse than a lost one), and unordered (the
/// receiver drops those that come after a newer one).
pub struct VoiceChannel;

/// Client → server: the next packet of the player's voice.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct VoicePacket {
    /// Counts the packets of the player, wrapping around.
    pub sequence: u16,
    /// Up to [`PACKET_BLOCKS`] blocks of PS-ADPCM.
    pub blocks: Vec<u8>,
}

impl VoicePacket {
    /// Whether it holds whole blocks, and not too many.
    pub fn is_valid(&self) -> bool {
        !self.blocks.is_empty()
            && self.blocks.len() <= MAX_PACKET_BYTES
            && self.blocks.len().is_multiple_of(BLOCK_BYTES)
    }
}

/// Server → clients: a packet of the voice of a player close by.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct VoiceFrame {
    pub speaker: PeerId,
    pub sequence: u16,
    pub blocks: Vec<u8>,
}

/// Whether sequence number `a` comes after `b`, allowing for wrapping around.
pub fn is_newer(a: u16, b: u16) -> bool {
    a != b && a.wrapping_sub(b) < u16::MAX / 2
}

/// The prediction filters of PS-ADPCM, in 64ths: each predicts a sample from the two before it.
const FILTERS: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];
const MAX_SHIFT: u8 = 12;

/// The state both ends keep between blocks: the last two decoded samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct History {
    last: i32,
    before_last: i32,
}

impl History {
    fn predict(self, (k1, k2): (i32, i32)) -> i32 {
        (self.last * k1 + self.before_last * k2 + 32) >> 6
    }

    fn push(&mut self, sample: i32) {
        self.before_last = self.last;
        self.last = sample;
    }
}

/// Compresses a voice, block by block.
#[derive(Clone, Debug, Default)]
pub struct Encoder {
    history: History,
}

impl Encoder {
    /// Encodes 28 samples: the filter and shift that fit them best, with the decoder's own state,
    /// so that errors don't add up.
    pub fn encode(&mut self, samples: &[i16; BLOCK_SAMPLES]) -> [u8; BLOCK_BYTES] {
        let mut best: Option<(i64, [u8; BLOCK_BYTES], History)> = None;
        for (index, &filter) in FILTERS.iter().enumerate() {
            let shift = Self::shift(self.history, filter, samples);
            let mut block = [0; BLOCK_BYTES];
            block[0] = ((index as u8) << 4) | shift;
            let mut history = self.history;
            let mut error = 0_i64;
            let step = 1_i32 << (MAX_SHIFT - shift);
            for (i, &sample) in samples.iter().enumerate() {
                let prediction = history.predict(filter);
                let wanted = i32::from(sample) - prediction;
                // Rounded to the nearest step, as the reference encoder does.
                let nibble = (wanted as f32 / step as f32).round().clamp(-8.0, 7.0) as i32;
                let decoded = (nibble * step + prediction).clamp(-32768, 32767);
                error += i64::from(i32::from(sample) - decoded).pow(2);
                history.push(decoded);
                block[2 + i / 2] |= ((nibble as u8) & 0x0f) << (4 * (i % 2));
            }
            if best.as_ref().is_none_or(|(least, _, _)| error < *least) {
                best = Some((error, block, history));
            }
        }
        let (_, block, history) = best.unwrap_or_default();
        self.history = history;
        block
    }

    /// The finest shift (`MAX_SHIFT` the finest) that fits the largest step from the
    /// prediction in four bits.
    fn shift(mut history: History, filter: (i32, i32), samples: &[i16; BLOCK_SAMPLES]) -> u8 {
        let mut largest = 0;
        for &sample in samples {
            largest = largest.max((i32::from(sample) - history.predict(filter)).abs());
            history.push(sample.into());
        }
        let mut shift = MAX_SHIFT;
        while shift > 0 && largest > 7 << (MAX_SHIFT - shift) {
            shift -= 1;
        }
        shift
    }
}

/// Decompresses a voice, block by block. Any bytes decode to something: a header out of range is
/// clamped, as hardware would.
#[derive(Clone, Debug, Default)]
pub struct Decoder {
    history: History,
}

impl Decoder {
    pub fn decode(&mut self, block: &[u8; BLOCK_BYTES]) -> [i16; BLOCK_SAMPLES] {
        let filter = FILTERS[usize::from(block[0] >> 4).min(FILTERS.len() - 1)];
        let shift = (block[0] & 0x0f).min(MAX_SHIFT);
        let step = 1_i32 << (MAX_SHIFT - shift);
        let mut samples = [0; BLOCK_SAMPLES];
        for (i, sample) in samples.iter_mut().enumerate() {
            let nibble = (block[2 + i / 2] >> (4 * (i % 2))) & 0x0f;
            // Sign-extends the four bits.
            let nibble = i32::from((nibble << 4) as i8 >> 4);
            let decoded = (nibble * step + self.history.predict(filter)).clamp(-32768, 32767);
            self.history.push(decoded);
            *sample = decoded as i16;
        }
        samples
    }

    /// Decodes every whole block of a packet.
    pub fn decode_packet(&mut self, blocks: &[u8]) -> Vec<i16> {
        blocks
            .as_chunks::<BLOCK_BYTES>()
            .0
            .iter()
            .flat_map(|block| self.decode(block))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vowel-like sound: a few harmonics of 180 Hz, as loud as a voice.
    fn voice(len: usize) -> Vec<i16> {
        (0..len)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                let tone: f32 = [(1.0, 1.0), (2.0, 0.6), (3.0, 0.4), (5.0, 0.2)]
                    .iter()
                    .map(|(harmonic, gain)| {
                        gain * (core::f32::consts::TAU * 180.0 * harmonic * t).sin()
                    })
                    .sum();
                (tone * 6000.0) as i16
            })
            .collect()
    }

    #[test]
    fn a_voice_survives_compression() {
        let original = voice(PACKET_SAMPLES * 10);
        let mut encoder = Encoder::default();
        let mut decoder = Decoder::default();
        let mut decoded = Vec::new();
        for block in original.as_chunks::<BLOCK_SAMPLES>().0 {
            let encoded = encoder.encode(block);
            decoded.extend(decoder.decode(&encoded));
        }
        let signal: f64 = original.iter().map(|&s| f64::from(s).powi(2)).sum();
        let noise: f64 = original
            .iter()
            .zip(&decoded)
            .map(|(&a, &b)| (f64::from(a) - f64::from(b)).powi(2))
            .sum();
        let snr = 10.0 * (signal / noise).log10();
        assert!(snr > 20.0, "signal to noise ratio: {snr:.1} dB");
    }

    #[test]
    fn silence_stays_silent_and_extremes_do_not_overflow() {
        let mut encoder = Encoder::default();
        let mut decoder = Decoder::default();
        let silent = decoder.decode(&encoder.encode(&[0; BLOCK_SAMPLES]));
        assert_eq!(silent, [0; BLOCK_SAMPLES]);
        let mut square = [i16::MAX; BLOCK_SAMPLES];
        square[14..].fill(i16::MIN);
        let decoded = decoder.decode(&encoder.encode(&square));
        assert!(decoded[10] > 20_000 && decoded[24] < -20_000, "{decoded:?}");
    }

    #[test]
    fn any_bytes_decode() {
        let mut decoder = Decoder::default();
        for block in [[0xff; BLOCK_BYTES], [0x5d; BLOCK_BYTES]] {
            decoder.decode(&block);
        }
        assert_eq!(
            decoder.decode_packet(&[0; BLOCK_BYTES + 3]).len(),
            BLOCK_SAMPLES
        );
    }

    #[test]
    fn packets_hold_whole_blocks() {
        let packet = |len| VoicePacket {
            sequence: 0,
            blocks: vec![0; len],
        };
        assert!(packet(BLOCK_BYTES).is_valid());
        assert!(packet(MAX_PACKET_BYTES).is_valid());
        assert!(!packet(0).is_valid());
        assert!(!packet(BLOCK_BYTES + 1).is_valid());
        assert!(!packet(MAX_PACKET_BYTES + BLOCK_BYTES).is_valid());
    }

    #[test]
    fn sequences_wrap_around() {
        assert!(is_newer(1, 0));
        assert!(is_newer(0, u16::MAX));
        assert!(!is_newer(0, 1));
        assert!(!is_newer(5, 5));
    }
}
