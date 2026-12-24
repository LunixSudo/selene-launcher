use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// Launcher settings that the backend acts on. Look-and-feel settings stay in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Update mods from Modrinth right before the game starts.
    pub auto_update_mods: bool,
    /// Move the Java the launcher installed to Mojang's newer builds.
    pub auto_update_java: bool,
    /// Ask Windows to run the game on the faster of two graphics cards.
    pub high_performance_gpu: bool,
    /// Files downloaded at once; `None` lets each task pick.
    pub max_downloads: Option<usize>,
    /// Download speed cap in KiB/s.
    pub speed_limit_kib: Option<u64>,
    /// The game's language code, like `ru_ru`, for an instance's first start; `None`
    /// follows the system.
    pub game_language: Option<String>,
    /// How the game's window opens.
    pub game_window: GameWindow,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_update_mods: false,
            auto_update_java: true,
            high_performance_gpu: true,
            max_downloads: None,
            speed_limit_kib: None,
            game_language: None,
            game_window: GameWindow::default(),
        }
    }
}

impl Config {
    /// Drops values the launcher would not have saved itself, for settings read from a file.
    pub fn cleaned(mut self) -> Self {
        self.game_language = self.game_language.filter(|code| {
            (2..=16).contains(&code.len())
                && code
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        });
        self.max_downloads = self.max_downloads.filter(|&count| count > 0);
        self.speed_limit_kib = self
            .speed_limit_kib
            .filter(|&kib| (1..=u64::MAX / 1024).contains(&kib));
        if let GameWindow::Custom { width, height } = self.game_window
            && (width.min(height) < 200 || i32::try_from(width.max(height)).is_err())
        {
            self.game_window = GameWindow::Standard;
        }
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode")]
pub enum GameWindow {
    /// Opens in a window while loading, then fills the screen.
    #[default]
    Fullscreen,
    /// The game's own window size.
    Standard,
    Custom {
        width: u32,
        height: u32,
    },
}

pub struct ConfigFile {
    path: PathBuf,
    config: Mutex<Config>,
}

impl ConfigFile {
    pub fn load(path: PathBuf) -> Self {
        let config = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Config>(&bytes).ok())
            .unwrap_or_default()
            .cleaned();
        apply(&config);
        Self {
            path,
            config: Mutex::new(config),
        }
    }

    pub fn get(&self) -> Config {
        self.lock().clone()
    }

    /// The lock stays held while the file is written, so two quick changes land in order.
    pub fn set(&self, config: Config) -> selene_core::Result<()> {
        let config = config.cleaned();
        let mut current = self.lock();
        selene_core::fs::write_atomic_blocking(&self.path, &serde_json::to_vec_pretty(&config)?)?;
        apply(&config);
        *current = config;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Config> {
        self.config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn apply(config: &Config) {
    selene_core::java::set_auto_update(config.auto_update_java);
    selene_core::download::set_limits(
        config.max_downloads,
        config.speed_limit_kib.map(|kib| kib * 1024),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_invalid_values_on_load_and_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let invalid = Config {
            speed_limit_kib: Some(u64::MAX),
            max_downloads: Some(0),
            game_language: Some("invalid language".into()),
            game_window: GameWindow::Custom {
                width: 0,
                height: 900,
            },
            ..Config::default()
        };
        std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        let config = ConfigFile::load(path.clone());
        let expected = Config {
            game_window: GameWindow::Standard,
            ..Config::default()
        };
        assert_eq!(config.get(), expected);
        config.set(invalid).unwrap();
        assert_eq!(config.get(), expected);
        assert_eq!(
            serde_json::from_slice::<Config>(&std::fs::read(path).unwrap()).unwrap(),
            expected
        );
    }
}
