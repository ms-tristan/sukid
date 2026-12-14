//! Player preferences, edited in the settings menu and kept between sessions.
//!
//! [`Settings`] is a resource read by the systems each setting affects: camera, input, HUD, audio,
//! window. It is loaded at startup from a RON file in the OS config directory (see
//! [`SettingsFile`]), and saved when [`SaveSettings`] is triggered. Players may edit the file by
//! hand: missing fields take their default value and out-of-range values are clamped.

mod bindings;
mod buttons;
mod storage;

pub(crate) use bindings::{Action, KeyBindings, Slot};
pub(crate) use buttons::{InputButton, InputButtonSystems, WheelNotches};
pub(crate) use storage::SettingsFile;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use core::ops::RangeInclusive;
use serde::{Deserialize, Serialize};
use sukid_shared::names::PlayerName;

pub(crate) const MOUSE_SENSITIVITY_RANGE: RangeInclusive<f32> = 0.1..=3.0;
pub(crate) const STICK_SENSITIVITY_RANGE: RangeInclusive<f32> = 0.2..=3.0;
/// Never zero: sticks don't rest exactly at their center.
pub(crate) const STICK_DEAD_ZONE_RANGE: RangeInclusive<f32> = 0.05..=0.5;
pub(crate) const INTERFACE_SCALE_RANGE: RangeInclusive<f32> = 0.75..=2.0;
/// Vertical field of view, in degrees.
pub(crate) const FIELD_OF_VIEW_RANGE: RangeInclusive<f32> = 35.0..=90.0;
pub(crate) const VOLUME_RANGE: RangeInclusive<f32> = 0.0..=1.0;

#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct Settings {
    /// The name to join servers with, as typed in the menu (checked when joining).
    pub name: String,
    pub gameplay: GameplaySettings,
    pub bindings: KeyBindings,
    pub hud: HudSettings,
    pub video: VideoSettings,
    pub audio: AudioSettings,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct GameplaySettings {
    /// Multiplies the camera's base rotation speed.
    pub mouse_sensitivity: f32,
    /// Multiplies how fast the right stick of a gamepad turns the camera.
    pub stick_sensitivity: f32,
    /// How far a stick must be tilted to count, from 0 to 1: pads whose sticks drift need more.
    pub stick_dead_zone: f32,
    /// How strongly the gamepad vibrates, from 0 (never) to 1.
    pub vibration: f32,
    pub invert_vertical_look: bool,
    /// How much the view follows the head as the body walks and runs, from 0 (steady) to 1.
    pub head_bob: f32,
    pub run_mode: ButtonMode,
    pub crouch_mode: ButtonMode,
}

impl Default for GameplaySettings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 1.0,
            stick_sensitivity: 1.0,
            stick_dead_zone: 0.2,
            vibration: 1.0,
            invert_vertical_look: false,
            head_bob: 0.5,
            run_mode: ButtonMode::Hold,
            crouch_mode: ButtonMode::Hold,
        }
    }
}

/// Whether an action lasts while its key is held, or switches on and off with each press.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ButtonMode {
    #[default]
    Hold,
    Toggle,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct HudSettings {
    pub show_fps: bool,
    pub show_latency: bool,
    pub show_player_count: bool,
    /// Scales the whole interface (HUD and menus).
    pub interface_scale: f32,
}

impl Default for HudSettings {
    fn default() -> Self {
        Self {
            show_fps: true,
            show_latency: true,
            show_player_count: true,
            interface_scale: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct VideoSettings {
    pub display_mode: DisplayMode,
    pub vsync: bool,
    pub frame_rate_limit: FrameRateLimit,
    /// Vertical field of view, in degrees.
    pub field_of_view: f32,
    /// How many lines the world is drawn with.
    pub resolution: Resolution,
    pub screen_filter: ScreenFilter,
    /// Blob shadows under players and props.
    pub shadows: bool,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Windowed,
            vsync: true,
            frame_rate_limit: FrameRateLimit::Off,
            // Wide enough to see one's own arms and what they hold, seen through the eyes.
            field_of_view: 60.0,
            resolution: Resolution::Authentic,
            screen_filter: ScreenFilter::Composite,
            shadows: true,
        }
    }
}

/// How many lines the world and the interface are drawn with (see `screen::picture_size`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Resolution {
    /// 448 lines, as most PS2 games put on a TV.
    #[default]
    Authentic,
    /// As many as the window has.
    Native,
}

/// How the picture is put on screen.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ScreenFilter {
    /// Clean, only smoothed when stretched.
    Off,
    /// Soft, like through the composite cable of a console.
    #[default]
    Composite,
}

