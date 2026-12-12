use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Settings {
    last_output_dir: PathBuf,
}

fn settings_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    Some(base.join("MaterialAtlasStudio").join("settings.json"))
}

fn load_at(path: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(path).ok()?;
    let settings = serde_json::from_slice::<Settings>(&bytes).ok()?;
    settings
        .last_output_dir
        .is_dir()
        .then_some(settings.last_output_dir)
}

fn save_at(path: &Path, output_dir: &Path) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Settings path has no parent directory.")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(&Settings {
        last_output_dir: output_dir.to_path_buf(),
    })
    .map_err(|error| error.to_string())?;
    crate::persist::write_atomic(path, &bytes)
}

pub fn load_last_output_dir() -> Option<PathBuf> {
    load_at(&settings_path()?)
}

pub fn save_last_output_dir(output_dir: &Path) -> Result<(), String> {
    let path = settings_path().ok_or("No user config directory is available.")?;
    save_at(&path, output_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn last_output_dir_round_trips_and_invalid_path_falls_back() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "atlas-settings-{}-{nonce}.json",
            std::process::id()
        ));
        let output = std::env::temp_dir();
        save_at(&path, &output).unwrap();
        assert_eq!(load_at(&path), Some(output));
        std::fs::write(&path, b"not json").unwrap();
        assert_eq!(load_at(&path), None);
        std::fs::remove_file(path).unwrap();
    }
}
