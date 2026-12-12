//! Load and save the settings as JSON under `%APPDATA%\universal-autoclicker`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::model::Settings;

pub fn config_path() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("universal-autoclicker")
        .join("config.json")
}

/// Returns the settings and, if the file was unreadable, where it was backed up.
pub fn load(path: &Path) -> (Settings, Option<PathBuf>) {
    let Ok(bytes) = fs::read(path) else {
        return (Settings::default(), None);
    };
    match serde_json::from_slice::<Settings>(&bytes) {
        Ok(mut settings) => {
            settings.normalize();
            (settings, None)
        }
        Err(_) => {
            let backup = path.with_extension("json.broken");
            let _ = fs::copy(path, &backup);
            (Settings::default(), Some(backup))
        }
    }
}

/// Writes to a temporary file first so a crash never leaves a half-written config.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_and_backup_of_broken_file() {
        let dir = std::env::temp_dir().join(format!("uac-test-{}", std::process::id()));
        let path = dir.join("config.json");

        let settings = Settings {
            record_mouse_path: true,
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        save(&path, &settings).unwrap(); // overwrite must work on Windows
        assert_eq!(load(&path), (settings, None));

        fs::write(&path, b"{ not json").unwrap();
        let (fallback, backup) = load(&path);
        assert_eq!(fallback, Settings::default());
        assert_eq!(fs::read(backup.unwrap()).unwrap(), b"{ not json");

        fs::remove_dir_all(&dir).unwrap();
    }
}
