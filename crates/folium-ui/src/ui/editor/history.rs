use std::cell::RefCell;
use std::rc::Rc;

use folium_core::Block;
use gtk4::prelude::*;

use crate::buffer_adapter;
use crate::state::AppState;

pub(super) struct HistoryControls {
    pub is_restoring_history: Rc<RefCell<bool>>,
    pub do_undo: Rc<dyn Fn()>,
    pub do_redo: Rc<dyn Fn()>,
    pub record_snapshot: Rc<dyn Fn()>,
    pub schedule_snapshot: Rc<dyn Fn()>,
}

fn find_scrolled(tv: &gtk4::TextView) -> Option<gtk4::ScrolledWindow> {
    let mut parent = tv.parent();
    while let Some(w) = parent {
        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
            return Some(sw);
        }
        parent = w.parent();
    }
    None
}

fn sync_dividers_now(tv: &gtk4::TextView) {
    let mut p = tv.parent();
    let mut inner = 600;
    while let Some(w) = p {
        if w.has_css_class("folium-page") {
            let wr = w.width_request();
            if wr > 0 {
                inner = (wr - tv.left_margin() - tv.right_margin()).max(1);
            }
            break;
        }
        p = w.parent();
    }
    buffer_adapter::sync_divider_widgets(tv, inner);
}

