//! Where the game finds its assets.

use bevy::asset::io::file::FileAssetReader;
use std::path::{Path, PathBuf};

/// The name of the assets folder.
const FOLDER: &str = "assets";

/// The game can't start without its assets: nearly nothing would be visible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "The assets are missing: there is no {} (set BEVY_ASSET_ROOT to the folder containing \"{FOLDER}\")",
    .0.display()
)]
pub struct MissingAssets(PathBuf);

/// The assets folder, whichever directory the game is started from, and however it is.
///
/// It's the one Bevy expects, next to the executable, in a distributed build. Executables started
/// from the build directory don't have one: they use the one of the source code they were built from.
pub fn directory() -> Result<PathBuf, MissingAssets> {
    choose(
        &FileAssetReader::get_base_path(),
        Path::new(env!("CARGO_MANIFEST_DIR")),
    )
}

fn choose(expected: &Path, source_code: &Path) -> Result<PathBuf, MissingAssets> {
    [expected, source_code]
        .into_iter()
        .map(|parent| parent.join(FOLDER))
        .find(|folder| folder.is_dir())
        .ok_or_else(|| MissingAssets(expected.join(FOLDER)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_next_to_the_executable_comes_first() {
        let root = std::env::temp_dir().join(format!("sukid-test-{}-assets", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (distributed, source_code) = (root.join("distributed"), root.join("source"));
        let missing = choose(&distributed, &source_code);
        assert_eq!(missing, Err(MissingAssets(distributed.join(FOLDER))));

        std::fs::create_dir_all(source_code.join(FOLDER)).unwrap();
        let found = choose(&distributed, &source_code);
        assert_eq!(found, Ok(source_code.join(FOLDER)));

        std::fs::create_dir_all(distributed.join(FOLDER)).unwrap();
        let found = choose(&distributed, &source_code);
        assert_eq!(found, Ok(distributed.join(FOLDER)));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_source_code_has_assets() {
        let folder = directory().unwrap();
        assert!(folder.is_absolute());
        assert!(folder.join("shaders").is_dir());
    }
}
