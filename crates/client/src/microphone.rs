//! Records the microphone, at the voice's sample rate, for the voice chat and the settings' meter.
//!
//! [`Microphone`] opens the device chosen in the settings when something records (holding push to
//! talk, in game or in the settings), reopens it when the choice changes, and closes it once
//! nothing has recorded for a few seconds, so that it isn't left on behind the player's back.
//!
//! The device delivers samples on its own thread, at its own rate and with its own channels:
//! they're mixed to mono, filtered and brought down to 8 kHz there, into a queue the game drains
//! each frame. The stream lives on a thread of its own (some platforms can't move it between
//! threads), which closes it once the capture is dropped. The microphone volume is applied as the
//! queue is drained, so that moving its slider is heard at once.

use crate::settings::{AudioSettings, Settings};
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use sukid_shared::voice::SAMPLE_RATE;

/// The highest frequency kept, in hertz: a telephone's, below half the sample rate.
const CUTOFF: f32 = 3_400.0;
/// The amplification at the top of the volume slider. Headset microphones are quiet: the default
/// volume amplifies 2.5 times, and loud ones can be turned down.
const MAX_GAIN: f32 = 10.0;
/// Samples not drained after this long are dropped: half a second.
const MAX_QUEUED: usize = SAMPLE_RATE as usize / 2;
/// The microphone closes after this many seconds without recording.
const IDLE_CLOSE: f32 = 3.0;
/// How fast the level shown falls back, per second.
const LEVEL_FALL: f32 = 4.0;
/// The loudness of a raised voice, as a fraction of the full scale: speech is far quieter.
const FULL_LEVEL_RMS: f32 = 0.12;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Microphone>()
        .init_resource::<InputDevices>();
    app.add_systems(Last, (close_when_idle, finish_listing));
}

/// The loudness of samples, from 0 to 1 at the loudness of a raised voice.
pub(crate) fn loudness(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let power = samples
        .iter()
        .map(|&sample| (f32::from(sample) / f32::from(i16::MAX)).powi(2))
        .sum::<f32>()
        / samples.len() as f32;
    (power.sqrt() / FULL_LEVEL_RMS).min(1.0)
}

/// The microphone, opened on demand.
#[derive(Resource, Default)]
pub(crate) struct Microphone {
    capture: Option<Capture>,
    /// Whether it recorded since the last frame, and for how long it hasn't, in seconds.
    used: bool,
    idle: f32,
    /// How loud it recently was, from 0 to 1, for the meter.
    level: f32,
}

impl Microphone {
    /// Records with the device of the settings, opening it first if needed, and returns what was
    /// recorded since the last call, at the volume of the settings.
    pub fn record(&mut self, audio: &AudioSettings) -> Vec<i16> {
        if self
            .capture
            .as_ref()
            .is_none_or(|capture| capture.device != audio.microphone)
        {
            self.capture = Some(Capture::open(audio.microphone.clone()));
        }
        self.used = true;
        let Some(capture) = &self.capture else {
            return Vec::new();
        };
        let samples = amplify(&capture.drain(), audio.microphone_volume);
        if !samples.is_empty() {
            self.level = self.level.max(loudness(&samples));
        }
        samples
    }

    pub fn close(&mut self) {
        self.capture = None;
        self.level = 0.0;
    }

    pub fn is_open(&self) -> bool {
        self.capture.is_some()
    }

    /// Whether the device couldn't be opened (none, or it refused).
    pub fn failed(&self) -> bool {
        self.capture.as_ref().is_some_and(Capture::failed)
    }

    /// How loud it recently was, from 0 to 1.
    pub fn level(&self) -> f32 {
        self.level
    }
}

/// Samples at the volume of a slider position: amplified, then gently clipped.
fn amplify(samples: &[f32], volume: f32) -> Vec<i16> {
    let gain = MAX_GAIN * AudioSettings::gain(volume);
    samples
        .iter()
        .map(|sample| ((sample * gain).tanh() * f32::from(i16::MAX)) as i16)
        .collect()
}

