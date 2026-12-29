use crate::i18n;

thread_local! {
    static TABLE_LANG: RefCell<String> = RefCell::new("en".to_string());
    static TABLE_EDITOR_DELETE: RefCell<String> = RefCell::new("BackSpace".to_string());
    static TABLE_ON_CHANGE: RefCell<Option<Rc<dyn Fn()>>> = RefCell::new(None);
    static TABLE_ON_FORMAT_CHANGE: RefCell<Option<FormatChangeCb>> = RefCell::new(None);
    static IS_TYPING_IN_CELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

type FormatChangeCb = Rc<dyn Fn(super::ActiveFormat)>;

pub fn set_on_change(cb: Rc<dyn Fn()>) {
    TABLE_ON_CHANGE.with(|c| *c.borrow_mut() = Some(cb));
}

pub fn set_on_format_change(cb: Rc<dyn Fn(super::ActiveFormat)>) {
    TABLE_ON_FORMAT_CHANGE.with(|c| *c.borrow_mut() = Some(cb));
}

fn notify_cell_format_changed(buf: &TextBuffer) {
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

fn notify_table_changed() {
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

fn tr(key: &str) -> String {
    let lang = TABLE_LANG.with(|l| l.borrow().clone());
    i18n::I18n::load(&lang).t(key).to_string()
}
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use folium_core::{Block, Span, TableCell, TextAlign};
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Grid, Justification, MenuButton, Orientation, TextBuffer,
    TextChildAnchor, TextView, WrapMode,
};

#[derive(Clone)]
struct LiveTable {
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
    static LIVE_TABLES: RefCell<HashMap<usize, LiveTable>> = RefCell::new(HashMap::new());
}

thread_local! {
    static ACTIVE_CELL_BUFFER: RefCell<Option<TextBuffer>> = const { RefCell::new(None) };
    static ACTIVE_CELL_VIEW: RefCell<Option<TextView>> = const { RefCell::new(None) };
    static ACTIVE_TABLE: RefCell<Option<LiveTable>> = const { RefCell::new(None) };
    static PENDING_SINGLE_CLICK: RefCell<Option<gtk4::glib::SourceId>> = const { RefCell::new(None) };
}

fn apply_range_classes(live: &LiveTable) {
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

/// Toggles an inline formatting tag across all multi-selected cells or tables selected in `main`
/// (whole cell text), or falls back to `toggle_inline_tag_state` on the active cell / main buffer.
pub fn toggle_tag_on_targets(main: &TextBuffer, tag_name: &str, cur_active: bool) -> bool {
    let targets = target_buffers_or(main);
    let whole_mode = targets.iter().any(|(_, whole)| *whole);
    if whole_mode {
        // Only inspect non-empty cells so blank cells don't force `any_missing` to stay true forever.
        let non_empty: Vec<&TextBuffer> = targets
            .iter()
            .map(|(b, _)| b)
            .filter(|b| b.char_count() > 0)
            .collect();
        let any_missing = if non_empty.is_empty() {
            false
        } else {
            non_empty.iter().any(|b| {
                let s = b.start_iter();
                !s.tags()
                    .iter()
                    .any(|t| t.name().as_deref() == Some(tag_name))
            })
        };
        for b in non_empty {
            let s = b.start_iter();
            let e = b.end_iter();
            if let Some(tag) = b.tag_table().lookup(tag_name) {
                if any_missing {
                    b.apply_tag(&tag, &s, &e);
                } else {
                    b.remove_tag(&tag, &s, &e);
                }
            }
        }
        return any_missing;
    }
    let target = active_or_main_buffer(main);
    super::toggle_inline_tag_state(&target, tag_name, cur_active)
}

/// Returns all buffers in the active multi-cell selection,
/// or falls back to the single active cell buffer (or `main`).
pub fn target_buffers(main: &TextBuffer) -> Vec<TextBuffer> {
    if let Some(live) = ACTIVE_TABLE.with(|t| t.borrow().clone()) {
        let selected = live.selected_cells.borrow().clone();
        if !selected.is_empty() {
            let cells = live.cells.borrow();
            let mut out = Vec::new();
            for (r, c) in selected {
                if let Some(b) = cells.get(r).and_then(|row| row.get(c)) {
                    out.push(b.clone());
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    vec![active_or_main_buffer(main)]
}

/// Returns the currently focused table cell buffer, or falls back to `main`.
pub fn active_or_main_buffer(main: &TextBuffer) -> TextBuffer {
    ACTIVE_CELL_BUFFER.with(|c| c.borrow().clone().unwrap_or_else(|| main.clone()))
}

/// Returns `true` when the active table currently has one or more cells multi-selected.
pub fn has_selected_cells() -> bool {
    ACTIVE_TABLE.with(|t| {
        t.borrow()
            .as_ref()
            .is_some_and(|live| !live.selected_cells.borrow().is_empty())
    })
}

pub fn active_buffer_or(main: &TextBuffer) -> TextBuffer {
    ACTIVE_CELL_BUFFER.with(|c| c.borrow().clone().unwrap_or_else(|| main.clone()))
}

/// Returns all target buffers for formatting actions as `(buffer, apply_to_whole_buffer)`:
/// 1. If cells are multi-selected (`selected_cells`), returns those cells (`true`).
/// 2. If one or more `block:table` anchors are inside the main buffer's selection, returns all cells of those tables (`true`).
/// 3. Otherwise returns `[(active_buffer_or(main), false)]`.
pub fn target_buffers_or(main: &TextBuffer) -> Vec<(TextBuffer, bool)> {
    // 1. Multi-cell selection in the active table
    let multi: Vec<TextBuffer> = ACTIVE_TABLE.with(|t| {
        let Some(live) = t.borrow().clone() else {
            return Vec::new();
        };
        let sel = live.selected_cells.borrow();
        if sel.is_empty() {
            return Vec::new();
        }
        let cells = live.cells.borrow();
        let mut out = Vec::with_capacity(sel.len());
        for &(r, c) in sel.iter() {
            if let Some(buf) = cells.get(r).and_then(|row| row.get(c)) {
                out.push(buf.clone());
            }
        }
        out
    });
    if !multi.is_empty() {
        return multi.into_iter().map(|b| (b, true)).collect();
    }

    // 2. Whole table(s) selected in the main buffer
    if let Some((s, e)) = main.selection_bounds() {
        let mut out = Vec::new();
        for line in s.line()..=e.line() {
            let Some(mut iter) = main.iter_at_line(line) else {
                continue;
            };
            loop {
                if let Some(anchor) = iter.child_anchor()
                    && is_table_anchor(&iter, main)
                {
                    let key = anchor_key(&anchor);
                    if let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) {
                        let cells = live.cells.borrow();
                        for row in cells.iter() {
                            for buf in row.iter() {
                                out.push((buf.clone(), true));
                            }
                        }
                    }
                }
                if iter.ends_line() || !iter.forward_char() {
                    break;
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    // 3. Single active cell or main buffer
    vec![(active_buffer_or(main), false)]
}

pub fn grab_active_or_main_focus(main_tv: &TextView) {
    let target = ACTIVE_CELL_VIEW.with(|v| v.borrow().clone());
    if let Some(cell_tv) = target {
        cell_tv.grab_focus();
    } else {
        main_tv.grab_focus();
    }
}

fn focus_cell_at(live: &LiveTable, target_r: usize, target_c: usize) {
    ACTIVE_TABLE.with(|t| *t.borrow_mut() = Some(live.clone()));
    live.selected_cells.borrow_mut().clear();
    *live.anchor_cell.borrow_mut() = Some((target_r, target_c));
    apply_range_classes(live);
    let cells = live.cells.borrow();
    if let Some(row) = cells.get(target_r)
        && let Some(buf) = row.get(target_c)
        && let Some(child) = live.grid.child_at(target_c as i32, target_r as i32)
    {
        let end = buf.end_iter();
        buf.place_cursor(&end);
        let saved_vf = preserve_scroll_value(&child);
        child.grab_focus();
        restore_scroll_value(saved_vf);
        ACTIVE_CELL_BUFFER.with(|c| *c.borrow_mut() = Some(buf.clone()));
        if let Ok(tv) = child.downcast::<TextView>() {
            ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = Some(tv));
        }
    }
}

fn preserve_scroll_value(widget: &impl IsA<gtk4::Widget>) -> Option<(gtk4::ScrolledWindow, f64)> {
    let mut cur = widget.parent();
    while let Some(w) = cur {
        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
            return Some((sw.clone(), sw.vadjustment().value()));
        }
        cur = w.parent();
    }
    None
}

fn restore_scroll_value(saved: Option<(gtk4::ScrolledWindow, f64)>) {
    if let Some((sw, val)) = saved {
        gtk4::glib::idle_add_local_once(move || {
            let vadj = sw.vadjustment();
            let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
            vadj.set_value(val.clamp(0.0, max_v));
        });
    }
}

fn wire_cell_nav(tv: &TextView, live: &LiveTable, r: usize, c: usize) {
    // Single click (250ms delay): selects cell; Ctrl/Shift: immediate; double click: cancels timer and edits text
    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let tv_c = tv.clone();
    let live_click = live.clone();
    click.connect_pressed(move |gesture, n_press, _, _| {
        let mods = gesture.current_event_state();
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);

        ACTIVE_TABLE.with(|t| *t.borrow_mut() = Some(live_click.clone()));
        // If this cell's TextView is already focused (editing text), let single clicks/drags
        // behave purely as text selection (like rename mode) without stealing focus or jumping scroll.
        if !ctrl && !shift && tv_c.is_focus() {
            ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = Some(tv_c.buffer()));
            ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = Some(tv_c.clone()));
            return;
        }
        // Avoid jumping the ScrolledWindow when focusing the table grid on click
        let saved_v = preserve_scroll_value(&live_click.grid);
        let _ = live_click.grid.grab_focus();
        restore_scroll_value(saved_v);
        if let Some(buf) = live_click
            .cells
            .borrow()
            .get(r)
            .and_then(|row| row.get(c))
            .cloned()
        {
            ACTIVE_CELL_BUFFER.with(|cb| *cb.borrow_mut() = Some(buf));
        }
        ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = Some(tv_c.clone()));

        // Cancel any pending global single-click timer from any cell
        PENDING_SINGLE_CLICK.with(|p| {
            if let Some(src_id) = p.borrow_mut().take() {
                src_id.remove();
            }
        });

        if n_press >= 2 && !ctrl && !shift {
            // Double click: clear selection and focus text directly
            live_click.selected_cells.borrow_mut().clear();
            *live_click.anchor_cell.borrow_mut() = Some((r, c));
            apply_range_classes(&live_click);
            gesture.set_state(gtk4::EventSequenceState::Claimed);

            let tv_focus = tv_c.clone();
            let saved_v2 = preserve_scroll_value(&tv_focus);
            gtk4::glib::idle_add_local_once(move || {
                tv_focus.grab_focus();
                restore_scroll_value(saved_v2);
            });
            return;
        }

        if ctrl {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            {
                let mut sel = live_click.selected_cells.borrow_mut();
                if !sel.remove(&(r, c)) {
                    sel.insert((r, c));
                }
            }
            *live_click.anchor_cell.borrow_mut() = Some((r, c));
            apply_range_classes(&live_click);
        } else if shift {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            let (ar, ac) = live_click.anchor_cell.borrow().unwrap_or((r, c));
            let (r0, r1) = (ar.min(r), ar.max(r));
            let (c0, c1) = (ac.min(c), ac.max(c));
            {
                let mut sel = live_click.selected_cells.borrow_mut();
                sel.clear();
                for rr in r0..=r1 {
                    for cc in c0..=c1 {
                        sel.insert((rr, cc));
                    }
                }
            }
            apply_range_classes(&live_click);
        } else {
            // Schedule a new single-click selection timer (skipped if user dragged to select text)
            let live_t = live_click.clone();
            let tv_t = tv_c.clone();
            let src_id = gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(250),
                move || {
                    PENDING_SINGLE_CLICK.with(|p| {
                        *p.borrow_mut() = None;
                    });
                    if tv_t.is_focus() || tv_t.buffer().has_selection() {
                        return;
                    }
                    {
                        let mut sel = live_t.selected_cells.borrow_mut();
                        sel.clear();
                        sel.insert((r, c));
                    }
                    *live_t.anchor_cell.borrow_mut() = Some((r, c));
                    apply_range_classes(&live_t);
                },
            );
            PENDING_SINGLE_CLICK.with(|p| {
                *p.borrow_mut() = Some(src_id);
            });
        }
    });
    tv.add_controller(click);

    // Spreadsheet-style keyboard navigation
    let key_ctrl = gtk4::EventControllerKey::new();
    key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let live_c = live.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        let (rows_len, cols_len) = {
            let cells = live_c.cells.borrow();
            (cells.len(), cells.first().map(|row| row.len()).unwrap_or(0))
        };
        if rows_len == 0 || cols_len == 0 {
            return gtk4::glib::Propagation::Proceed;
        }
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        if ctrl {
            if matches!(key, gtk4::gdk::Key::v | gtk4::gdk::Key::V)
                && !mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK)
                && !mods.contains(gtk4::gdk::ModifierType::ALT_MASK)
            {
                let target_buf = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned();
                if let (Some(buf_p), Some(display)) = (target_buf, gtk4::gdk::Display::default()) {
                    display.clipboard().read_text_async(
                        None::<&gtk4::gio::Cancellable>,
                        move |res| {
                            if let Ok(Some(text)) = res {
                                let text_str = text.to_string();
                                if let Some(blocks) = super::get_shared_rich_clipboard(&text_str) {
                                    super::insert_blocks_at_cursor(&buf_p, &blocks);
                                } else {
                                    buf_p.begin_user_action();
                                    if let Some((mut s, mut e)) = buf_p.selection_bounds() {
                                        buf_p.delete(&mut s, &mut e);
                                    }
                                    buf_p.insert_at_cursor(&text_str);
                                    buf_p.end_user_action();
                                }
                                notify_table_changed();
                            }
                        },
                    );
                    return gtk4::glib::Propagation::Stop;
                }
            }
            let tag_opt = match key {
                gtk4::gdk::Key::b | gtk4::gdk::Key::B => Some("bold"),
                gtk4::gdk::Key::i | gtk4::gdk::Key::I => Some("italic"),
                gtk4::gdk::Key::u | gtk4::gdk::Key::U => Some("underline"),
                _ => None,
            };
            if let Some(tag_name) = tag_opt {
                let target_buf = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned();
                if let Some(buf) = target_buf {
                    let cur = if let Some((s, _e)) = buf.selection_bounds() {
                        s.tags()
                            .iter()
                            .any(|t| t.name().as_deref() == Some(tag_name))
                    } else {
                        buf.iter_at_offset(buf.cursor_position())
                            .tags()
                            .iter()
                            .any(|t| t.name().as_deref() == Some(tag_name))
                    };
                    let next = super::toggle_inline_tag_state(&buf, tag_name, cur);
                    ACTIVE_CELL_FORMAT.with(|f| {
                        let mut state = f.borrow().unwrap_or((false, false, false, false));
                        match tag_name {
                            "bold" => state.0 = next,
                            "italic" => state.1 = next,
                            "underline" => state.2 = next,
                            "strikethrough" => state.3 = next,
                            _ => {}
                        }
                        *f.borrow_mut() = Some(state);
                    });
                    notify_cell_format_changed(&buf);
                }
                return gtk4::glib::Propagation::Stop;
            }
        }
        if shift && !ctrl {
            let delta = match key {
                gtk4::gdk::Key::Left => Some((0isize, -1isize)),
                gtk4::gdk::Key::Right => Some((0isize, 1isize)),
                gtk4::gdk::Key::Up => Some((-1isize, 0isize)),
                gtk4::gdk::Key::Down => Some((1isize, 0isize)),
                _ => None,
            };
            if let Some((dr, dc)) = delta {
                let has_cell_sel = !live_c.selected_cells.borrow().is_empty();
                if !has_cell_sel {
                    return gtk4::glib::Propagation::Proceed;
                }
                let (anchor_r, anchor_c) = live_c.anchor_cell.borrow().unwrap_or((r, c));
                let next_r = (r as isize + dr).clamp(0, rows_len as isize - 1) as usize;
                let next_c = (c as isize + dc).clamp(0, cols_len as isize - 1) as usize;
                let (r0, r1_) = (anchor_r.min(next_r), anchor_r.max(next_r));
                let (c0, c1_) = (anchor_c.min(next_c), anchor_c.max(next_c));
                {
                    let mut sel = live_c.selected_cells.borrow_mut();
                    sel.clear();
                    for rr in r0..=r1_ {
                        for cc in c0..=c1_ {
                            sel.insert((rr, cc));
                        }
                    }
                }
                ACTIVE_TABLE.with(|t| *t.borrow_mut() = Some(live_c.clone()));
                apply_range_classes(&live_c);
                return gtk4::glib::Propagation::Stop;
            }
        }
        if !ctrl && !shift && matches!(key, gtk4::gdk::Key::BackSpace | gtk4::gdk::Key::Delete) {
            let target_buf = live_c
                .cells
                .borrow()
                .get(r)
                .and_then(|row| row.get(c))
                .cloned();
            if let Some(cell_buf) = target_buf
                && cell_buf.has_selection()
                && let Some((mut s, mut e)) = cell_buf.selection_bounds()
            {
                cell_buf.begin_user_action();
                cell_buf.delete(&mut s, &mut e);
                cell_buf.end_user_action();
                notify_table_changed();
                return gtk4::glib::Propagation::Stop;
            }
            let selected = live_c.selected_cells.borrow().clone();
            if !selected.is_empty() {
                if key == gtk4::gdk::Key::Delete {
                    ACTIVE_TABLE.with(|t| *t.borrow_mut() = Some(live_c.clone()));
                    if delete_selected_cells() {
                        return gtk4::glib::Propagation::Stop;
                    }
                } else {
                    let rows_buf = live_c.cells.borrow();
                    for (sr, sc) in selected {
                        if let Some(cell_buf) = rows_buf.get(sr).and_then(|row| row.get(sc)) {
                            cell_buf.begin_user_action();
                            let mut s = cell_buf.start_iter();
                            let mut e = cell_buf.end_iter();
                            cell_buf.delete(&mut s, &mut e);
                            cell_buf.end_user_action();
                        }
                    }
                    notify_table_changed();
                    return gtk4::glib::Propagation::Stop;
                }
            }
            return gtk4::glib::Propagation::Proceed;
        }
        match key {
            gtk4::gdk::Key::Right if !shift && !ctrl => {
                if let Some(buf) = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned()
                    && !buf.has_selection()
                    && buf.cursor_position() >= buf.end_iter().offset()
                {
                    if c + 1 < cols_len {
                        focus_cell_at(&live_c, r, c + 1);
                        return gtk4::glib::Propagation::Stop;
                    } else if r + 1 < rows_len {
                        focus_cell_at(&live_c, r + 1, 0);
                        return gtk4::glib::Propagation::Stop;
                    }
                }
                gtk4::glib::Propagation::Proceed
            }
            gtk4::gdk::Key::Left if !shift && !ctrl => {
                if let Some(buf) = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned()
                    && !buf.has_selection()
                    && buf.cursor_position() == 0
                {
                    if c > 0 {
                        focus_cell_at(&live_c, r, c - 1);
                        return gtk4::glib::Propagation::Stop;
                    } else if r > 0 {
                        focus_cell_at(&live_c, r - 1, cols_len - 1);
                        return gtk4::glib::Propagation::Stop;
                    }
                }
                gtk4::glib::Propagation::Proceed
            }
            gtk4::gdk::Key::Down if !shift && !ctrl => {
                if let Some(buf) = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned()
                {
                    let cur_line = buf.iter_at_offset(buf.cursor_position()).line();
                    if cur_line + 1 >= buf.line_count() && r + 1 < rows_len {
                        focus_cell_at(&live_c, r + 1, c);
                        return gtk4::glib::Propagation::Stop;
                    }
                }
                gtk4::glib::Propagation::Proceed
            }
            gtk4::gdk::Key::Up if !shift && !ctrl => {
                if let Some(buf) = live_c
                    .cells
                    .borrow()
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned()
                {
                    let cur_line = buf.iter_at_offset(buf.cursor_position()).line();
                    if cur_line == 0 && r > 0 {
                        focus_cell_at(&live_c, r - 1, c);
                        return gtk4::glib::Propagation::Stop;
                    }
                }
                gtk4::glib::Propagation::Proceed
            }
            gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter => {
                if shift {
                    // Shift+Enter inserts a newline inside the cell
                    return gtk4::glib::Propagation::Proceed;
                }
                if r + 1 < rows_len {
                    focus_cell_at(&live_c, r + 1, c);
                }
                gtk4::glib::Propagation::Stop
            }
            gtk4::gdk::Key::Tab => {
                if shift {
                    if c > 0 {
                        focus_cell_at(&live_c, r, c - 1);
                    } else if r > 0 {
                        focus_cell_at(&live_c, r - 1, cols_len - 1);
                    }
                } else if c + 1 < cols_len {
                    focus_cell_at(&live_c, r, c + 1);
                } else if r + 1 < rows_len {
                    focus_cell_at(&live_c, r + 1, 0);
                }
                gtk4::glib::Propagation::Stop
            }
            gtk4::gdk::Key::ISO_Left_Tab => {
                if c > 0 {
                    focus_cell_at(&live_c, r, c - 1);
                } else if r > 0 {
                    focus_cell_at(&live_c, r - 1, cols_len - 1);
                }
                gtk4::glib::Propagation::Stop
            }
            _ => gtk4::glib::Propagation::Proceed,
        }
    });
    tv.add_controller(key_ctrl);
}

