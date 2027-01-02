use std::cell::RefCell;
use std::rc::Rc;

use folium_core::Block;
use gtk4::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::AppState;

pub(super) fn attach_clipboard_and_keys(
    text_view: &gtk4::TextView,
    buffer: &gtk4::TextBuffer,
    state: &Rc<RefCell<AppState>>,
    i18n: &Rc<I18n>,
    history: &super::history::HistoryControls,
) {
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
        let undo_fn = Rc::clone(&history.do_undo);
        let redo_fn = Rc::clone(&history.do_redo);
        let buf_clip = buffer.clone();
        let tv_clip = text_view.clone();
        let rich_clip = Rc::clone(&rich_clipboard);
        buffer_adapter::table::set_on_change(Rc::clone(&history.schedule_snapshot));
        buffer_adapter::code_block::set_on_change(Rc::clone(&history.schedule_snapshot));
        let rec_clip = Rc::clone(&history.record_snapshot);
        let flag_clip = Rc::clone(&history.is_restoring_history);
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
                if key == gtk4::gdk::Key::Delete {
                    let deleted_table = buffer_adapter::table::delete_selected_cells();
                    let deleted_code =
                        buffer_adapter::code_block::delete_code_blocks_in_selection(&tv_clip);
                    if deleted_table || deleted_code {
                        return gtk4::glib::Propagation::Stop;
                    }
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
                && key
                    .name()
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case("v"))
                    .unwrap_or(false)
            {
                let buf_p = buf_clip.clone();
                let tv_p = tv_clip.clone();
                let rich_p = Rc::clone(&rich_clip);
                let rec_p = Rc::clone(&rec_clip);
                let flag_p = Rc::clone(&flag_clip);
                let plain_only = shift;
                tv_clip
                    .clipboard()
                    .read_text_async(None::<&gtk4::gio::Cancellable>, move |res| {
                        if let Ok(Some(text)) = res {
                            let text_str = text.to_string();
                            if plain_only {
                                buf_p.begin_user_action();
                                if let Some((mut s, mut e)) = buf_p.selection_bounds() {
                                    buf_p.delete(&mut s, &mut e);
                                }
                                buf_p.insert_at_cursor(&text_str);
                                buf_p.end_user_action();
                                rec_p();
                                return;
                            }
                            let rich_match = buffer_adapter::get_shared_rich_clipboard(&text_str)
                                .or_else(|| {
                                    rich_p
                                        .borrow()
                                        .as_ref()
                                        .filter(|(plain, _)| plain == &text_str)
                                        .map(|(_, blocks)| blocks.clone())
                                });

                            let from_rich = rich_match.is_some();
                            if let Some(blocks) = rich_match
                                .or_else(|| buffer_adapter::parse_markdown_to_blocks(&text_str))
                            {
                                *flag_p.borrow_mut() = true;
                                buffer_adapter::insert_blocks_at_cursor_with_spacing(
                                    &buf_p, &blocks, !from_rich,
                                );
                                buffer_adapter::autolink_buffer(&buf_p);
                                let inner = (tv_p.allocated_width()
                                    - tv_p.left_margin()
                                    - tv_p.right_margin())
                                .max(1);
                                buffer_adapter::sync_divider_widgets(&tv_p, inner);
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
        let undo_ctx = Rc::clone(&history.do_undo);
        let redo_ctx = Rc::clone(&history.do_redo);
        let rec_ctx = Rc::clone(&history.record_snapshot);

        let ctx_pop = gtk4::Popover::new();
        ctx_pop.set_parent(text_view);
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
}
