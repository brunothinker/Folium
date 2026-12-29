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
    TrashBatch {
        note_ids: Vec<String>,
        folder_ids: Vec<String>,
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
    pub save_cb: RefreshCallback,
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
    pub clipboard_is_cut: bool,
    pub undo_stack: Vec<SidebarAction>,
    pub redo_stack: Vec<SidebarAction>,
    pub pointer_in_sidebar: bool,
    pub i18n: Rc<I18n>,
}

/// Saves the open note if it has unsaved changes. Call with no active borrow of `state`.
pub fn flush_active_note(state: &Rc<RefCell<AppState>>) {
    let callback = state.borrow().save_cb.borrow().clone();
    if let Some(save) = callback {
        save();
    }
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