/// Clears any visual selection across all live table cells except `keep_buf`.
pub fn clear_other_cell_selections(keep_buf: Option<&TextBuffer>) {
    LIVE_TABLES.with(|m| {
        for live in m.borrow().values() {
            let cells = live.cells.borrow();
            for row in cells.iter() {
                for buf in row.iter() {
                    if let Some(keep) = keep_buf
                        && buf == keep
                    {
                        continue;
                    }
                    let cursor = buf.iter_at_offset(buf.cursor_position());
                    buf.select_range(&cursor, &cursor);
                }
            }
        }
    });
}

thread_local! {
    static ACTIVE_CELL_FORMAT: RefCell<Option<(bool, bool, bool, bool)>> = const { RefCell::new(None) };
}

/// Mirrors the toolbar's current inline formatting state (bold, italic, underline, strikethrough)
/// so newly typed characters inside table cells inherit active shortcuts.
pub fn set_active_cell_format(bold: bool, italic: bool, underline: bool, strikethrough: bool) {
    ACTIVE_CELL_FORMAT.with(|f| *f.borrow_mut() = Some((bold, italic, underline, strikethrough)));
}

fn wire_cell_typing_format(_buf: &TextBuffer) {
    // Formatting on typing is inherited from the preceding character in make_cell_view
    // and synced via cursor_position_notify, so shortcuts never lock stale state.
}

