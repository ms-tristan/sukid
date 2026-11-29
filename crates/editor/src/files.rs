//! Where the maps are: the files the editor lists in its Open and Save dialogs.

use std::path::{Path, PathBuf};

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

/// The map files (`.ron`) of a folder, by name.
pub fn maps_in(directory: &Path) -> Vec<PathBuf> {
    let mut maps: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ron"))
        .collect();
    maps.sort();
    maps
}

/// The path of the map called `name` in `directory`: a name without an extension gets `.ron`.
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
        path.with_extension("ron")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_get_an_extension_and_a_folder() {
        let folder = Path::new("/maps");
        assert_eq!(path_for(folder, "arena"), Path::new("/maps/arena.ron"));
        assert_eq!(
            path_for(folder, " arena.ron "),
            Path::new("/maps/arena.ron")
        );
        assert_eq!(
            path_for(folder, "/elsewhere/city"),
            Path::new("/elsewhere/city.ron")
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