/// The most frames drawn a second (vertical sync also holds them to the screen's refresh).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FrameRateLimit {
    #[default]
    Off,
    Fps30,
    Fps60,
    Fps120,
    Fps144,
}

impl FrameRateLimit {
    /// In the order the settings menu lists them.
    pub(crate) const ALL: [Self; 5] = [
        Self::Off,
        Self::Fps30,
        Self::Fps60,
        Self::Fps120,
        Self::Fps144,
    ];

    /// The shortest a frame may last.
    pub(crate) fn frame_time(self) -> Option<core::time::Duration> {
        let rate = match self {
            Self::Off => return None,
            Self::Fps30 => 30.0,
            Self::Fps60 => 60.0,
            Self::Fps120 => 120.0,
            Self::Fps144 => 144.0,
        };
        Some(core::time::Duration::from_secs_f64(1.0 / rate))
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    #[default]
    Windowed,
    /// Borderless, covering the monitor the window is on.
    Fullscreen,
}

/// Volumes are slider positions between 0 and 1 (see [`AudioSettings::gain`]).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct AudioSettings {
    pub master_volume: f32,
    /// Gameplay sounds: movement and items.
    pub effects_volume: f32,
    /// Menu sounds.
    pub interface_volume: f32,
    /// The city's background sound.
    pub ambience_volume: f32,
    /// Silence the game while its window isn't focused.
    pub mute_in_background: bool,
    /// Talk with push to talk, and hear the players around. Off, the microphone is never opened.
    pub voice_chat: bool,
    /// Other players' voices.
    pub voice_volume: f32,
    /// The id of the input device to talk with, `None` for the system's default.
    pub microphone: Option<String>,
    /// How much the microphone is amplified (see `crate::microphone`).
    pub microphone_volume: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.8,
            effects_volume: 1.0,
            interface_volume: 1.0,
            ambience_volume: 0.6,
            mute_in_background: false,
            voice_chat: true,
            voice_volume: 1.0,
            microphone: None,
            microphone_volume: 0.5,
        }
    }
}

impl AudioSettings {
    /// The amplitude factor of a volume slider position.
    ///
    /// Loudness is perceived logarithmically: squaring the position makes the middle of the
    /// slider sound about half as loud as the top, instead of barely quieter.
    pub fn gain(volume: f32) -> f32 {
        volume * volume
    }
}

impl Settings {
    /// The name to join with: the one chosen, if it's valid.
    pub fn player_name(&self) -> PlayerName {
        PlayerName::new(&self.name).unwrap_or_default()
    }

    /// Brings hand-edited values back into their valid range.
    fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        let gameplay = &mut self.gameplay;
        gameplay.mouse_sensitivity = clamp(
            gameplay.mouse_sensitivity,
            MOUSE_SENSITIVITY_RANGE,
            defaults.gameplay.mouse_sensitivity,
        );
        gameplay.stick_sensitivity = clamp(
            gameplay.stick_sensitivity,
            STICK_SENSITIVITY_RANGE,
            defaults.gameplay.stick_sensitivity,
        );
        gameplay.stick_dead_zone = clamp(
            gameplay.stick_dead_zone,
            STICK_DEAD_ZONE_RANGE,
            defaults.gameplay.stick_dead_zone,
        );
        gameplay.vibration = clamp(
            gameplay.vibration,
            VOLUME_RANGE,
            defaults.gameplay.vibration,
        );
        gameplay.head_bob = clamp(gameplay.head_bob, VOLUME_RANGE, defaults.gameplay.head_bob);
        let hud = &mut self.hud;
        hud.interface_scale = clamp(
            hud.interface_scale,
            INTERFACE_SCALE_RANGE,
            defaults.hud.interface_scale,
        );
        let video = &mut self.video;
        video.field_of_view = clamp(
            video.field_of_view,
            FIELD_OF_VIEW_RANGE,
            defaults.video.field_of_view,
        );
        let audio = &mut self.audio;
        for (volume, default) in [
            (&mut audio.master_volume, defaults.audio.master_volume),
            (&mut audio.effects_volume, defaults.audio.effects_volume),
            (&mut audio.interface_volume, defaults.audio.interface_volume),
            (&mut audio.ambience_volume, defaults.audio.ambience_volume),
            (&mut audio.voice_volume, defaults.audio.voice_volume),
            (
                &mut audio.microphone_volume,
                defaults.audio.microphone_volume,
            ),
        ] {
            *volume = clamp(*volume, VOLUME_RANGE, default);
        }
        self.bindings = self.bindings.sanitized();
        self
    }
}

