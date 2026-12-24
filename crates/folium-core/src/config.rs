use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::FoliumError;
use crate::storage::{read_json, write_json_atomic};

/// Preferred UI color scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Persistent application configuration stored under the XDG config directory.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppConfig {
    /// Active vault directory. `None` triggers first-run vault selection.
    #[serde(default)]
    pub vault_path: Option<PathBuf>,

    #[serde(default)]
    pub theme: ThemeMode,
}

impl AppConfig {
    /// Returns `~/.config/folium/config.json` (or OS equivalent).
    pub fn default_config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("folium").join("config.json"))
    }

    /// Returns the suggested default vault folder (e.g., `~/Documents/Folium`).
    pub fn default_vault_path() -> Option<PathBuf> {
        dirs::document_dir()
            .or_else(dirs::home_dir)
            .map(|dir| dir.join("Folium"))
    }

    /// Loads config from `path`, returning defaults if the file does not exist yet.
    pub fn load_from(path: &Path) -> Result<Self, FoliumError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        read_json(path)
    }

    /// Saves config atomically to `path`.
    pub fn save_to(&self, path: &Path) -> Result<(), FoliumError> {
        write_json_atomic(path, self)
    }

    /// Updates the active vault directory and persists the config.
    pub fn set_vault(&mut self, path: impl Into<PathBuf>, config_path: &Path) -> Result<(), FoliumError> {
        self.vault_path = Some(path.into());
        self.save_to(config_path)
    }
}