fn close_when_idle(
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    mut microphone: ResMut<Microphone>,
) {
    let dt = time.delta_secs();
    microphone.level = (microphone.level - LEVEL_FALL * dt).max(0.0);
    microphone.idle = if microphone.used {
        0.0
    } else {
        microphone.idle + dt
    };
    microphone.used = false;
    if microphone.is_open() && (microphone.idle > IDLE_CLOSE || !settings.audio.voice_chat) {
        microphone.close();
    }
}

/// The microphones the player can choose from, listed on demand: listing them takes a while.
#[derive(Resource, Default)]
pub(crate) struct InputDevices {
    /// The id and name of each device, once listed.
    pub list: Option<Vec<(String, String)>>,
    pub(crate) listing: Option<Task<Vec<(String, String)>>>,
}

impl InputDevices {
    /// Lists them again, in the background.
    pub fn refresh(&mut self) {
        if self.listing.is_none() {
            self.listing = Some(IoTaskPool::get().spawn(async { list_input_devices() }));
        }
    }

    /// The name of a device, as listed.
    pub fn name(&self, id: &str) -> Option<&str> {
        self.list
            .iter()
            .flatten()
            .find(|(candidate, _)| candidate == id)
            .map(|(_, name)| name.as_str())
    }
}

fn finish_listing(mut devices: ResMut<InputDevices>) {
    if let Some(listing) = &mut devices.listing
        && let Some(list) = check_ready(listing)
    {
        devices.list = Some(list);
        devices.listing = None;
    }
}

fn list_input_devices() -> Vec<(String, String)> {
    let devices = match cpal::default_host().input_devices() {
        Ok(devices) => devices,
        Err(error) => {
            warn!("Cannot list the microphones: {error}");
            return Vec::new();
        }
    };
    let listed = devices
        .filter_map(|device| {
            let id = device.id().ok()?.to_string();
            let name = device
                .description()
                .map_or_else(|_| id.clone(), |description| description.name().to_owned());
            Some((id, name))
        })
        .collect();
    tidy(listed)
}

/// Keeps the devices worth choosing, with names that tell them apart.
///
/// ALSA (Linux) lists its plugins too (resamplers, mixers, a null device), and every card under
/// several ids with the same name: only the sound servers, each card's default and its inputs
/// (`plughw`, which converts formats) are kept, and inputs sharing a name are numbered. Other
/// systems list actual devices.
fn tidy(listed: Vec<(String, String)>) -> Vec<(String, String)> {
    let kept: Vec<(String, String)> = listed
        .into_iter()
        .filter(|(id, _)| match id.strip_prefix("alsa:") {
            Some(alsa) => {
                matches!(alsa, "pipewire" | "pulse")
                    || alsa.starts_with("sysdefault:")
                    || alsa.starts_with("plughw:")
            }
            None => true,
        })
        .map(|(id, name)| {
            let name = name.trim().trim_end_matches(',').trim().to_owned();
            (id, name)
        })
        .collect();
    let shared = |name: &str| kept.iter().filter(|(_, other)| other == name).count() > 1;
    kept.iter()
        .map(|(id, name)| match id.split("DEV=").nth(1) {
            Some(input) if shared(name) => (id.clone(), format!("{name}, input {input}")),
            _ => (id.clone(), name.clone()),
        })
        .collect()
}

type Queue = Arc<Mutex<VecDeque<f32>>>;

/// A device being recorded, until dropped.
struct Capture {
    /// The id of the device, `None` for the system's default.
    device: Option<String>,
    samples: Queue,
    failed: Arc<AtomicBool>,
    /// Dropping it ends the recording thread.
    _stop: Sender<()>,
}

