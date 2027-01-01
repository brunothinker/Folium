pub const MIN_SIDEBAR_WIDTH: i32 = 300;
pub const MAX_SIDEBAR_WIDTH: i32 = 480;
pub const DEFAULT_SIDEBAR_WIDTH: i32 = 360;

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

/// Display mode for open note tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabsMode {
    #[default]
    Classic,
    Cards,
}

/// Visual density and icon scale for the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSize {
    Compact,
    #[default]
    #[serde(alias = "normal")]
    Medium,
    Large,
}

/// Ordering criteria for notes in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    #[default]
    UpdatedDesc,
    AccessedDesc,
    CreatedDesc,
    NameAsc,
    NameDesc,
}

fn default_language() -> String {
    "en".to_string()
}

fn default_auto_save_delay_ms() -> u64 {
    1000
}

fn default_shortcut_rename() -> String {
    "F2".to_string()
}

fn default_shortcut_save_note() -> String {
    "Ctrl+S".to_string()
}

fn default_shortcut_pin() -> String {
    "Alt+P".to_string()
}

fn default_shortcut_toggle_sidebar() -> String {
    "Alt+B".to_string()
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

fn default_shortcut_zoom_in() -> String {
    "Ctrl+=".to_string()
}

fn default_shortcut_zoom_out() -> String {
    "Ctrl+-".to_string()
}

fn default_shortcut_zoom_reset() -> String {
    "Ctrl+0".to_string()
}

fn default_shortcut_find_in_note() -> String {
    "Ctrl+F".to_string()
}

fn default_shortcut_bold() -> String {
    "Ctrl+B".to_string()
}

fn default_shortcut_italic() -> String {
    "Ctrl+I".to_string()
}

fn default_shortcut_underline() -> String {
    "Ctrl+U".to_string()
}

fn default_shortcut_strikethrough() -> String {
    "Ctrl+T".to_string()
}

fn default_shortcut_undo() -> String {
    "Ctrl+Z".to_string()
}

fn default_shortcut_redo() -> String {
    "Ctrl+Y".to_string()
}

fn default_shortcut_editor_delete() -> String {
    "Backspace".to_string()
}

/// Customizable keyboard shortcuts stored in `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutsConfig {
    #[serde(default = "default_shortcut_rename")]
    pub rename: String,

    #[serde(default = "default_shortcut_save_note")]
    pub save_note: String,

    #[serde(default = "default_shortcut_delete")]
    pub delete: String,

    #[serde(default = "default_shortcut_pin")]
    pub pin: String,

    #[serde(default = "default_shortcut_toggle_sidebar")]
    pub toggle_sidebar: String,

    #[serde(default = "default_shortcut_new_note")]
    pub new_note: String,

    #[serde(default = "default_shortcut_new_folder")]
    pub new_folder: String,

    #[serde(default = "default_shortcut_zoom_in")]
    pub zoom_in: String,

    #[serde(default = "default_shortcut_zoom_out")]
    pub zoom_out: String,

    #[serde(default = "default_shortcut_zoom_reset")]
    pub zoom_reset: String,

    #[serde(default = "default_shortcut_find_in_note")]
    pub find_in_note: String,

    #[serde(default = "default_shortcut_bold")]
    pub bold: String,

    #[serde(default = "default_shortcut_italic")]
    pub italic: String,

    #[serde(default = "default_shortcut_underline")]
    pub underline: String,

    #[serde(default = "default_shortcut_strikethrough")]
    pub strikethrough: String,

    #[serde(default = "default_shortcut_undo")]
    pub undo: String,

    #[serde(default = "default_shortcut_redo")]
    pub redo: String,

    #[serde(default = "default_shortcut_editor_delete")]
    pub editor_delete: String,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            save_note: default_shortcut_save_note(),
            rename: default_shortcut_rename(),
            delete: default_shortcut_delete(),
            pin: default_shortcut_pin(),
            toggle_sidebar: default_shortcut_toggle_sidebar(),
            new_note: default_shortcut_new_note(),
            new_folder: default_shortcut_new_folder(),
            zoom_in: default_shortcut_zoom_in(),
            zoom_out: default_shortcut_zoom_out(),
            zoom_reset: default_shortcut_zoom_reset(),
            find_in_note: default_shortcut_find_in_note(),
            bold: default_shortcut_bold(),
            italic: default_shortcut_italic(),
            underline: default_shortcut_underline(),
            strikethrough: default_shortcut_strikethrough(),
            undo: default_shortcut_undo(),
            redo: default_shortcut_redo(),
            editor_delete: default_shortcut_editor_delete(),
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

    /// Delay in milliseconds before auto-saving while typing (default: 1000ms = 1s).
    #[serde(default = "default_auto_save_delay_ms")]
    pub auto_save_delay_ms: u64,

    /// Preferred sort order for notes in the sidebar.
    #[serde(default)]
    pub sort_order: SortOrder,

    /// Visual density and icon scale for the sidebar.
    #[serde(default)]
    pub sidebar_size: SidebarSize,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default)]
    pub tabs_mode: TabsMode,
    #[serde(default = "default_editor_zoom_pct")]
    pub editor_zoom_pct: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            vault_path: None,
            theme: ThemeMode::default(),
            language: default_language(),
            shortcuts: ShortcutsConfig::default(),
            auto_save_delay_ms: default_auto_save_delay_ms(),
            sort_order: SortOrder::default(),
            sidebar_size: SidebarSize::default(),
            sidebar_width: default_sidebar_width(),
            tabs_mode: TabsMode::default(),
            editor_zoom_pct: default_editor_zoom_pct(),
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

    /// Updates auto-save debounce delay (in milliseconds) and persists the config.
    pub fn set_auto_save_delay_ms(
        &mut self,
        delay_ms: u64,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.auto_save_delay_ms = delay_ms.clamp(200, 30_000);
        self.save_to(config_path)
    }

    /// Updates preferred UI color scheme and persists the config.
    pub fn set_theme(&mut self, theme: ThemeMode, config_path: &Path) -> Result<(), FoliumError> {
        self.theme = theme;
        self.save_to(config_path)
    }

    /// Updates note sort order and persists the config.
    pub fn set_sort_order(
        &mut self,
        sort_order: SortOrder,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.sort_order = sort_order;
        self.save_to(config_path)
    }

    /// Updates the open-tabs display mode and persists the config.
    pub fn set_tabs_mode(&mut self, mode: TabsMode, path: &Path) -> Result<(), FoliumError> {
        self.tabs_mode = mode;
        self.save_to(path)
    }

    /// Updates sidebar icon/button density and persists the config.
    pub fn set_sidebar_size(
        &mut self,
        sidebar_size: SidebarSize,
        config_path: &Path,
    ) -> Result<(), FoliumError> {
        self.sidebar_size = sidebar_size;
        self.save_to(config_path)
    }

    pub fn set_sidebar_width(
        &mut self,
        sidebar_width: i32,
        path: &Path,
    ) -> Result<(), FoliumError> {
        self.sidebar_width = sidebar_width.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
        self.save_to(path)
    }

    pub fn set_editor_zoom_pct(&mut self, zoom_pct: u32, path: &Path) -> Result<(), FoliumError> {
        self.editor_zoom_pct = zoom_pct.clamp(50, 250);
        self.save_to(path)
    }
}

fn default_sidebar_width() -> i32 {
    DEFAULT_SIDEBAR_WIDTH
}

fn default_editor_zoom_pct() -> u32 {
    100
}