pub(super) fn build_history(
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    state: &Rc<RefCell<AppState>>,
) -> HistoryControls {
    // Snapshot-based Undo/Redo preserving inline formatting and alignment.
    buffer.set_enable_undo(false);
    let undo_stack: Rc<RefCell<Vec<Vec<Block>>>> = Rc::new(RefCell::new(Vec::new()));
    let redo_stack: Rc<RefCell<Vec<Vec<Block>>>> = Rc::new(RefCell::new(Vec::new()));
    let is_restoring_history = Rc::new(RefCell::new(false));
    let last_snapshot: Rc<RefCell<Vec<Block>>> =
        Rc::new(RefCell::new(buffer_adapter::save_buffer_to_blocks(buffer)));

    let do_undo: Rc<dyn Fn()> = {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let us = Rc::clone(&undo_stack);
        let rs = Rc::clone(&redo_stack);
        let flag = Rc::clone(&is_restoring_history);
        let last = Rc::clone(&last_snapshot);
        Rc::new(move || {
            let prev = us.borrow_mut().pop();
            if let Some(blocks) = prev {
                let current = buffer_adapter::save_buffer_to_blocks(&buf);
                rs.borrow_mut().push(current.clone());
                let old_text = buf
                    .text(&buf.start_iter(), &buf.end_iter(), false)
                    .to_string();
                let saved_scroll = find_scrolled(&tv).map(|sw| sw.vadjustment().value());
                *flag.borrow_mut() = true;
                buffer_adapter::patch_buffer_blocks(&buf, &current, &blocks);
                sync_dividers_now(&tv);
                let new_text = buf
                    .text(&buf.start_iter(), &buf.end_iter(), false)
                    .to_string();
                let diff_off = find_diff_offset(&old_text, &new_text);
                let max_off = buf.end_iter().offset();
                let target_iter =
                    buf.iter_at_offset(offset_with_anchors(&buf, diff_off).clamp(0, max_off));
                buf.place_cursor(&target_iter);
                *last.borrow_mut() = blocks;
                *flag.borrow_mut() = false;
                if let Some(val) = saved_scroll {
                    if let Some(sw) = find_scrolled(&tv) {
                        let vadj = sw.vadjustment();
                        let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                        vadj.set_value(val.clamp(0.0, max_v));
                    }
                    let tv_s = tv.clone();
                    gtk4::glib::idle_add_local_once(move || {
                        let mut p = tv_s.parent();
                        while let Some(w) = p {
                            if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                                let vadj = sw.vadjustment();
                                let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                                vadj.set_value(val.clamp(0.0, max_v));
                                break;
                            }
                            p = w.parent();
                        }
                        tv_s.queue_draw();
                    });
                } else {
                    tv.queue_draw();
                }
            }
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        })
    };

    let do_redo: Rc<dyn Fn()> = {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let us = Rc::clone(&undo_stack);
        let rs = Rc::clone(&redo_stack);
        let flag = Rc::clone(&is_restoring_history);
        let last = Rc::clone(&last_snapshot);
        Rc::new(move || {
            let next = rs.borrow_mut().pop();
            if let Some(blocks) = next {
                let current = buffer_adapter::save_buffer_to_blocks(&buf);
                us.borrow_mut().push(current.clone());
                let old_text = buf
                    .text(&buf.start_iter(), &buf.end_iter(), false)
                    .to_string();
                let saved_scroll = find_scrolled(&tv).map(|sw| sw.vadjustment().value());
                *flag.borrow_mut() = true;
                buffer_adapter::patch_buffer_blocks(&buf, &current, &blocks);
                sync_dividers_now(&tv);
                let new_text = buf
                    .text(&buf.start_iter(), &buf.end_iter(), false)
                    .to_string();
                let diff_off = find_diff_offset(&old_text, &new_text);
                let max_off = buf.end_iter().offset();
                let target_iter =
                    buf.iter_at_offset(offset_with_anchors(&buf, diff_off).clamp(0, max_off));
                buf.place_cursor(&target_iter);
                *last.borrow_mut() = blocks;
                *flag.borrow_mut() = false;
                if let Some(val) = saved_scroll {
                    if let Some(sw) = find_scrolled(&tv) {
                        let vadj = sw.vadjustment();
                        let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                        vadj.set_value(val.clamp(0.0, max_v));
                    }
                    let tv_s = tv.clone();
                    gtk4::glib::idle_add_local_once(move || {
                        let mut p = tv_s.parent();
                        while let Some(w) = p {
                            if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                                let vadj = sw.vadjustment();
                                let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                                vadj.set_value(val.clamp(0.0, max_v));
                                break;
                            }
                            p = w.parent();
                        }
                        tv_s.queue_draw();
                    });
                } else {
                    tv.queue_draw();
                }
            }
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        })
    };

    let last_note_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let record_snapshot: Rc<dyn Fn()> = {
        let buf = buffer.clone();
        let us = Rc::clone(&undo_stack);
        let rs = Rc::clone(&redo_stack);
        let flag = Rc::clone(&is_restoring_history);
        let last = Rc::clone(&last_snapshot);
        let lnid = Rc::clone(&last_note_id);
        let st_rec = Rc::clone(state);
        Rc::new(move || {
            if *flag.borrow() {
                return;
            }
            let active_id = st_rec.borrow().active_note.as_ref().map(|n| n.id.clone());
            let current = buffer_adapter::save_buffer_to_blocks(&buf);
            if *lnid.borrow() != active_id {
                *lnid.borrow_mut() = active_id;
                us.borrow_mut().clear();
                rs.borrow_mut().clear();
                *last.borrow_mut() = current;
                return;
            }
            let prev = last.borrow().clone();
            if prev != current {
                us.borrow_mut().push(prev);
                if us.borrow().len() > 100 {
                    us.borrow_mut().remove(0);
                }
                rs.borrow_mut().clear();
                *last.borrow_mut() = current;
            }
        })
    };

    let schedule_snapshot: Rc<dyn Fn()> = {
        let src: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));
        let rec = Rc::clone(&record_snapshot);
        let flag = Rc::clone(&is_restoring_history);
        let buf_sched = buffer.clone();
        Rc::new(move || {
            if *flag.borrow() {
                return;
            }
            if let Some(id) = src.borrow_mut().take() {
                id.remove();
            }
            let rec_c = Rc::clone(&rec);
            let src_c = Rc::clone(&src);
            let buf_c = buf_sched.clone();
            let id = gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(500),
                move || {
                    src_c.borrow_mut().take();
                    // Avoid splitting a word in half: check the char right before the cursor
                    // in the active cell buffer (if any) or in the main editor buffer.
                    let active_buf = buffer_adapter::table::active_buffer_or(&buf_c);
                    let pos = active_buf.cursor_position();
                    if pos > 0 {
                        let end = active_buf.iter_at_offset(pos);
                        let mut start = end;
                        if start.backward_char() {
                            let ch_str = active_buf.text(&start, &end, false);
                            if ch_str.chars().next().is_some_and(|c| c.is_alphanumeric()) {
                                // Still inside a word: postpone snapshot until a boundary or longer pause.
                                let rec_r = Rc::clone(&rec_c);
                                let src_r = Rc::clone(&src_c);
                                let retry = gtk4::glib::timeout_add_local_once(
                                    std::time::Duration::from_millis(500),
                                    move || {
                                        src_r.borrow_mut().take();
                                        rec_r();
                                    },
                                );
                                *src_c.borrow_mut() = Some(retry);
                                return;
                            }
                        }
                    }
                    rec_c();
                },
            );
            *src.borrow_mut() = Some(id);
        })
    };
    {
        // Debounced so rapid typing becomes a single undo entry instead of per-character.
        let s0 = Rc::clone(&schedule_snapshot);
        buffer.connect_changed(move |_| s0());
        let s1 = Rc::clone(&schedule_snapshot);
        buffer.connect_apply_tag(move |_, _, _, _| s1());
        let s2 = Rc::clone(&schedule_snapshot);
        buffer.connect_remove_tag(move |_, _, _, _| s2());
    }

    HistoryControls {
        is_restoring_history,
        do_undo,
        do_redo,
        record_snapshot,
        schedule_snapshot,
    }
}

