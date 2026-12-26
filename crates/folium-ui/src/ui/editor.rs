type RebuildFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{AutoSaveMode, Block, TextAlign};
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
    pub buffer: gtk4::TextBuffer,
    pub save_btn: gtk4::Button,
    pub auto_save_mode: Rc<RefCell<AutoSaveMode>>,
    pub auto_save_delay_ms: Rc<RefCell<u64>>,
    pub cfg_chk_off: gtk4::CheckButton,
    pub cfg_chk_on_close: gtk4::CheckButton,
    pub cfg_chk_on_type: gtk4::CheckButton,
    pub pop_chk_off: gtk4::CheckButton,
    pub pop_chk_on_close: gtk4::CheckButton,
    pub pop_chk_on_type: gtk4::CheckButton,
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

pub fn install_editor_css() {
    let page_css = gtk4::CssProvider::new();
    page_css.load_from_data(
        "
        .folium-page {
            background-color: alpha(@view_bg_color, 0.92);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: 12px;
            box-shadow: 0 6px 24px alpha(black, 0.25);
        }
        .folium-page-view, .folium-page-view text {
            background-color: transparent;
        }
        .color-swatch {
            min-width: 24px;
            min-height: 24px;
            padding: 0;
            border-radius: 6px;
            border: 1px solid alpha(@window_fg_color, 0.22);
        }
        .color-swatch:hover {
            border: 1px solid @window_fg_color;
        }
        .toolbar-active {
            background-color: alpha(@accent_bg_color, 0.28);
            color: @accent_color;
        }
        colorchooser {
            min-width: 340px;
            min-height: 280px;
        }
        colorchooser .color-editor,
        colorchooser colorswatch {
            min-height: 22px;
        }
        .sidebar-compact .folium-sidebar .navigation-sidebar,
        .sidebar-compact .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-compact .navigation-sidebar {
            padding: 0;
        }
        .folium-sidebar .navigation-sidebar row,
        .folium-sidebar .navigation-sidebar row:hover,
        .folium-sidebar .navigation-sidebar row:selected,
        .folium-sidebar .navigation-sidebar row:active,
        .active-note-row,
        .active-note-row:hover {
            border-radius: 6px;
        }
        .active-note-row {
            background-color: rgba(255, 255, 255, 0.1);
            color: inherit;
        }
        .active-note-row label,
        .active-note-row image {
            color: inherit;
        }
        .sidebar-compact .navigation-sidebar row,
        .sidebar-compact listbox row {
            min-height: 22px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 1px;
            padding-bottom: 1px;
            font-size: 0.90em;
        }
        .sidebar-compact .navigation-sidebar row > box,
        .sidebar-compact .navigation-sidebar row box.header,
        .sidebar-compact listbox row > box,
        .sidebar-compact listbox row box.header {
            min-height: 22px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row image,
        .sidebar-compact listbox row image {
            -gtk-icon-size: 13px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row label,
        .sidebar-compact listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row button,
        .sidebar-compact listbox row button {
            min-width: 20px;
            min-height: 20px;
            padding: 0;
            margin: 0;
        }
        .sidebar-compact .sidebar-actions {
            margin-top: 2px;
            margin-bottom: 2px;
        }
        .sidebar-compact .sidebar-actions button,
        .sidebar-compact .sidebar-actions menubutton > button,
        .sidebar-compact .sidebar-trash-btn,
        .sidebar-compact .sidebar-settings-btn {
            min-width: 24px;
            min-height: 24px;
            padding: 1px 4px;
            margin: 0;
        }
        .sidebar-compact .sidebar-actions image,
        .sidebar-compact .sidebar-trash-btn image,
        .sidebar-compact .sidebar-settings-btn image {
            -gtk-icon-size: 14px;
        }
        .sidebar-compact .sidebar-actions entry {
            min-height: 24px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 0.90em;
        }
        .sidebar-medium .folium-sidebar .navigation-sidebar,
        .sidebar-medium .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-medium .navigation-sidebar {
            padding: 0;
        }
        .sidebar-medium .navigation-sidebar row,
        .sidebar-medium listbox row {
            min-height: 26px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 2px;
            padding-bottom: 2px;
            font-size: 1.00em;
        }
        .sidebar-medium .navigation-sidebar row > box,
        .sidebar-medium .navigation-sidebar row box.header,
        .sidebar-medium listbox row > box,
        .sidebar-medium listbox row box.header {
            min-height: 26px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row image,
        .sidebar-medium listbox row image {
            -gtk-icon-size: 15px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row label,
        .sidebar-medium listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row button,
        .sidebar-medium listbox row button {
            min-width: 22px;
            min-height: 22px;
            padding: 0;
            margin: 0;
        }
        .sidebar-medium .sidebar-actions {
            margin-top: 2px;
            margin-bottom: 2px;
        }
        .sidebar-medium .sidebar-actions button,
        .sidebar-medium .sidebar-actions menubutton > button,
        .sidebar-medium .sidebar-trash-btn,
        .sidebar-medium .sidebar-settings-btn {
            min-width: 26px;
            min-height: 26px;
            padding: 2px 5px;
            margin: 0;
        }
        .sidebar-medium .sidebar-actions image,
        .sidebar-medium .sidebar-trash-btn image,
        .sidebar-medium .sidebar-settings-btn image {
            -gtk-icon-size: 15px;
        }
        .sidebar-medium .sidebar-actions entry {
            min-height: 26px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 1.00em;
        }
        .sidebar-large .folium-sidebar .navigation-sidebar,
        .sidebar-large .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-large .navigation-sidebar {
            padding: 0;
        }
        .sidebar-large .navigation-sidebar row,
        .sidebar-large listbox row {
            min-height: 30px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 3px;
            padding-bottom: 3px;
            font-size: 1.12em;
        }
        .sidebar-large .navigation-sidebar row > box,
        .sidebar-large .navigation-sidebar row box.header,
        .sidebar-large listbox row > box,
        .sidebar-large listbox row box.header {
            min-height: 30px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row image,
        .sidebar-large listbox row image {
            -gtk-icon-size: 17px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row label,
        .sidebar-large listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row button,
        .sidebar-large listbox row button {
            min-width: 26px;
            min-height: 26px;
            padding: 0;
            margin: 0;
        }

        /* Trash row action buttons: always keep comfortable click targets in all densities */
        .sidebar-compact .folium-sidebar listbox row button,
        .sidebar-medium .folium-sidebar listbox row button,
        .sidebar-large .folium-sidebar listbox row button,
        .folium-sidebar.sidebar-compact listbox row button,
        .folium-sidebar.sidebar-medium listbox row button,
        .folium-sidebar.sidebar-large listbox row button,
        .folium-sidebar listbox row button.flat,
        .folium-sidebar listbox row button.destructive-action {
            min-height: 30px;
            min-width: 30px;
            padding: 4px 10px;
            border-radius: 6px;
        }
        .sidebar-large .sidebar-actions {
            margin-top: 3px;
            margin-bottom: 3px;
        }
        .sidebar-large .sidebar-actions button,
        .sidebar-large .sidebar-actions menubutton > button,
        .sidebar-large .sidebar-trash-btn,
        .sidebar-large .sidebar-settings-btn {
            min-width: 30px;
            min-height: 30px;
            padding: 3px 6px;
            margin: 0;
        }
        .sidebar-large .sidebar-actions image,
        .sidebar-large .sidebar-trash-btn image,
        .sidebar-large .sidebar-settings-btn image {
            -gtk-icon-size: 17px;
        }
        .sidebar-large .sidebar-actions entry {
            min-height: 30px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 1.12em;
        }
        


",
    );
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &page_css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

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
        .width_chars(24)
        .max_width_chars(48)
        .xalign(0.5)
        .hexpand(false)
        .visible(true)
        .css_classes(["title-4", "flat"])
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
                rs.borrow_mut().push(current);
                let cursor_off = buf.cursor_position();
                *flag.borrow_mut() = true;
                buffer_adapter::load_blocks_into_buffer(&buf, &blocks);
                let max_off = buf.end_iter().offset();
                let target_iter = buf.iter_at_offset(cursor_off.clamp(0, max_off));
                buf.place_cursor(&target_iter);
                *last.borrow_mut() = blocks;
                *flag.borrow_mut() = false;
                tv.queue_draw();
            }
            tv.grab_focus();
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
                us.borrow_mut().push(current);
                let cursor_off = buf.cursor_position();
                *flag.borrow_mut() = true;
                buffer_adapter::load_blocks_into_buffer(&buf, &blocks);
                let max_off = buf.end_iter().offset();
                let target_iter = buf.iter_at_offset(cursor_off.clamp(0, max_off));
                buf.place_cursor(&target_iter);
                *last.borrow_mut() = blocks;
                *flag.borrow_mut() = false;
                tv.queue_draw();
            }
            tv.grab_focus();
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

    {
        let pending = Rc::new(RefCell::new(false));
        let schedule = {
            let rec = Rc::clone(&record_snapshot);
            let pending = Rc::clone(&pending);
            let flag = Rc::clone(&is_restoring_history);
            Rc::new(move || {
                if *flag.borrow() || *pending.borrow() {
                    return;
                }
                *pending.borrow_mut() = true;
                let rec_c = Rc::clone(&rec);
                let pending_c = Rc::clone(&pending);
                gtk4::glib::idle_add_local_once(move || {
                    *pending_c.borrow_mut() = false;
                    rec_c();
                });
            })
        };
        // Deferred so a multi-step edit becomes a single undo entry.
        let s0 = Rc::clone(&schedule);
        buffer.connect_changed(move |_| s0());
        let s1 = Rc::clone(&schedule);
        buffer.connect_apply_tag(move |_, _, _, _| s1());
        let s2 = Rc::clone(&schedule);
        buffer.connect_remove_tag(move |_, _, _, _| s2());
    }

    type RichClipboard = Rc<RefCell<Option<(String, Vec<Block>)>>>;
    let rich_clipboard: RichClipboard = Rc::new(RefCell::new(None));
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let undo_fn = Rc::clone(&do_undo);
        let redo_fn = Rc::clone(&do_redo);
        let buf_clip = buffer.clone();
        let tv_clip = text_view.clone();
        let rich_clip = Rc::clone(&rich_clipboard);
        let rec_clip = Rc::clone(&record_snapshot);
        let flag_clip = Rc::clone(&is_restoring_history);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            if matches!(key, gtk4::gdk::Key::BackSpace | gtk4::gdk::Key::Delete) {
                let cursor_iter = buf_clip.iter_at_offset(buf_clip.cursor_position());
                let cur_line = cursor_iter.line();
                if buffer_adapter::is_divider_line(&buf_clip, cur_line) {
                    buffer_adapter::delete_divider_line(&buf_clip, cur_line);
                    rec_clip();
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::BackSpace
                    && cursor_iter.line_offset() == 0
                    && cur_line > 0
                    && buffer_adapter::is_divider_line(&buf_clip, cur_line - 1)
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
                undo_fn();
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
                redo_fn();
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
                    *rich_clip.borrow_mut() = Some((plain, blocks));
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
                    *rich_clip.borrow_mut() = Some((plain, blocks));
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
                            let rich_match = rich_p
                                .borrow()
                                .as_ref()
                                .filter(|(plain, _)| plain == &text_str)
                                .map(|(_, blocks)| blocks.clone());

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
    toolbar_slot.append(&btn_undo);
    toolbar_slot.append(&btn_redo);
    toolbar_slot.append(&make_sep());

    let active_format = Rc::new(RefCell::new(buffer_adapter::ActiveFormat::default()));
    let format_override = Rc::new(RefCell::new(false));
    let mut inline_btns: Vec<(&'static str, gtk4::Button)> = Vec::new();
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

    let sync_format_ui: Rc<dyn Fn()> = {
        let af = Rc::clone(&active_format);
        let btns = inline_btns.clone();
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
                let next = buffer_adapter::toggle_inline_tag_state(&buf, tag_s, cur);
                fmt.set_tag(tag_s, next);
            }
            *ov.borrow_mut() = true;
            sync();
            rec();
            tv.grab_focus();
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
    {
        let sz = Rc::clone(&current_font_size);
        let af = Rc::clone(&active_format);
        let flag = Rc::clone(&is_restoring_history);
        buffer.connect_insert_text(move |buf, loc, text| {
            if *flag.borrow() || buffer_adapter::is_loading_buffer() || text.is_empty() {
                return;
            }
            let mut fmt = af.borrow().clone();
            fmt.font_size = *sz.borrow();
            let start_off = loc.offset();
            let char_len = text.chars().count() as i32;
            let buf_c = buf.clone();
            let flag_c = Rc::clone(&flag);
            gtk4::glib::idle_add_local_once(move || {
                if *flag_c.borrow() {
                    return;
                }
                let max_off = buf_c.end_iter().offset();
                let s_off = start_off.clamp(0, max_off);
                let e_off = (start_off + char_len).clamp(0, max_off);
                if e_off > s_off {
                    let start = buf_c.iter_at_offset(s_off);
                    let end = buf_c.iter_at_offset(e_off);
                    buffer_adapter::apply_active_format_range(&buf_c, &start, &end, &fmt);
                }
            });
        });
    }
    {
        let af = Rc::clone(&active_format);
        let ov = Rc::clone(&format_override);
        let sz = Rc::clone(&current_font_size);
        let flag = Rc::clone(&is_restoring_history);
        let sync_cpn = Rc::clone(&sync_format_ui);
        buffer.connect_cursor_position_notify(move |buf| {
            if *flag.borrow() || *ov.borrow() {
                return;
            }
            let off = buf.cursor_position();
            if off > 0 {
                let mut prev = buf.iter_at_offset(off);
                prev.backward_char();
                let fmt = buffer_adapter::ActiveFormat::from_iter(&prev);
                *sz.borrow_mut() = fmt.font_size;
                *af.borrow_mut() = fmt;
                sync_cpn();
            }
        });
    }
    let btn_font_dec = make_tb_btn("value-decrease-symbolic", "toolbar.font_dec");
    let btn_font_inc = make_tb_btn("value-increase-symbolic", "toolbar.font_inc");

    let font_size_label = gtk4::Label::builder()
        .label("12")
        .width_chars(3)
        .css_classes(["numeric"])
        .build();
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
                buffer_adapter::apply_font_size(&buf, prev);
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
                buffer_adapter::apply_font_size(&buf, pts);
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
            buffer_adapter::apply_font_size(&buf, pts);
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
            buffer_adapter::apply_font_size(&buf, next_sz);
            rec();
            tv.grab_focus();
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
            buffer_adapter::apply_font_size(&buf, next_sz);
            rec();
            tv.grab_focus();
        });
    }

    toolbar_slot.append(&btn_font_dec);
    toolbar_slot.append(&font_size_btn);
    toolbar_slot.append(&btn_font_inc);
    toolbar_slot.append(&make_sep());

    let make_color_swatch = |hex: &str| {
        let safe = hex.trim_start_matches('#');
        let class_name = format!("color-swatch-{safe}");
        let btn = gtk4::Button::builder()
            .width_request(24)
            .height_request(24)
            .tooltip_text(hex)
            .css_classes(["color-swatch", &class_name])
            .build();
        let css = gtk4::CssProvider::new();
        css.load_from_data(&format!(
            ".{class_name} {{ background-color: {hex}; background-image: none; }}"
        ));
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        btn
    };

    let default_colors: &[&str] = &[
        "#99c1f1", "#8ff0a4", "#f9f06b", "#ffbe6f", "#f66151", "#dc8add", "#cdab8f", "#ffffff",
        "#77767b", "#62a0ea", "#57e389", "#f8e45c", "#ffa348", "#ed333b", "#c061cb", "#b5835a",
        "#f6f5f4", "#5e5c64", "#3584e4", "#33d17a", "#f6d32d", "#ff7800", "#e01b24", "#9141ac",
        "#986a44", "#deddda", "#3d3846", "#1c71d8", "#2ec27e", "#f5c211", "#e66100", "#c01c28",
        "#813d9c", "#865e3c", "#c0bfbc", "#241f31", "#1a5fb4", "#26a269", "#e5a50a", "#c64600",
        "#a51d2d", "#613583", "#63452c", "#9a9996", "#000000",
    ];
    let recent_colors: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    let push_recent = Rc::new({
        let recent_colors = Rc::clone(&recent_colors);
        move |hex: &str| {
            let mut list = recent_colors.borrow_mut();
            list.retain(|c| !c.eq_ignore_ascii_case(hex));
            list.insert(0, hex.to_string());
            list.truncate(9);
        }
    });

    let i18n_dialog = Rc::clone(i18n);
    let open_custom_color_window = {
        let rec_custom = Rc::clone(&record_snapshot);
        let window_parent = window.clone();
        let push_recent = Rc::clone(&push_recent);
        move |is_fg: bool, buf: gtk4::TextBuffer, tv: gtk4::TextView, rebuild_ref: RebuildFn| {
            let dlg = adw::Window::builder()
                .title(i18n_dialog.t("color.choose_title"))
                .transient_for(&window_parent)
                .modal(true)
                .default_width(480)
                .default_height(380)
                .resizable(true)
                .build();

            let toolbar = adw::ToolbarView::new();
            let header = adw::HeaderBar::builder()
                .show_end_title_buttons(false)
                .build();
            let cancel_btn = gtk4::Button::builder()
                .label(i18n_dialog.t("color.cancel"))
                .build();
            let select_btn = gtk4::Button::builder()
                .label(i18n_dialog.t("color.select"))
                .css_classes(["suggested-action"])
                .build();
            header.pack_start(&cancel_btn);
            header.pack_end(&select_btn);
            toolbar.add_top_bar(&header);

            #[allow(deprecated)]
            let chooser = gtk4::ColorChooserWidget::builder()
                .use_alpha(false)
                .show_editor(true)
                .hexpand(true)
                .vexpand(true)
                .margin_top(16)
                .margin_bottom(16)
                .margin_start(16)
                .margin_end(16)
                .build();
            #[allow(deprecated)]
            chooser.set_rgba(&gtk4::gdk::RGBA::new(0.21, 0.52, 0.89, 1.0));
            toolbar.set_content(Some(&chooser));
            dlg.set_content(Some(&toolbar));

            {
                let d = dlg.clone();
                let t = tv.clone();
                cancel_btn.connect_clicked(move |_| {
                    d.close();
                    t.grab_focus();
                });
            }
            {
                let d = dlg.clone();
                let ch = chooser.clone();
                let pr = Rc::clone(&push_recent);
                let rec_c = Rc::clone(&rec_custom);
                select_btn.connect_clicked(move |_| {
                    #[allow(deprecated)]
                    let rgba = ch.rgba();
                    let r = (rgba.red() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let g = (rgba.green() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let bl = (rgba.blue() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let hex = format!("#{r:02x}{g:02x}{bl:02x}");

                    pr(&hex);
                    if is_fg {
                        buffer_adapter::apply_foreground(&buf, &hex);
                    } else {
                        buffer_adapter::apply_background(&buf, &hex);
                    }
                    rec_c();
                    if let Some(ref f) = *rebuild_ref.borrow() {
                        f();
                    }
                    d.close();
                    tv.grab_focus();
                });
            }

            dlg.present();
        }
    };
    let open_custom_color_window = Rc::new(open_custom_color_window);

    let fg_pop = gtk4::Popover::new();
    let bg_pop = gtk4::Popover::new();

    let rebuild_color_popovers: RebuildFn = Rc::new(RefCell::new(None));
    let rebuild_impl: Rc<dyn Fn()> = {
        let fg_pop = fg_pop.clone();
        let bg_pop = bg_pop.clone();
        let buf_fg = buffer.clone();
        let buf_bg = buffer.clone();
        let tv_fg = text_view.clone();
        let tv_bg = text_view.clone();
        let recent_colors = Rc::clone(&recent_colors);
        let push_recent = Rc::clone(&push_recent);
        let open_custom = Rc::clone(&open_custom_color_window);
        let rebuild_self = Rc::clone(&rebuild_color_popovers);
        let rec_rb = Rc::clone(&record_snapshot);
        let lbl_recent = i18n.t("color.recent").to_string();
        let lbl_remove_fg = i18n.t("color.remove_fg").to_string();
        let lbl_remove_bg = i18n.t("color.remove_bg").to_string();
        let lbl_custom = i18n.t("color.custom").to_string();

        Rc::new(move || {
            let recents = recent_colors.borrow().clone();

            let build_palette =
                |is_fg: bool, pop: &gtk4::Popover, buf: &gtk4::TextBuffer, tv: &gtk4::TextView| {
                    let container = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Vertical)
                        .spacing(6)
                        .margin_top(8)
                        .margin_bottom(8)
                        .margin_start(8)
                        .margin_end(8)
                        .build();

                    if !recents.is_empty() {
                        container.append(
                            &gtk4::Label::builder()
                                .label(lbl_recent.as_str())
                                .xalign(0.0)
                                .css_classes(["caption", "dim-label"])
                                .build(),
                        );
                        let recent_grid = gtk4::Grid::builder()
                            .row_spacing(4)
                            .column_spacing(4)
                            .build();
                        for (i, hex) in recents.iter().enumerate() {
                            let swatch = make_color_swatch(hex);
                            let b = buf.clone();
                            let t = tv.clone();
                            let p = pop.clone();
                            let hex_owned = hex.clone();
                            let pr = Rc::clone(&push_recent);
                            let rf = Rc::clone(&rebuild_self);
                            swatch.connect_clicked(move |_| {
                                pr(&hex_owned);
                                if is_fg {
                                    buffer_adapter::apply_foreground(&b, &hex_owned);
                                } else {
                                    buffer_adapter::apply_background(&b, &hex_owned);
                                }
                                p.popdown();
                                if let Some(ref f) = *rf.borrow() {
                                    f();
                                }
                                t.grab_focus();
                            });
                            recent_grid.attach(&swatch, (i % 9) as i32, (i / 9) as i32, 1, 1);
                        }
                        container.append(&recent_grid);
                        container.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
                    }

                    let grid = gtk4::Grid::builder()
                        .row_spacing(4)
                        .column_spacing(4)
                        .build();

                    for (i, hex) in default_colors.iter().enumerate() {
                        let swatch = make_color_swatch(hex);
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let hex_owned = (*hex).to_string();
                        let pr = Rc::clone(&push_recent);
                        let rf = Rc::clone(&rebuild_self);
                        swatch.connect_clicked(move |_| {
                            pr(&hex_owned);
                            if is_fg {
                                buffer_adapter::apply_foreground(&b, &hex_owned);
                            } else {
                                buffer_adapter::apply_background(&b, &hex_owned);
                            }
                            p.popdown();
                            if let Some(ref f) = *rf.borrow() {
                                f();
                            }
                            t.grab_focus();
                        });
                        grid.attach(&swatch, (i % 9) as i32, (i / 9) as i32, 1, 1);
                    }
                    container.append(&grid);

                    let actions = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Horizontal)
                        .spacing(6)
                        .margin_top(2)
                        .build();

                    let clear_btn = gtk4::Button::builder()
                        .label(if is_fg {
                            lbl_remove_fg.as_str()
                        } else {
                            lbl_remove_bg.as_str()
                        })
                        .css_classes(["flat"])
                        .hexpand(true)
                        .build();
                    {
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let rec_c = Rc::clone(&rec_rb);
                        clear_btn.connect_clicked(move |_| {
                            buffer_adapter::clear_color(&b, if is_fg { "fg:" } else { "bg:" });
                            rec_c();
                            p.popdown();
                            t.grab_focus();
                        });
                    }

                    let add_btn = gtk4::Button::builder()
                        .label(lbl_custom.as_str())
                        .css_classes(["flat"])
                        .build();
                    {
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let oc = Rc::clone(&open_custom);
                        let rf = Rc::clone(&rebuild_self);
                        add_btn.connect_clicked(move |_| {
                            p.popdown();
                            oc(is_fg, b.clone(), t.clone(), Rc::clone(&rf));
                        });
                    }

                    actions.append(&clear_btn);
                    actions.append(&add_btn);
                    container.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
                    container.append(&actions);

                    pop.set_child(Some(&container));
                };

            build_palette(true, &fg_pop, &buf_fg, &tv_fg);
            build_palette(false, &bg_pop, &buf_bg, &tv_bg);
        })
    };
    *rebuild_color_popovers.borrow_mut() = Some(Rc::clone(&rebuild_impl));
    rebuild_impl();

    // Static color indicator bars (like Google Docs: "A" with bar underneath).
    let make_color_bar = |initial_hex: &str, class_name: &str| {
        let bar = gtk4::Box::builder()
            .width_request(16)
            .height_request(3)
            .halign(gtk4::Align::Center)
            .css_classes([class_name])
            .build();
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(&format!(
            ".{class_name} {{ background-color: {initial_hex}; border-radius: 1px; }}"
        ));
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
            );
        }
        bar
    };

    let fg_bar = make_color_bar("currentColor", "folium-fg-indicator");
    let fg_child = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(1)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .build();
    fg_child.append(
        &gtk4::Label::builder()
            .use_markup(true)
            .label("<b>A</b>")
            .build(),
    );
    fg_child.append(&fg_bar);

    let btn_fg = gtk4::MenuButton::builder()
        .child(&fg_child)
        .tooltip_text(i18n.t("toolbar.fg_color"))
        .css_classes(["flat", "circular"])
        .popover(&fg_pop)
        .build();

    let bg_bar = make_color_bar("transparent", "folium-bg-indicator");
    let bg_child = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(1)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .build();
    bg_child.append(&gtk4::Image::from_icon_name("document-edit-symbolic"));
    bg_child.append(&bg_bar);

    let btn_bg = gtk4::MenuButton::builder()
        .child(&bg_child)
        .tooltip_text(i18n.t("toolbar.bg_color"))
        .css_classes(["flat", "circular"])
        .popover(&bg_pop)
        .build();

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
            item.connect_clicked(move |_| {
                buffer_adapter::apply_alignment(&buf, align);
                menu_btn.set_icon_name(icon);
                rec();
                pop.popdown();
                tv.grab_focus();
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
                tv.grab_focus();
            });
            list_box.append(&item);
        }
        list_pop.set_child(Some(&list_box));
        toolbar_slot.append(&list_btn);

        {
            let key_ctrl_list = gtk4::EventControllerKey::new();
            let buf_list = buffer.clone();
            key_ctrl_list.connect_key_pressed(move |_, key, _, mods| {
                let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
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

    // Block controls: Text style dropdown (Normal, Title, Subtitle, H1-H3) with hover preview and divider.
    {
        let heading_pop = gtk4::Popover::new();
        let heading_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let saved_heading: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(None));
        let heading_committed = Rc::new(RefCell::new(false));

        {
            let buf_show = buffer.clone();
            let saved_show = Rc::clone(&saved_heading);
            let comm_show = Rc::clone(&heading_committed);
            heading_pop.connect_show(move |_| {
                *saved_show.borrow_mut() = buffer_adapter::current_heading_tag(&buf_show);
                *comm_show.borrow_mut() = false;
            });
        }
        {
            let buf_close = buffer.clone();
            let saved_close = Rc::clone(&saved_heading);
            let comm_close = Rc::clone(&heading_committed);
            heading_pop.connect_closed(move |_| {
                if !*comm_close.borrow() {
                    buffer_adapter::set_heading_tag(&buf_close, *saved_close.borrow());
                }
            });
        }

        for (label_key, tag_opt, markup_wrap) in [
            ("toolbar.normal", None, ("<span>", "</span>")),
            (
                "toolbar.title",
                Some("block:title"),
                ("<span size='xx-large' weight='bold'>", "</span>"),
            ),
            (
                "toolbar.subtitle",
                Some("block:subtitle"),
                ("<span size='large' foreground='#888888'>", "</span>"),
            ),
            (
                "toolbar.h1",
                Some("block:h1"),
                ("<span size='x-large' weight='bold'>", "</span>"),
            ),
            (
                "toolbar.h2",
                Some("block:h2"),
                ("<span size='large' weight='bold'>", "</span>"),
            ),
            (
                "toolbar.h3",
                Some("block:h3"),
                ("<span size='medium' weight='bold'>", "</span>"),
            ),
        ] {
            let lbl = gtk4::Label::builder()
                .use_markup(true)
                .label(format!(
                    "{}{}{}",
                    markup_wrap.0,
                    i18n.t(label_key),
                    markup_wrap.1
                ))
                .xalign(0.0)
                .build();
            let item = gtk4::Button::builder()
                .child(&lbl)
                .css_classes(["flat"])
                .halign(gtk4::Align::Fill)
                .build();

            let motion = gtk4::EventControllerMotion::new();
            let buf_m = buffer.clone();
            motion.connect_enter(move |_, _, _| {
                buffer_adapter::set_heading_tag(&buf_m, tag_opt);
            });
            item.add_controller(motion);

            let buf = buffer.clone();
            let tv = text_view.clone();
            let pop = heading_pop.clone();
            let rec = Rc::clone(&record_snapshot);
            let comm = Rc::clone(&heading_committed);
            item.connect_clicked(move |_| {
                *comm.borrow_mut() = true;
                buffer_adapter::set_heading_tag(&buf, tag_opt);
                rec();
                pop.popdown();
                tv.grab_focus();
            });
            heading_box.append(&item);
        }

        heading_pop.set_child(Some(&heading_box));
        let btn_heading_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_start(8)
            .margin_end(4)
            .build();
        let btn_heading_label = gtk4::Label::builder()
            .label(i18n.t("toolbar.normal"))
            .width_chars(10)
            .max_width_chars(10)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build();
        let btn_heading_arrow = gtk4::Image::from_icon_name("pan-down-symbolic");
        btn_heading_box.append(&btn_heading_label);
        btn_heading_box.append(&btn_heading_arrow);

        let btn_heading = gtk4::MenuButton::builder()
            .child(&btn_heading_box)
            .tooltip_text(i18n.t("toolbar.text_style"))
            .css_classes(["flat"])
            .popover(&heading_pop)
            .build();
        toolbar_slot.append(&btn_heading);
    }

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
            tv.grab_focus();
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
            let fl = font_label.clone();
            let rec = Rc::clone(&record_snapshot);
            let af = Rc::clone(&active_format);
            let ov = Rc::clone(&format_override);
            let fam = family.clone();
            item.connect_clicked(move |_| {
                af.borrow_mut().font_family = Some(fam.clone());
                *ov.borrow_mut() = true;
                buffer_adapter::apply_font_family(&buf, &fam);
                fl.set_label(&fam);
                rec();
                pop.popdown();
                tv.grab_focus();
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
    // Undo, Redo | Text Style | Font | Size (- 12 +) | B I U S | Colors | Align, Lists | Divider
    {
        let mut children: Vec<gtk4::Widget> = Vec::new();
        let mut cur = toolbar_slot.first_child();
        while let Some(w) = cur {
            cur = w.next_sibling();
            children.push(w);
        }
        // Expected current order (20 widgets):
        // 0:undo 1:redo 2:sep 3:B 4:I 5:U 6:S 7:sep 8:dec 9:size 10:inc 11:sep
        // 12:fg 13:bg 14:sep 15:align 16:list 17:sep 18:heading 19:divider (20 widgets)
        if children.len() == 20 {
            let mut order: Vec<gtk4::Widget> = vec![
                children[0].clone(),  // undo
                children[1].clone(),  // redo
                children[2].clone(),  // sep
                children[18].clone(), // text style (Normal)
                btn_font_family.upcast(),
                children[7].clone(),  // sep
                children[8].clone(),  // font dec
                children[9].clone(),  // font size
                children[10].clone(), // font inc
                children[11].clone(), // sep
                children[3].clone(),  // B
                children[4].clone(),  // I
                children[5].clone(),  // U
                children[6].clone(),  // S
                children[12].clone(), // fg
                children[13].clone(), // bg
                children[14].clone(), // sep
                children[15].clone(), // align
                children[16].clone(), // list
                children[17].clone(), // sep
                children[19].clone(), // divider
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

    let find_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();

    let find_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("editor.find_placeholder"))
        .width_chars(22)
        .valign(gtk4::Align::Center)
        .build();

    let find_count_label = gtk4::Label::builder()
        .label("")
        .width_chars(5)
        .css_classes(["caption", "dim-label", "numeric"])
        .valign(gtk4::Align::Center)
        .build();

    let find_prev_btn = gtk4::Button::builder()
        .icon_name("go-up-symbolic")
        .tooltip_text(i18n.t("editor.find_prev"))
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .valign(gtk4::Align::Center)
        .build();

    let find_next_btn = gtk4::Button::builder()
        .icon_name("go-down-symbolic")
        .tooltip_text(i18n.t("editor.find_next"))
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .valign(gtk4::Align::Center)
        .build();

    find_box.append(&find_entry);
    find_box.append(&find_count_label);
    find_box.append(&find_prev_btn);
    find_box.append(&find_next_btn);

    {
        let entry_c = find_entry.clone();
        *clear_find_on_click.borrow_mut() = Some(Rc::new(move || {
            if !entry_c.text().is_empty() {
                entry_c.set_text("");
            }
        }));
    }

    let find_matches: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let find_index: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));

    let highlight_match: Rc<dyn Fn(usize, bool)> = {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let cnt_lbl = find_count_label.clone();
        let cur_tag = search_current_tag.clone();
        let flag = Rc::clone(&is_restoring_history);
        Rc::new(move |idx: usize, select_text: bool| {
            *flag.borrow_mut() = true;
            buf.remove_tag(&cur_tag, &buf.start_iter(), &buf.end_iter());
            let list = matches.borrow();
            if list.is_empty() {
                *flag.borrow_mut() = false;
                cnt_lbl.set_label("");
                return;
            }
            let wrapped = idx % list.len();
            *idx_rc.borrow_mut() = wrapped;
            let (s_off, e_off) = list[wrapped];
            let s = buf.iter_at_offset(s_off);
            let e = buf.iter_at_offset(e_off);
            buf.apply_tag(&cur_tag, &s, &e);
            if select_text {
                buf.select_range(&s, &e);
            }
            *flag.borrow_mut() = false;
            let mut mark_iter = s;
            tv.scroll_to_iter(&mut mark_iter, 0.15, false, 0.0, 0.0);
            cnt_lbl.set_label(&format!("{}/{}", wrapped + 1, list.len()));
        })
    };

    let run_find: Rc<dyn Fn(bool)> = {
        let entry = find_entry.clone();
        let buf = buffer.clone();
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let cnt_lbl = find_count_label.clone();
        let prev_btn = find_prev_btn.clone();
        let next_btn = find_next_btn.clone();
        let hl = Rc::clone(&highlight_match);
        let match_tag = search_match_tag.clone();
        let cur_tag = search_current_tag.clone();
        let flag = Rc::clone(&is_restoring_history);
        Rc::new(move |jump_to_first: bool| {
            let query = entry.text().to_string().to_lowercase();
            let mut found = Vec::new();

            *flag.borrow_mut() = true;
            buf.remove_tag(&match_tag, &buf.start_iter(), &buf.end_iter());
            buf.remove_tag(&cur_tag, &buf.start_iter(), &buf.end_iter());
            if !query.is_empty() {
                let mut cur = buf.start_iter();
                while let Some((s, e)) =
                    cur.forward_search(&query, gtk4::TextSearchFlags::CASE_INSENSITIVE, None)
                {
                    buf.apply_tag(&match_tag, &s, &e);
                    found.push((s.offset(), e.offset()));
                    cur = e;
                }
            }
            *flag.borrow_mut() = false;

            let count = found.len();
            *matches.borrow_mut() = found;
            let has_matches = count > 0;
            prev_btn.set_sensitive(has_matches);
            next_btn.set_sensitive(has_matches);

            if query.is_empty() {
                cnt_lbl.set_label("");
            } else if count == 0 {
                cnt_lbl.set_label("0/0");
            } else if jump_to_first {
                *idx_rc.borrow_mut() = 0;
                hl(0, true);
            } else {
                let cur_i = (*idx_rc.borrow()).min(count - 1);
                hl(cur_i, false);
            }
        })
    };

    {
        let rf = Rc::clone(&run_find);
        find_entry.connect_search_changed(move |_| rf(true));
    }
    {
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        find_next_btn.connect_clicked(move |_| {
            let len = matches.borrow().len();
            if len > 0 {
                let next = (*idx_rc.borrow() + 1) % len;
                hl(next, true);
            }
        });
    }
    {
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        find_prev_btn.connect_clicked(move |_| {
            let len = matches.borrow().len();
            if len > 0 {
                let prev = (*idx_rc.borrow() + len - 1) % len;
                hl(prev, true);
            }
        });
    }
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let entry_c = find_entry.clone();
        let tv_c = text_view.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            if key == gtk4::gdk::Key::Escape {
                entry_c.set_text("");
                tv_c.grab_focus();
                return gtk4::glib::Propagation::Stop;
            }
            if matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter) {
                let len = matches.borrow().len();
                if len > 0 {
                    let target = if shift {
                        (*idx_rc.borrow() + len - 1) % len
                    } else {
                        (*idx_rc.borrow() + 1) % len
                    };
                    hl(target, true);
                }
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        find_entry.add_controller(key_ctrl);
    }

    let lbl_words_unit = i18n.t("editor.words").to_string();
    let lbl_chars_unit = i18n.t("editor.chars").to_string();
    let stats_label = gtk4::Label::builder()
        .label(format!("0 {lbl_words_unit} • 0 {lbl_chars_unit}"))
        .xalign(0.5)
        .valign(gtk4::Align::Center)
        .css_classes(["caption", "dim-label", "numeric"])
        .build();

    {
        let stats_lbl = stats_label.clone();
        let lw = lbl_words_unit.clone();
        let lc = lbl_chars_unit.clone();
        let rf = Rc::clone(&run_find);
        buffer.connect_changed(move |buf| {
            let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
            let words = text.split_whitespace().count();
            let chars = text.chars().count();
            stats_lbl.set_label(&format!("{words} {lw} • {chars} {lc}"));
            rf(false);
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

    let zoom_pct = Rc::new(RefCell::new(100.0f64));
    let zoom_css = gtk4::CssProvider::new();
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &zoom_css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );
    }

    let zoom_reset_btn = gtk4::Button::builder()
        .label("150%")
        .tooltip_text(i18n.t("editor.zoom_reset"))
        .css_classes(["flat", "caption", "numeric"])
        .build();

    let zoom_adj = gtk4::Adjustment::new(150.0, 50.0, 250.0, 10.0, 25.0, 0.0);
    let zoom_scale = gtk4::Scale::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .adjustment(&zoom_adj)
        .draw_value(false)
        .width_request(110)
        .valign(gtk4::Align::Center)
        .build();

    let page_frame = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Center)
        .hexpand(true)
        .vexpand(true)
        .width_request(794)
        .margin_top(36)
        .margin_bottom(32)
        .margin_start(32)
        .margin_end(32)
        .css_classes(["folium-page"])
        .build();
    page_frame.append(&text_view);

    let apply_zoom: Rc<dyn Fn(f64)> = {
        let zp = Rc::clone(&zoom_pct);
        let zcss = zoom_css.clone();
        let zbtn = zoom_reset_btn.clone();
        let zscale = zoom_scale.clone();
        let pf = page_frame.clone();
        let tv = text_view.clone();
        let zbuf = buffer.clone();
        Rc::new(move |val: f64| {
            let clamped = val.clamp(50.0, 250.0).round();
            *zp.borrow_mut() = clamped;
            const A4_VIEW_SCALE: f64 = 1.5;
            let factor = clamped / 100.0;
            let render_scale = factor * A4_VIEW_SCALE;

            let scaled_width = (794.0 * render_scale).round() as i32;
            pf.set_width_request(scaled_width);

            let scaled_margin = (56.0 * render_scale).round() as i32;
            tv.set_top_margin(scaled_margin);
            tv.set_bottom_margin(scaled_margin);
            tv.set_left_margin(scaled_margin);
            tv.set_right_margin(scaled_margin);

            let pt = (12.0 * render_scale).round();
            zcss.load_from_data(&format!(".folium-page-view {{ font-size: {pt}pt; }}"));
            buffer_adapter::scale_font_tags(&zbuf, render_scale);
            let inner_width = (scaled_width - 2 * scaled_margin).max(1);
            buffer_adapter::sync_divider_widgets(&tv, inner_width);

            zbtn.set_label(&format!("{}%", clamped as i32));
            if (zscale.value() - clamped).abs() > 0.5 {
                zscale.set_value(clamped);
            }
        })
    };

    {
        let tv_sync = text_view.clone();
        let pf_sync = page_frame.clone();
        buffer.connect_changed(move |_| {
            let tv_i = tv_sync.clone();
            let pf_i = pf_sync.clone();
            gtk4::glib::idle_add_local_once(move || {
                let w = pf_i.width_request();
                let inner = (w - tv_i.left_margin() - tv_i.right_margin()).max(1);
                buffer_adapter::sync_divider_widgets(&tv_i, inner);
            });
        });
    }

    let zoom_out_btn = gtk4::Button::builder()
        .icon_name("zoom-out-symbolic")
        .tooltip_text(i18n.t("editor.zoom_out"))
        .css_classes(["flat", "circular"])
        .build();
    let zoom_in_btn = gtk4::Button::builder()
        .icon_name("zoom-in-symbolic")
        .tooltip_text(i18n.t("editor.zoom_in"))
        .css_classes(["flat", "circular"])
        .build();

    {
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        zoom_out_btn.connect_clicked(move |_| {
            let cur = *zp.borrow();
            az(cur - 10.0);
        });
    }
    {
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        zoom_in_btn.connect_clicked(move |_| {
            let cur = *zp.borrow();
            az(cur + 10.0);
        });
    }
    apply_zoom(100.0);

    {
        let az = Rc::clone(&apply_zoom);
        zoom_reset_btn.connect_clicked(move |_| az(100.0));
    }
    {
        let az = Rc::clone(&apply_zoom);
        zoom_scale.connect_value_changed(move |s| az(s.value()));
    }
    {
        let scroll_ctrl =
            gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        scroll_ctrl.connect_scroll(move |ctrl, _, dy| {
            let state = ctrl.current_event_state();
            if state.contains(gtk4::gdk::ModifierType::CONTROL_MASK) {
                let delta = if dy < 0.0 { 10.0 } else { -10.0 };
                let cur = *zp.borrow();
                az(cur + delta);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        text_view.add_controller(scroll_ctrl);
    }

    let zoom_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(2)
        .valign(gtk4::Align::Center)
        .build();
    zoom_box.append(&zoom_out_btn);
    zoom_box.append(&zoom_scale);
    zoom_box.append(&zoom_in_btn);
    zoom_box.append(&zoom_reset_btn);

    status_bar.set_start_widget(Some(&find_box));
    status_bar.set_center_widget(Some(&stats_label));
    status_bar.set_end_widget(Some(&zoom_box));

    let editor_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    editor_box.append(&editor_topbar);
    editor_box.append(&topbar_bottom_sep);
    editor_box.append(
        &gtk4::ScrolledWindow::builder()
            .child(&page_frame)
            .vexpand(true)
            .overlay_scrolling(false)
            .vscrollbar_policy(gtk4::PolicyType::Always)
            .build(),
    );
    editor_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    editor_box.append(&status_bar);

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&title_entry));
    let save_btn = gtk4::Button::builder()
        .label(i18n.t("editor.save"))
        .css_classes(["suggested-action"])
        .build();

    let (init_mode, init_delay) = {
        let st = state.borrow();
        (
            st.config.auto_save,
            st.config.auto_save_delay_ms.clamp(200, 30_000),
        )
    };
    let auto_save_mode = Rc::new(RefCell::new(init_mode));
    let auto_save_delay_ms = Rc::new(RefCell::new(init_delay));
    let auto_save_source: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));

    let save_opts_pop = gtk4::Popover::new();
    let save_opts_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(12)
        .build();

    save_opts_box.append(
        &gtk4::Label::builder()
            .label(i18n.t("editor.autosave_heading"))
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );

    let chk_off = gtk4::CheckButton::with_label(i18n.t("editor.autosave_off"));
    let chk_on_close = gtk4::CheckButton::with_label(i18n.t("editor.autosave_on_close"));
    chk_on_close.set_group(Some(&chk_off));
    let chk_on_type = gtk4::CheckButton::with_label(i18n.t("editor.autosave_on_type"));
    chk_on_type.set_group(Some(&chk_off));

    match init_mode {
        AutoSaveMode::Off => chk_off.set_active(true),
        AutoSaveMode::OnClose => chk_on_close.set_active(true),
        AutoSaveMode::OnType => chk_on_type.set_active(true),
    }

    let cfg_chk_off = gtk4::CheckButton::new();
    let cfg_chk_on_close = gtk4::CheckButton::new();
    cfg_chk_on_close.set_group(Some(&cfg_chk_off));
    let cfg_chk_on_type = gtk4::CheckButton::new();
    cfg_chk_on_type.set_group(Some(&cfg_chk_off));

    match init_mode {
        AutoSaveMode::Off => cfg_chk_off.set_active(true),
        AutoSaveMode::OnClose => cfg_chk_on_close.set_active(true),
        AutoSaveMode::OnType => cfg_chk_on_type.set_active(true),
    }

    let syncing_autosave = Rc::new(RefCell::new(false));
    let bind_autosave_radio =
        |chk: &gtk4::CheckButton, mirror: &gtk4::CheckButton, mode: AutoSaveMode| {
            let asm = Rc::clone(&auto_save_mode);
            let st = Rc::clone(state);
            let pop = save_opts_pop.clone();
            let m = mirror.clone();
            let sync = Rc::clone(&syncing_autosave);
            chk.connect_toggled(move |b| {
                if !b.is_active() || *sync.borrow() {
                    return;
                }
                *sync.borrow_mut() = true;
                *asm.borrow_mut() = mode;
                if !m.is_active() {
                    m.set_active(true);
                }
                {
                    let mut s = st.borrow_mut();
                    let cfg_path = s.config_path.clone();
                    if let Err(err) = s.config.set_auto_save(mode, &cfg_path) {
                        eprintln!("Failed to save auto-save setting: {err}");
                    }
                }
                *sync.borrow_mut() = false;
                let p = pop.clone();
                gtk4::glib::idle_add_local_once(move || p.popdown());
            });
        };
    bind_autosave_radio(&chk_off, &cfg_chk_off, AutoSaveMode::Off);
    bind_autosave_radio(&chk_on_close, &cfg_chk_on_close, AutoSaveMode::OnClose);
    bind_autosave_radio(&chk_on_type, &cfg_chk_on_type, AutoSaveMode::OnType);

    save_opts_box.append(&chk_off);
    save_opts_box.append(&chk_on_close);
    save_opts_box.append(&chk_on_type);
    save_opts_pop.set_child(Some(&save_opts_box));

    let save_split = adw::SplitButton::builder()
        .label(i18n.t("editor.save"))
        .popover(&save_opts_pop)
        .css_classes(["suggested-action"])
        .build();
    {
        let sb = save_btn.clone();
        save_split.connect_clicked(move |_| {
            sb.emit_clicked();
        });
    }

    {
        let asm = Rc::clone(&auto_save_mode);
        let delay = Rc::clone(&auto_save_delay_ms);
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        let flag_as = Rc::clone(&is_restoring_history);
        buffer.connect_changed(move |_| {
            if *flag_as.borrow() || *asm.borrow() != AutoSaveMode::OnType {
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

    {
        let asm = Rc::clone(&auto_save_mode);
        let sb = save_btn.clone();
        window.connect_close_request(move |_| {
            if *asm.borrow() == AutoSaveMode::OnClose {
                sb.emit_clicked();
            }
            gtk4::glib::Propagation::Proceed
        });
    }

    header.pack_end(&save_split);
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
    delay_row.set_sensitive(init_mode == AutoSaveMode::OnType);

    EditorView {
        toolbar,
        title_entry,
        buffer,
        save_btn,
        auto_save_mode,
        auto_save_delay_ms,
        cfg_chk_off,
        cfg_chk_on_close,
        cfg_chk_on_type,
        pop_chk_off: chk_off,
        pop_chk_on_close: chk_on_close,
        pop_chk_on_type: chk_on_type,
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
