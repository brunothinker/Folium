use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use folium_core::{AppConfig, Note, Vault};
use libadwaita as adw;

use crate::i18n::I18n;

pub type RefreshCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Shared mutable UI state holding config, active vault, tree state, and active note.

#[derive(Clone, Debug)]
pub enum SidebarAction {
    Move {
        moves: Vec<(String, Option<String>, Option<String>)>,
    },
    TrashNote {
        note_id: String,
    },
    TrashFolder {
        folder_id: String,
    },
    Create {
        note_ids: Vec<String>,
        folder_ids: Vec<String>,
    },
}

pub struct AppState {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub vault: Option<Vault>,
    pub active_note: Option<Note>,
    pub open_notes: Vec<(String, String)>,
    pub tabs_cb: RefreshCallback,
    pub current_folder: Option<String>,
    pub selected_folder_id: Option<String>,
    pub hovered_item: Option<(bool, String)>,
    pub expanded_folders: HashSet<String>,
    pub sidebar_note_rows: HashMap<String, adw::ActionRow>,
    pub sidebar_folder_rows: HashMap<String, adw::ActionRow>,
    pub selected_items: HashSet<String>,
    pub selection_anchor: Option<String>,
    pub visible_order: Vec<String>,
    pub clipboard_items: Vec<String>,
    pub undo_stack: Vec<SidebarAction>,
    pub redo_stack: Vec<SidebarAction>,
    pub pointer_in_sidebar: bool,
    pub i18n: Rc<I18n>,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Decides which sidebar item `(is_note, id)` should receive Delete/Rename.
#[allow(dead_code)]
pub fn resolve_hover_shortcut_target(
    focused_is_entry: bool,
    focused_is_text_view: bool,
    hovered_item: Option<&(bool, String)>,
) -> Option<(bool, String)> {
    if focused_is_entry {
        return None;
    }
    if focused_is_text_view && hovered_item.is_none() {
        return None;
    }
    hovered_item.cloned()
}

/// Snapshot-based Undo/Redo stack mirroring editor.rs behavior.
#[allow(dead_code)]
pub struct HistoryStack<T: Clone + PartialEq> {
    active_id: Option<String>,
    last: T,
    undo: Vec<T>,
    redo: Vec<T>,
}

#[allow(dead_code)]
impl<T: Clone + PartialEq> HistoryStack<T> {
    pub fn new(initial: T) -> Self {
        Self {
            active_id: None,
            last: initial,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn record(&mut self, active_id: Option<String>, current: T) {
        if self.active_id != active_id {
            self.active_id = active_id;
            self.undo.clear();
            self.redo.clear();
            self.last = current;
            return;
        }
        if self.last != current {
            let prev = std::mem::replace(&mut self.last, current);
            self.undo.push(prev);
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) -> Option<T> {
        let prev = self.undo.pop()?;
        let cur = std::mem::replace(&mut self.last, prev.clone());
        self.redo.push(cur);
        Some(prev)
    }

    pub fn redo(&mut self) -> Option<T> {
        let next = self.redo.pop()?;
        let cur = std::mem::replace(&mut self.last, next.clone());
        self.undo.push(cur);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folium_core::{Block, Span, TextAlign};

    fn para(text: &str, bold: bool) -> Vec<Block> {
        vec![Block::Paragraph {
            align: TextAlign::Left,
            spans: vec![Span {
                text: text.to_string(),
                bold,
                ..Default::default()
            }],
        }]
    }

    #[test]
    fn hover_target_respects_focus_and_mouse_presence() {
        let note_hover = Some((true, "note-1".to_string()));
        let folder_hover = Some((false, "folder-1".to_string()));

        // Never delete/rename when an Entry (search/inline rename) has focus.
        assert_eq!(
            resolve_hover_shortcut_target(true, false, note_hover.as_ref()),
            None
        );
        // Never delete/rename when nothing is hovered, even in the editor.
        assert_eq!(resolve_hover_shortcut_target(false, true, None), None);
        assert_eq!(resolve_hover_shortcut_target(false, false, None), None);
        // Hovering a note or folder works even while the TextView has focus.
        assert_eq!(
            resolve_hover_shortcut_target(false, true, note_hover.as_ref()),
            note_hover
        );
        assert_eq!(
            resolve_hover_shortcut_target(false, true, folder_hover.as_ref()),
            folder_hover
        );
    }

    #[test]
    fn undo_redo_treats_formatting_as_distinct_states() {
        let mut h = HistoryStack::new(para("", false));
        let nid = Some("note-1".to_string());

        // Type "teste", toggle bold on -> off -> on.
        h.record(nid.clone(), para("teste", false));
        h.record(nid.clone(), para("teste", true));
        h.record(nid.clone(), para("teste", false));
        h.record(nid.clone(), para("teste", true));

        // Each Ctrl+Z must toggle bold without deleting characters from "teste".
        assert_eq!(h.undo(), Some(para("teste", false)));
        assert_eq!(h.undo(), Some(para("teste", true)));
        assert_eq!(h.undo(), Some(para("teste", false)));

        // Redo walks forward through the exact same formatting states.
        assert_eq!(h.redo(), Some(para("teste", true)));
        assert_eq!(h.redo(), Some(para("teste", false)));
        assert_eq!(h.redo(), Some(para("teste", true)));
    }

    #[test]
    fn switching_notes_clears_undo_redo_history() {
        let mut h = HistoryStack::new(para("", false));
        h.record(Some("note-a".to_string()), para("Hello A", false));
        h.record(Some("note-a".to_string()), para("Hello A!", true));

        // Switch to note-b: history resets instead of leaking note-a.
        h.record(Some("note-b".to_string()), para("Note B", false));
        assert_eq!(h.undo(), None);
        assert_eq!(h.redo(), None);
    }
}