fn wire_cell_focus(tv: &TextView, buf: &TextBuffer) {
    let focus_ctrl = gtk4::EventControllerFocus::new();
    let b_enter = buf.clone();
    let tv_enter = tv.clone();
    focus_ctrl.connect_enter(move |_| {
        clear_other_cell_selections(Some(&b_enter));
        ACTIVE_CELL_BUFFER.with(|c| *c.borrow_mut() = Some(b_enter.clone()));
        ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = Some(tv_enter.clone()));
    });

    tv.add_controller(focus_ctrl);
}

fn anchor_key(anchor: &TextChildAnchor) -> usize {
    anchor.as_ptr() as usize
}

fn extract_selected_or_full(live: &LiveTable) -> (String, Block) {
    let rows_buf = live.cells.borrow();
    let sel = live.selected_cells.borrow();
    let total_r = rows_buf.len();
    let total_c = rows_buf.first().map(|r| r.len()).unwrap_or(0);

    let (min_r, max_r, min_c, max_c) = if sel.is_empty() || total_r == 0 || total_c == 0 {
        (0, total_r.saturating_sub(1), 0, total_c.saturating_sub(1))
    } else {
        let mut rmin = usize::MAX;
        let mut rmax = 0usize;
        let mut cmin = usize::MAX;
        let mut cmax = 0usize;
        for &(r, c) in sel.iter() {
            rmin = rmin.min(r);
            rmax = rmax.max(r);
            cmin = cmin.min(c);
            cmax = cmax.max(c);
        }
        (
            rmin,
            rmax.min(total_r.saturating_sub(1)),
            cmin,
            cmax.min(total_c.saturating_sub(1)),
        )
    };

    let mut data_rows = Vec::new();
    let mut plain_lines = Vec::new();
    for r in min_r..=max_r {
        if let Some(row) = rows_buf.get(r) {
            let mut row_cells = Vec::new();
            let mut plain_cols = Vec::new();
            for c in min_c..=max_c {
                if let Some(cell_buf) = row.get(c) {
                    let s = cell_buf.start_iter();
                    let e = cell_buf.end_iter();
                    let text = cell_buf.text(&s, &e, false).to_string();
                    plain_cols.push(text.clone());
                    let (align, spans) = serialize_cell_buffer(cell_buf);
                    row_cells.push(TableCell { align, spans });
                }
            }
            plain_lines.push(plain_cols.join("\t"));
            data_rows.push(row_cells);
        }
    }

    let plain = plain_lines.join("\n");
    let block = Block::Table {
        align: *live.align.borrow(),
        has_header: live.has_header,
        rows: data_rows,
    };
    (plain, block)
}

pub fn copy_selected_cells(cut: bool) -> bool {
    let Some(live) = ACTIVE_TABLE.with(|t| t.borrow().clone()) else {
        return false;
    };
    if live.selected_cells.borrow().is_empty() {
        return false;
    }
    let (plain, block) = extract_selected_or_full(&live);
    crate::buffer_adapter::set_shared_rich_clipboard(plain.clone(), vec![block]);
    if let Some(display) = gtk4::gdk::Display::default() {
        display.clipboard().set_text(&plain);
    }
    if cut {
        delete_selected_cells();
    }
    true
}

/// Clears text in the active cell's text selection (if any), or in all currently
/// selected cells, without deleting rows, columns, or the table.
pub fn clear_selected_cells() -> bool {
    if let Some(cell_buf) = ACTIVE_CELL_BUFFER.with(|b| b.borrow().clone())
        && cell_buf.has_selection()
        && let Some((mut s, mut e)) = cell_buf.selection_bounds()
    {
        cell_buf.begin_user_action();
        cell_buf.delete(&mut s, &mut e);
        cell_buf.end_user_action();
        notify_table_changed();
        return true;
    }
    let Some(live) = ACTIVE_TABLE.with(|t| t.borrow().clone()) else {
        return false;
    };
    let sel: Vec<(usize, usize)> = live.selected_cells.borrow().iter().copied().collect();
    if sel.is_empty() {
        return false;
    }
    let rows_buf = live.cells.borrow();
    for (r, c) in sel {
        if let Some(cell_buf) = rows_buf.get(r).and_then(|row| row.get(c)) {
            cell_buf.begin_user_action();
            let mut s = cell_buf.start_iter();
            let mut e = cell_buf.end_iter();
            cell_buf.delete(&mut s, &mut e);
            cell_buf.end_user_action();
        }
    }
    notify_table_changed();
    true
}

/// Clears text in every table anchored within the main buffer's selection (or current line),
/// keeping the table structure intact.
pub fn clear_tables_in_selection(main: &TextBuffer) -> bool {
    let (start_line, end_line) = if let Some((s, e)) = main.selection_bounds() {
        (s.line(), e.line())
    } else {
        let cur = main.iter_at_offset(main.cursor_position()).line();
        (cur, cur)
    };
    let mut cleared = false;
    for line in start_line..=end_line {
        let Some(mut iter) = main.iter_at_line(line) else {
            continue;
        };
        loop {
            if let Some(anchor) = iter.child_anchor()
                && is_table_anchor(&iter, main)
            {
                let key = anchor_key(&anchor);
                if let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) {
                    let rows_buf = live.cells.borrow();
                    for row in rows_buf.iter() {
                        for cell_buf in row.iter() {
                            cell_buf.begin_user_action();
                            let mut s = cell_buf.start_iter();
                            let mut e = cell_buf.end_iter();
                            cell_buf.delete(&mut s, &mut e);
                            cell_buf.end_user_action();
                        }
                    }
                    cleared = true;
                }
            }
            if iter.ends_line() || !iter.forward_char() {
                break;
            }
        }
    }
    if cleared {
        notify_table_changed();
    }
    cleared
}

