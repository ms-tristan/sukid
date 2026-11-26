//! Reading and writing the settings file.

use super::Settings;
use bevy::prelude::*;
use ron::ser::PrettyConfig;
use std::io;
use std::path::{Path, PathBuf};

/// Where the settings are saved: `sukid/settings.ron` in the OS config directory
/// (`~/.config` on Linux, `%APPDATA%` on Windows, `~/Library/Application Support` on macOS).
///
/// If the OS has no such directory, settings only last for the session.
#[derive(Resource, Clone, Debug)]
pub(crate) struct SettingsFile(Option<PathBuf>);

#[derive(Debug, thiserror::Error)]
pub(crate) enum StorageError {
    #[error("Cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("Invalid settings in {path}: {source}")]
    Parse {
        path: PathBuf,
        // Boxed: the error is large, and would make every `Result` carrying it large too.
        source: Box<ron::error::SpannedError>,
    },
    #[error("Cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("Cannot serialize the settings: {0}")]
    Serialize(#[from] ron::Error),
}

impl SettingsFile {
    pub fn in_config_dir() -> Self {
        Self(dirs::config_dir().map(|dir| dir.join("sukid").join("settings.ron")))
    }

    /// Loads the settings, or the defaults if the file doesn't exist yet.
    pub fn load(&self) -> Result<Settings, StorageError> {
        let Some(path) = &self.0 else {
            return Ok(Settings::default());
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
            Err(source) => {
                return Err(StorageError::Read {
                    path: path.clone(),
                    source,
                });
            }
        };
        parse(&text)
            .map(Settings::sanitized)
            .map_err(|source| StorageError::Parse {
                path: path.clone(),
                source: Box::new(source),
            })
    }

    pub fn save(&self, settings: &Settings) -> Result<(), StorageError> {
        let Some(path) = &self.0 else {
            return Ok(());
        };
        let text = ron::ser::to_string_pretty(settings, PrettyConfig::default())?;
        write_atomically(path, &text).map_err(|source| StorageError::Write {
            path: path.clone(),
            source,
        })
    }
}

fn parse(text: &str) -> Result<Settings, ron::error::SpannedError> {
    ron::from_str(text)
}

/// Writes through a temporary file, so that a crash mid-write never leaves a truncated file.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("ron.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Action, ButtonMode, InputButton, Slot};

    fn temporary_file(name: &str) -> SettingsFile {
        let dir = std::env::temp_dir().join(format!("sukid-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        SettingsFile(Some(dir.join("settings.ron")))
    }

    #[test]
    fn saved_settings_load_back() {
        let file = temporary_file("round-trip");
        assert_eq!(file.load().unwrap(), Settings::default(), "missing file");
        let mut settings = Settings::default();
        settings.gameplay.crouch_mode = ButtonMode::Toggle;
        settings.audio.master_volume = 0.35;
        for (action, button) in [
            (Action::Jump, InputButton::Key(KeyCode::KeyF)),
            (Action::Use, InputButton::Mouse(MouseButton::Right)),
        ] {
            settings
                .bindings
                .bind(action, Slot::Secondary, Some(button));
        }
        file.save(&settings).unwrap();
        assert_eq!(file.load().unwrap(), settings);
        let _ = std::fs::remove_dir_all(file.0.unwrap().parent().unwrap());
    }

    #[test]
    fn partial_files_use_defaults_for_the_rest() {
        let settings = parse("(audio: (master_volume: 0.5), video: (vsync: false))").unwrap();
        assert_eq!(settings.audio.master_volume, 0.5);
        assert!(!settings.video.vsync);
        assert_eq!(settings.gameplay, Default::default());
        assert_eq!(settings.bindings, Default::default());
    }

    #[test]
    fn invalid_files_are_reported() {
        let file = temporary_file("invalid");
        let path = file.0.clone().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "(audio: (master_volume: \"loud\"))").unwrap();
        assert!(matches!(file.load(), Err(StorageError::Parse { .. })));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn sessions_without_a_config_dir_still_work() {
        let file = SettingsFile(None);
        assert!(file.save(&Settings::default()).is_ok());
        assert_eq!(file.load().unwrap(), Settings::default());
    }
}
