use std::fs;
use std::path::PathBuf;

use folium_core::config::{DEFAULT_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH};
use folium_core::{AppConfig, FoliumError, ShortcutsConfig, SidebarSize, SortOrder, ThemeMode};
use uuid::Uuid;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("folium-cfg-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn config(&self) -> PathBuf {
        self.0.join("config.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn missing_file_gives_defaults_without_creating_it() {
    let dir = TempDir::new();
    let cfg = AppConfig::load_from(&dir.config()).unwrap();
    assert_eq!(cfg, AppConfig::default());
    assert_eq!(cfg.language, "en");
    assert_eq!(cfg.auto_save_delay_ms, 1000);
    assert_eq!(cfg.sidebar_width, DEFAULT_SIDEBAR_WIDTH);
    assert!(!dir.config().exists());
}

#[test]
fn partial_config_from_older_version_is_completed() {
    let dir = TempDir::new();
    fs::write(
        dir.config(),
        r#"{"language":"pt-BR","shortcuts":{"bold":"Ctrl+M"}}"#,
    )
    .unwrap();
    let cfg = AppConfig::load_from(&dir.config()).unwrap();
    assert_eq!(cfg.language, "pt-BR");
    assert_eq!(cfg.shortcuts.bold, "Ctrl+M");
    assert_eq!(cfg.shortcuts.italic, ShortcutsConfig::default().italic);
    assert_eq!(cfg.sidebar_size, SidebarSize::Medium);
}

#[test]
fn legacy_sidebar_size_normal_is_read_as_medium() {
    let dir = TempDir::new();
    fs::write(dir.config(), r#"{"sidebar_size":"normal"}"#).unwrap();
    let cfg = AppConfig::load_from(&dir.config()).unwrap();
    assert_eq!(cfg.sidebar_size, SidebarSize::Medium);
}

#[test]
fn corrupt_config_returns_json_error() {
    let dir = TempDir::new();
    fs::write(dir.config(), "{ not json").unwrap();
    assert!(matches!(
        AppConfig::load_from(&dir.config()),
        Err(FoliumError::Json(_))
    ));
}

#[test]
fn every_setter_persists() {
    let dir = TempDir::new();
    let path = dir.config();
    let mut cfg = AppConfig::default();
    cfg.set_theme(ThemeMode::Dark, &path).unwrap();
    cfg.set_sort_order(SortOrder::CreatedDesc, &path).unwrap();
    cfg.set_sidebar_size(SidebarSize::Large, &path).unwrap();
    cfg.set_sidebar_width(400, &path).unwrap();
    assert_eq!(AppConfig::load_from(&path).unwrap(), cfg);
}

#[test]
fn sidebar_width_is_clamped() {
    let dir = TempDir::new();
    let mut cfg = AppConfig::default();
    cfg.set_sidebar_width(1, &dir.config()).unwrap();
    assert_eq!(cfg.sidebar_width, MIN_SIDEBAR_WIDTH);
    cfg.set_sidebar_width(9999, &dir.config()).unwrap();
    assert_eq!(cfg.sidebar_width, MAX_SIDEBAR_WIDTH);
}

#[test]
fn atomic_save_creates_parents_and_leaves_no_tmp_file() {
    let dir = TempDir::new();
    let path = dir.0.join("a/b/config.json");
    AppConfig::default().save_to(&path).unwrap();
    assert!(path.exists());
    assert!(!path.with_extension("tmp").exists());
}
