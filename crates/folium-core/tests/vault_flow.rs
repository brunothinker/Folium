use std::fs;
use std::path::PathBuf;

use folium_core::{Block, Note, Span, TextAlign, Vault};
use uuid::Uuid;

fn temp_vault_dir() -> PathBuf {
    std::env::temp_dir().join(format!("folium-test-{}", Uuid::new_v4()))
}

#[test]
fn full_vault_lifecycle() {
    let root = temp_vault_dir();
    let vault = Vault::open(&root).expect("failed to open vault");

    // Create and save note
    let mut note = Note::new("First Note", 1_700_000_000);
    note.blocks.push(Block::Paragraph {
        align: TextAlign::Left,
        spans: vec![Span {
            text: "Hello Folium".to_string(),
            bold: true,
            ..Default::default()
        }],
    });
    vault.save_note(&note).expect("failed to save note");

    let loaded = vault.load_note(&note.id).expect("failed to load note");
    assert_eq!(loaded.title, "First Note");
    assert_eq!(vault.list_notes().unwrap().len(), 1);

    // Create folder, rename it, and move note into it
    let folder = vault
        .create_folder("Work", None, 1_700_000_010)
        .expect("failed to create folder");
    let renamed = vault
        .rename_folder(&folder.id, "Projects")
        .expect("failed to rename folder");
    assert_eq!(renamed.name, "Projects");

    let moved = vault
        .move_note_to_folder(&note.id, Some(folder.id.clone()), 1_700_000_020)
        .expect("failed to move note");
    assert_eq!(moved.folder_id.as_deref(), Some(folder.id.as_str()));

    // Trash note
    let trashed = vault
        .trash_note(&note.id, 1_700_000_030)
        .expect("failed to trash note");
    assert_eq!(trashed.deleted_at, Some(1_700_000_030));
    assert!(vault.list_notes().unwrap().is_empty());
    assert_eq!(vault.list_trashed_notes().unwrap().len(), 1);

    // Restore note
    let restored = vault
        .restore_note(&note.id, 1_700_000_040)
        .expect("failed to restore note");
    assert_eq!(restored.deleted_at, None);
    assert_eq!(vault.list_notes().unwrap().len(), 1);
    assert!(vault.list_trashed_notes().unwrap().is_empty());

    // Trash and delete permanently
    vault
        .trash_note(&note.id, 1_700_000_050)
        .expect("failed to trash note again");
    vault
        .delete_trashed_note(&note.id)
        .expect("failed to permanently delete note");
    assert!(vault.list_trashed_notes().unwrap().is_empty());

    // Cleanup temporary directory
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn folder_trash_and_restore_preserves_hierarchy() {
    let root = temp_vault_dir();
    let vault = Vault::open(&root).expect("failed to open vault");

    let parent = vault
        .create_folder("Parent", None, 1_700_000_000)
        .expect("failed to create parent folder");
    let child = vault
        .create_folder("Child", Some(parent.id.clone()), 1_700_000_010)
        .expect("failed to create child folder");

    let mut note = Note::new("Nested Note", 1_700_000_020);
    note.folder_id = Some(child.id.clone());
    vault.save_note(&note).expect("failed to save nested note");

    // Deleting parent folder moves child folder and nested note to .trash/
    vault
        .delete_folder(&parent.id, 1_700_000_030)
        .expect("failed to delete parent folder");
    assert!(vault.load_folders().unwrap().is_empty());
    assert!(vault.list_notes().unwrap().is_empty());
    assert_eq!(vault.list_trashed_folders().unwrap().len(), 2);
    assert_eq!(vault.list_trashed_notes().unwrap().len(), 1);

    // Restoring parent folder restores child folder and preserves folder_id on the note
    vault
        .restore_folder(&parent.id, 1_700_000_040)
        .expect("failed to restore parent folder");
    assert_eq!(vault.load_folders().unwrap().len(), 2);
    assert!(vault.list_trashed_folders().unwrap().is_empty());
    assert!(vault.list_trashed_notes().unwrap().is_empty());

    let restored_note = vault
        .load_note(&note.id)
        .expect("failed to load restored note");
    assert_eq!(restored_note.folder_id.as_deref(), Some(child.id.as_str()));
    assert_eq!(restored_note.deleted_at, None);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn config_persistence_roundtrip() {
    use folium_core::{AppConfig, ShortcutsConfig};

    let dir = temp_vault_dir();
    let cfg_path = dir.join("config.json");
    let vault_path = dir.join("vault");

    let mut cfg = AppConfig::load_from(&cfg_path).expect("failed to load default config");
    assert_eq!(cfg.shortcuts.save_note, "Ctrl+S");

    cfg.set_vault(vault_path.clone(), &cfg_path)
        .expect("failed to set vault");
    cfg.set_language("pt-BR", &cfg_path)
        .expect("failed to set language");
    cfg.set_shortcuts(
        ShortcutsConfig {
            save_note: "Ctrl+Alt+S".to_string(),
            ..ShortcutsConfig::default()
        },
        &cfg_path,
    )
    .expect("failed to set shortcuts");

    let reloaded = AppConfig::load_from(&cfg_path).expect("failed to reload config");
    assert_eq!(reloaded.vault_path, Some(vault_path));
    assert_eq!(reloaded.language, "pt-BR");
    assert_eq!(reloaded.shortcuts.save_note, "Ctrl+Alt+S");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rich_blocks_and_spans_roundtrip() {
    let root = temp_vault_dir();
    let vault = Vault::open(&root).expect("failed to open vault");

    let mut note = Note::new("Formatted", 1_700_000_000);
    note.blocks = vec![
        Block::Paragraph {
            align: TextAlign::Center,
            spans: vec![
                Span {
                    text: "Bold ".to_string(),
                    bold: true,
                    font_size: Some(18),
                    color: Some("#ff7800".to_string()),
                    ..Default::default()
                },
                Span {
                    text: "Styled".to_string(),
                    italic: true,
                    underline: true,
                    strikethrough: true,
                    highlight: Some("#f9f06b".to_string()),
                    ..Default::default()
                },
            ],
        },
        Block::ChecklistItem {
            checked: true,
            spans: vec![Span {
                text: "Done".to_string(),
                ..Default::default()
            }],
        },
        Block::NumberedItem {
            spans: vec![Span {
                text: "Item 1".to_string(),
                ..Default::default()
            }],
        },
    ];

    vault
        .save_note(&note)
        .expect("failed to save formatted note");
    let loaded = vault.load_note(&note.id).expect("failed to reload note");
    assert_eq!(loaded.blocks, note.blocks);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn restore_single_note_moves_to_root_and_missing_ids_error() {
    use folium_core::FoliumError;

    let root = temp_vault_dir();
    let vault = Vault::open(&root).expect("failed to open vault");

    let folder = vault
        .create_folder("Work", None, 1_700_000_000)
        .expect("failed to create folder");
    let mut note = Note::new("Single", 1_700_000_010);
    note.folder_id = Some(folder.id.clone());
    vault.save_note(&note).expect("failed to save note");

    // Folder still exists: restore_note preserves folder_id.
    vault.trash_note(&note.id, 1_700_000_020).unwrap();
    let restored = vault.restore_note(&note.id, 1_700_000_030).unwrap();
    assert_eq!(restored.folder_id.as_deref(), Some(folder.id.as_str()));
    assert_eq!(restored.deleted_at, None);

    // Folder was deleted: restore_note falls back to root (None).
    vault.trash_note(&note.id, 1_700_000_035).unwrap();
    vault.delete_folder(&folder.id, 1_700_000_040).unwrap();
    let restored_root = vault.restore_note(&note.id, 1_700_000_045).unwrap();
    assert_eq!(restored_root.folder_id, None);
    assert_eq!(restored_root.deleted_at, None);

    assert!(matches!(
        vault.load_note("missing-id"),
        Err(FoliumError::NoteNotFound(_))
    ));
    assert!(matches!(
        vault.rename_folder("missing-folder", "X"),
        Err(FoliumError::FolderNotFound(_))
    ));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn config_clamps_autosave_delay_and_saves_sort_order() {
    use folium_core::{AppConfig, AutoSaveMode, SortOrder};

    let dir = temp_vault_dir();
    let cfg_path = dir.join("config.json");

    let mut cfg = AppConfig::load_from(&cfg_path).unwrap();
    cfg.set_auto_save(AutoSaveMode::OnType, &cfg_path).unwrap();
    cfg.set_auto_save_delay_ms(50, &cfg_path).unwrap();
    assert_eq!(cfg.auto_save_delay_ms, 200);

    cfg.set_auto_save_delay_ms(99_999, &cfg_path).unwrap();
    assert_eq!(cfg.auto_save_delay_ms, 30_000);

    cfg.set_sort_order(SortOrder::NameAsc, &cfg_path).unwrap();

    let reloaded = AppConfig::load_from(&cfg_path).unwrap();
    assert_eq!(reloaded.auto_save, AutoSaveMode::OnType);
    assert_eq!(reloaded.auto_save_delay_ms, 30_000);
    assert_eq!(reloaded.sort_order, SortOrder::NameAsc);

    let _ = fs::remove_dir_all(&dir);
}
