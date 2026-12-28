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

#[test]
fn default_shortcuts_have_no_duplicates_per_scope() {
    use std::collections::HashSet;
    let s = folium_core::ShortcutsConfig::default();

    let vault = [
        s.rename.to_lowercase(),
        s.delete.to_lowercase(),
        s.save_note.to_lowercase(),
        s.new_note.to_lowercase(),
        s.new_folder.to_lowercase(),
    ];
    let mut seen_vault = HashSet::new();
    for key in &vault {
        assert!(
            seen_vault.insert(key),
            "duplicate default vault shortcut: {key}"
        );
    }

    let editor = [
        s.editor_delete.to_lowercase(),
        s.zoom_in.to_lowercase(),
        s.zoom_out.to_lowercase(),
        s.zoom_reset.to_lowercase(),
        s.find_in_note.to_lowercase(),
        s.bold.to_lowercase(),
        s.italic.to_lowercase(),
        s.underline.to_lowercase(),
        s.strikethrough.to_lowercase(),
        s.undo.to_lowercase(),
        s.redo.to_lowercase(),
    ];
    let mut seen_editor = HashSet::new();
    for key in &editor {
        assert!(
            seen_editor.insert(key),
            "duplicate default editor shortcut: {key}"
        );
    }
}

#[test]
fn legacy_config_without_editor_delete_defaults_to_backspace() {
    let raw = r#"{
        "shortcuts": {
            "rename": "F2",
            "delete": "Delete",
            "save_note": "Ctrl+S",
            "new_note": "Ctrl+N",
            "new_folder": "Ctrl+Shift+N",
            "zoom_in": "Ctrl+Plus",
            "zoom_out": "Ctrl+Minus",
            "zoom_reset": "Ctrl+0",
            "find_in_note": "Ctrl+F",
            "bold": "Ctrl+B",
            "italic": "Ctrl+I",
            "underline": "Ctrl+U",
            "strikethrough": "Ctrl+Shift+X",
            "undo": "Ctrl+Z",
            "redo": "Ctrl+Y"
        }
    }"#;
    let parsed: folium_core::AppConfig =
        serde_json::from_str(raw).expect("legacy config without editor_delete must parse");
    assert_eq!(parsed.shortcuts.editor_delete, "Backspace");
}
