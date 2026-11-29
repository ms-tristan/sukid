//! Where the maps are: the files the editor lists in its Open and Save dialogs.

use std::path::{Path, PathBuf};
use sukid_shared::pack;

/// The folder the game's maps are kept in (`crates/shared/maps`), when the editor runs from the
/// source tree; the current folder otherwise.
pub fn maps_directory() -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps");
    if source.is_dir() {
        source.canonicalize().unwrap_or(source)
    } else {
        PathBuf::from(".")
    }
}

/// The map files of a folder (`.sukmap` packs, and the `.ron` maps they replace), by name.
pub fn maps_in(directory: &Path) -> Vec<PathBuf> {
    files_in(directory, &[pack::EXTENSION, "ron"])
}

/// The models (`.glb`) and textures (`.png`) of a folder, by name.
pub fn assets_in(directory: &Path) -> Vec<PathBuf> {
    files_in(directory, &["glb", "png"])
}

/// The folders inside a folder, by name.
pub fn folders_in(directory: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        })
        .collect();
    folders.sort();
    folders
}

/// Where to start looking for files to import: the home folder, if there is one.
pub fn home_directory() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

fn files_in(directory: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extensions
                        .iter()
                        .any(|wanted| wanted.eq_ignore_ascii_case(extension))
                })
        })
        .collect();
    files.sort();
    files
}

/// The path of the map called `name` in `directory`: a name without an extension gets `.sukmap`.
pub fn path_for(directory: &Path, name: &str) -> PathBuf {
    let name = name.trim();
    let path = Path::new(name);
    if path.is_absolute() {
        return with_extension(path);
    }
    with_extension(&directory.join(name))
}

fn with_extension(path: &Path) -> PathBuf {
    if path.extension().is_some() {
        path.to_owned()
    } else {
        path.with_extension(pack::EXTENSION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_get_an_extension_and_a_folder() {
        let folder = Path::new("/maps");
        assert_eq!(path_for(folder, "arena"), Path::new("/maps/arena.sukmap"));
        assert_eq!(
            path_for(folder, " arena.ron "),
            Path::new("/maps/arena.ron")
        );
        assert_eq!(
            path_for(folder, "/elsewhere/city"),
            Path::new("/elsewhere/city.sukmap")
        );
    }

    #[test]
    fn the_games_maps_are_listed() {
        let maps = maps_in(&maps_directory());
        assert!(
            maps.iter().any(|path| path
                .file_name()
                .is_some_and(|name| name == "town_square.ron")),
            "{maps:?}"
        );
    }
}