/// Converts a character offset from `buffer.text(..., false)` into a buffer offset
/// by counting any `TextChildAnchor` slots (such as tables) that appear before it.
pub(crate) fn offset_with_anchors(buf: &gtk4::TextBuffer, text_offset: i32) -> i32 {
    let mut anchor_count = 0i32;
    let mut scan = buf.start_iter();
    let mut seen_chars = 0i32;
    while seen_chars < text_offset {
        if scan.child_anchor().is_some() {
            anchor_count += 1;
        } else {
            seen_chars += 1;
        }
        if !scan.forward_char() {
            break;
        }
    }
    text_offset + anchor_count
}

/// Computes the cursor offset in `new_text` right after the changed span relative to `old_text`.
pub(crate) fn find_diff_offset(old_text: &str, new_text: &str) -> i32 {
    let a_chars: Vec<char> = old_text.chars().collect();
    let b_chars: Vec<char> = new_text.chars().collect();
    let mut prefix = 0usize;
    while prefix < a_chars.len() && prefix < b_chars.len() && a_chars[prefix] == b_chars[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (a_chars.len() - prefix)
        && suffix < (b_chars.len() - prefix)
        && a_chars[a_chars.len() - 1 - suffix] == b_chars[b_chars.len() - 1 - suffix]
    {
        suffix += 1;
    }
    if b_chars.len() < a_chars.len() {
        prefix.max(b_chars.len() - suffix) as i32
    } else {
        (b_chars.len() - suffix) as i32
    }
}

#[cfg(test)]
mod undo_offset_tests {
    use super::{find_diff_offset, offset_with_anchors};
    use gtk4::prelude::TextBufferExt;

    #[gtk4::test]
    fn offset_with_anchors_accounts_for_table_anchors_before_cursor() {
        let buf = gtk4::TextBuffer::new(None);
        let mut iter = buf.start_iter();
        let _anchor1 = buf.create_child_anchor(&mut iter);
        buf.insert(&mut iter, "\n");
        buf.insert(&mut iter, "hello");

        // `buf.text(..., false)` skips the child anchor, so "hello" ends at index 6 ("\nhello").
        let visible = buf.text(&buf.start_iter(), &buf.end_iter(), false);
        assert_eq!(visible.as_str(), "\nhello");
        let text_off = visible.chars().count() as i32;

        let buf_off = offset_with_anchors(&buf, text_off);
        assert_eq!(buf_off, buf.end_iter().offset());
    }

    #[test]
    fn cursor_lands_at_end_of_change_for_undo_and_redo() {
        // Undo typing a single character at the end.
        assert_eq!(find_diff_offset("hello!", "hello"), 5);
        // Redo typing a single character at the end.
        assert_eq!(find_diff_offset("hello", "hello!"), 6);
        // Undo inserting in the middle.
        assert_eq!(find_diff_offset("abXYZcd", "abcd"), 2);
        // Redo inserting in the middle.
        assert_eq!(find_diff_offset("abcd", "abXYZcd"), 5);
        // Repeated characters at the end.
        assert_eq!(find_diff_offset("aaaa", "aaa"), 3);
        assert_eq!(find_diff_offset("aaa", "aaaa"), 4);
    }
}
