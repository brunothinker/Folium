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

fn default_language() -> String {
    "en".to_string()
}

fn default_shortcut_rename() -> String {
    "F2".to_string()
}

fn default_shortcut_delete() -> String {
    "Delete".to_string()
}

fn default_shortcut_new_note() -> String {
    "Ctrl+N".to_string()
}

fn default_shortcut_new_folder() -> String {
    "Ctrl+Shift+N".to_string()
}

/// Customizable keyboard shortcuts stored in `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutsConfig {
    #[serde(default = "default_shortcut_rename")]
    pub rename: String,

    #[serde(default = "default_shortcut_delete")]
    pub delete: String,

    #[serde(default = "default_shortcut_new_note")]
    pub new_note: String,

    #[serde(default = "default_shortcut_new_folder")]
    pub new_folder: String,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            rename: default_shortcut_rename(),
            delete: default_shortcut_delete(),
            new_note: default_shortcut_new_note(),
            new_folder: default_shortcut_new_folder(),
        }
    }
}

/// Persistent application configuration stored under the XDG config directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Active vault directory. `None` triggers first-run vault selection.
    #[serde(default)]
    pub vault_path: Option<PathBuf>,

    #[serde(default)]
    pub theme: ThemeMode,

    /// UI locale code (`"en"` or `"pt-BR"`).
    #[serde(default = "default_language")]
    pub language: String,

    /// User-configurable keyboard shortcuts.
    #[serde(default)]
    pub shortcuts: ShortcutsConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            vault_path: None,
            theme: ThemeMode::default(),
            language: default_language(),
            shortcuts: ShortcutsConfig::default(),
        }
    }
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
    pub fn set_vault(
        &mut self,
        path: impl Into<PathBuf>,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.vault_path = Some(path.into());
        self.save_to(config_path)
    }

    /// Updates the UI language code and persists the config.
    pub fn set_language(
        &mut self,
        language: impl Into<String>,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.language = language.into();
        self.save_to(config_path)
    }

    /// Updates keyboard shortcuts and persists the config.
    pub fn set_shortcuts(
        &mut self,
        shortcuts: ShortcutsConfig,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.shortcuts = shortcuts;
        self.save_to(config_path)
    }
}
