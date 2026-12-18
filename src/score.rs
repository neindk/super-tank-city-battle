//! High-score persistence.

use std::fs;
use std::path::{Path, PathBuf};

/// Default save location on macOS: `~/Library/Application Support/SuperTankCityBattle/highscore.txt`.
pub fn default_highscore_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Library")
        .join("Application Support")
        .join("SuperTankCityBattle")
        .join("highscore.txt")
}

pub fn load_highscore(path: &Path) -> u32 {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn save_highscore(path: &Path, score: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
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
}