/// Structurally deletes selected full table, full rows, or full columns without touching the clipboard.
/// For partial cell selections, clears text in the selected cells.
pub fn delete_selected_cells() -> bool {
    let Some(live) = ACTIVE_TABLE.with(|t| t.borrow().clone()) else {
        return false;
    };
    let sel: Vec<(usize, usize)> = live.selected_cells.borrow().iter().copied().collect();
    if sel.is_empty() {
        return false;
    }
    let mut need_rebuild = false;
    {
        let mut rows_buf = live.cells.borrow_mut();
        let total_r = rows_buf.len();
        let total_c = rows_buf.first().map(|r| r.len()).unwrap_or(0);

        if total_r > 0 && total_c > 0 {
            let mut full_rows: Vec<usize> = (0..total_r)
                .filter(|&r| (0..total_c).all(|c| sel.contains(&(r, c))))
                .collect();
            let mut full_cols: Vec<usize> = (0..total_c)
                .filter(|&c| (0..total_r).all(|r| sel.contains(&(r, c))))
                .collect();

            if full_rows.len() == total_r && full_cols.len() == total_c {
                let wrapper = live.wrapper.clone();
                let main_buf = wrapper
                    .parent()
                    .and_then(|p| p.downcast::<TextView>().ok())
                    .map(|tv| tv.buffer());
                drop(rows_buf);
                live.selected_cells.borrow_mut().clear();
                clear_active_table_state();
                if let Some(buf) = main_buf {
                    let wrapper_c = wrapper.clone();
                    gtk4::glib::idle_add_local_once(move || {
                        let mut iter = buf.start_iter();
                        loop {
                            if let Some(anchor) = iter.child_anchor()
                                && anchor.widgets().iter().any(|w| w == &wrapper_c)
                            {
                                let line = iter.line();
                                crate::buffer_adapter::delete_divider_line(&buf, line);
                                notify_table_changed();
                                break;
                            }
                            if !iter.forward_char() {
                                break;
                            }
                        }
                    });
                }
                return true;
            } else if !full_rows.is_empty() && full_rows.len() < total_r {
                full_rows.sort_unstable_by(|a, b| b.cmp(a));
                for r in full_rows {
                    rows_buf.remove(r);
                }
                need_rebuild = true;
            } else if !full_cols.is_empty() && full_cols.len() < total_c {
                full_cols.sort_unstable_by(|a, b| b.cmp(a));
                for row in rows_buf.iter_mut() {
                    for &c in &full_cols {
                        if c < row.len() {
                            row.remove(c);
                        }
                    }
                }
                need_rebuild = true;
            } else {
                for &(r, c) in &sel {
                    if let Some(cell_buf) = rows_buf.get(r).and_then(|row| row.get(c)) {
                        cell_buf.set_text("");
                    }
                }
            }
        }
    }

    if need_rebuild {
        live.selected_cells.borrow_mut().clear();
        rebuild_grid(&live);
    }
    notify_table_changed();
    true
}

/// Inserts a blank `rows x cols` table block at the current cursor position.
pub fn insert_table(buffer: &TextBuffer, rows: usize, cols: usize, at_end: bool) {
    let rows = rows.max(1);
    let cols = cols.max(1);
    let table_tag = buffer.tag_table().lookup("block:table");

    buffer.begin_user_action();
    let mut iter = if at_end {
        buffer.end_iter()
    } else {
        buffer.iter_at_offset(buffer.cursor_position())
    };
    if iter.line_offset() > 0 {
        buffer.insert(&mut iter, "\n");
    }
    let start_off = iter.offset();
    let anchor = buffer.create_child_anchor(&mut iter);
    if let Some(tag) = table_tag {
        let start = buffer.iter_at_offset(start_off);
        buffer.apply_tag(&tag, &start, &iter);
    }
    buffer.insert(&mut iter, "\n");
    buffer.end_user_action();

    let mut data_rows = Vec::with_capacity(rows);
    for _ in 0..rows {
        data_rows.push(vec![TableCell::default(); cols]);
    }
    let block = Block::Table {
        align: TextAlign::Left,
        has_header: false,
        rows: data_rows,
    };
    PENDING_TABLES.with(|p| p.borrow_mut().insert(anchor_key(&anchor), block));
}

thread_local! {
    static PENDING_TABLES: RefCell<HashMap<usize, Block>> = RefCell::new(HashMap::new());
}

/// Registers a `Block::Table` to be hydrated when `sync_table_widgets` runs for `anchor`.
pub fn register_table_block(anchor: &TextChildAnchor, block: Block) {
    PENDING_TABLES.with(|p| p.borrow_mut().insert(anchor_key(anchor), block));
}

/// Returns true if `anchor` belongs to a `block:table` line.
pub fn is_table_anchor(iter: &gtk4::TextIter, buffer: &TextBuffer) -> bool {
    if let Some(tag) = buffer.tag_table().lookup("block:table") {
        iter.has_tag(&tag)
    } else {
        false
    }
}

/// Serializes the live table attached to `anchor` back into a `Block::Table`.
pub fn save_table_at_anchor(anchor: &TextChildAnchor) -> Option<Block> {
    let key = anchor_key(anchor);
    if let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) {
        let align = *live.align.borrow();
        let cells = live.cells.borrow();
        let mut out_rows = Vec::with_capacity(cells.len());
        for row in cells.iter() {
            let mut out_row = Vec::with_capacity(row.len());
            for cell_buf in row.iter() {
                let (text_align, spans) = serialize_cell_buffer(cell_buf);
                out_row.push(TableCell {
                    align: text_align,
                    spans,
                });
            }
            out_rows.push(out_row);
        }
        return Some(Block::Table {
            align,
            has_header: live.has_header,
            rows: out_rows,
        });
    }
    PENDING_TABLES.with(|p| p.borrow().get(&key).cloned())
}

fn serialize_cell_buffer(buf: &TextBuffer) -> (TextAlign, Vec<Span>) {
    let blocks = super::save_buffer_to_blocks(buf);
    let mut out_align = TextAlign::Left;
    let mut align_set = false;
    let mut out_spans: Vec<Span> = Vec::new();
    for (idx, b) in blocks.into_iter().enumerate() {
        if let Block::Paragraph { align, spans } = b {
            if !align_set {
                out_align = align;
                align_set = true;
            }
            if idx > 0 && !out_spans.is_empty() {
                out_spans.push(Span {
                    text: "
"
                    .to_string(),
                    ..Default::default()
                });
            }
            out_spans.extend(spans);
        }
    }
    if !out_spans.is_empty() {
        return (out_align, out_spans);
    }
    let text = buf
        .text(&buf.start_iter(), &buf.end_iter(), false)
        .to_string();
    let spans = if text.is_empty() {
        Vec::new()
    } else {
        vec![Span {
            text,
            ..Default::default()
        }]
    };
    (out_align, spans)
}

/// Widest line of the cell in pixels, as GTK lays it out (size, bold, font and zoom).
fn content_width(tv: &TextView) -> i32 {
    let buf = tv.buffer();
    let mut widest = 0;
    for line in 0..buf.line_count() {
        let Some(start) = buf.iter_at_line(line) else {
            continue;
        };
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let width = tv.iter_location(&end).x() - tv.iter_location(&start).x();
        widest = widest.max(width.abs());
    }
    widest
}

fn fit_cell_width(tv: &TextView) {
    // Measure unwrapped width first; otherwise WordChar wraps at the current width
    // and prevents the cell from ever growing past 96px.
    tv.set_wrap_mode(gtk4::WrapMode::None);
    let padding = tv.left_margin() + tv.right_margin() + 4;
    let desired = (content_width(tv) + padding).max(96);

    // Clamp the cell width so the table never overflows the A4 page margin (`inner_width`).
    let mut max_cell_w = desired;
    if let Some(grid) = tv.parent().and_then(|p| p.downcast::<Grid>().ok()) {
        let mut my_col = 0;
        let mut col_widths: std::collections::BTreeMap<i32, i32> =
            std::collections::BTreeMap::new();
        let mut child = grid.first_child();
        while let Some(w) = child {
            child = w.next_sibling();
            if let Ok(cell_tv) = w.downcast::<TextView>() {
                let (col, _, _, _) = grid.query_child(&cell_tv);
                if &cell_tv == tv {
                    my_col = col;
                } else {
                    let cw = cell_tv.width_request().max(96);
                    col_widths
                        .entry(col)
                        .and_modify(|v| *v = (*v).max(cw))
                        .or_insert(cw);
                }
            }
        }
        // Find the table wrapper box whose `width_request` holds `inner_width`.
        let mut cur = grid.parent();
        while let Some(node) = cur {
            if let Ok(b) = node.clone().downcast::<GtkBox>()
                && b.width_request() >= 240
            {
                // Reserve space for the 3-dot button, grid borders, column spacing, and hyphenation overhang.
                let grid_overhead = (col_widths.len() as i32) + 4;
                let menu_reserve = 52 + grid_overhead;
                let page_budget = (b.width_request() - menu_reserve).max(96);
                let other_cols: i32 = col_widths
                    .iter()
                    .filter(|(c, _)| **c != my_col)
                    .map(|(_, w)| *w)
                    .sum();
                max_cell_w = (page_budget - other_cols).max(96);
                break;
            }
            cur = node.parent();
        }
    }

    if desired > max_cell_w {
        tv.set_width_request(max_cell_w);
        tv.set_wrap_mode(gtk4::WrapMode::WordChar);
    } else {
        tv.set_width_request(desired);
        tv.set_wrap_mode(gtk4::WrapMode::None);
    }
}

/// Fits the cell width to its text. Waits for the second frame: tag signals fire
/// before the tag is applied, and a zoom font change is only restyled on the next frame.
fn schedule_fit_width(tv: &TextView) {
    let frames = std::cell::Cell::new(0);
    tv.add_tick_callback(move |tv, _| {
        frames.set(frames.get() + 1);
        if frames.get() < 2 {
            return gtk4::glib::ControlFlow::Continue;
        }
        fit_cell_width(tv);
        gtk4::glib::ControlFlow::Break
    });
}

