use folium_core::{Block, Span, TableCell, TextAlign};
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextChildAnchor, TextView};

use super::cell::rebuild_grid;
use super::layout::apply_table_alignment;
use super::{
    ACTIVE_CELL_BUFFER, ACTIVE_TABLE, LIVE_TABLES, LiveTable, PENDING_TABLES, anchor_key,
    clear_active_table_state, is_table_anchor, notify_table_changed,
};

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
    crate::buffer_adapter::toggle_inline_tag_state(&target, tag_name, cur_active)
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
    active_buffer_or(main)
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

pub(super) fn extract_selected_or_full(live: &LiveTable) -> (String, Block) {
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

/// Registers a `Block::Table` to be hydrated when `sync_table_widgets` runs for `anchor`.
pub fn register_table_block(anchor: &TextChildAnchor, block: Block) {
    PENDING_TABLES.with(|p| p.borrow_mut().insert(anchor_key(anchor), block));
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
    let blocks = crate::buffer_adapter::save_buffer_to_blocks(buf);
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
                crate::buffer_adapter::insert_spans(buf, &mut iter, &n_cell.spans);
            }
        }
    }
    true
}
