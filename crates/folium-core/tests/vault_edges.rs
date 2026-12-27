use std::fs;
use std::path::PathBuf;

use folium_core::{Block, FoliumError, Note, Span, TextAlign, Vault};
use uuid::Uuid;

struct TempVault {
    root: PathBuf,
    vault: Vault,
}

impl TempVault {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("folium-vault-{}", Uuid::new_v4()));
        let vault = Vault::open(&root).unwrap();
        Self { root, vault }
    }

    fn note(&self, title: &str, folder: Option<&str>, now: i64) -> Note {
        let mut note = Note::new(title, now);
        note.folder_id = folder.map(str::to_string);
        self.vault.save_note(&note).unwrap();
        note
    }
}

impl Drop for TempVault {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn paragraph(text: &str) -> Vec<Block> {
    vec![Block::Paragraph {
        align: TextAlign::Left,
        spans: vec![Span {
            text: text.to_string(),
            ..Default::default()
        }],
    }]
}

#[test]
fn list_notes_is_newest_first_and_ignores_other_files() {
    let t = TempVault::new();
    t.note("old", None, 10);
    t.note("new", None, 20);
    fs::write(t.vault.notes_dir().join("readme.txt"), "x").unwrap();
    fs::write(t.vault.notes_dir().join("half.tmp"), "x").unwrap();
    let titles: Vec<_> = t
        .vault
        .list_notes()
        .unwrap()
        .into_iter()
        .map(|n| n.title)
        .collect();
    assert_eq!(titles, ["new", "old"]);
}

#[test]
fn update_note_content_without_changes_keeps_the_date() {
    let t = TempVault::new();
    let note = t.note("a", None, 10);
    let out = t
        .vault
        .update_note_content(&note.id, "a".into(), Vec::new(), 99)
        .unwrap();
    assert_eq!(out.updated_at, 10);
}

#[test]
fn update_note_content_saves_title_and_blocks() {
    let t = TempVault::new();
    let note = t.note("a", None, 10);
    t.vault
        .update_note_content(&note.id, "b".into(), paragraph("oi"), 99)
        .unwrap();
    let saved = t.vault.load_note(&note.id).unwrap();
    assert_eq!(saved.title, "b");
    assert_eq!(saved.blocks, paragraph("oi"));
    assert_eq!(saved.updated_at, 99);
}

#[test]
fn update_note_content_keeps_a_move_made_elsewhere() {
    let t = TempVault::new();
    let folder = t.vault.create_folder("F", None, 1).unwrap();
    let note = t.note("a", None, 10);
    t.vault
        .move_note_to_folder(&note.id, Some(folder.id.clone()), 20)
        .unwrap();
    let out = t
        .vault
        .update_note_content(&note.id, "a".into(), paragraph("x"), 30)
        .unwrap();
    assert_eq!(out.folder_id, Some(folder.id));
}

#[test]
fn update_note_content_does_not_resurrect_a_trashed_note() {
    let t = TempVault::new();
    let note = t.note("a", None, 10);
    t.vault.trash_note(&note.id, 20).unwrap();
    let result = t
        .vault
        .update_note_content(&note.id, "a".into(), paragraph("x"), 30);
    assert!(matches!(result, Err(FoliumError::NoteNotFound(_))));
    assert!(t.vault.list_notes().unwrap().is_empty());
}

#[test]
fn moving_to_a_missing_folder_changes_nothing() {
    let t = TempVault::new();
    let note = t.note("a", None, 10);
    let result = t
        .vault
        .move_note_to_folder(&note.id, Some("nope".into()), 20);
    assert!(matches!(result, Err(FoliumError::FolderNotFound(_))));
    assert_eq!(t.vault.load_note(&note.id).unwrap(), note);
}

#[test]
fn missing_ids_are_reported() {
    let t = TempVault::new();
    assert!(matches!(
        t.vault.trash_note("x", 1),
        Err(FoliumError::NoteNotFound(_))
    ));
    assert!(matches!(
        t.vault.restore_note("x", 1),
        Err(FoliumError::NoteNotFound(_))
    ));
    assert!(matches!(
        t.vault.delete_trashed_note("x"),
        Err(FoliumError::NoteNotFound(_))
    ));
    assert!(matches!(
        t.vault.delete_folder("x", 1),
        Err(FoliumError::FolderNotFound(_))
    ));
    assert!(matches!(
        t.vault.restore_folder("x", 1),
        Err(FoliumError::FolderNotFound(_))
    ));
}

#[test]
fn deleting_a_folder_leaves_siblings_alone() {
    let t = TempVault::new();
    let a = t.vault.create_folder("A", None, 1).unwrap();
    let b = t.vault.create_folder("B", None, 1).unwrap();
    t.note("in a", Some(&a.id), 10);
    let kept = t.note("in b", Some(&b.id), 10);
    t.vault.delete_folder(&a.id, 20).unwrap();
    assert_eq!(t.vault.load_folders().unwrap(), vec![b]);
    assert_eq!(t.vault.list_notes().unwrap(), vec![kept]);
}

#[test]
fn restoring_a_folder_does_not_restore_notes_trashed_on_their_own() {
    let t = TempVault::new();
    let a = t.vault.create_folder("A", None, 1).unwrap();
    let alone = t.note("alone", Some(&a.id), 10);
    t.note("with folder", Some(&a.id), 10);
    t.vault.trash_note(&alone.id, 20).unwrap();
    t.vault.delete_folder(&a.id, 30).unwrap();
    t.vault.restore_folder(&a.id, 40).unwrap();
    assert_eq!(t.vault.list_notes().unwrap().len(), 1);
    assert_eq!(t.vault.list_trashed_notes().unwrap()[0].id, alone.id);
}

#[test]
fn permanently_deleting_a_folder_removes_subfolders_and_notes() {
    let t = TempVault::new();
    let a = t.vault.create_folder("A", None, 1).unwrap();
    let b = t.vault.create_folder("B", Some(a.id.clone()), 1).unwrap();
    t.note("deep", Some(&b.id), 10);
    t.vault.delete_folder(&a.id, 20).unwrap();
    t.vault.delete_trashed_folder(&a.id).unwrap();
    assert!(t.vault.list_trashed_folders().unwrap().is_empty());
    assert!(t.vault.list_trashed_notes().unwrap().is_empty());
}

#[test]
#[ignore = "bug: one corrupt file makes the whole note list fail"]
fn a_corrupt_note_does_not_hide_the_others() {
    let t = TempVault::new();
    t.note("good", None, 10);
    fs::write(t.vault.notes_dir().join("broken.json"), "{").unwrap();
    assert_eq!(t.vault.list_notes().unwrap().len(), 1);
}