impl Capture {
    fn open(device: Option<String>) -> Self {
        let samples = Queue::default();
        let failed = Arc::new(AtomicBool::new(false));
        let (stop, stopped) = mpsc::channel();
        let thread = {
            let (samples, failed, device) = (samples.clone(), failed.clone(), device.clone());
            std::thread::Builder::new()
                .name("microphone".into())
                .spawn(move || record(device.as_deref(), &samples, &failed, &stopped))
        };
        if let Err(error) = thread {
            warn!("Cannot record the microphone: {error}");
            failed.store(true, Ordering::Relaxed);
        }
        Self {
            device,
            samples,
            failed,
            _stop: stop,
        }
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    fn drain(&self) -> Vec<f32> {
        let mut queue = self.samples.lock().unwrap_or_else(PoisonError::into_inner);
        queue.drain(..).collect()
    }
}

fn record(device: Option<&str>, samples: &Queue, failed: &AtomicBool, stopped: &Receiver<()>) {
    match open_stream(device, samples) {
        Ok(stream) => {
            // Blocks until the capture is dropped, then closes the stream.
            let _ = stopped.recv();
            drop(stream);
        }
        Err(error) => {
            warn!("Cannot record the microphone: {error}");
            failed.store(true, Ordering::Relaxed);
        }
    }
}

fn open_stream(device: Option<&str>, samples: &Queue) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = match device {
        Some(id) => {
            let id = id.parse().map_err(|error| format!("{error}"))?;
            host.device_by_id(&id)
                .ok_or("the chosen microphone isn't connected")?
        }
        None => host
            .default_input_device()
            .ok_or("there is no input device")?,
    };
    let config = device
        .default_input_config()
        .map_err(|error| error.to_string())?;
    info!(
        "Recording the microphone: {} Hz, {} channels, {}",
        config.sample_rate(),
        config.channels(),
        config.sample_format()
    );
    let resampler = Resampler::new(config.sample_rate(), config.channels().into());
    let stream_config = config.config();
    let samples = samples.clone();
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, &stream_config, resampler, samples),
        cpal::SampleFormat::I16 => build::<i16>(&device, &stream_config, resampler, samples),
        cpal::SampleFormat::U16 => build::<u16>(&device, &stream_config, resampler, samples),
        cpal::SampleFormat::I32 => build::<i32>(&device, &stream_config, resampler, samples),
        cpal::SampleFormat::I8 => build::<i8>(&device, &stream_config, resampler, samples),
        format => return Err(format!("unsupported sample format {format}")),
    }
    .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut resampler: Resampler,
    samples: Queue,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut converted = Vec::new();
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            converted.clear();
            resampler.feed(data.iter().map(|sample| sample.to_sample()), &mut converted);
            let mut queue = samples.lock().unwrap_or_else(PoisonError::into_inner);
            queue.extend(&converted);
            let excess = queue.len().saturating_sub(MAX_QUEUED);
            queue.drain(..excess);
        },
        |error| warn!("Microphone error: {error}"),
        None,
    )
}

struct Resampler {
    channels: usize,
    /// Output samples per input frame.
    ratio: f32,
    /// How far into the next output sample the input is, from 0 to 1.
    phase: f32,
    sum: f32,
    count: u32,
    /// The one-pole low-pass filter's state and coefficient.
    filtered: f32,
    smoothing: f32,
    /// The channels of the frame being read.
    frame: f32,
    channel: usize,
}

impl Resampler {
    fn new(input_rate: u32, channels: usize) -> Self {
        let input_rate = input_rate.max(1) as f32;
        Self {
            channels: channels.max(1),
            ratio: SAMPLE_RATE as f32 / input_rate,
            phase: 0.0,
            sum: 0.0,
            count: 0,
            filtered: 0.0,
            smoothing: 1.0 - (-core::f32::consts::TAU * CUTOFF / input_rate).exp(),
            frame: 0.0,
            channel: 0,
        }
    }

