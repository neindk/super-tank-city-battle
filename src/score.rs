//! High-score persistence, stored in the platform's per-user data directory.

use std::fs;
use std::path::{Path, PathBuf};

/// Per-user data directory for the game, or `None` when the environment does
/// not expose one (the high score is then simply not persisted).
///
/// * macOS:   `~/Library/Application Support/SuperTankCityBattle`
/// * Windows: `%APPDATA%\SuperTankCityBattle`
/// * other:   `$XDG_DATA_HOME/super-tank-city-battle` or `~/.local/share/...`
#[cfg(target_os = "macos")]
fn platform_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(
        home.join("Library")
            .join("Application Support")
            .join("SuperTankCityBattle"),
    )
}

#[cfg(target_os = "windows")]
fn platform_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|home| PathBuf::from(home).join("AppData").join("Roaming"))
        })
        .map(|base| base.join("SuperTankCityBattle"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));
    Some(data.join("super-tank-city-battle"))
}

/// Default save location of the high score file.
pub fn default_highscore_path() -> PathBuf {
    platform_data_dir()
        .map(|dir| dir.join("highscore.txt"))
        .unwrap_or_else(|| PathBuf::from("highscore.txt"))
}

pub fn load_highscore(path: &Path) -> u32 {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn save_highscore(path: &Path, score: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, format!("{score}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_zero() {
        let p = std::env::temp_dir().join("super_tank_no_such_dir_xyz/highscore.txt");
        assert_eq!(load_highscore(&p), 0);
    }

    #[test]
    fn round_trip() {
        let dir =
            std::env::temp_dir().join(format!("super_tank_score_test_{}", std::process::id()));
        let p = dir.join("nested").join("highscore.txt");
        save_highscore(&p, 12_345).unwrap();
        assert_eq!(load_highscore(&p), 12_345);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_path_is_a_file_named_highscore_txt() {
        let p = default_highscore_path();
        assert_eq!(
            p.file_name().and_then(|n| n.to_str()),
            Some("highscore.txt")
        );
        #[cfg(target_os = "macos")]
        assert!(p.ends_with("Library/Application Support/SuperTankCityBattle/highscore.txt"));
    }
}
