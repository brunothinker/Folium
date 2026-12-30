mod cell;
mod css;
mod layout;
mod ops;
mod widget;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use folium_core::{Block, TextAlign};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Grid, TextBuffer, TextChildAnchor, TextView};

use crate::i18n;

pub use cell::grab_active_or_main_focus;
pub use layout::is_relayouting;
pub use ops::{
    active_buffer_or, clear_selected_cells, clear_tables_in_selection, copy_selected_cells,
    delete_selected_cells, has_selected_cells, insert_table, patch_table_cells_in_place,
    register_table_block, save_table_at_anchor, target_buffers, target_buffers_or,
    toggle_tag_on_targets,
};
pub use widget::sync_table_widgets;

thread_local! {
    static TABLE_LANG: RefCell<String> = RefCell::new("en".to_string());
    static TABLE_EDITOR_DELETE: RefCell<String> = RefCell::new("BackSpace".to_string());
    static TABLE_ON_CHANGE: RefCell<Option<Rc<dyn Fn()>>> = RefCell::new(None);
    static TABLE_ON_FORMAT_CHANGE: RefCell<Option<FormatChangeCb>> = RefCell::new(None);
    pub(super) static IS_TYPING_IN_CELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

type FormatChangeCb = Rc<dyn Fn(super::ActiveFormat)>;

pub fn set_on_change(cb: Rc<dyn Fn()>) {
    TABLE_ON_CHANGE.with(|c| *c.borrow_mut() = Some(cb));
}

pub fn set_on_format_change(cb: Rc<dyn Fn(super::ActiveFormat)>) {
    TABLE_ON_FORMAT_CHANGE.with(|c| *c.borrow_mut() = Some(cb));
}

pub(super) fn notify_cell_format_changed(buf: &TextBuffer) {
    let off = buf.cursor_position();
    let fmt = if off > 0 {
        let mut prev = buf.iter_at_offset(off);
        prev.backward_char();
        super::ActiveFormat::from_iter(&prev)
    } else {
        super::ActiveFormat::default()
    };
    ACTIVE_CELL_FORMAT.with(|f| {
        *f.borrow_mut() = Some((fmt.bold, fmt.italic, fmt.underline, fmt.strikethrough));
    });
    TABLE_ON_FORMAT_CHANGE.with(|c| {
        if let Some(cb) = c.borrow().as_ref() {
            cb(fmt);
        }
    });
}

pub(super) fn notify_table_changed() {
    TABLE_ON_CHANGE.with(|c| {
        if let Some(cb) = c.borrow().as_ref() {
            cb();
        }
    });
}

pub fn set_language(lang: &str) {
    TABLE_LANG.with(|l| *l.borrow_mut() = lang.to_string());
}

fn to_gtk_accel(shortcut: &str) -> String {
    let mut mods = String::new();
    let mut key = String::new();
    for part in shortcut.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => mods.push_str("<Control>"),
            "alt" => mods.push_str("<Alt>"),
            "shift" => mods.push_str("<Shift>"),
            "backspace" | "bksp" => key = "BackSpace".to_string(),
            "delete" | "del" => key = "Delete".to_string(),
            other => key = other.to_string(),
        }
    }
    format!("{mods}{key}")
}

pub fn set_editor_delete(shortcut: &str) {
    let accel = to_gtk_accel(shortcut);
    TABLE_EDITOR_DELETE.with(|d| *d.borrow_mut() = accel);
}

pub(super) fn tr(key: &str) -> String {
    let lang = TABLE_LANG.with(|l| l.borrow().clone());
    i18n::I18n::load(&lang).t(key).to_string()
}

#[derive(Clone)]
pub(super) struct LiveTable {
    align: Rc<RefCell<TextAlign>>,
    has_header: bool,
    /// Grid of cell TextBuffers [row][col].
    cells: Rc<RefCell<Vec<Vec<TextBuffer>>>>,
    wrapper: GtkBox,
    grid: Grid,
    inner_width: Rc<RefCell<i32>>,
    selected_cells: Rc<RefCell<HashSet<(usize, usize)>>>,
    anchor_cell: Rc<RefCell<Option<(usize, usize)>>>,
}

thread_local! {
    pub(super) static LIVE_TABLES: RefCell<HashMap<usize, LiveTable>> = RefCell::new(HashMap::new());
}

thread_local! {
    pub(super) static ACTIVE_CELL_BUFFER: RefCell<Option<TextBuffer>> = const { RefCell::new(None) };
    pub(super) static ACTIVE_CELL_VIEW: RefCell<Option<TextView>> = const { RefCell::new(None) };
    pub(super) static ACTIVE_TABLE: RefCell<Option<LiveTable>> = const { RefCell::new(None) };
    pub(super) static PENDING_SINGLE_CLICK: RefCell<Option<gtk4::glib::SourceId>> = const { RefCell::new(None) };
}

pub(super) fn apply_range_classes(live: &LiveTable) {
    let selected = live.selected_cells.borrow().clone();
    let rows = live.cells.borrow().len();
    let cols = live.cells.borrow().first().map(|r| r.len()).unwrap_or(0);
    for r in 0..rows {
        for c in 0..cols {
            if let Some(child) = live.grid.child_at(c as i32, r as i32) {
                if selected.contains(&(r, c)) {
                    child.add_css_class("folium-table-cell-selected");
                } else {
                    child.remove_css_class("folium-table-cell-selected");
                }
            }
        }
    }
}

/// Clears any active table focus, multi-cell selection, and cached live/pending tables.
pub fn clear_active_table_state() {
    ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = None);
    ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
    ACTIVE_TABLE.with(|t| {
        if let Some(live) = t.borrow_mut().take() {
            live.selected_cells.borrow_mut().clear();
        }
    });
    LIVE_TABLES.with(|m| m.borrow_mut().clear());
    PENDING_TABLES.with(|p| p.borrow_mut().clear());
}

pub fn clear_cell_range_selection() {
    ACTIVE_TABLE.with(|t| {
        if let Some(live) = t.borrow_mut().take() {
            live.selected_cells.borrow_mut().clear();
            apply_range_classes(&live);
        }
    });
    ACTIVE_CELL_BUFFER.with(|c| *c.borrow_mut() = None);
    ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
}

thread_local! {
    pub(super) static ACTIVE_CELL_FORMAT: RefCell<Option<(bool, bool, bool, bool)>> = const { RefCell::new(None) };
}

/// Mirrors the toolbar's current inline formatting state (bold, italic, underline, strikethrough)
/// so newly typed characters inside table cells inherit active shortcuts.
pub fn set_active_cell_format(bold: bool, italic: bool, underline: bool, strikethrough: bool) {
    ACTIVE_CELL_FORMAT.with(|f| *f.borrow_mut() = Some((bold, italic, underline, strikethrough)));
}

pub(super) fn anchor_key(anchor: &TextChildAnchor) -> usize {
    anchor.as_ptr() as usize
}

thread_local! {
    pub(super) static PENDING_TABLES: RefCell<HashMap<usize, Block>> = RefCell::new(HashMap::new());
}

/// Returns true if `anchor` belongs to a `block:table` line.
pub fn is_table_anchor(iter: &gtk4::TextIter, buffer: &TextBuffer) -> bool {
    if let Some(tag) = buffer.tag_table().lookup("block:table") {
        iter.has_tag(&tag)
    } else {
        false
    }
}

#[cfg(test)]
mod tests;