    fn feed(&mut self, interleaved: impl Iterator<Item = f32>, output: &mut Vec<f32>) {
        for sample in interleaved {
            self.frame += sample;
            self.channel += 1;
            if self.channel < self.channels {
                continue;
            }
            let mono = self.frame / self.channels as f32;
            (self.frame, self.channel) = (0.0, 0);
            self.filtered += self.smoothing * (mono - self.filtered);
            self.sum += self.filtered;
            self.count += 1;
            self.phase += self.ratio;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let average = self.sum / self.count as f32;
                (self.sum, self.count) = (0.0, 0);
                output.push(average);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_duration_and_mixes_channels() {
        // One second of a stereo 48 kHz tone, louder on the left.
        let mut resampler = Resampler::new(48_000, 2);
        let tone = (0..48_000).flat_map(|i| {
            let s = (core::f32::consts::TAU * 300.0 * i as f32 / 48_000.0).sin() * 0.2;
            [s, s * 0.5]
        });
        let mut output = Vec::new();
        resampler.feed(tone, &mut output);
        assert!(
            output.len().abs_diff(SAMPLE_RATE as usize) <= 1,
            "{}",
            output.len()
        );
        let peak = output.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        // The two channels mixed: 0.15.
        assert!((0.13..0.16).contains(&peak), "{peak}");
    }

    #[test]
    fn frequencies_above_the_voice_are_filtered_out() {
        let mut resampler = Resampler::new(48_000, 1);
        let hiss = (0..48_000).map(|i| if i % 2 == 0 { 0.3 } else { -0.3 });
        let mut output = Vec::new();
        resampler.feed(hiss, &mut output);
        let peak = output
            .iter()
            .skip(10)
            .fold(0.0_f32, |peak, s| peak.max(s.abs()));
        assert!(peak < 0.015, "{peak}");
    }

    #[test]
    fn the_volume_amplifies_then_clips_gently() {
        let quiet = amplify(&[0.1, -0.1], 0.5);
        // The default volume amplifies 2.5 times.
        assert!((7_500..8_200).contains(&quiet[0]), "{quiet:?}");
        assert_eq!(quiet[1], -quiet[0]);
        assert_eq!(amplify(&[0.5], 0.0), [0]);
        let loud = amplify(&[1.0], 1.0)[0];
        assert!(loud > 32_000, "{loud}");
    }

    #[test]
    fn alsa_plugins_are_left_out_and_inputs_numbered() {
        let listed = [
            ("alsa:null", "Discard all samples"),
            ("alsa:speexrate", "Rate Converter Plugin"),
            ("alsa:pipewire", "PipeWire Sound Server"),
            ("alsa:sysdefault:CARD=sofhdadsp", "sof-hda-dsp, "),
            ("alsa:hw:CARD=0,DEV=0", "sof-hda-dsp, "),
            ("alsa:plughw:CARD=0,DEV=0", "sof-hda-dsp, "),
            ("alsa:plughw:CARD=0,DEV=6", "sof-hda-dsp, "),
            ("wasapi:{0.0.1}", "Headset Microphone"),
        ];
        let listed = listed
            .iter()
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .collect();
        let names: Vec<String> = tidy(listed).into_iter().map(|(_, name)| name).collect();
        assert_eq!(
            names,
            [
                "PipeWire Sound Server",
                "sof-hda-dsp",
                "sof-hda-dsp, input 0",
                "sof-hda-dsp, input 6",
                "Headset Microphone",
            ]
        );
    }

    #[test]
    fn levels_follow_loudness() {
        assert_eq!(loudness(&[]), 0.0);
        assert_eq!(loudness(&[0; 64]), 0.0);
        assert_eq!(loudness(&[i16::MAX; 64]), 1.0);
        let whisper = loudness(&[1000; 64]);
        assert!(whisper > 0.1 && whisper < 0.5, "{whisper}");
    }
}