thread_local! {
    static RELAYOUT_PENDING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Returns `true` while one or more tables are settling their initial layout frames.
pub fn is_relayouting() -> bool {
    RELAYOUT_PENDING.with(|c| c.get() > 0)
}

/// Coordinates initial table sizing, main TextView relayout, and visibility reveal
/// in a single FrameClock callback so the table and caret settle without racing.
fn schedule_table_fit_and_reveal(outer: &GtkBox, grid: &Grid, main_tv: &TextView) {
    RELAYOUT_PENDING.with(|c| c.set(c.get() + 1));
    outer.set_opacity(0.0);
    let frames = std::cell::Cell::new(0);
    let grid_c = grid.clone();
    let tv_relayout = main_tv.clone();
    outer.add_tick_callback(move |w, _| {
        let f = frames.get() + 1;
        frames.set(f);
        if f < 2 {
            return gtk4::glib::ControlFlow::Continue;
        }
        if f == 2 {
            let mut child = grid_c.first_child();
            while let Some(node) = child {
                child = node.next_sibling();
                if let Ok(cell_tv) = node.downcast::<TextView>() {
                    fit_cell_width(&cell_tv);
                }
            }
            return gtk4::glib::ControlFlow::Continue;
        }
        if f == 3 {
            // Run the line-height invalidation one frame AFTER fit_cell_width so GtkTextView
            // sees the final table height when recalculating caret Y below the anchor.
            let p = tv_relayout.pixels_below_lines();
            tv_relayout.set_pixels_below_lines(p + 1);
            tv_relayout.set_pixels_below_lines(p);
            tv_relayout.queue_resize();
            return gtk4::glib::ControlFlow::Continue;
        }
        RELAYOUT_PENDING.with(|c| c.set(c.get().saturating_sub(1)));
        tv_relayout.reset_cursor_blink();
        tv_relayout.queue_draw();
        w.set_opacity(1.0);
        gtk4::glib::ControlFlow::Break
    });
}

fn bind_auto_width(tv: &TextView, buf: &TextBuffer) {
    let weak = tv.downgrade();
    let pending_notify = Rc::new(RefCell::new(false));
    let update = move || {
        if let Some(tv) = weak.upgrade() {
            schedule_fit_width(&tv);
        }
    };
    let schedule_notify = {
        let pending = Rc::clone(&pending_notify);
        move || {
            if *pending.borrow() {
                return;
            }
            *pending.borrow_mut() = true;
            let pending_c = Rc::clone(&pending);
            gtk4::glib::idle_add_local_once(move || {
                *pending_c.borrow_mut() = false;
                notify_table_changed();
            });
        }
    };
    let update_changed = update.clone();
    let notify_changed = schedule_notify.clone();
    buf.connect_changed(move |_| {
        update_changed();
        notify_changed();
    });
    let update_tag_apply = update.clone();
    let notify_tag_apply = schedule_notify.clone();
    buf.connect_apply_tag(move |_, _, _, _| {
        update_tag_apply();
        notify_tag_apply();
    });
    let update_tag_remove = update.clone();
    let notify_tag_remove = schedule_notify;
    buf.connect_remove_tag(move |_, _, _, _| {
        update_tag_remove();
        notify_tag_remove();
    });
    let tv_j = tv.clone();
    let buf_j = buf.clone();
    let sync_just = Rc::new(move || {
        let j = match super::current_line_alignment(&buf_j) {
            TextAlign::Left => Justification::Left,
            TextAlign::Center => Justification::Center,
            TextAlign::Right => Justification::Right,
            TextAlign::Justify => Justification::Fill,
        };
        tv_j.set_justification(j);
    });
    let sj_apply = sync_just.clone();
    buf.connect_apply_tag(move |_, tag, _, _| {
        if tag.name().is_some_and(|n| n.starts_with("align:")) {
            sj_apply();
        }
    });
    let sj_remove = sync_just.clone();
    buf.connect_remove_tag(move |_, tag, _, _| {
        if tag.name().is_some_and(|n| n.starts_with("align:")) {
            sj_remove();
        }
    });
    sync_just();
    tv.connect_map(move |_| update());
    schedule_fit_width(tv);
}

fn apply_table_alignment(wrapper: &GtkBox, grid: &Grid, align: TextAlign, inner_width: i32) {
    let width = inner_width.max(240);
    let set_cells_expand = |expand: bool| {
        let mut child = grid.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if widget.is::<TextView>() {
                widget.set_hexpand(expand);
            }
        }
    };
    wrapper.set_width_request(width);
    wrapper.set_halign(Align::Fill);
    wrapper.set_hexpand(true);
    let inner = wrapper.first_child();
    if let Some(ref box_inner) = inner {
        box_inner.set_hexpand(true);
    }
    match align {
        TextAlign::Left => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Start);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Center => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Center);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Right => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::End);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Justify => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Fill);
            }
            grid.set_hexpand(true);
            grid.set_halign(Align::Fill);
            set_cells_expand(true);
        }
    }
}

fn make_cell_view(parent_table: &gtk4::TextTagTable, cell: &TableCell) -> (TextBuffer, TextView) {
    let buf = TextBuffer::new(Some(parent_table));
    let mut iter = buf.start_iter();
    if !cell.spans.is_empty() {
        super::insert_spans(&buf, &mut iter, &cell.spans);
    }
    if cell.align != TextAlign::Left {
        super::apply_alignment(&buf, cell.align);
    }
    buf.connect_cursor_position_notify(|b| {
        if super::is_loading_buffer() || IS_TYPING_IN_CELL.with(|f| f.get()) {
            return;
        }
        notify_cell_format_changed(b);
    });
    buf.connect_insert_text(|b, loc, text| {
        if super::is_loading_buffer() || text.is_empty() {
            return;
        }
        let char_len = text.chars().count() as i32;
        if char_len > 1 {
            // Preserve rich-text tags from paste/multi-char inserts untouched.
            return;
        }
        let start_off = loc.offset();
        let active = ACTIVE_CELL_FORMAT.with(|f| *f.borrow());
        let tags_to_apply: Vec<gtk4::TextTag> = if start_off > 0 {
            b.iter_at_offset(start_off - 1).tags()
        } else {
            loc.tags()
        };
        IS_TYPING_IN_CELL.with(|f| f.set(true));
        let b_c = b.clone();
        gtk4::glib::idle_add_local_once(move || {
            let max_off = b_c.end_iter().offset();
            let s_off = start_off.clamp(0, max_off);
            let e_off = (start_off + char_len).clamp(0, max_off);
            if e_off > s_off {
                let s = b_c.iter_at_offset(s_off);
                let e = b_c.iter_at_offset(e_off);
                if let Some((bold, italic, underline, strikethrough)) = active {
                    let tt = b_c.tag_table();
                    for (name, on) in [
                        ("bold", bold),
                        ("italic", italic),
                        ("underline", underline),
                        ("strikethrough", strikethrough),
                    ] {
                        if on && let Some(tag) = tt.lookup(name) {
                            b_c.apply_tag(&tag, &s, &e);
                        }
                    }
                }
                for tag in &tags_to_apply {
                    if !matches!(
                        tag.name().as_deref(),
                        Some("bold" | "italic" | "underline" | "strikethrough")
                    ) {
                        b_c.apply_tag(tag, &s, &e);
                    }
                }
            }
            IS_TYPING_IN_CELL.with(|f| f.set(false));
        });
    });
    let justification = match cell.align {
        TextAlign::Left => Justification::Left,
        TextAlign::Center => Justification::Center,
        TextAlign::Right => Justification::Right,
        TextAlign::Justify => Justification::Fill,
    };
    let tv = TextView::builder()
        .buffer(&buf)
        .wrap_mode(WrapMode::None)
        .justification(justification)
        .hexpand(false)
        .vexpand(false)
        .editable(true)
        .can_focus(true)
        .focusable(true)
        .cursor_visible(true)
        .width_request(96)
        .height_request(32)
        .left_margin(8)
        .right_margin(8)
        .top_margin(6)
        .bottom_margin(6)
        .css_classes(["folium-table-cell"])
        .build();
    tv.buffer().set_enable_undo(false);
    bind_auto_width(&tv, &buf);

    wire_cell_focus(&tv, &buf);
    wire_cell_typing_format(&buf);
    (buf, tv)
}

fn rebuild_grid(live: &LiveTable) {
    while let Some(child) = live.grid.first_child() {
        live.grid.remove(&child);
    }
    let cells = live.cells.borrow();
    for (r, row) in cells.iter().enumerate() {
        for (c, buf) in row.iter().enumerate() {
            let tv = TextView::builder()
                .buffer(buf)
                .wrap_mode(WrapMode::None)
                .editable(true)
                .can_focus(true)
                .focusable(true)
                .cursor_visible(true)
                .hexpand(false)
                .vexpand(false)
                .width_request(96)
                .height_request(32)
                .left_margin(8)
                .right_margin(8)
                .top_margin(6)
                .bottom_margin(6)
                .css_classes(["folium-table-cell"])
                .build();
            tv.buffer().set_enable_undo(false);
            bind_auto_width(&tv, buf);
            wire_cell_focus(&tv, buf);
            wire_cell_nav(&tv, live, r, c);
            live.grid.attach(&tv, c as i32, r as i32, 1, 1);
        }
    }
    apply_table_alignment(
        &live.wrapper,
        &live.grid,
        *live.align.borrow(),
        *live.inner_width.borrow(),
    );
}

