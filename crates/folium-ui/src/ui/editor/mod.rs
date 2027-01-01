use std::cell::RefCell;
use std::rc::Rc;

use folium_core::TextAlign;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::AppState;

mod autoscroll;

pub(super) type RebuildFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
pub(super) type SyncUiSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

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
    pub cards_rail: cards::NoteCardsRail,
    pub cards_switch_cb: cards::CardsSwitchCallback,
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

pub mod cards;
mod caret;
mod clipboard_keys;
mod color;
pub mod css;
pub mod find;
mod history;
mod layout;
mod toolbar_blocks;
mod toolbar_font;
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

    let history = history::build_history(&buffer, &text_view, state);
    let do_undo = Rc::clone(&history.do_undo);
    let do_redo = Rc::clone(&history.do_redo);
    let record_snapshot = Rc::clone(&history.record_snapshot);
    let is_restoring_history = Rc::clone(&history.is_restoring_history);

    clipboard_keys::attach_clipboard_and_keys(&text_view, &buffer, state, i18n, &history);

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
    let toolbar_font::FontSizeControls {
        btn_dec: btn_font_dec,
        size_btn: font_size_btn,
        btn_inc: btn_font_inc,
    } = toolbar_font::build_font_size_controls(toolbar_font::FontSizeDeps {
        buffer: &buffer,
        text_view: &text_view,
        i18n,
        current_font_size: &current_font_size,
        active_format: &active_format,
        format_override: &format_override,
        sync_font_size_ui_slot: &sync_font_size_ui_slot,
        record_snapshot: &record_snapshot,
    });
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

    toolbar_blocks::build_block_controls(toolbar_blocks::BlocksDeps {
        toolbar_slot: &toolbar_slot,
        buffer: &buffer,
        text_view: &text_view,
        i18n,
        pending_align: &pending_align,
        sync_align_ui_slot: &sync_align_ui_slot,
        record_snapshot: &record_snapshot,
    });

    let btn_font_family = toolbar_font::build_font_family_button(
        &buffer,
        &text_view,
        i18n,
        &active_format,
        &format_override,
        &sync_font_family_ui_slot,
        &record_snapshot,
    );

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

    let cards_switch_cb: cards::CardsSwitchCallback = Rc::new(RefCell::new(None));
    let cards_rail = cards::build_note_cards_rail(state, i18n, {
        let cb_slot = Rc::clone(&cards_switch_cb);
        Rc::new(move |nid: String| {
            if let Some(ref cb) = *cb_slot.borrow() {
                cb(nid);
            }
        })
    });

    let stats_label = gtk4::Label::builder()
        .label("")
        .css_classes(["caption", "dim-label"])
        .build();

    {
        let lbl_words = i18n.t("info.words").to_string();
        let lbl_chars = i18n.t("info.chars").to_string();
        let lbl_stats = stats_label.clone();
        let cards_stats_slot = Rc::clone(&cards_rail.active_stats);
        let state_stats = Rc::clone(state);
        let update_stats = move |buf: &gtk4::TextBuffer| {
            let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
            let words = text.split_whitespace().count();
            let chars = text.chars().count();
            lbl_stats.set_label(&format!("{words} {lbl_words} • {chars} {lbl_chars}"));
            if let Some(note_id) = state_stats
                .borrow()
                .active_note
                .as_ref()
                .map(|n| n.id.clone())
            {
                cards::NoteCardsRail::set_active_stats_in_slot(
                    &cards_stats_slot,
                    &note_id,
                    words,
                    chars,
                );
            }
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
    } = {
        let initial_zoom = state.borrow().config.editor_zoom_pct as f64;
        let state_z = Rc::clone(state);
        let debounce_id: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));
        let on_zoom_changed: Rc<dyn Fn(u32)> = Rc::new(move |pct| {
            state_z.borrow_mut().config.editor_zoom_pct = pct.clamp(50, 250);
            if let Some(id) = debounce_id.borrow_mut().take() {
                id.remove();
            }
            let st_save = Rc::clone(&state_z);
            let slot = Rc::clone(&debounce_id);
            let id = gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(250),
                move || {
                    slot.borrow_mut().take();
                    if let Some(cfg_path) = folium_core::AppConfig::default_config_path() {
                        let _ = st_save
                            .borrow_mut()
                            .config
                            .set_editor_zoom_pct(pct, &cfg_path);
                    }
                },
            );
            *debounce_id.borrow_mut() = Some(id);
        });
        zoom::build_zoom_controls(&buffer, &text_view, i18n, initial_zoom, on_zoom_changed)
    };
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

    find_box.set_hexpand(false);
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

    autoscroll::install_selection_autoscroll(&editor_scroll, &text_view, &buffer);
    editor_box.append(&editor_scroll);
    editor_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    editor_box.append(&status_bar);

    let cards_topbar_sg = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    cards_topbar_sg.add_widget(&cards_rail.header);
    cards_topbar_sg.add_widget(&editor_topbar);

    let cards_footer_sg = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    cards_footer_sg.add_widget(&cards_rail.footer);
    cards_footer_sg.add_widget(&status_bar);

    let editor_with_cards = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(0)
        .hexpand(true)
        .vexpand(true)
        .build();
    editor_box.set_hexpand(true);
    editor_with_cards.append(&cards_rail.root);
    editor_with_cards.append(&editor_box);

    let toolbar = adw::ToolbarView::new();
    let layout::EditorChrome {
        header,
        tabs_bar,
        save_btn,
        auto_save_delay_ms,
        delay_spin,
        delay_row,
    } = layout::build_chrome(window, &buffer, state, i18n, &is_restoring_history);
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&editor_with_cards));

    EditorView {
        toolbar,
        title_entry,
        tabs_bar,
        cards_rail,
        cards_switch_cb,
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
