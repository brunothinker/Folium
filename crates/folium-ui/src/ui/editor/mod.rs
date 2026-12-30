type RebuildFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{Block, TextAlign};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::AppState;

fn format_tip(label: &str, shortcut: &str) -> String {
    let s = shortcut.trim();
    if s.is_empty() {
        label.to_string()
    } else {
        format!("{label} ({s})")
    }
}

pub struct EditorView {
    pub toolbar: adw::ToolbarView,
    pub title_entry: gtk4::Entry,
    pub tabs_bar: gtk4::Box,
    pub buffer: gtk4::TextBuffer,
    pub save_btn: gtk4::Button,
    pub auto_save_delay_ms: Rc<RefCell<u64>>,
    pub delay_spin: gtk4::SpinButton,
    pub delay_row: adw::ActionRow,
    pub status_bar: gtk4::CenterBox,
    pub active_format: Rc<RefCell<buffer_adapter::ActiveFormat>>,
    pub format_override: Rc<RefCell<bool>>,
    pub sync_format_ui: Rc<dyn Fn()>,
    pub zoom_in_btn: gtk4::Button,
    pub zoom_out_btn: gtk4::Button,
    pub zoom_reset_btn: gtk4::Button,
    pub find_entry: gtk4::SearchEntry,
    pub format_btns: Vec<(&'static str, gtk4::Button)>,
}

mod caret;
mod color;
pub mod css;
pub mod find;
pub mod zoom;
pub use self::css::install_editor_css;

pub fn build_editor_view(
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    i18n: &Rc<I18n>,
    top_bars_size_group: &gtk4::SizeGroup,
) -> EditorView {
    let editor_topbar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(12)
        .margin_top(0)
        .margin_bottom(0)
        .margin_start(16)
        .margin_end(16)
        .build();

    let title_entry = gtk4::Entry::builder()
        .placeholder_text(i18n.t("editor.note_title_placeholder"))
        .width_chars(12)
        .max_width_chars(20)
        .xalign(0.0)
        .hexpand(false)
        .visible(true)
        .css_classes(["title-4", "folium-title-entry"])
        .build();

    let buffer = gtk4::TextBuffer::new(None);
    buffer_adapter::init_tag_table(&buffer.tag_table());
    let search_match_tag = gtk4::TextTag::builder()
        .name("search:match")
        .background_rgba(&gtk4::gdk::RGBA::new(0.65, 0.35, 0.85, 0.28))
        .build();
    let search_current_tag = gtk4::TextTag::builder()
        .name("search:current")
        .background_rgba(&gtk4::gdk::RGBA::new(0.70, 0.30, 0.88, 0.72))
        .foreground("#ffffff")
        .build();
    buffer.tag_table().add(&search_match_tag);
    buffer.tag_table().add(&search_current_tag);
    let text_view = gtk4::TextView::builder()
        .buffer(&buffer)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(56)
        .bottom_margin(56)
        .left_margin(56)
        .right_margin(56)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["folium-page-view"])
        .build();

    // Clear active find-in-note highlights when clicking anywhere in the editor.
    let clear_find_on_click: RebuildFn = Rc::new(RefCell::new(None));
    // Show link popover on click, or toggle checklist marker on the leading glyph.
    let link_popover = gtk4::Popover::new();
    link_popover.set_parent(&text_view);
    link_popover.set_has_arrow(true);
    link_popover.set_position(gtk4::PositionType::Bottom);
    {
        let pop_cleanup = link_popover.clone();
        text_view.connect_destroy(move |_| {
            pop_cleanup.unparent();
        });
    }

    let link_pop_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(2)
        .margin_bottom(2)
        .margin_start(2)
        .margin_end(2)
        .build();

    let link_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .build();
    link_btn_content.append(&gtk4::Image::from_icon_name("adw-external-link-symbolic"));
    link_btn_content.append(&gtk4::Label::new(Some(i18n.t("link.open"))));

    let open_link_btn = gtk4::Button::builder()
        .child(&link_btn_content)
        .css_classes(["flat"])
        .build();

    link_pop_box.append(&open_link_btn);
    link_popover.set_child(Some(&link_pop_box));

    let active_link_url: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    {
        let url_ref = Rc::clone(&active_link_url);
        let win_c = window.clone();
        let pop_c = link_popover.clone();
        open_link_btn.connect_clicked(move |_| {
            if let Some(url) = url_ref.borrow().clone() {
                let launcher = gtk4::UriLauncher::new(&url);
                launcher.launch(Some(&win_c), None::<&gtk4::gio::Cancellable>, |_| {});
            }
            pop_c.popdown();
        });
    }

    {
        let click = gtk4::GestureClick::builder()
            .button(1)
            .propagation_phase(gtk4::PropagationPhase::Capture)
            .build();
        let tv_c = text_view.clone();
        let buf_c = buffer.clone();
        let cf_c = Rc::clone(&clear_find_on_click);
        let pop_c = link_popover.clone();
        let url_ref = Rc::clone(&active_link_url);
        click.connect_pressed(move |_, _, x, y| {
            if let Some(picked) = tv_c.pick(x, y, gtk4::PickFlags::DEFAULT)
                && picked != tv_c.clone().upcast::<gtk4::Widget>()
            {
                return;
            }
            buffer_adapter::table::clear_cell_range_selection();
            if let Some(ref f) = *cf_c.borrow() {
                f();
            }
            let (bx, by) =
                tv_c.window_to_buffer_coords(gtk4::TextWindowType::Widget, x as i32, y as i32);
            if let Some(iter) = tv_c.iter_at_location(bx, by) {
                if let Some(url) = buffer_adapter::link_at_iter(&iter) {
                    *url_ref.borrow_mut() = Some(url.clone());
                    let rect = gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                    pop_c.set_pointing_to(Some(&rect));
                    pop_c.popup();
                    return;
                }
                pop_c.popdown();
                buffer_adapter::toggle_checkbox_at_iter(&buf_c, &iter);
            } else {
                pop_c.popdown();
            }
        });
        text_view.add_controller(click);
    }

    let toolbar_slot = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(2)
        .hexpand(true)
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .build();

