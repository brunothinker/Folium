use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{TableCell, TextAlign};
use gtk4::prelude::*;
use gtk4::{Justification, TextBuffer, TextView, WrapMode};

use super::layout::{
    apply_table_alignment, preserve_scroll_value, restore_scroll_value, schedule_fit_width,
};
use super::ops::delete_selected_cells;
use super::{
    ACTIVE_CELL_BUFFER, ACTIVE_CELL_FORMAT, ACTIVE_CELL_VIEW, ACTIVE_TABLE, IS_TYPING_IN_CELL,
    LIVE_TABLES, LiveTable, PENDING_SINGLE_CLICK, apply_range_classes, notify_cell_format_changed,
    notify_table_changed,
};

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

pub(super) fn wire_cell_nav(tv: &TextView, live: &LiveTable, r: usize, c: usize) {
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
                                if let Some(blocks) =
                                    crate::buffer_adapter::get_shared_rich_clipboard(&text_str)
                                {
                                    crate::buffer_adapter::insert_blocks_at_cursor(&buf_p, &blocks);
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
                    let next = crate::buffer_adapter::toggle_inline_tag_state(&buf, tag_name, cur);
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
        let j = match crate::buffer_adapter::current_line_alignment(&buf_j) {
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

pub(super) fn make_cell_view(
    parent_table: &gtk4::TextTagTable,
    cell: &TableCell,
) -> (TextBuffer, TextView) {
    let buf = TextBuffer::new(Some(parent_table));
    let mut iter = buf.start_iter();
    if !cell.spans.is_empty() {
        crate::buffer_adapter::insert_spans(&buf, &mut iter, &cell.spans);
    }
    if cell.align != TextAlign::Left {
        crate::buffer_adapter::apply_alignment(&buf, cell.align);
    }
    buf.connect_cursor_position_notify(|b| {
        if crate::buffer_adapter::is_loading_buffer() || IS_TYPING_IN_CELL.with(|f| f.get()) {
            return;
        }
        notify_cell_format_changed(b);
    });
    buf.connect_insert_text(|b, loc, text| {
        if crate::buffer_adapter::is_loading_buffer() || text.is_empty() {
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
    (buf, tv)
}

pub(super) fn rebuild_grid(live: &LiveTable) {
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
