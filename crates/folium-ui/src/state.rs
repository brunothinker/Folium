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
pub struct AppState {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub vault: Option<Vault>,
    pub active_note: Option<Note>,
    pub current_folder: Option<String>,
    pub selected_folder_id: Option<String>,
    pub hovered_item: Option<(bool, String)>,
    pub expanded_folders: HashSet<String>,
    pub sidebar_note_rows: HashMap<String, adw::ActionRow>,
    pub sidebar_folder_rows: HashMap<String, adw::ActionRow>,
    pub i18n: Rc<I18n>,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