thread_local! {
    static TABLE_CSS_LOADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ensure_table_css() {
    TABLE_CSS_LOADED.with(|loaded| {
        if loaded.get() {
            return;
        }
        let Some(display) = gtk4::gdk::Display::default() else {
            return;
        };
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(
            r#"
.folium-table-grid {
    background-color: rgba(255, 255, 255, 0.14);
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 6px;
    padding: 0px;
}
.folium-table-cell {
    background-color: #1f1f1f;
    border: none;
    border-radius: 0px;
}
.folium-table-cell:focus-within {
    background-color: #28282c;
}
.folium-table-cell text {
    background-color: transparent;
    color: #f6f5f4;
}
.folium-table-cell text selection,
.folium-table-cell text selection:focus {
    background-color: alpha(@accent_bg_color, 0.55);
    color: @accent_fg_color;
}
.folium-table-cell.folium-table-cell-selected,
.folium-table-cell.folium-table-cell-selected:focus-within {
    background-color: alpha(@accent_bg_color, 0.35);
}
.folium-table-menu {
    opacity: 0.65;
}
.folium-table-menu:hover {
    opacity: 1.0;
}
"#,
        );
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
        loaded.set(true);
    });
}

/// Updates changed cell buffers in place when both blocks are tables with identical dimensions.
/// Returns `false` if the table must be recreated (dimension mismatch or missing live widget).
pub fn patch_table_cells_in_place(
    anchor: &gtk4::TextChildAnchor,
    old_block: &Block,
    new_block: &Block,
) -> bool {
    let (
        Block::Table {
            rows: old_rows,
            align: old_align,
            ..
        },
        Block::Table {
            rows: new_rows,
            align: new_align,
            ..
        },
    ) = (old_block, new_block)
    else {
        return false;
    };

    if old_rows.len() != new_rows.len()
        || old_rows
            .iter()
            .zip(new_rows.iter())
            .any(|(a, b)| a.len() != b.len())
    {
        return false;
    }

    let key = anchor_key(anchor);
    let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) else {
        return false;
    };

    if old_align != new_align {
        *live.align.borrow_mut() = *new_align;
        let iw = *live.inner_width.borrow();
        apply_table_alignment(&live.wrapper, &live.grid, *new_align, iw);
    }

    let cells = live.cells.borrow();
    for (r, (o_row, n_row)) in old_rows.iter().zip(new_rows.iter()).enumerate() {
        for (c, (o_cell, n_cell)) in o_row.iter().zip(n_row.iter()).enumerate() {
            if o_cell != n_cell
                && let Some(buf) = cells.get(r).and_then(|row| row.get(c))
            {
                let mut s = buf.start_iter();
                let mut e = buf.end_iter();
                buf.delete(&mut s, &mut e);
                let mut iter = buf.start_iter();
                super::insert_spans(buf, &mut iter, &n_cell.spans);
            }
        }
    }
    true
}