    let make_sep = || {
        gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Vertical)
            .margin_start(4)
            .margin_end(4)
            .margin_top(6)
            .margin_bottom(6)
            .build()
    };

    let make_tb_btn = |icon: &str, tooltip_key: &str| {
        gtk4::Button::builder()
            .icon_name(icon)
            .tooltip_text(i18n.t(tooltip_key))
            .css_classes(["flat", "circular"])
            .build()
    };

    // Snapshot-based Undo/Redo preserving inline formatting and alignment.
    buffer.set_enable_undo(false);
    let undo_stack: Rc<RefCell<Vec<Vec<Block>>>> = Rc::new(RefCell::new(Vec::new()));
    let redo_stack: Rc<RefCell<Vec<Vec<Block>>>> = Rc::new(RefCell::new(Vec::new()));
    let is_restoring_history = Rc::new(RefCell::new(false));
    let last_snapshot: Rc<RefCell<Vec<Block>>> =
        Rc::new(RefCell::new(buffer_adapter::save_buffer_to_blocks(&buffer)));

    let find_scrolled = |tv: &gtk4::TextView| -> Option<gtk4::ScrolledWindow> {
        let mut parent = tv.parent();
        while let Some(w) = parent {
            if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                return Some(sw);
            }
            parent = w.parent();
        }
        None
    };

    let sync_dividers_now = |tv: &gtk4::TextView| {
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
    };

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

    type RichClipboard = Rc<RefCell<Option<(String, Vec<Block>)>>>;
    let rich_clipboard: RichClipboard = Rc::new(RefCell::new(None));
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        {
            let tv_f = text_view.clone();
            gtk4::glib::idle_add_local_once(move || {
                tv_f.grab_focus();
            });
        }
        let undo_fn = Rc::clone(&do_undo);
        let redo_fn = Rc::clone(&do_redo);
        let buf_clip = buffer.clone();
        let tv_clip = text_view.clone();
        let rich_clip = Rc::clone(&rich_clipboard);
        buffer_adapter::table::set_on_change(Rc::clone(&schedule_snapshot));
        let rec_clip = Rc::clone(&record_snapshot);
        let flag_clip = Rc::clone(&is_restoring_history);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            if ctrl
                && !shift
                && let Some(name) = key.name()
            {
                if name.eq_ignore_ascii_case("c")
                    && buffer_adapter::table::copy_selected_cells(false)
                {
                    return gtk4::glib::Propagation::Stop;
                }
                if name.eq_ignore_ascii_case("x")
                    && buffer_adapter::table::copy_selected_cells(true)
                {
                    return gtk4::glib::Propagation::Stop;
                }
            }
            if !mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                && !mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK)
            {
                if key == gtk4::gdk::Key::Delete && buffer_adapter::table::delete_selected_cells() {
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::BackSpace && buffer_adapter::table::clear_selected_cells()
                {
                    rec_clip();
                    return gtk4::glib::Propagation::Stop;
                }
            }
            if !tv_clip.is_focus() {
                return gtk4::glib::Propagation::Proceed;
            }
            if matches!(key, gtk4::gdk::Key::BackSpace | gtk4::gdk::Key::Delete) {
                let cursor_iter = buf_clip.iter_at_offset(buf_clip.cursor_position());
                let cur_line = cursor_iter.line();
                if key == gtk4::gdk::Key::BackSpace
                    && buffer_adapter::table::clear_tables_in_selection(&buf_clip)
                {
                    rec_clip();
                    return gtk4::glib::Propagation::Stop;
                }
                if buffer_adapter::is_divider_line(&buf_clip, cur_line) {
                    if key == gtk4::gdk::Key::Delete
                        || !buffer_adapter::is_table_line(&buf_clip, cur_line)
                    {
                        buffer_adapter::delete_divider_line(&buf_clip, cur_line);
                        rec_clip();
                    }
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::BackSpace
                    && cursor_iter.line_offset() == 0
                    && cur_line > 0
                    && buffer_adapter::is_divider_line(&buf_clip, cur_line - 1)
                    && !buffer_adapter::is_table_line(&buf_clip, cur_line - 1)
                {
                    buffer_adapter::delete_divider_line(&buf_clip, cur_line - 1);
                    rec_clip();
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::Delete
                    && cursor_iter.ends_line()
                    && cur_line + 1 < buf_clip.line_count()
                    && buffer_adapter::is_divider_line(&buf_clip, cur_line + 1)
                {
                    buffer_adapter::delete_divider_line(&buf_clip, cur_line + 1);
                    rec_clip();
                    return gtk4::glib::Propagation::Stop;
                }
            }
            // Block any typing or pasting on a divider line (even at line end).
            {
                let cursor_iter = buf_clip.iter_at_offset(buf_clip.cursor_position());
                if buffer_adapter::is_divider_line(&buf_clip, cursor_iter.line()) {
                    let is_nav = matches!(
                        key,
                        gtk4::gdk::Key::Left
                            | gtk4::gdk::Key::Right
                            | gtk4::gdk::Key::Up
                            | gtk4::gdk::Key::Down
                            | gtk4::gdk::Key::Home
                            | gtk4::gdk::Key::End
                            | gtk4::gdk::Key::Page_Up
                            | gtk4::gdk::Key::Page_Down
                            | gtk4::gdk::Key::Escape
                            | gtk4::gdk::Key::Tab
                            | gtk4::gdk::Key::ISO_Left_Tab
                            | gtk4::gdk::Key::Shift_L
                            | gtk4::gdk::Key::Shift_R
                            | gtk4::gdk::Key::Control_L
                            | gtk4::gdk::Key::Control_R
                            | gtk4::gdk::Key::Alt_L
                            | gtk4::gdk::Key::Alt_R
                            | gtk4::gdk::Key::Meta_L
                            | gtk4::gdk::Key::Meta_R
                    );
                    let alt = mods.contains(gtk4::gdk::ModifierType::ALT_MASK);
                    let is_paste = ctrl
                        && key
                            .name()
                            .as_deref()
                            .map(|n| n.eq_ignore_ascii_case("v"))
                            .unwrap_or(false);
                    if is_paste || (!is_nav && !ctrl && !alt) {
                        return gtk4::glib::Propagation::Stop;
                    }
                }
            }
            if ctrl
                && !shift
                && key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("z"))
                    .unwrap_or(false)
            {
                let f = Rc::clone(&undo_fn);
                gtk4::glib::idle_add_local_once(move || f());
                return gtk4::glib::Propagation::Stop;
            }
            if ctrl
                && (key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("y"))
                    .unwrap_or(false)
                    || (shift
                        && key
                            .name()
                            .as_deref()
                            .map(|n| n.eq_ignore_ascii_case("z"))
                            .unwrap_or(false)))
            {
                let f = Rc::clone(&redo_fn);
                gtk4::glib::idle_add_local_once(move || f());
                return gtk4::glib::Propagation::Stop;
            }
            if ctrl
                && !shift
                && key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("c"))
                    .unwrap_or(false)
            {
                if let Some((plain, blocks)) = buffer_adapter::extract_selection_blocks(&buf_clip) {
                    tv_clip.clipboard().set_text(&plain);
                    buffer_adapter::set_shared_rich_clipboard(plain.clone(), blocks);
                }
                return gtk4::glib::Propagation::Stop;
            }
            if ctrl
                && !shift
                && key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("x"))
                    .unwrap_or(false)
            {
                if let Some((plain, blocks)) = buffer_adapter::extract_selection_blocks(&buf_clip) {
                    tv_clip.clipboard().set_text(&plain);
                    buffer_adapter::set_shared_rich_clipboard(plain.clone(), blocks);
                    if let Some((mut s, mut e)) = buf_clip.selection_bounds() {
                        buf_clip.begin_user_action();
                        buf_clip.delete(&mut s, &mut e);
                        buf_clip.end_user_action();
                    }
                    rec_clip();
                }
                return gtk4::glib::Propagation::Stop;
            }
            if ctrl
                && !shift
                && key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("v"))
                    .unwrap_or(false)
            {
                let buf_p = buf_clip.clone();
                let rich_p = Rc::clone(&rich_clip);
                let rec_p = Rc::clone(&rec_clip);
                let flag_p = Rc::clone(&flag_clip);
                tv_clip
                    .clipboard()
                    .read_text_async(None::<&gtk4::gio::Cancellable>, move |res| {
                        if let Ok(Some(text)) = res {
                            let text_str = text.to_string();
                            let rich_match = buffer_adapter::get_shared_rich_clipboard(&text_str)
                                .or_else(|| {
                                    rich_p
                                        .borrow()
                                        .as_ref()
                                        .filter(|(plain, _)| plain == &text_str)
                                        .map(|(_, blocks)| blocks.clone())
                                });

                            if let Some(blocks) = rich_match {
                                *flag_p.borrow_mut() = true;
                                buffer_adapter::insert_blocks_at_cursor(&buf_p, &blocks);
                                *flag_p.borrow_mut() = false;
                            } else {
                                buf_p.begin_user_action();
                                if let Some((mut s, mut e)) = buf_p.selection_bounds() {
                                    buf_p.delete(&mut s, &mut e);
                                }
                                buf_p.insert_at_cursor(&text_str);
                                buf_p.end_user_action();
                            }
                            rec_p();
                        }
                    });
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        text_view.add_controller(key_ctrl);
    }

    // Custom context menu for the main TextView so shortcuts always reflect config.shortcuts
    // instead of GTK's hardcoded Shift+Ctrl+Z label.
    {
        let tv_ctx = text_view.clone();
        let buf_ctx = buffer.clone();
        let state_ctx = Rc::clone(state);
        let i18n_ctx = Rc::clone(i18n);
        let undo_ctx = Rc::clone(&do_undo);
        let redo_ctx = Rc::clone(&do_redo);
        let rec_ctx = Rc::clone(&record_snapshot);

        let ctx_pop = gtk4::Popover::new();
        ctx_pop.set_parent(&text_view);
        ctx_pop.set_has_arrow(false);
        ctx_pop.set_autohide(true);
        ctx_pop.add_css_class("folium-menu");
        ctx_pop.set_halign(gtk4::Align::Start);

        let make_row = |label: &str, shortcut: &str, sensitive: bool| -> gtk4::Button {
            let hbox = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(24)
                .build();
            let lbl = gtk4::Label::builder()
                .label(label)
                .halign(gtk4::Align::Start)
                .hexpand(true)
                .build();
            hbox.append(&lbl);
            if !shortcut.is_empty() {
                let sc = gtk4::Label::builder()
                    .label(shortcut)
                    .halign(gtk4::Align::End)
                    .css_classes(["dim-label"])
                    .build();
                hbox.append(&sc);
            }
            let btn = gtk4::Button::builder()
                .child(&hbox)
                .css_classes(["flat"])
                .sensitive(sensitive)
                .build();
            btn.set_margin_start(2);
            btn.set_margin_end(2);
            btn
        };

        let right_click = gtk4::GestureClick::new();
        right_click.set_button(3);
        right_click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        right_click.connect_pressed(move |gesture, _, x, y| {
            // Do not hijack right-click inside embedded table cells
            if let Some(picked) = tv_ctx.pick(x, y, gtk4::PickFlags::DEFAULT)
                && picked != tv_ctx.clone().upcast::<gtk4::Widget>()
            {
                return;
            }
            gesture.set_state(gtk4::EventSequenceState::Claimed);

            let shortcuts = state_ctx.borrow().config.shortcuts.clone();
            let has_sel = buf_ctx.has_selection();

            let vbox = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .spacing(2)
                .build();

            let btn_cut = make_row(i18n_ctx.t("ctx.cut"), "Ctrl+X", has_sel);
            let btn_copy = make_row(i18n_ctx.t("ctx.copy"), "Ctrl+C", has_sel);
            let btn_paste = make_row(i18n_ctx.t("ctx.paste"), "Ctrl+V", true);
            let btn_del = make_row(i18n_ctx.t("ctx.delete"), &shortcuts.editor_delete, has_sel);

            let btn_u = make_row(i18n_ctx.t("toolbar.undo"), &shortcuts.undo, true);
            let btn_r = make_row(i18n_ctx.t("toolbar.redo"), &shortcuts.redo, true);

            let btn_sel_all = make_row(i18n_ctx.t("ctx.select_all"), "Ctrl+A", true);

            {
                let pop = ctx_pop.clone();
                let tv = tv_ctx.clone();
                let buf = buf_ctx.clone();
                let rec = Rc::clone(&rec_ctx);
                btn_cut.connect_clicked(move |_| {
                    pop.popdown();
                    if let Some((plain, blocks)) = buffer_adapter::extract_selection_blocks(&buf) {
                        tv.clipboard().set_text(&plain);
                        buffer_adapter::set_shared_rich_clipboard(plain, blocks);
                        if let Some((mut s, mut e)) = buf.selection_bounds() {
                            buf.begin_user_action();
                            buf.delete(&mut s, &mut e);
                            buf.end_user_action();
                            rec();
                        }
                    }
                    tv.grab_focus();
                });
            }
            {
                let pop = ctx_pop.clone();
                let tv = tv_ctx.clone();
                let buf = buf_ctx.clone();
                btn_copy.connect_clicked(move |_| {
                    pop.popdown();
                    if let Some((plain, blocks)) = buffer_adapter::extract_selection_blocks(&buf) {
                        tv.clipboard().set_text(&plain);
                        buffer_adapter::set_shared_rich_clipboard(plain, blocks);
                    }
                    tv.grab_focus();
                });
            }
            {
                let pop = ctx_pop.clone();
                let tv = tv_ctx.clone();
                btn_paste.connect_clicked(move |_| {
                    pop.popdown();
                    tv.emit_by_name::<()>("paste-clipboard", &[]);
                    tv.grab_focus();
                });
            }
            {
                let pop = ctx_pop.clone();
                let tv = tv_ctx.clone();
                let buf = buf_ctx.clone();
                let rec = Rc::clone(&rec_ctx);
                btn_del.connect_clicked(move |_| {
                    pop.popdown();
                    if let Some((mut s, mut e)) = buf.selection_bounds() {
                        buf.begin_user_action();
                        buf.delete(&mut s, &mut e);
                        buf.end_user_action();
                        rec();
                    }
                    tv.grab_focus();
                });
            }
            {
                let pop = ctx_pop.clone();
                let f = Rc::clone(&undo_ctx);
                btn_u.connect_clicked(move |_| {
                    pop.popdown();
                    f();
                });
            }
            {
                let pop = ctx_pop.clone();
                let f = Rc::clone(&redo_ctx);
                btn_r.connect_clicked(move |_| {
                    pop.popdown();
                    f();
                });
            }
            {
                let pop = ctx_pop.clone();
                let tv = tv_ctx.clone();
                let buf = buf_ctx.clone();
                btn_sel_all.connect_clicked(move |_| {
                    pop.popdown();
                    let s = buf.start_iter();
                    let e = buf.end_iter();
                    buf.select_range(&s, &e);
                    tv.grab_focus();
                });
            }

            vbox.append(&btn_cut);
            vbox.append(&btn_copy);
            vbox.append(&btn_paste);
            vbox.append(&btn_del);
            vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
            vbox.append(&btn_u);
            vbox.append(&btn_r);
            vbox.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
            vbox.append(&btn_sel_all);

            ctx_pop.set_child(Some(&vbox));
            ctx_pop.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            ctx_pop.popup();
        });
        text_view.add_controller(right_click);
    }

    let btn_undo = make_tb_btn("edit-undo-symbolic", "toolbar.undo");
    let btn_redo = make_tb_btn("edit-redo-symbolic", "toolbar.redo");
    {
        let undo_fn = Rc::clone(&do_undo);
        btn_undo.connect_clicked(move |_| undo_fn());
    }
    {
        let redo_fn = Rc::clone(&do_redo);
        btn_redo.connect_clicked(move |_| redo_fn());
    }
    // Place note title in the formatting bar before undo/redo to free the HeaderBar for tabs.
    toolbar_slot.append(&title_entry);
    toolbar_slot.append(&make_sep());
    toolbar_slot.append(&btn_undo);
    toolbar_slot.append(&btn_redo);
    toolbar_slot.append(&make_sep());

    let active_format = Rc::new(RefCell::new(buffer_adapter::ActiveFormat::default()));
    let format_override = Rc::new(RefCell::new(false));
    let mut inline_btns: Vec<(&'static str, gtk4::Button)> =
        vec![("undo", btn_undo.clone()), ("redo", btn_redo.clone())];
    for (icon, tip, tag) in [
        ("format-text-bold-symbolic", "toolbar.bold", "bold"),
        ("format-text-italic-symbolic", "toolbar.italic", "italic"),
        (
            "format-text-underline-symbolic",
            "toolbar.underline",
            "underline",
        ),
        (
            "format-text-strikethrough-symbolic",
            "toolbar.strikethrough",
            "strikethrough",
        ),
    ] {
        let btn = make_tb_btn(icon, tip);
        inline_btns.push((tag, btn.clone()));
        toolbar_slot.append(&btn);
    }

    type SyncUiSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let sync_color_ui_slot: SyncUiSlot = Rc::new(RefCell::new(None));
    let sync_align_ui_slot: SyncUiSlot = Rc::new(RefCell::new(None));
    let sync_font_size_ui_slot: SyncUiSlot = Rc::new(RefCell::new(None));
    let sync_font_family_ui_slot: SyncUiSlot = Rc::new(RefCell::new(None));
    let sync_format_ui: Rc<dyn Fn()> = {
        let af = Rc::clone(&active_format);
        let btns = inline_btns.clone();
        let color_sync_slot = Rc::clone(&sync_color_ui_slot);
        let align_sync_slot = Rc::clone(&sync_align_ui_slot);
        let font_size_sync_slot = Rc::clone(&sync_font_size_ui_slot);
        let font_family_sync_slot = Rc::clone(&sync_font_family_ui_slot);
        Rc::new(move || {
            let fmt = af.borrow();
            for (tag, btn) in &btns {
                let is_on = match *tag {
                    "bold" => fmt.bold,
                    "italic" => fmt.italic,
                    "underline" => fmt.underline,
                    "strikethrough" => fmt.strikethrough,
                    _ => false,
                };
                if is_on {
                    btn.add_css_class("toolbar-active");
                } else {
                    btn.remove_css_class("toolbar-active");
                }
            }
            buffer_adapter::table::set_active_cell_format(
                fmt.bold,
                fmt.italic,
                fmt.underline,
                fmt.strikethrough,
            );
            if let Some(ref sync_colors) = *color_sync_slot.borrow() {
                sync_colors();
            }
            if let Some(ref sync_align) = *align_sync_slot.borrow() {
                sync_align();
            }
            if let Some(ref sync_sz) = *font_size_sync_slot.borrow() {
                sync_sz();
            }
            if let Some(ref sync_ff) = *font_family_sync_slot.borrow() {
                sync_ff();
            }
        })
    };

    for (tag, btn) in &inline_btns {
        let tag_s = *tag;
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(&record_snapshot);
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let sync = Rc::clone(&sync_format_ui);
        btn.connect_clicked(move |_| {
            {
                let mut fmt = af.borrow_mut();
                let cur = match tag_s {
                    "bold" => fmt.bold,
                    "italic" => fmt.italic,
                    "underline" => fmt.underline,
                    "strikethrough" => fmt.strikethrough,
                    _ => false,
                };
                let next = buffer_adapter::table::toggle_tag_on_targets(&buf, tag_s, cur);
                fmt.set_tag(tag_s, next);
            }
            *ov.borrow_mut() = true;
            sync();
            rec();
            if !buffer_adapter::table::has_selected_cells() {
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            }
        });
    }
    let format_btns = inline_btns.clone();
    toolbar_slot.append(&make_sep());

    let format_font_size = |val: f64| -> String {
        if val.fract().abs() < 0.001 {
            format!("{}", val.round() as i32)
        } else {
            format!("{val:.1}")
        }
    };
    let current_font_size = Rc::new(RefCell::new(12.0f64));
    let pending_align: Rc<RefCell<Option<TextAlign>>> = Rc::new(RefCell::new(None));
    let is_inserting_text = Rc::new(RefCell::new(false));
    {
        let sz = Rc::clone(&current_font_size);
        let af = Rc::clone(&active_format);
        let flag = Rc::clone(&is_restoring_history);
        let pa = Rc::clone(&pending_align);
        let sync_al = Rc::clone(&sync_align_ui_slot);
        let ins_flag = Rc::clone(&is_inserting_text);
        buffer.connect_insert_text(move |buf, loc, text| {
            if *flag.borrow() || buffer_adapter::is_loading_buffer() || text.is_empty() {
                return;
            }
            let mut fmt = af.borrow().clone();
            fmt.font_size = *sz.borrow();
            let start_off = loc.offset();
            let char_len = text.chars().count() as i32;
            let align_to_apply = if text.contains('\n') {
                let align = buffer_adapter::current_line_alignment(buf);
                if align != TextAlign::Left {
                    *pa.borrow_mut() = Some(align);
                    Some(align)
                } else {
                    *pa.borrow_mut() = None;
                    None
                }
            } else {
                pa.borrow_mut().take()
            };
            *ins_flag.borrow_mut() = true;
            let buf_c = buf.clone();
            let flag_c = Rc::clone(&flag);
            let sync_al_c = Rc::clone(&sync_al);
            let ins_flag_c = Rc::clone(&ins_flag);
            gtk4::glib::idle_add_local_once(move || {
                if !*flag_c.borrow() {
                    let max_off = buf_c.end_iter().offset();
                    let s_off = start_off.clamp(0, max_off);
                    let e_off = (start_off + char_len).clamp(0, max_off);
                    if e_off > s_off {
                        let start = buf_c.iter_at_offset(s_off);
                        let end = buf_c.iter_at_offset(e_off);
                        buffer_adapter::apply_active_format_range(&buf_c, &start, &end, &fmt);
                    }
                    if let Some(align) = align_to_apply {
                        buffer_adapter::apply_alignment(&buf_c, align);
                        if let Some(ref f) = *sync_al_c.borrow() {
                            f();
                        }
                    }
                }
                *ins_flag_c.borrow_mut() = false;
            });
        });
    }
    {
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let sz = Rc::clone(&current_font_size);
        let flag = Rc::clone(&is_restoring_history);
        let ins_flag = Rc::clone(&is_inserting_text);
        let sync_cpn_tbl = Rc::clone(&sync_format_ui);
        let sz_tbl = Rc::clone(&current_font_size);
        let af_tbl = Rc::clone(&active_format);
        let flag_tbl = Rc::clone(&is_restoring_history);
        let ov_tbl = Rc::clone(&ov);
        buffer_adapter::table::set_on_format_change(Rc::new(move |fmt| {
            if *flag_tbl.borrow() {
                return;
            }
            *ov_tbl.borrow_mut() = false;
            *sz_tbl.borrow_mut() = fmt.font_size;
            *af_tbl.borrow_mut() = fmt;
            sync_cpn_tbl();
        }));
        let sync_cpn = Rc::clone(&sync_format_ui);
        buffer.connect_cursor_position_notify(move |buf| {
            if *flag.borrow() || *ov.borrow() || *ins_flag.borrow() {
                return;
            }
            let off = buf.cursor_position();
            let fmt = if off > 0 {
                let mut prev = buf.iter_at_offset(off);
                prev.backward_char();
                buffer_adapter::ActiveFormat::from_iter(&prev)
            } else {
                buffer_adapter::ActiveFormat::default()
            };
            *sz.borrow_mut() = fmt.font_size;
            *af.borrow_mut() = fmt;
            sync_cpn();
        });
    }
    let btn_font_dec = make_tb_btn("value-decrease-symbolic", "toolbar.font_dec");
    let btn_font_inc = make_tb_btn("value-increase-symbolic", "toolbar.font_inc");

    let font_size_label = gtk4::Label::builder()
        .label("12")
        .width_chars(3)
        .css_classes(["numeric"])
        .build();
    {
        let lbl = font_size_label.clone();
        let sz = Rc::clone(&current_font_size);
        *sync_font_size_ui_slot.borrow_mut() = Some(Rc::new(move || {
            let val = *sz.borrow();
            let text = if val.fract().abs() < 0.001 {
                format!("{}", val.round() as i32)
            } else {
                format!("{val:.1}")
            };
            lbl.set_label(&text);
        }));
    }
    let font_size_pop = gtk4::Popover::new();
    let font_size_btn = gtk4::MenuButton::builder()
        .child(&font_size_label)
        .tooltip_text(i18n.t("toolbar.font_size"))
        .css_classes(["flat"])
        .popover(&font_size_pop)
        .build();

    let size_list_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(16)
        .build();

    let original_font_size = Rc::new(RefCell::new(12.0f64));
    let committed_size = Rc::new(RefCell::new(false));
    {
        let sz = Rc::clone(&current_font_size);
        let orig = Rc::clone(&original_font_size);
        let comm = Rc::clone(&committed_size);
        font_size_pop.connect_show(move |_| {
            *orig.borrow_mut() = *sz.borrow();
            *comm.borrow_mut() = false;
        });
    }
    {
        let sz = Rc::clone(&current_font_size);
        let orig = Rc::clone(&original_font_size);
        let comm = Rc::clone(&committed_size);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        font_size_pop.connect_closed(move |_| {
            if !*comm.borrow() {
                let prev = *orig.borrow();
                *sz.borrow_mut() = prev;
                lbl.set_label(&format_font_size(prev));
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_size(tb, prev);
                }
            }
        });
    }

    let preset_sizes: &[f64] = &[
        8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 60.0,
        72.0, 96.0, 120.0, 144.0,
    ];
    for &pts in preset_sizes {
        let item = gtk4::Button::builder()
            .label(format_font_size(pts))
            .css_classes(["flat"])
            .build();

        let motion = gtk4::EventControllerMotion::new();
        {
            let buf = buffer.clone();
            let lbl = font_size_label.clone();
            motion.connect_enter(move |_, _, _| {
                lbl.set_label(&format_font_size(pts));
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_size(tb, pts);
                }
            });
        }
        item.add_controller(motion);

        let sz = Rc::clone(&current_font_size);
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let comm = Rc::clone(&committed_size);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let pop = font_size_pop.clone();
        let rec = Rc::clone(&record_snapshot);
        item.connect_clicked(move |_| {
            *comm.borrow_mut() = true;
            *sz.borrow_mut() = pts;
            af.borrow_mut().font_size = pts;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(pts));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, pts);
            }
            rec();
            let p = pop.clone();
            let t = tv.clone();
            gtk4::glib::idle_add_local_once(move || {
                p.popdown();
                t.grab_focus();
            });
        });
        size_list_box.append(&item);
    }

    let size_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .min_content_width(92)
        .max_content_height(340)
        .propagate_natural_height(true)
        .child(&size_list_box)
        .build();
    font_size_pop.set_child(Some(&size_scroll));

    {
        let sz = Rc::clone(&current_font_size);
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(&record_snapshot);
        btn_font_dec.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v - 1.0).max(8.0);
            let next_sz = *v;
            drop(v);
            af.borrow_mut().font_size = next_sz;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(next_sz));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, next_sz);
            }
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }
    {
        let sz = Rc::clone(&current_font_size);
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(&record_snapshot);
        btn_font_inc.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v + 1.0).min(144.0);
            let next_sz = *v;
            drop(v);
            af.borrow_mut().font_size = next_sz;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(next_sz));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, next_sz);
            }
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }

    toolbar_slot.append(&btn_font_dec);
    toolbar_slot.append(&font_size_btn);
    toolbar_slot.append(&btn_font_inc);
    toolbar_slot.append(&make_sep());

    let (btn_fg, btn_bg, sync_color_ui) = color::build_color_controls(
        window,
        &buffer,
        &text_view,
        &record_snapshot,
        &active_format,
        &format_override,
        i18n,
    );
    *sync_color_ui_slot.borrow_mut() = Some(sync_color_ui);

    toolbar_slot.append(&btn_fg);
    toolbar_slot.append(&btn_bg);
    toolbar_slot.append(&make_sep());

    // Alignment dropdown (single MenuButton with icon + label items).
    {
        let align_pop = gtk4::Popover::new();
        let align_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let align_btn = gtk4::MenuButton::builder()
            .icon_name("format-justify-left-symbolic")
            .tooltip_text(i18n.t("toolbar.align"))
            .css_classes(["flat", "circular"])
            .popover(&align_pop)
            .build();
        {
            let buf_al = buffer.clone();
            let btn_al = align_btn.clone();
            let pa_sync = Rc::clone(&pending_align);
            *sync_align_ui_slot.borrow_mut() = Some(Rc::new(move || {
                let align = pa_sync.borrow().unwrap_or_else(|| {
                    let target = buffer_adapter::table::active_buffer_or(&buf_al);
                    buffer_adapter::current_line_alignment(&target)
                });
                let icon = match align {
                    TextAlign::Left => "format-justify-left-symbolic",
                    TextAlign::Center => "format-justify-center-symbolic",
                    TextAlign::Right => "format-justify-right-symbolic",
                    TextAlign::Justify => "format-justify-fill-symbolic",
                };
                btn_al.set_icon_name(icon);
            }));
        }

        for (icon, label_key, align) in [
            (
                "format-justify-left-symbolic",
                "toolbar.align_left",
                TextAlign::Left,
            ),
            (
                "format-justify-center-symbolic",
                "toolbar.align_center",
                TextAlign::Center,
            ),
            (
                "format-justify-right-symbolic",
                "toolbar.align_right",
                TextAlign::Right,
            ),
            (
                "format-justify-fill-symbolic",
                "toolbar.align_justify",
                TextAlign::Justify,
            ),
        ] {
            let row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(8)
                .build();
            row.append(&gtk4::Image::from_icon_name(icon));
            row.append(&gtk4::Label::new(Some(i18n.t(label_key))));

            let item = gtk4::Button::builder()
                .child(&row)
                .css_classes(["flat"])
                .build();

            let buf = buffer.clone();
            let tv = text_view.clone();
            let rec = Rc::clone(&record_snapshot);
            let pop = align_pop.clone();
            let menu_btn = align_btn.clone();
            let pa_click = Rc::clone(&pending_align);
            item.connect_clicked(move |_| {
                *pa_click.borrow_mut() = if align != TextAlign::Left {
                    Some(align)
                } else {
                    None
                };
                for (tb, whole) in buffer_adapter::table::target_buffers_or(&buf) {
                    if whole {
                        tb.select_range(&tb.start_iter(), &tb.end_iter());
                    }
                    buffer_adapter::apply_alignment(&tb, align);
                }
                menu_btn.set_icon_name(icon);
                rec();
                pop.popdown();
                if !buffer_adapter::table::has_selected_cells() {
                    buffer_adapter::table::grab_active_or_main_focus(&tv);
                }
            });
            align_box.append(&item);
        }
        align_pop.set_child(Some(&align_box));
        toolbar_slot.append(&align_btn);
    }

    // Lists dropdown (single MenuButton with icon/glyph + label items).
    {
        let list_pop = gtk4::Popover::new();
        let list_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let list_btn = gtk4::MenuButton::builder()
            .icon_name("view-list-bullet-symbolic")
            .tooltip_text(i18n.t("toolbar.lists"))
            .css_classes(["flat", "circular"])
            .popover(&list_pop)
            .build();

        let make_list_row = |icon_opt: Option<&str>, glyph_opt: Option<&str>, label_key: &str| {
            let row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(8)
                .build();
            if let Some(icon) = icon_opt {
                row.append(&gtk4::Image::from_icon_name(icon));
            } else if let Some(glyph) = glyph_opt {
                row.append(
                    &gtk4::Label::builder()
                        .label(glyph)
                        .width_chars(2)
                        .css_classes(["numeric"])
                        .build(),
                );
            }
            row.append(&gtk4::Label::new(Some(i18n.t(label_key))));
            gtk4::Button::builder()
                .child(&row)
                .css_classes(["flat"])
                .build()
        };

        let items: [(Option<&str>, Option<&str>, &str, u8); 5] = [
            (
                Some("view-list-bullet-symbolic"),
                None,
                "toolbar.list_bullet",
                0,
            ),
            (
                Some("view-list-ordered-symbolic"),
                None,
                "toolbar.list_numbered",
                1,
            ),
            (None, Some("a."), "toolbar.list_alpha", 2),
            (None, Some("A."), "toolbar.list_alpha_upper", 3),
            (
                Some("checkbox-checked-symbolic"),
                None,
                "toolbar.list_check",
                4,
            ),
        ];

        for (icon_opt, glyph_opt, label_key, kind) in items {
            let item = make_list_row(icon_opt, glyph_opt, label_key);
            let buf = buffer.clone();
            let tv = text_view.clone();
            let pop = list_pop.clone();
            item.connect_clicked(move |_| {
                match kind {
                    0 => buffer_adapter::toggle_list_prefix(&buf, "• "),
                    1 => buffer_adapter::toggle_numbered_list(&buf),
                    2 => buffer_adapter::toggle_alpha_list(&buf),
                    3 => buffer_adapter::toggle_alpha_list_upper(&buf),
                    _ => buffer_adapter::toggle_list_prefix(&buf, "☐ "),
                }
                pop.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            });
            list_box.append(&item);
        }
        list_pop.set_child(Some(&list_box));
        toolbar_slot.append(&list_btn);

        let table_btn = gtk4::MenuButton::builder()
            .icon_name("view-grid-symbolic")
            .tooltip_text(i18n.t("toolbar.table"))
            .has_frame(false)
            .build();
        table_btn.add_css_class("flat");
        let table_pop = gtk4::Popover::new();
        let pop_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();

        let rows_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();
        let rows_lbl = gtk4::Label::builder()
            .label(i18n.t("table.rows"))
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .build();
        let rows_spin = gtk4::SpinButton::with_range(1.0, 50.0, 1.0);
        rows_spin.set_value(3.0);
        rows_row.append(&rows_lbl);
        rows_row.append(&rows_spin);

        let cols_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();
        let cols_lbl = gtk4::Label::builder()
            .label(i18n.t("table.cols"))
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .build();
        let cols_spin = gtk4::SpinButton::with_range(1.0, 20.0, 1.0);
        cols_spin.set_value(3.0);
        cols_row.append(&cols_lbl);
        cols_row.append(&cols_spin);

        let insert_tbl_btn = gtk4::Button::builder()
            .label(i18n.t("table.insert"))
            .build();
        insert_tbl_btn.add_css_class("suggested-action");

        pop_box.append(&rows_row);
        pop_box.append(&cols_row);
        pop_box.append(&insert_tbl_btn);
        table_pop.set_child(Some(&pop_box));
        table_btn.set_popover(Some(&table_pop));

        {
            let buf = buffer.clone();
            let tv = text_view.clone();
            let rec = Rc::clone(&record_snapshot);
            let pop_c = table_pop.clone();
            let rs = rows_spin.clone();
            let cs = cols_spin.clone();
            insert_tbl_btn.connect_clicked(move |_| {
                let r = rs.value_as_int().max(1) as usize;
                let c = cs.value_as_int().max(1) as usize;
                buffer_adapter::table::insert_table(&buf, r, c, false);
                let inner = (tv.allocated_width() - tv.left_margin() - tv.right_margin()).max(1);
                buffer_adapter::sync_divider_widgets(&tv, inner);
                rec();
                pop_c.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            });
        }
        toolbar_slot.append(&table_btn);

        {
            let key_ctrl_list = gtk4::EventControllerKey::new();
            let buf_list = buffer.clone();
            key_ctrl_list.connect_key_pressed(move |_, key, _, mods| {
                let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
                if matches!(key, gtk4::gdk::Key::Tab | gtk4::gdk::Key::ISO_Left_Tab)
                    && buffer_adapter::indent_list_block(
                        &buf_list,
                        shift || key == gtk4::gdk::Key::ISO_Left_Tab,
                    )
                {
                    return gtk4::glib::Propagation::Stop;
                }
                if !shift
                    && matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter)
                    && buffer_adapter::handle_list_enter(&buf_list)
                {
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            text_view.add_controller(key_ctrl_list);
        }
    }
    toolbar_slot.append(&make_sep());

    let btn_divider = make_tb_btn("list-remove-symbolic", "toolbar.divider");
    {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(&record_snapshot);
        btn_divider.connect_clicked(move |_| {
            buffer_adapter::insert_divider(&buf);
            let inner = (tv.width() - tv.left_margin() - tv.right_margin()).max(1);
            buffer_adapter::sync_divider_widgets(&tv, inner);
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }
    toolbar_slot.append(&btn_divider);

    // Font family dropdown (Sans/Serif/Monospace + system fonts via Pango).
    let btn_font_family = {
        let font_pop = gtk4::Popover::new();
        let font_list = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let btn_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_start(8)
            .margin_end(4)
            .build();
        let font_label = gtk4::Label::builder()
            .label("Sans")
            .width_chars(10)
            .max_width_chars(10)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build();
        btn_box.append(&font_label);
        btn_box.append(&gtk4::Image::from_icon_name("pan-down-symbolic"));

        let btn = gtk4::MenuButton::builder()
            .child(&btn_box)
            .tooltip_text(i18n.t("toolbar.font_family"))
            .css_classes(["flat"])
            .popover(&font_pop)
            .build();

        let mut families: Vec<String> = vec![
            "Sans".to_string(),
            "Serif".to_string(),
            "Monospace".to_string(),
        ];
        let mut system_families: Vec<String> = text_view
            .pango_context()
            .list_families()
            .into_iter()
            .map(|f| f.name().to_string())
            .filter(|n| !families.iter().any(|base| base.eq_ignore_ascii_case(n)))
            .collect();
        system_families.sort_by_key(|a| a.to_lowercase());
        families.extend(system_families);

        for family in families {
            let lbl = gtk4::Label::builder().label(&family).xalign(0.0).build();
            let item = gtk4::Button::builder()
                .child(&lbl)
                .css_classes(["flat"])
                .halign(gtk4::Align::Fill)
                .build();
            let buf = buffer.clone();
            let tv = text_view.clone();
            let pop = font_pop.clone();
            let fl_sync = font_label.clone();
            let af_sync = Rc::clone(&active_format);
            *sync_font_family_ui_slot.borrow_mut() = Some(Rc::new(move || {
                let fam = af_sync
                    .borrow()
                    .font_family
                    .clone()
                    .unwrap_or_else(|| "Sans".to_string());
                fl_sync.set_label(&fam);
            }));

            let fl = font_label.clone();
            let rec = Rc::clone(&record_snapshot);
            let af = Rc::clone(&active_format);
            let ov = Rc::clone(&format_override);
            let fam = family.clone();
            item.connect_clicked(move |_| {
                let saved_scroll = {
                    let mut p = tv.parent();
                    let mut found = None;
                    while let Some(w) = p {
                        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                            found = Some(sw.vadjustment().value());
                            break;
                        }
                        p = w.parent();
                    }
                    found
                };
                af.borrow_mut().font_family = Some(fam.clone());
                *ov.borrow_mut() = true;
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_family(tb, &fam);
                }
                fl.set_label(&fam);
                rec();
                pop.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
                if let Some(val) = saved_scroll {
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
                    });
                }
            });
            font_list.append(&item);
        }

        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .min_content_width(180)
            .max_content_height(320)
            .propagate_natural_height(true)
            .child(&font_list)
            .build();
        font_pop.set_child(Some(&scroll));
        btn
    };

    // Reorder toolbar_slot to match Google Docs:
    // Undo, Redo | Font | Size (- 12 +) | B I U S | Colors | Align, Lists | Divider
    {
        let mut children: Vec<gtk4::Widget> = Vec::new();
        let mut cur = toolbar_slot.first_child();
        while let Some(w) = cur {
            cur = w.next_sibling();
            children.push(w);
        }
        // Expected current order (22 widgets):
        // 0:title 1:sep 2:undo 3:redo 4:sep 5:B 6:I 7:U 8:S 9:sep 10:font_dec 11:font_size 12:font_inc 13:sep
        // 14:fg 15:bg 16:sep 17:align 18:list 19:table 20:sep 21:divider (22 widgets)
        if children.len() == 22 {
            let mut order: Vec<gtk4::Widget> = vec![
                children[0].clone(), // title
                children[1].clone(), // sep
                children[2].clone(), // undo
                children[3].clone(), // redo
                children[4].clone(), // sep
                btn_font_family.upcast(),
                children[9].clone(),  // sep
                children[10].clone(), // font dec
                children[11].clone(), // font size
                children[12].clone(), // font inc
                children[13].clone(), // sep
                children[5].clone(),  // B
                children[6].clone(),  // I
                children[7].clone(),  // U
                children[8].clone(),  // S
                children[14].clone(), // fg
                children[15].clone(), // bg
                children[16].clone(), // sep
                children[17].clone(), // align
                children[18].clone(), // list
                children[19].clone(), // table
                children[20].clone(), // sep
                children[21].clone(), // divider
            ];
            for w in &children {
                toolbar_slot.remove(w);
            }
            for w in order.drain(..) {
                toolbar_slot.append(&w);
            }
        } else {
            toolbar_slot.append(&btn_font_family);
        }
    }

    editor_topbar.append(&toolbar_slot);
    top_bars_size_group.add_widget(&editor_topbar);

    let topbar_bottom_sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    // Bottom bar: zoom (left), word/char stats (center), find-in-note (right).
    let status_bar = gtk4::CenterBox::builder()
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(14)
        .build();

    let (find_box, find_entry) = find::build_find_bar(
        &buffer,
        &text_view,
        &search_match_tag,
        &search_current_tag,
        &is_restoring_history,
        &clear_find_on_click,
        i18n,
    );

    let stats_label = gtk4::Label::builder()
        .label("")
        .css_classes(["caption", "dim-label"])
        .build();

    {
        let lbl_words = i18n.t("info.words").to_string();
        let lbl_chars = i18n.t("info.chars").to_string();
        let lbl_stats = stats_label.clone();
        let update_stats = move |buf: &gtk4::TextBuffer| {
            let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
            let words = text.split_whitespace().count();
            let chars = text.chars().count();
            lbl_stats.set_label(&format!("{words} {lbl_words} • {chars} {lbl_chars}"));
        };
        update_stats(&buffer);
        buffer.connect_changed(move |buf| {
            update_stats(buf);
        });
    }

    {
        let flag_al = Rc::clone(&is_restoring_history);
        let buf_al = buffer.clone();
        buffer.connect_changed(move |_| {
            if *flag_al.borrow() {
                return;
            }
            let buf_c = buf_al.clone();
            let flag_c = Rc::clone(&flag_al);
            gtk4::glib::idle_add_local_once(move || {
                if *flag_c.borrow() {
                    return;
                }
                *flag_c.borrow_mut() = true;
                buffer_adapter::autolink_buffer(&buf_c);
                *flag_c.borrow_mut() = false;
            });
        });
    }

    let zoom::ZoomControls {
        page_frame,
        overlay,
        zoom_pct,
        zoom_box,
        zoom_in_btn,
        zoom_out_btn,
        zoom_reset_btn,
    } = zoom::build_zoom_controls(&buffer, &text_view, i18n);
    {
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Bubble);
        let ov = Rc::clone(&format_override);
        click.connect_pressed(move |_, _, _, _| {
            *ov.borrow_mut() = false;
        });
        text_view.add_controller(click);
    }

    let _reset_caret_blink =
        caret::install_custom_caret(&overlay, &buffer, &text_view, &current_font_size, &zoom_pct);

    status_bar.set_start_widget(Some(&find_box));
    status_bar.set_center_widget(Some(&stats_label));
    status_bar.set_end_widget(Some(&zoom_box));

    let editor_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    editor_box.append(&editor_topbar);
    editor_box.append(&topbar_bottom_sep);
    let editor_scroll = gtk4::ScrolledWindow::builder()
        .child(&page_frame)
        .vexpand(true)
        .overlay_scrolling(false)
        .vscrollbar_policy(gtk4::PolicyType::Always)
        .build();
    if let Some(vp) = editor_scroll
        .child()
        .and_then(|w| w.downcast::<gtk4::Viewport>().ok())
    {
        // Prevent GTK's automatic scroll-to-focus from jumping to the top of the note
        // when clicking embedded tables or refocusing the editor.
        vp.set_scroll_to_focus(false);
    }
    {
        let pf_map = page_frame.clone();
        let tv_map = text_view.clone();
        let sw_map = editor_scroll.clone();
        editor_scroll.connect_map(move |_| {
            let pf = pf_map.clone();
            let tv = tv_map.clone();
            let sw = sw_map.clone();
            gtk4::glib::idle_add_local_once(move || {
                tv.queue_resize();
                pf.queue_resize();
                sw.queue_resize();
            });
        });
    }
    editor_box.append(&editor_scroll);
    editor_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    editor_box.append(&status_bar);

    let toolbar = adw::ToolbarView::new();
    // Horizontal scrollable tab strip aligned directly next to the sidebar
    let tabs_bar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();
    let tabs_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::External)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .vexpand(true)
        .valign(gtk4::Align::Fill)
        .margin_start(0)
        .margin_end(16)
        .css_classes(["folium-tabs-scroll"])
        .child(&tabs_bar)
        .build();
    // Map vertical mouse wheel to horizontal scrolling when hovering the tabs area
    let tab_scroll_ctrl =
        gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let hadj = tabs_scroll.hadjustment();
    tab_scroll_ctrl.connect_scroll(move |_, _, dy| {
        let step = dy * 48.0;
        let max_val = (hadj.upper() - hadj.page_size()).max(hadj.lower());
        let next = (hadj.value() + step).clamp(hadj.lower(), max_val);
        hadj.set_value(next);
        gtk4::glib::Propagation::Stop
    });
    tabs_scroll.add_controller(tab_scroll_ctrl);

    // Thin horizontal scrollbar placed strictly BELOW the tabs (never overlapping text)
    // Only visible when open tabs overflow the available width.
    let tabs_hscrollbar = gtk4::Scrollbar::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .adjustment(&tabs_scroll.hadjustment())
        .valign(gtk4::Align::End)
        .visible(false)
        .css_classes(["folium-tabs-hscrollbar"])
        .build();
    let update_scrollbar_vis = {
        let sb = tabs_hscrollbar.clone();
        move |adj: &gtk4::Adjustment| {
            sb.set_visible(adj.upper() > adj.page_size() + 1.0);
        }
    };
    let hadj_vis = tabs_scroll.hadjustment();
    update_scrollbar_vis(&hadj_vis);
    hadj_vis.connect_upper_notify(update_scrollbar_vis.clone());
    hadj_vis.connect_page_size_notify(update_scrollbar_vis);

    let tabs_area = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(0)
        .hexpand(true)
        .valign(gtk4::Align::Fill)
        .build();
    tabs_area.append(&tabs_scroll);
    tabs_area.append(&tabs_hscrollbar);

    let header_inner = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(0)
        .hexpand(true)
        .css_classes(["folium-tabs-header"])
        .build();
    header_inner.append(&tabs_area);
    header_inner.append(
        &gtk4::WindowControls::builder()
            .side(gtk4::PackType::End)
            .valign(gtk4::Align::Center)
            .margin_end(8)
            .build(),
    );

    let header = gtk4::WindowHandle::builder().child(&header_inner).build();
    let save_btn = gtk4::Button::builder()
        .label(i18n.t("editor.save"))
        .css_classes(["suggested-action"])
        .build();

    let init_delay = state.borrow().config.auto_save_delay_ms.clamp(200, 30_000);
    let auto_save_delay_ms = Rc::new(RefCell::new(init_delay));
    let auto_save_source: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));

    // Debounced auto-save is always enabled while typing.
    {
        let delay = Rc::clone(&auto_save_delay_ms);
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        let flag_as = Rc::clone(&is_restoring_history);
        buffer.connect_changed(move |_| {
            if *flag_as.borrow() {
                return;
            }
            if let Some(id) = src.borrow_mut().take() {
                id.remove();
            }
            let wait_ms = *delay.borrow();
            let sb2 = sb.clone();
            let src2 = Rc::clone(&src);
            let id = gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(wait_ms),
                move || {
                    src2.borrow_mut().take();
                    sb2.emit_clicked();
                },
            );
            *src.borrow_mut() = Some(id);
        });
    }

    // Flush pending changes unconditionally when closing the window.
    {
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        window.connect_close_request(move |_| {
            if let Some(id) = src.borrow_mut().take() {
                id.remove();
            }
            sb.emit_clicked();
            gtk4::glib::Propagation::Proceed
        });
    }
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&editor_box));

    let init_secs = (init_delay as f64) / 1000.0;
    let delay_adj = gtk4::Adjustment::new(init_secs, 0.5, 10.0, 0.5, 1.0, 0.0);
    let delay_spin = gtk4::SpinButton::builder()
        .adjustment(&delay_adj)
        .digits(1)
        .numeric(true)
        .valign(gtk4::Align::Center)
        .width_chars(5)
        .build();
    let delay_row = adw::ActionRow::builder()
        .title(i18n.t("settings.autosave_delay_title"))
        .subtitle(i18n.t("settings.autosave_delay_subtitle"))
        .build();
    delay_row.add_suffix(&delay_spin);
    delay_row.set_sensitive(true);

    EditorView {
        toolbar,
        title_entry,
        tabs_bar,
        buffer,
        save_btn,
        auto_save_delay_ms,
        delay_spin,
        delay_row,
        status_bar,
        active_format,
        format_override,
        sync_format_ui,
        zoom_in_btn,
        zoom_out_btn,
        zoom_reset_btn,
        find_entry,
        format_btns,
    }
}

impl EditorView {
    pub fn sync_shortcut_tooltips(
        &self,
        i18n: &crate::i18n::I18n,
        shortcuts: &folium_core::config::ShortcutsConfig,
    ) {
        let base_find = i18n.t("editor.find_placeholder");
        let find_label = base_find.trim_end_matches(['.', '…']).trim();
        self.find_entry
            .set_tooltip_text(Some(&format_tip(find_label, &shortcuts.find_in_note)));

        let items = [
            ("undo", "toolbar.undo", shortcuts.undo.as_str()),
            ("redo", "toolbar.redo", shortcuts.redo.as_str()),
            ("bold", "toolbar.bold", shortcuts.bold.as_str()),
            ("italic", "toolbar.italic", shortcuts.italic.as_str()),
            (
                "underline",
                "toolbar.underline",
                shortcuts.underline.as_str(),
            ),
            (
                "strikethrough",
                "toolbar.strikethrough",
                shortcuts.strikethrough.as_str(),
            ),
        ];
        for (tag, key, shortcut) in items {
            if let Some((_, btn)) = self.format_btns.iter().find(|(t, _)| *t == tag) {
                let label = i18n.t(key);
                btn.set_tooltip_text(Some(&format_tip(label, shortcut)));
            }
        }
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