/// Clamps `value` into `range`, falling back to `default` for NaN or infinity.
fn clamp(value: f32, range: RangeInclusive<f32>, default: f32) -> f32 {
    if value.is_finite() {
        value.clamp(*range.start(), *range.end())
    } else {
        default
    }
}

/// Writes the current [`Settings`] to the [`SettingsFile`].
#[derive(Event, Clone, Copy, Debug, Default)]
pub(crate) struct SaveSettings;

pub(crate) fn plugin(app: &mut App) {
    let file = SettingsFile::in_config_dir();
    let settings = match file.load() {
        Ok(settings) => settings,
        Err(error) => {
            warn!("{error}. Using the default settings; the file will be replaced once saved.");
            Settings::default()
        }
    };
    app.insert_resource(settings).insert_resource(file);
    app.add_plugins(buttons::plugin);
    app.add_observer(save);
    app.add_systems(
        Update,
        apply_window_settings.run_if(resource_changed::<Settings>),
    );
    app.add_systems(Last, limit_frame_rate);
}

/// Waits out what is left of the frame's time under the frame rate limit. The render thread draws
/// the frame meanwhile: holding the main thread back paces both.
fn limit_frame_rate(settings: Res<Settings>, mut previous: Local<Option<std::time::Instant>>) {
    if let (Some(frame_time), Some(previous)) =
        (settings.video.frame_rate_limit.frame_time(), *previous)
    {
        let elapsed = previous.elapsed();
        if elapsed < frame_time {
            std::thread::sleep(frame_time - elapsed);
        }
    }
    *previous = Some(std::time::Instant::now());
}

fn save(_: On<SaveSettings>, settings: Res<Settings>, file: Res<SettingsFile>) {
    match file.save(&settings) {
        Ok(()) => debug!("Saved the settings"),
        Err(error) => warn!("Could not save the settings: {error}"),
    }
}

fn apply_window_settings(
    settings: Res<Settings>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    let video = &settings.video;
    let mode = match video.display_mode {
        DisplayMode::Windowed => WindowMode::Windowed,
        DisplayMode::Fullscreen => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
    };
    if window.mode != mode {
        window.mode = mode;
    }
    // `Fifo` is Bevy's default: always synchronized, supported everywhere.
    let present_mode = if video.vsync {
        PresentMode::Fifo
    } else {
        PresentMode::AutoNoVsync
    };
    if window.present_mode != present_mode {
        window.present_mode = present_mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_limits_set_the_shortest_frame() {
        assert_eq!(FrameRateLimit::Off.frame_time(), None);
        let frame = FrameRateLimit::Fps60.frame_time().unwrap();
        assert!((frame.as_secs_f64() - 1.0 / 60.0).abs() < 1e-9);
        // The menu lists them all, once each.
        for limit in FrameRateLimit::ALL {
            let count = FrameRateLimit::ALL.iter().filter(|l| **l == limit).count();
            assert_eq!(count, 1);
        }
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut settings = Settings::default();
        settings.gameplay.mouse_sensitivity = 100.0;
        settings.hud.interface_scale = f32::NAN;
        settings.video.field_of_view = -5.0;
        settings.audio.master_volume = f32::INFINITY;
        settings.audio.effects_volume = 1.5;
        let settings = settings.sanitized();
        assert_eq!(
            settings.gameplay.mouse_sensitivity,
            *MOUSE_SENSITIVITY_RANGE.end()
        );
        assert_eq!(
            settings.hud.interface_scale,
            HudSettings::default().interface_scale
        );
        assert_eq!(settings.video.field_of_view, *FIELD_OF_VIEW_RANGE.start());
        assert_eq!(
            settings.audio.master_volume,
            AudioSettings::default().master_volume
        );
        assert_eq!(settings.audio.effects_volume, 1.0);
    }

    #[test]
    fn files_with_removed_settings_still_load() {
        // Written before the resolution setting replaced the render scale, and anti-aliasing was
        // removed.
        let file = "(video: (render_scale: 0.75, anti_aliasing: false, shadows: false))";
        let settings: Settings = ron::from_str(file).unwrap();
        assert!(!settings.video.shadows);
        assert_eq!(settings.video.resolution, Resolution::Authentic);
    }

    #[test]
    fn defaults_are_valid() {
        assert_eq!(Settings::default().sanitized(), Settings::default());
    }

    #[test]
    fn volume_gain_is_perceptual() {
        assert_eq!(AudioSettings::gain(0.0), 0.0);
        assert_eq!(AudioSettings::gain(1.0), 1.0);
        assert_eq!(AudioSettings::gain(0.5), 0.25);
    }
}
