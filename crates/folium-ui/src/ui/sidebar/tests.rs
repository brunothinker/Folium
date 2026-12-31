use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{Block, Folder, Note, Vault};

use super::info::{compute_folder_stats, count_note_stats, format_relative_short};
use super::ops::{is_descendant_folder, push_undo};
use crate::state::{AppState, now_unix};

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
            clipboard_is_cut: false,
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
    let sidebar_src = concat!(
        include_str!("info.rs"),
        "\n",
        include_str!("rename.rs"),
        "\n",
        include_str!("context_menu.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("tree/mod.rs"),
        "\n",
        include_str!("tree/interaction.rs"),
        "\n",
        include_str!("tree/folder_row.rs"),
        "\n",
        include_str!("tree/note_row.rs")
    );
    let window_src = concat!(
        include_str!("../../window/mod.rs"),
        "\n",
        include_str!("../../window/onboarding.rs"),
        "\n",
        include_str!("../../window/sidebar_shell.rs"),
        "\n",
        include_str!("../../window/refresh.rs"),
        "\n",
        include_str!("../../window/create.rs"),
        "\n",
        include_str!("../../window/tabs.rs"),
        "\n",
        include_str!("../../window/shortcuts.rs")
    );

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
    let window_src = concat!(
        include_str!("../../window/mod.rs"),
        "\n",
        include_str!("../../window/onboarding.rs"),
        "\n",
        include_str!("../../window/sidebar_shell.rs"),
        "\n",
        include_str!("../../window/refresh.rs"),
        "\n",
        include_str!("../../window/create.rs"),
        "\n",
        include_str!("../../window/tabs.rs"),
        "\n",
        include_str!("../../window/shortcuts.rs")
    );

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

#[test]
fn cut_and_move_note_and_folder_with_undo_redo() {
    let f = Fixture::new();
    let folder_a = f.folder("A", None);
    let folder_b = f.folder("B", None);
    let child = f.folder("Child", Some(&folder_a.id));
    let note = f.note("Moved");

    // Cutting keeps clipboard_is_cut=true and leaves items intact until pasted
    {
        let mut st = f.state.borrow_mut();
        st.selected_items.insert(format!("note:{}", note.id));
        st.selected_items.insert(format!("folder:{}", folder_a.id));
    }
    cut_selected_items(&f.state);
    let items = {
        let st = f.state.borrow();
        assert!(st.clipboard_is_cut);
        assert_eq!(st.clipboard_items.len(), 2);
        st.clipboard_items.clone()
    };
    assert_eq!(f.vault.load_note(&note.id).unwrap().folder_id, None);

    // Moving a folder into itself or a descendant is rejected
    assert!(!move_items_into(
        &f.state,
        &[format!("folder:{}", folder_a.id)],
        Some(child.id.clone()),
    ));

    // Moving note + folder into folder_b updates parents and supports undo/redo
    assert!(move_items_into(&f.state, &items, Some(folder_b.id.clone())));
    assert_eq!(
        f.vault.load_note(&note.id).unwrap().folder_id,
        Some(folder_b.id.clone())
    );
    let moved_a = f
        .vault
        .load_folders()
        .unwrap()
        .into_iter()
        .find(|x| x.id == folder_a.id)
        .unwrap();
    assert_eq!(moved_a.parent_id, Some(folder_b.id.clone()));

    assert!(undo_sidebar_action(&f.state));
    assert_eq!(f.vault.load_note(&note.id).unwrap().folder_id, None);
    let restored_a = f
        .vault
        .load_folders()
        .unwrap()
        .into_iter()
        .find(|x| x.id == folder_a.id)
        .unwrap();
    assert_eq!(restored_a.parent_id, None);

    assert!(redo_sidebar_action(&f.state));
    assert_eq!(
        f.vault.load_note(&note.id).unwrap().folder_id,
        Some(folder_b.id.clone())
    );

    // Copying clears clipboard_is_cut
    copy_selected_items(&f.state);
    assert!(!f.state.borrow().clipboard_is_cut);
}

#[test]
fn context_menus_cut_create_and_empty_area_invariants() {
    let window_src = concat!(
        include_str!("../../window/mod.rs"),
        "\n",
        include_str!("../../window/onboarding.rs"),
        "\n",
        include_str!("../../window/sidebar_shell.rs"),
        "\n",
        include_str!("../../window/refresh.rs"),
        "\n",
        include_str!("../../window/create.rs"),
        "\n",
        include_str!("../../window/tabs.rs"),
        "\n",
        include_str!("../../window/shortcuts.rs")
    );
    let sidebar_src = concat!(
        include_str!("info.rs"),
        "\n",
        include_str!("rename.rs"),
        "\n",
        include_str!("context_menu.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("tree/mod.rs"),
        "\n",
        include_str!("tree/interaction.rs"),
        "\n",
        include_str!("tree/folder_row.rs"),
        "\n",
        include_str!("tree/note_row.rs")
    );

    assert!(
        window_src.contains("crate::ui::sidebar::cut_selected_items(&state_k);"),
        "window.rs must wire Ctrl+X to cut_selected_items"
    );
    assert!(
        window_src.contains("crate::ui::sidebar::move_items_into(&state_k, &items, target)"),
        "window.rs must move cut items on Ctrl+V"
    );
    assert!(
        window_src.contains(
            "install_empty_area_context_menu(&sidebar_scroll, &state, &refresh_lists_impl);"
        ),
        "window.rs must install the empty-area context menu on sidebar_scroll"
    );

    for needle in [
        "fn create_note_from_ctx(",
        "fn create_folder_from_ctx(",
        "pub fn cut_selected_items(",
        "pub fn move_items_into(",
        "pub fn install_empty_area_context_menu(",
        "if st_rc.borrow().hovered_item.is_some() {",
    ] {
        assert!(
            sidebar_src.contains(needle),
            "sidebar.rs missing expected helper/guard: {needle}"
        );
    }
}

#[test]
fn note_info_dialog_closes_on_escape() {
    let sidebar_src = concat!(
        include_str!("info.rs"),
        "\n",
        include_str!("rename.rs"),
        "\n",
        include_str!("context_menu.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("tree/mod.rs"),
        "\n",
        include_str!("tree/interaction.rs"),
        "\n",
        include_str!("tree/folder_row.rs"),
        "\n",
        include_str!("tree/note_row.rs")
    );
    let css_src = include_str!("../editor/css.rs");
    assert!(
        sidebar_src.contains("if key == gtk4::gdk::Key::Escape {")
            && sidebar_src.contains("dlg_esc.close();"),
        "show_note_info_dialog must close on Escape"
    );
    assert!(
        sidebar_src.contains("folium-info-list") && sidebar_src.contains("close_btn.grab_focus();"),
        "show_note_info_dialog must tag .folium-info-list and focus Close on open"
    );
    assert!(
        css_src.contains(".folium-info-list label")
            && css_src.contains("caret-color: transparent;"),
        "css.rs must hide the caret on selectable labels inside Properties"
    );
}

#[test]
fn folder_stats_count_recursively() {
    let f = Fixture::new();
    let root = f.folder("Root", None);
    let sub = f.folder("Sub", Some(&root.id));
    let mut n1 = f.note("One");
    n1.folder_id = Some(root.id.clone());
    n1.blocks = vec![folium_core::Block::Paragraph {
        align: folium_core::TextAlign::Left,
        spans: vec![folium_core::Span {
            text: "hello world".to_string(),
            ..Default::default()
        }],
    }];
    f.vault.save_note(&n1).unwrap();

    let mut n2 = f.note("Two");
    n2.folder_id = Some(sub.id.clone());
    n2.blocks = vec![folium_core::Block::Paragraph {
        align: folium_core::TextAlign::Left,
        spans: vec![folium_core::Span {
            text: "abc".to_string(),
            ..Default::default()
        }],
    }];
    f.vault.save_note(&n2).unwrap();

    let folders = f.vault.load_folders().unwrap();
    let stats = compute_folder_stats(&f.vault, &folders, &root.id);
    assert_eq!(stats.subfolders, 1);
    assert_eq!(stats.notes, 2);
    assert!(stats.size_bytes > 0);
    assert_eq!(stats.words, 3);
    assert_eq!(stats.chars, 14);
}