/// Attaches interactive table widgets to any `block:table` anchors in `text_view`.
pub fn sync_table_widgets(text_view: &TextView, inner_width: i32) {
    ensure_table_css();
    let buffer = text_view.buffer();
    let tag_table = buffer.tag_table();
    let mut iter = buffer.start_iter();
    loop {
        if let Some(anchor) = iter.child_anchor()
            && is_table_anchor(&iter, &buffer)
        {
            let key = anchor_key(&anchor);
            if anchor.widgets().is_empty() {
                let block = PENDING_TABLES
                    .with(|p| p.borrow_mut().remove(&key))
                    .unwrap_or_else(|| Block::Table {
                        align: TextAlign::Left,
                        has_header: false,
                        rows: vec![
                            vec![TableCell::default(); 3],
                            vec![TableCell::default(); 3],
                            vec![TableCell::default(); 3],
                        ],
                    });
                let (init_align, has_header, init_rows) = match block {
                    Block::Table {
                        align,
                        has_header,
                        rows,
                    } => (align, has_header, rows),
                    _ => continue,
                };

                let outer = GtkBox::builder()
                    .orientation(Orientation::Horizontal)
                    .spacing(4)
                    .margin_top(0)
                    .margin_bottom(0)
                    .build();

                let grid = Grid::builder()
                    .column_spacing(1)
                    .row_spacing(1)
                    .column_homogeneous(false)
                    .row_homogeneous(false)
                    .overflow(gtk4::Overflow::Hidden)
                    .css_classes(["folium-table-grid"])
                    .build();

                let mut live_cells: Vec<Vec<TextBuffer>> = Vec::new();
                for (r, row) in init_rows.iter().enumerate() {
                    let mut buf_row = Vec::new();
                    for (c, cell) in row.iter().enumerate() {
                        let (cbuf, ctv) = make_cell_view(&tag_table, cell);
                        grid.attach(&ctv, c as i32, r as i32, 1, 1);
                        buf_row.push(cbuf);
                    }
                    live_cells.push(buf_row);
                }

                let align_rc = Rc::new(RefCell::new(init_align));
                let cells_rc = Rc::new(RefCell::new(live_cells));
                let iw_rc = Rc::new(RefCell::new(inner_width));

                // Floating 3-dots menu button using native PopoverMenu with stacked submenus
                let menu_model = gtk4::gio::Menu::new();
                let add_sub = gtk4::gio::Menu::new();
                add_sub.append(Some(&tr("table.row")), Some("tbl.add_row"));
                add_sub.append(Some(&tr("table.col")), Some("tbl.add_col"));
                menu_model.append_submenu(Some(&tr("table.add")), &add_sub);

                let rem_sub = gtk4::gio::Menu::new();
                rem_sub.append(Some(&tr("table.row")), Some("tbl.rem_row"));
                rem_sub.append(Some(&tr("table.col")), Some("tbl.rem_col"));
                menu_model.append_submenu(Some(&tr("table.remove")), &rem_sub);

                let align_sub = gtk4::gio::Menu::new();
                align_sub.append(Some(&tr("toolbar.align_left")), Some("tbl.align_left"));
                align_sub.append(Some(&tr("toolbar.align_center")), Some("tbl.align_center"));
                align_sub.append(Some(&tr("toolbar.align_right")), Some("tbl.align_right"));
                align_sub.append(
                    Some(&tr("toolbar.align_justify")),
                    Some("tbl.align_justify"),
                );
                menu_model.append_submenu(Some(&tr("toolbar.align")), &align_sub);
                let clip_sec = gtk4::gio::Menu::new();
                let copy_item = gtk4::gio::MenuItem::new(Some(&tr("table.copy")), Some("tbl.copy"));
                copy_item.set_attribute_value("accel", Some(&"<Control>c".to_variant()));
                clip_sec.append_item(&copy_item);
                let cut_item = gtk4::gio::MenuItem::new(Some(&tr("table.cut")), Some("tbl.cut"));
                cut_item.set_attribute_value("accel", Some(&"<Control>x".to_variant()));
                clip_sec.append_item(&cut_item);
                menu_model.append_section(None, &clip_sec);

                let del_sec = gtk4::gio::Menu::new();
                let del_item =
                    gtk4::gio::MenuItem::new(Some(&tr("table.delete")), Some("tbl.delete"));
                del_item.set_attribute_value("accel", Some(&"Delete".to_variant()));
                del_sec.append_item(&del_item);
                menu_model.append_section(None, &del_sec);

                let menu_pop = gtk4::PopoverMenu::from_model(Some(&menu_model));
                menu_pop.set_autohide(true);
                menu_pop.set_has_arrow(false);
                menu_pop.set_cascade_popdown(false);
                menu_pop.set_offset(0, 2);
                menu_pop.add_css_class("folium-menu");
                menu_pop.set_position(gtk4::PositionType::Bottom);

                let menu_btn = MenuButton::builder()
                    .icon_name("view-more-symbolic")
                    .css_classes(["flat", "circular", "folium-table-menu"])
                    .valign(Align::Start)
                    .focus_on_click(false)
                    .can_focus(false)
                    .popover(&menu_pop)
                    .build();

                // Keep the popover transparent on the initial map frame so Wayland finishes
                // anchoring it before it becomes visible (prevents flashing at (0, 0)).
                {
                    let pop_c = menu_pop.clone();
                    menu_pop.connect_show(move |_| {
                        pop_c.set_opacity(0.0);
                        let pop_re = pop_c.clone();
                        let frames = std::cell::Cell::new(0);
                        pop_re.add_tick_callback(move |p, _| {
                            frames.set(frames.get() + 1);
                            if frames.get() < 2 {
                                return gtk4::glib::ControlFlow::Continue;
                            }
                            p.set_opacity(1.0);
                            gtk4::glib::ControlFlow::Break
                        });
                    });
                }

                // Prevent the ScrolledWindow from jumping when the popover opens/closes
                let saved_scroll = Rc::new(std::cell::Cell::new(None::<f64>));
                {
                    let btn_c = menu_btn.clone();
                    let saved_c = Rc::clone(&saved_scroll);
                    menu_pop.connect_show(move |_| {
                        let mut cur = btn_c.parent();
                        while let Some(w) = cur {
                            if let Some(sw) = w.downcast_ref::<gtk4::ScrolledWindow>() {
                                let val = sw.vadjustment().value();
                                saved_c.set(Some(val));
                                let sw_c = sw.clone();
                                gtk4::glib::idle_add_local_once(move || {
                                    sw_c.vadjustment().set_value(val);
                                });
                                break;
                            }
                            cur = w.parent();
                        }
                    });
                }
                {
                    let btn_c = menu_btn.clone();
                    let saved_c = Rc::clone(&saved_scroll);
                    menu_pop.connect_closed(move |_| {
                        if let Some(val) = saved_c.take() {
                            let mut cur = btn_c.parent();
                            while let Some(w) = cur {
                                if let Some(sw) = w.downcast_ref::<gtk4::ScrolledWindow>() {
                                    let sw_c = sw.clone();
                                    gtk4::glib::idle_add_local_once(move || {
                                        sw_c.vadjustment().set_value(val);
                                    });
                                    break;
                                }
                                cur = w.parent();
                            }
                        }
                    });
                }

                let inner = GtkBox::builder()
                    .orientation(Orientation::Horizontal)
                    .spacing(4)
                    .build();
                inner.append(&grid);
                inner.append(&menu_btn);
                outer.append(&inner);

                let live = LiveTable {
                    selected_cells: Rc::new(RefCell::new(HashSet::new())),
                    anchor_cell: Rc::new(RefCell::new(None)),
                    align: Rc::clone(&align_rc),
                    has_header,
                    cells: Rc::clone(&cells_rc),
                    wrapper: outer.clone(),
                    grid: grid.clone(),
                    inner_width: Rc::clone(&iw_rc),
                };
                apply_table_alignment(&outer, &grid, init_align, inner_width);

                let actions = gtk4::gio::SimpleActionGroup::new();

                for (act_name, target_align) in [
                    ("align_left", TextAlign::Left),
                    ("align_center", TextAlign::Center),
                    ("align_right", TextAlign::Right),
                    ("align_justify", TextAlign::Justify),
                ] {
                    let act = gtk4::gio::SimpleAction::new(act_name, None);
                    let l_clone = live.clone();
                    act.connect_activate(move |_, _| {
                        *l_clone.align.borrow_mut() = target_align;
                        apply_table_alignment(
                            &l_clone.wrapper,
                            &l_clone.grid,
                            target_align,
                            *l_clone.inner_width.borrow(),
                        );
                        notify_table_changed();
                    });
                    actions.add_action(&act);
                }

                let add_row_act = gtk4::gio::SimpleAction::new("add_row", None);
                {
                    let l_clone = live.clone();
                    let tt = tag_table.clone();
                    add_row_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            let cols = rows.first().map(|r| r.len()).unwrap_or(1);
                            let new_row = (0..cols).map(|_| TextBuffer::new(Some(&tt))).collect();
                            rows.push(new_row);
                        }
                        rebuild_grid(&l_clone);
                    });
                }
                actions.add_action(&add_row_act);

                let rem_row_act = gtk4::gio::SimpleAction::new("rem_row", None);
                {
                    let l_clone = live.clone();
                    rem_row_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            if rows.len() > 1 {
                                rows.pop();
                            }
                        }
                        rebuild_grid(&l_clone);
                    });
                }
                actions.add_action(&rem_row_act);

                let add_col_act = gtk4::gio::SimpleAction::new("add_col", None);
                {
                    let l_clone = live.clone();
                    let tt = tag_table.clone();
                    add_col_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            for r in rows.iter_mut() {
                                r.push(TextBuffer::new(Some(&tt)));
                            }
                        }
                        rebuild_grid(&l_clone);
                    });
                }
                actions.add_action(&add_col_act);

                let rem_col_act = gtk4::gio::SimpleAction::new("rem_col", None);
                {
                    let l_clone = live.clone();
                    rem_col_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            for r in rows.iter_mut() {
                                if r.len() > 1 {
                                    r.pop();
                                }
                            }
                        }
                        rebuild_grid(&l_clone);
                    });
                }
                actions.add_action(&rem_col_act);

                let copy_act = gtk4::gio::SimpleAction::new("copy", None);
                {
                    let l_clone = live.clone();
                    copy_act.connect_activate(move |_, _| {
                        let (plain, block) = extract_selected_or_full(&l_clone);
                        crate::buffer_adapter::set_shared_rich_clipboard(
                            plain.clone(),
                            vec![block],
                        );
                        if let Some(display) = gtk4::gdk::Display::default() {
                            display.clipboard().set_text(&plain);
                        }
                    });
                }
                actions.add_action(&copy_act);

                let cut_act = gtk4::gio::SimpleAction::new("cut", None);
                {
                    let l_clone = live.clone();
                    let buf_c = buffer.clone();
                    let anchor_c = anchor.clone();
                    cut_act.connect_activate(move |_, _| {
                        let (plain, block) = extract_selected_or_full(&l_clone);
                        crate::buffer_adapter::set_shared_rich_clipboard(
                            plain.clone(),
                            vec![block],
                        );
                        if let Some(display) = gtk4::gdk::Display::default() {
                            display.clipboard().set_text(&plain);
                        }
                        let is_empty_sel = l_clone.selected_cells.borrow().is_empty();
                        if is_empty_sel {
                            ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = None);
                            ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
                            let mut start = buf_c.iter_at_child_anchor(&anchor_c);
                            let mut end = start;
                            end.forward_char();
                            buf_c.delete(&mut start, &mut end);
                        } else {
                            let sel = l_clone.selected_cells.borrow();
                            let rows_buf = l_clone.cells.borrow();
                            for &(r, c) in sel.iter() {
                                if let Some(cell_buf) = rows_buf.get(r).and_then(|row| row.get(c)) {
                                    cell_buf.set_text("");
                                }
                            }
                        }
                    });
                }
                actions.add_action(&cut_act);

                let del_act = gtk4::gio::SimpleAction::new("delete", None);
                {
                    let buf_c = buffer.clone();
                    let anchor_c = anchor.clone();
                    del_act.connect_activate(move |_, _| {
                        ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = None);
                        ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
                        let mut start = buf_c.iter_at_child_anchor(&anchor_c);
                        let mut end = start;
                        end.forward_char();
                        buf_c.delete(&mut start, &mut end);
                    });
                }
                actions.add_action(&del_act);

                outer.insert_action_group("tbl", Some(&actions));

                LIVE_TABLES.with(|m| {
                    m.borrow_mut().insert(key, live.clone());
                });

                {
                    let cells = live.cells.borrow();
                    for (r, row) in cells.iter().enumerate() {
                        for (c, _buf) in row.iter().enumerate() {
                            if let Some(child) = live.grid.child_at(c as i32, r as i32)
                                && let Ok(tv) = child.downcast::<TextView>()
                            {
                                wire_cell_nav(&tv, &live, r, c);
                            }
                        }
                    }
                }
                // Pre-fit cells before attaching so GtkTextView computes the anchor
                // height accurately on the very first frame (avoids caret jump on first undo).
                {
                    let mut child = grid.first_child();
                    while let Some(node) = child {
                        child = node.next_sibling();
                        if let Ok(cell_tv) = node.downcast::<TextView>() {
                            fit_cell_width(&cell_tv);
                        }
                    }
                }
                text_view.add_child_at_anchor(&outer, &anchor);
                let p = text_view.pixels_below_lines();
                text_view.set_pixels_below_lines(p + 1);
                text_view.set_pixels_below_lines(p);
                text_view.queue_resize();
                schedule_table_fit_and_reveal(&outer, &grid, text_view);
            } else if let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) {
                *live.inner_width.borrow_mut() = inner_width;
                apply_table_alignment(&live.wrapper, &live.grid, *live.align.borrow(), inner_width);
                // Zoom changes tag sizes without emitting any buffer signal.
                let mut child = live.grid.first_child();
                while let Some(widget) = child {
                    child = widget.next_sibling();
                    if let Ok(tv) = widget.downcast::<TextView>() {
                        schedule_fit_width(&tv);
                    }
                }
            }
        }
        if !iter.forward_char() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn live_tables_is_never_removed_individually() {
        let src = include_str!("table.rs");
        for line in src.lines() {
            if line.contains("LIVE_TABLES") {
                assert!(
                    !line.contains(".remove("),
                    "LIVE_TABLES must not remove individual entries during cut/delete (breaks Ctrl+Z): {line}"
                );
            }
        }
    }

    #[test]
    fn typing_guard_and_paste_preservation_invariants() {
        let src = include_str!("table.rs");
        assert!(
            src.contains("IS_TYPING_IN_CELL"),
            "IS_TYPING_IN_CELL must guard cursor_position_notify while typing tags are queued"
        );
        assert!(
            src.contains("if char_len > 1"),
            "connect_insert_text must skip multi-char inserts so pasted rich-text tags are preserved"
        );
        assert!(
            src.contains("if !ctrl && !shift && tv_c.is_focus()"),
            "wire_cell_nav must not steal focus when editing a focused cell TextView"
        );
        assert!(
            src.contains("pub fn active_buffer_or("),
            "active_buffer_or must stay exposed for color controls"
        );
    }

    #[test]
    fn schedule_fit_width_clamps_to_a4_and_wraps_only_on_overflow() {
        let table_src = include_str!("table.rs");
        let fit_fn = table_src
            .split("fn fit_cell_width(")
            .nth(1)
            .and_then(|s| s.split("fn bind_auto_width(").next())
            .expect("table.rs must define schedule_fit_width");

        let none_pos = fit_fn
            .find("tv.set_wrap_mode(gtk4::WrapMode::None);")
            .expect("schedule_fit_width must reset WrapMode::None before measuring");
        let measure_pos = fit_fn
            .find("content_width(tv)")
            .expect("schedule_fit_width must measure content_width(tv)");
        assert!(
            none_pos < measure_pos,
            "WrapMode::None must be set before content_width(tv) so cells can grow horizontally"
        );

        assert!(
            fit_fn.contains("let menu_reserve = 52 + grid_overhead;")
                && fit_fn.contains("max_cell_w = (page_budget - other_cols).max(96);"),
            "schedule_fit_width must clamp cell width to the remaining A4 page budget"
        );

        assert!(
            fit_fn.contains("if desired > max_cell_w {")
                && fit_fn.contains("tv.set_wrap_mode(gtk4::WrapMode::WordChar);"),
            "schedule_fit_width must enable WrapMode::WordChar only when overflowing max_cell_w"
        );
    }

    #[test]
    fn multiselect_formatting_ignores_empty_cells_and_preserves_selection() {
        let table_src = include_str!("table.rs");
        let editor_src = include_str!("../ui/editor/mod.rs");

        // toggle_tag_on_targets must filter out empty cells before computing `any_missing`
        let toggle_fn = table_src
            .split("pub fn toggle_tag_on_targets(")
            .nth(1)
            .expect("table.rs must define toggle_tag_on_targets");
        assert!(
            toggle_fn.contains("b.char_count() > 0"),
            "toggle_tag_on_targets must ignore empty cells so formatting buttons don't lock active"
        );
        assert!(
            toggle_fn.contains("target_buffers_or(main)"),
            "toggle_tag_on_targets must route through target_buffers_or(main)"
        );

        // Toolbar formatting and alignment must keep multi-cell selection alive
        let guards = editor_src
            .matches("if !buffer_adapter::table::has_selected_cells()")
            .count();
        assert!(
            guards >= 2,
            "editor/mod.rs must guard grab_active_or_main_focus with has_selected_cells() (found {guards})"
        );
    }

    #[test]
    fn color_controls_target_active_cell_buffer() {
        let color_src = include_str!("../ui/editor/color.rs");
        let calls = color_src
            .matches("buffer_adapter::table::target_buffers_or(&buf)")
            .count();
        assert!(
            calls >= 2,
            "color.rs must route both apply and clear color actions through active_buffer_or (found {calls})"
        );
    }

    #[test]
    fn delete_vs_backspace_and_cut_undo_invariants() {
        let table_src = include_str!("table.rs");
        let editor_src = include_str!("../ui/editor/mod.rs");
        let ba_src = include_str!("../buffer_adapter.rs");

        // buffer_adapter must distinguish tables from dividers
        assert!(
            ba_src.contains("pub fn is_table_line("),
            "buffer_adapter.rs must expose is_table_line"
        );

        // copy_selected_cells(true) must reuse delete_selected_cells()
        assert!(
            table_src.contains(
                "if cut {
        delete_selected_cells();
    }"
            ),
            "copy_selected_cells(true) must delegate structural deletion to delete_selected_cells()"
        );

        // delete_selected_cells must notify undo on both idle (full table) and sync paths
        assert!(
            table_src.contains(
                "delete_divider_line(&buf, line);
                                notify_table_changed();"
            ),
            "full-table idle deletion must call notify_table_changed() after delete_divider_line"
        );
        assert!(
            table_src.contains(
                "rebuild_grid(&live);
    }
    notify_table_changed();
    true"
            ),
            "sync delete_selected_cells paths must call notify_table_changed() before returning"
        );

        // Context menu delete accelerator must show Delete (not BackSpace)
        assert!(
            table_src.contains(
                r#"del_item.set_attribute_value("accel", Some(&"Delete".to_variant()));"#
            ),
            "table.delete menu item accelerator must be Delete"
        );

        // editor/mod.rs must intercept table Delete/BackSpace before is_focus() and avoid sync rec_clip on Ctrl+X / Delete
        let del_pos = editor_src
            .find("buffer_adapter::table::delete_selected_cells()")
            .expect("editor/mod.rs must call delete_selected_cells()");
        let focus_pos = editor_src
            .find("if !tv_clip.is_focus()")
            .expect("editor/mod.rs must check !tv_clip.is_focus()");
        assert!(
            del_pos < focus_pos,
            "Delete/BackSpace table interception must run before !tv_clip.is_focus()"
        );
        assert!(
            editor_src.contains("!buffer_adapter::is_table_line(&buf_clip, cur_line)"),
            "BackSpace on a table line must be guarded by !is_table_line"
        );
        assert!(
            editor_src.contains("!buffer_adapter::is_table_line(&buf_clip, cur_line - 1)"),
            "BackSpace after a table line must be guarded by !is_table_line"
        );
    }

    #[test]
    fn cell_edits_schedule_undo_snapshot() {
        let table_src = include_str!("table.rs");
        assert!(
            table_src.contains("notify_changed();"),
            "bind_auto_width must schedule notify_table_changed on connect_changed"
        );
        assert!(
            table_src.contains("notify_tag_apply();"),
            "bind_auto_width must schedule notify_table_changed on connect_apply_tag"
        );
        assert!(
            table_src.contains("notify_tag_remove();"),
            "bind_auto_width must schedule notify_table_changed on connect_remove_tag"
        );
    }

    #[test]
    fn unified_debounced_undo_invariants() {
        let table_src = include_str!("table.rs");
        let editor_src = include_str!("../ui/editor/mod.rs");

        // Both make_cell_view and rebuild_grid must disable GTK's native per-cell undo
        let disabled_undo = table_src
            .matches("tv.buffer().set_enable_undo(false);")
            .count();
        assert!(
            disabled_undo >= 2,
            "both make_cell_view and rebuild_grid must call set_enable_undo(false) (found {disabled_undo})"
        );

        // Table edits must flow through the debounced schedule_snapshot, not raw record_snapshot
        assert!(
            editor_src
                .contains("buffer_adapter::table::set_on_change(Rc::clone(&schedule_snapshot));"),
            "editor/mod.rs must wire table::set_on_change to schedule_snapshot"
        );
        assert!(
            editor_src.contains("is_alphanumeric()"),
            "schedule_snapshot must guard against splitting words mid-word"
        );
    }

    #[test]
    fn editor_viewport_disables_scroll_to_focus() {
        let editor_src = include_str!("../ui/editor/mod.rs");
        assert!(
            editor_src.contains("vp.set_scroll_to_focus(false);"),
            "editor ScrolledWindow Viewport must disable scroll_to_focus to prevent jumping to top on focus"
        );
    }

    #[test]
    fn backspace_clears_text_selection_and_selected_table_lines() {
        let table_src = include_str!("table.rs");
        let editor_src = include_str!("../ui/editor/mod.rs");

        // clear_selected_cells must check active cell text selection before clearing whole cells
        let clear_fn = table_src
            .split("pub fn clear_selected_cells()")
            .nth(1)
            .expect("table.rs must define clear_selected_cells");
        let active_pos = clear_fn
            .find("ACTIVE_CELL_BUFFER")
            .expect("clear_selected_cells must inspect ACTIVE_CELL_BUFFER");
        let sel_pos = clear_fn
            .find("live.selected_cells")
            .expect("clear_selected_cells must fall back to live.selected_cells");
        assert!(
            active_pos < sel_pos,
            "clear_selected_cells must prioritize active cell text selection over whole-cell selection"
        );

        // clear_tables_in_selection must exist and be wired to BackSpace in editor/mod.rs
        assert!(
            table_src.contains("pub fn clear_tables_in_selection("),
            "table.rs must expose clear_tables_in_selection"
        );
        assert!(
            editor_src.contains("buffer_adapter::table::clear_tables_in_selection(&buf_clip)"),
            "editor/mod.rs must call clear_tables_in_selection on BackSpace"
        );
    }

    #[test]
    fn table_alignment_menu_and_layout_invariants() {
        let table_src = include_str!("table.rs");
        let editor_src = include_str!("../ui/editor/mod.rs");

        // Submenu must use i18n locale keys (no hardcoded labels)
        for key in [
            r#"tr("toolbar.align")"#,
            r#"tr("toolbar.align_left")"#,
            r#"tr("toolbar.align_center")"#,
            r#"tr("toolbar.align_right")"#,
            r#"tr("toolbar.align_justify")"#,
        ] {
            assert!(
                table_src.contains(key),
                "table.rs alignment submenu must use locale key {key}"
            );
        }

        // Actions must be registered and wired
        for act in [
            "tbl.align_left",
            "tbl.align_center",
            "tbl.align_right",
            "tbl.align_justify",
        ] {
            assert!(
                table_src.contains(act),
                "table.rs menu model must reference action {act}"
            );
        }

        // Layout invariant: outer stays full-width while inner wraps grid + menu_btn
        assert!(
            table_src.contains("inner.append(&grid);")
                && table_src.contains("inner.append(&menu_btn);")
                && table_src.contains("outer.append(&inner);"),
            "table.rs must wrap grid and menu_btn inside `inner` so the 3-dot button follows table alignment"
        );
        assert!(
            table_src.contains("wrapper.set_width_request(width);")
                && table_src.contains("let inner = wrapper.first_child();"),
            "apply_table_alignment must keep wrapper full-width and align `inner`"
        );

        // Toolbar alignment only aligns text; table alignment stays in the 3-dot menu
        assert!(
            !editor_src.contains(
                "buffer_adapter::table::apply_alignment_to_tables_in_selection(&buf, align);"
            ),
            "toolbar alignment in editor/mod.rs must align text only, leaving table alignment to the 3-dot menu"
        );
        assert!(
            editor_src.contains("buffer_adapter::table::active_buffer_or(&buf_al)"),
            "editor/mod.rs sync_align_ui_slot must inspect active_buffer_or"
        );
    }

    #[test]
    fn caret_relayout_frames_and_guard_invariants() {
        let table_src = include_str!("table.rs");
        let caret_src = include_str!("../ui/editor/caret.rs");

        // RELAYOUT_PENDING / is_relayouting guard
        assert!(
            table_src.contains("pub fn is_relayouting() -> bool")
                && table_src.contains("RELAYOUT_PENDING.with(|c| c.set(c.get() + 1));")
                && table_src
                    .contains("RELAYOUT_PENDING.with(|c| c.set(c.get().saturating_sub(1)));"),
            "table.rs must expose is_relayouting() and balance RELAYOUT_PENDING"
        );

        // fit_cell_width must happen in frame 2, and pixels_below_lines invalidation in frame 3
        let sched_fn = table_src
            .split("fn schedule_table_fit_and_reveal(")
            .nth(1)
            .and_then(|s| s.split("fn bind_auto_width(").next())
            .expect("table.rs must define schedule_table_fit_and_reveal");
        let fit_pos = sched_fn.find("fit_cell_width(&cell_tv);").unwrap();
        let f3_pos = sched_fn.find("if f == 3 {").unwrap();
        let pbl_pos = sched_fn
            .find("tv_relayout.set_pixels_below_lines(p + 1);")
            .unwrap();
        assert!(
            fit_pos < f3_pos && f3_pos < pbl_pos,
            "pixels_below_lines invalidation must run in frame 3, after fit_cell_width in frame 2"
        );

        // Immediate invalidation right after add_child_at_anchor
        assert!(
            table_src.contains(
                "text_view.add_child_at_anchor(&outer, &anchor);
                let p = text_view.pixels_below_lines();"
            ),
            "sync_table_widgets must invalidate line heights immediately after add_child_at_anchor"
        );

        // Custom caret must skip drawing while a table is relayouting
        assert!(
            caret_src.contains("buffer_adapter::table::is_relayouting()"),
            "caret.rs must suppress drawing while table::is_relayouting() is true"
        );
    }
}
