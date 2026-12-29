use super::*;
use std::path::PathBuf;

/// State backed by a temporary vault, removed on drop.
struct Fixture {
    state: Rc<RefCell<AppState>>,
    vault: Vault,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = gtk4::glib::uuid_string_random();
        let root = std::env::temp_dir().join(format!("folium-sidebar-{id}"));
        let vault = Vault::open(&root).unwrap();
        let state = Rc::new(RefCell::new(AppState {
            config: Default::default(),
            config_path: root.join("config.json"),
            vault: Some(vault.clone()),
            active_note: None,
            open_notes: Vec::new(),
            tabs_cb: Default::default(),
            save_cb: Default::default(),
            current_folder: None,
            selected_folder_id: None,
            hovered_item: None,
            expanded_folders: Default::default(),
            sidebar_note_rows: Default::default(),
            sidebar_folder_rows: Default::default(),
            selected_items: Default::default(),
            selection_anchor: None,
            visible_order: Vec::new(),
            clipboard_items: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pointer_in_sidebar: false,
            i18n: Rc::new(crate::i18n::I18n::load("en")),
        }));
        Self { state, vault, root }
    }

    fn folder(&self, name: &str, parent: Option<&str>) -> Folder {
        self.vault
            .create_folder(name, parent.map(str::to_string), 1)
            .unwrap()
    }

    fn note(&self, title: &str) -> Note {
        let note = Note::new(title, 1);
        self.vault.save_note(&note).unwrap();
        note
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn relative_time_picks_the_right_unit() {
    let f = |diff| format_relative_short(0, diff, "now", "w", "mo", "y");
    assert_eq!(f(59), "now");
    assert_eq!(f(60), "1m");
    assert_eq!(f(3_600), "1h");
    assert_eq!(f(86_400), "1d");
    assert_eq!(f(604_800), "1w");
    assert_eq!(f(2_592_000), "1mo");
    assert_eq!(f(31_536_000), "1y");
    assert_eq!(f(-100), "now");
}

#[test]
fn stats_count_unicode_characters_in_text_and_code() {
    let mut note = Note::new("n", 1);
    note.blocks = vec![
        Block::Quote {
            spans: vec![folium_core::Span {
                text: "olá mundo".into(),
                ..Default::default()
            }],
        },
        Block::Code {
            language: None,
            code: "x y".into(),
        },
        Block::Divider,
    ];
    assert_eq!(count_note_stats(&note), (4, 12));
}

#[test]
fn unique_names_are_numbered_and_translated() {
    let used = vec!["A".to_string(), "A (copy)".to_string()];
    assert_eq!(unique_name(&used, "B", false, false), "B");
    assert_eq!(unique_name(&used, "A", false, false), "A (2)");
    assert_eq!(unique_name(&used, "A", true, false), "A (copy 2)");
    assert_eq!(unique_name(&used, "A", true, true), "A (cópia)");
}

#[test]
fn descendant_check_walks_up_the_tree() {
    let a = Folder::new("a", None, 1);
    let b = Folder::new("b", Some(a.id.clone()), 1);
    let folders = vec![a.clone(), b.clone()];
    assert!(is_descendant_folder(&folders, &a.id, &b.id));
    assert!(is_descendant_folder(&folders, &a.id, &a.id));
    assert!(!is_descendant_folder(&folders, &b.id, &a.id));
}

#[test]
fn dropping_a_folder_into_its_child_is_rejected() {
    let fx = Fixture::new();
    let a = fx.folder("A", None);
    let b = fx.folder("B", Some(&a.id));
    let payload = format!("folder:{}", a.id);
    assert!(!handle_note_drop(&fx.vault, &payload, Some(b.id.clone())));
    assert_eq!(fx.vault.load_folders().unwrap(), vec![a, b]);
}

#[test]
fn dropping_several_items_moves_all_of_them() {
    let fx = Fixture::new();
    let target = fx.folder("T", None);
    let (one, two) = (fx.note("1"), fx.note("2"));
    let payload = format!("note:{}\nnote:{}", one.id, two.id);
    assert!(handle_note_drop(
        &fx.vault,
        &payload,
        Some(target.id.clone())
    ));
    let notes = fx.vault.list_notes().unwrap();
    assert!(notes.iter().all(|n| n.folder_id == Some(target.id.clone())));
}

#[test]
fn pasting_a_folder_into_itself_or_a_child_terminates() {
    let fx = Fixture::new();
    let a = fx.folder("A", None);
    let b = fx.folder("B", Some(&a.id));
    let item = [format!("folder:{}", a.id)];
    assert!(paste_items_into(&fx.state, &item, Some(a.id.clone())));
    assert_eq!(fx.vault.load_folders().unwrap().len(), 4);
    assert!(paste_items_into(&fx.state, &item, Some(b.id)));
    assert_eq!(fx.vault.load_folders().unwrap().len(), 6);
}

#[test]
fn pasted_note_can_be_undone_and_redone() {
    let fx = Fixture::new();
    let note = fx.note("N");
    assert!(paste_items_into(
        &fx.state,
        &[format!("note:{}", note.id)],
        None
    ));
    assert_eq!(fx.vault.list_notes().unwrap().len(), 2);
    assert!(undo_sidebar_action(&fx.state));
    assert_eq!(fx.vault.list_notes().unwrap(), vec![note]);
    assert!(redo_sidebar_action(&fx.state));
    assert_eq!(fx.vault.list_notes().unwrap().len(), 2);
}

#[test]
fn duplicate_adds_a_copy_suffix() {
    let fx = Fixture::new();
    let note = fx.note("N");
    fx.state
        .borrow_mut()
        .selected_items
        .insert(format!("note:{}", note.id));
    assert!(duplicate_selected_items(&fx.state));
    let titles: Vec<_> = fx
        .vault
        .list_notes()
        .unwrap()
        .into_iter()
        .map(|n| n.title)
        .collect();
    assert!(titles.contains(&"N (copy)".to_string()));
}

#[test]
fn undo_with_empty_history_does_nothing() {
    let fx = Fixture::new();
    assert!(!undo_sidebar_action(&fx.state));
    assert!(!redo_sidebar_action(&fx.state));
}

#[test]
fn pasted_folder_can_be_undone() {
    let fx = Fixture::new();
    let a = fx.folder("A", None);
    assert!(paste_items_into(
        &fx.state,
        &[format!("folder:{}", a.id)],
        None
    ));
    assert!(undo_sidebar_action(&fx.state));
    assert_eq!(fx.vault.load_folders().unwrap(), vec![a]);
}

#[test]
fn duplicated_note_can_be_undone_and_redone() {
    let f = Fixture::new();
    let note = f.note("Original");
    let key = format!("note:{}", note.id);
    f.state.borrow_mut().selected_items.insert(key);

    assert!(duplicate_selected_items(&f.state));
    assert_eq!(f.vault.list_notes().unwrap().len(), 2);

    assert!(undo_sidebar_action(&f.state));
    assert_eq!(f.vault.list_notes().unwrap().len(), 1);

    assert!(redo_sidebar_action(&f.state));
    assert_eq!(f.vault.list_notes().unwrap().len(), 2);
}

#[test]
fn trash_batch_can_be_undone_and_redone() {
    let f = Fixture::new();
    let folder = f.folder("Batch Folder", None);
    let note = f.note("Batch Note");
    let now = now_unix();

    f.vault.delete_folder(&folder.id, now).unwrap();
    f.vault.trash_note(&note.id, now).unwrap();
    push_undo(
        &f.state,
        crate::state::SidebarAction::TrashBatch {
            note_ids: vec![note.id.clone()],
            folder_ids: vec![folder.id.clone()],
        },
    );

    assert!(f.vault.load_folders().unwrap().is_empty());
    assert!(f.vault.list_notes().unwrap().is_empty());

    assert!(undo_sidebar_action(&f.state));
    assert_eq!(f.vault.load_folders().unwrap().len(), 1);
    assert_eq!(f.vault.list_notes().unwrap().len(), 1);

    assert!(redo_sidebar_action(&f.state));
    assert!(f.vault.load_folders().unwrap().is_empty());
    assert!(f.vault.list_notes().unwrap().is_empty());
}

#[test]
fn inline_rename_and_tabs_sync_invariants() {
    let sidebar_src = include_str!("../sidebar.rs");
    let window_src = include_str!("../../window.rs");

    // Inline rename must re-check has_focus() on idle before cancelling on focus-leave
    assert!(
        sidebar_src.contains("if entry_idle.has_focus() || *committed_idle.borrow()"),
        "sidebar.rs must re-check entry focus on idle before cancelling inline rename"
    );
    assert!(
        sidebar_src.contains("entry.grab_focus();"),
        "sidebar.rs must grab focus immediately when switching rename stack to edit"
    );

    // Context-menu rename must sync open_notes and invoke tabs_cb
    assert!(
        sidebar_src.contains("st.open_notes.iter_mut().find(|(id, _)| id == &u.id)"),
        "sidebar.rs rename must update open_notes"
    );
    assert!(
        sidebar_src.contains("let tabs_cb = st.tabs_cb.borrow().clone();"),
        "sidebar.rs rename must invoke tabs_cb"
    );

    // window.rs F2 rename must run on idle and never clear window focus prematurely
    assert!(
        window_src.contains(
            "if is_rename_key {
                    return gtk4::glib::Propagation::Stop;
                }"
        ),
        "window.rs must ignore duplicate rename shortcut while inline rename is focused"
    );
    assert!(
        window_src.contains(
            "gtk4::glib::idle_add_local_once(move || {
                            start_inline_rename("
        ),
        "window.rs F2 rename must defer start_inline_rename via idle_add_local_once"
    );
    assert!(
        window_src.contains("editor_title_entry.connect_activate"),
        "window.rs must wire Enter commit on editor_title_entry"
    );
}

#[test]
fn sidebar_shortcuts_hover_and_inline_rename_invariants() {
    let window_src = include_str!("../../window.rs");

    assert!(
        window_src.contains("cur = w.parent();"),
        "window.rs must walk widget parents to detect .folium-inline-rename on gtk4::Entry inner Text"
    );
    assert!(
        window_src.contains(
            "if (!in_text_input || pointer_in_sidebar)
                && !focused_is_inline_rename
                && mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)"
        ),
        "window.rs must gate Ctrl+C/V/D on pointer_in_sidebar and exclude inline rename"
    );
    assert!(
        window_src.contains("let select_hover_or_selection = || {"),
        "window.rs must resolve hovered_item or existing selection for Ctrl+C/D"
    );
    assert!(
        window_src.contains("let target = match st.hovered_item.as_ref() {"),
        "window.rs must resolve hovered_item as paste target for Ctrl+V"
    );
}
