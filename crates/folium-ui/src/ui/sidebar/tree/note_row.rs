use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{Folder, Note};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::state::{AppState, RefreshCallback, flush_active_note, now_unix};

use super::super::context_menu::make_ctx_item;
use super::super::info::{format_relative_short, format_timestamp_full, show_note_info_dialog};
use super::super::ops::{
    create_folder_from_ctx, create_note_from_ctx, duplicate_selected_items, handle_single_drop,
    move_items_into, paste_items_into, push_undo,
};
use super::super::rename::{attach_rename_stack, start_inline_rename};
use super::interaction::{attach_dynamic_drag_icon, attach_multi_select_click};
use super::make_tree_guides;

#[allow(clippy::too_many_arguments)]
pub(super) fn build_note_row(
    note: &Note,
    depth: i32,
    show_pin_icon: bool,
    folders: &[Folder],
    active_note_id: Option<&str>,
    list: &gtk4::ListBox,
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    refresh_self: &RefreshCallback,
    stack: &gtk4::Stack,
    content_stack: &gtk4::Stack,
    editor_title_entry: &gtk4::Entry,
    editor_buffer: &gtk4::TextBuffer,
) {
    let row = adw::ActionRow::builder()
        .title(&note.title)
        .activatable(true)
        .focusable(false)
        .build();
    row.add_css_class("folium-tree-row");

    if active_note_id == Some(note.id.as_str()) {
        row.add_css_class("active-note-row");
    }

    let prefix_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .build();

    prefix_box.append(&make_tree_guides(depth));

    let note_icon = gtk4::Image::builder()
        .icon_name("text-x-generic-symbolic")
        .build();
    prefix_box.append(&note_icon);
    attach_rename_stack(&prefix_box, &note.title);
    row.add_prefix(&prefix_box);

    let accessed_ts = note.last_accessed_at.unwrap_or(note.updated_at);
    let (time_now_label, time_week, time_month, time_year) = {
        let st = state.borrow();
        (
            st.i18n.t("time.now").to_string(),
            st.i18n.t("time.week").to_string(),
            st.i18n.t("time.month").to_string(),
            st.i18n.t("time.year").to_string(),
        )
    };
    let short_time = format_relative_short(
        accessed_ts,
        now_unix(),
        &time_now_label,
        &time_week,
        &time_month,
        &time_year,
    );
    let time_label = gtk4::Label::builder()
        .label(&short_time)
        .tooltip_text(format_timestamp_full(accessed_ts))
        .valign(gtk4::Align::Center)
        .margin_end(4)
        .css_classes(["caption", "dim-label", "numeric"])
        .build();
    row.add_suffix(&time_label);
    if show_pin_icon && note.pinned {
        row.add_suffix(&crate::ui::sidebar::pin::make_pin_icon());
    }

    let ctx_popover = gtk4::Popover::new();
    ctx_popover.set_parent(&row);
    ctx_popover.set_has_arrow(false);
    ctx_popover.set_halign(gtk4::Align::End);
    ctx_popover.set_position(gtk4::PositionType::Bottom);
    {
        let pop_cleanup = ctx_popover.clone();
        row.connect_destroy(move |_| {
            pop_cleanup.unparent();
        });
    }
    let ctx_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .width_request(210)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();

    let (lbl_rename, lbl_info, lbl_delete, sc_rename, sc_delete) = {
        let st = state.borrow();
        (
            st.i18n.t("ctx.rename").to_string(),
            st.i18n.t("ctx.info").to_string(),
            st.i18n.t("ctx.delete").to_string(),
            st.config.shortcuts.rename.clone(),
            st.config.shortcuts.delete.clone(),
        )
    };

    let (
        lbl_new_note,
        lbl_new_folder,
        sc_new_note,
        sc_new_folder,
        lbl_cut,
        lbl_copy,
        lbl_paste,
        lbl_dup,
    ) = {
        let st = state.borrow();
        (
            st.i18n.t("home.new_note").to_string(),
            st.i18n.t("home.new_folder").to_string(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
            st.i18n.t("ctx.cut").to_string(),
            st.i18n.t("ctx.copy").to_string(),
            st.i18n.t("ctx.paste").to_string(),
            st.i18n.t("ctx.duplicate").to_string(),
        )
    };
    let ctx_new_note_btn = make_ctx_item(&lbl_new_note, &sc_new_note);
    let ctx_new_folder_btn = make_ctx_item(&lbl_new_folder, &sc_new_folder);
    let ctx_cut_btn = make_ctx_item(&lbl_cut, "Ctrl+X");
    let ctx_copy_btn = make_ctx_item(&lbl_copy, "Ctrl+C");
    let ctx_paste_btn = make_ctx_item(&lbl_paste, "Ctrl+V");
    let ctx_dup_btn = make_ctx_item(&lbl_dup, "Ctrl+D");
    let ctx_rename_btn = make_ctx_item(&lbl_rename, &sc_rename);
    let ctx_info_btn = make_ctx_item(&lbl_info, "Alt+Enter");
    let ctx_delete_btn = make_ctx_item(&lbl_delete, &sc_delete);

    {
        let st_nn = Rc::clone(state);
        let rf_nn = Rc::clone(refresh_self);
        let pop_nn = ctx_popover.clone();
        let target_nn = note.folder_id.clone();
        ctx_new_note_btn.connect_clicked(move |_| {
            pop_nn.popdown();
            if create_note_from_ctx(&st_nn, target_nn.clone())
                && let Some(ref f) = *rf_nn.borrow()
            {
                f();
            }
        });
    }
    {
        let st_nf = Rc::clone(state);
        let rf_nf = Rc::clone(refresh_self);
        let pop_nf = ctx_popover.clone();
        let target_nf = note.folder_id.clone();
        ctx_new_folder_btn.connect_clicked(move |_| {
            pop_nf.popdown();
            if create_folder_from_ctx(&st_nf, target_nf.clone())
                && let Some(ref f) = *rf_nf.borrow()
            {
                f();
            }
        });
    }
    {
        let st_ct = Rc::clone(state);
        let pop_ct = ctx_popover.clone();
        let k_ct = format!("note:{}", note.id);
        ctx_cut_btn.connect_clicked(move |_| {
            pop_ct.popdown();
            let mut st = st_ct.borrow_mut();
            if !st.selected_items.contains(&k_ct) {
                st.selected_items.clear();
                st.selected_items.insert(k_ct.clone());
            }
            st.clipboard_items = st.selected_items.iter().cloned().collect();
            st.clipboard_is_cut = true;
        });
    }
    {
        let st_cp = Rc::clone(state);
        let pop_cp = ctx_popover.clone();
        let k_cp = format!("note:{}", note.id);
        ctx_copy_btn.connect_clicked(move |_| {
            pop_cp.popdown();
            {
                let mut st = st_cp.borrow_mut();
                if !st.selected_items.contains(&k_cp) {
                    st.selected_items.clear();
                    st.selected_items.insert(k_cp.clone());
                }
                st.clipboard_items = st.selected_items.iter().cloned().collect();
                st.clipboard_is_cut = false;
            }
        });
    }
    {
        let st_ps = Rc::clone(state);
        let rf_ps = Rc::clone(refresh_self);
        let pop_ps = ctx_popover.clone();
        let target_ps = note.folder_id.clone();
        ctx_paste_btn.connect_clicked(move |_| {
            pop_ps.popdown();
            let (items, is_cut) = {
                let st = st_ps.borrow();
                (st.clipboard_items.clone(), st.clipboard_is_cut)
            };
            let ok = if is_cut {
                let moved = move_items_into(&st_ps, &items, target_ps.clone());
                if moved {
                    let mut st = st_ps.borrow_mut();
                    st.clipboard_items.clear();
                    st.clipboard_is_cut = false;
                }
                moved
            } else {
                paste_items_into(&st_ps, &items, target_ps.clone())
            };
            if ok && let Some(ref f) = *rf_ps.borrow() {
                f();
            }
        });
    }
    {
        let st_dp = Rc::clone(state);
        let rf_dp = Rc::clone(refresh_self);
        let pop_dp = ctx_popover.clone();
        let k_dp = format!("note:{}", note.id);
        ctx_dup_btn.connect_clicked(move |_| {
            pop_dp.popdown();
            {
                let mut st = st_dp.borrow_mut();
                if !st.selected_items.contains(&k_dp) {
                    st.selected_items.clear();
                    st.selected_items.insert(k_dp.clone());
                }
            }
            if duplicate_selected_items(&st_dp)
                && let Some(ref f) = *rf_dp.borrow()
            {
                f();
            }
        });
    }

    ctx_box.append(&ctx_new_note_btn);
    ctx_box.append(&ctx_new_folder_btn);
    ctx_box.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(2)
            .margin_bottom(2)
            .build(),
    );
    ctx_box.append(&ctx_cut_btn);
    ctx_box.append(&ctx_copy_btn);
    ctx_box.append(&ctx_paste_btn);
    ctx_box.append(&ctx_dup_btn);
    ctx_box.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(2)
            .margin_bottom(2)
            .build(),
    );
    let (pin_label, pin_shortcut) = {
        let st = state.borrow();
        let key = crate::ui::sidebar::pin::pin_menu_key(note.pinned);
        (st.i18n.t(key).to_string(), st.config.shortcuts.pin.clone())
    };
    let ctx_pin_btn = make_ctx_item(&pin_label, &pin_shortcut);
    ctx_box.append(&ctx_pin_btn);
    ctx_box.append(&ctx_rename_btn);
    ctx_box.append(&ctx_info_btn);
    ctx_box.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(2)
            .margin_bottom(2)
            .build(),
    );
    ctx_box.append(&ctx_delete_btn);
    ctx_popover.set_child(Some(&ctx_box));

    let right_click = gtk4::GestureClick::builder().button(3).build();
    let pop_rc = ctx_popover.clone();
    right_click.connect_pressed(move |_, _, _, _| {
        pop_rc.popup();
    });
    row.add_controller(right_click);

    let pin_note_id = note.id.clone();
    let state_pin = Rc::clone(state);
    let refresh_pin = Rc::clone(refresh_self);
    let pop_pin = ctx_popover.clone();
    ctx_pin_btn.connect_clicked(move |_| {
        pop_pin.popdown();
        crate::ui::sidebar::pin::toggle_pin_notes(
            &state_pin,
            std::slice::from_ref(&pin_note_id),
            &refresh_pin,
        );
    });

    let rename_note_id = note.id.clone();
    let rename_current_title = note.title.clone();
    let state_r = Rc::clone(state);
    let refresh_r = Rc::clone(refresh_self);
    let title_entry_r = editor_title_entry.clone();
    let pop_r = ctx_popover.clone();
    let row_n = row.clone();
    ctx_rename_btn.connect_clicked(move |_| {
        pop_r.popdown();
        let state_c = Rc::clone(&state_r);
        let refresh_c = Rc::clone(&refresh_r);
        let nid = rename_note_id.clone();
        let te_c = title_entry_r.clone();
        start_inline_rename(
            &row_n,
            &rename_current_title,
            "text-x-generic-symbolic",
            move |new_title| {
                let mut st = state_c.borrow_mut();
                let mut updated = None;
                if let Some(ref vault) = st.vault
                    && let Ok(mut n) = vault.load_note(&nid)
                {
                    n.title = new_title.clone();
                    n.updated_at = now_unix();
                    let _ = vault.save_note(&n);
                    updated = Some(n);
                }
                let tabs_cb = st.tabs_cb.borrow().clone();
                if let Some(ref u) = updated {
                    if let Some(slot) = st.open_notes.iter_mut().find(|(id, _)| id == &u.id) {
                        slot.1 = u.title.clone();
                    }
                    if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(u.id.as_str()) {
                        st.active_note = Some(u.clone());
                        te_c.set_text(&u.title);
                    }
                }
                drop(st);
                if let Some(cb) = tabs_cb {
                    cb();
                }
                if let Some(ref f) = *refresh_c.borrow() {
                    f();
                }
            },
            {
                let refresh_cancel = Rc::clone(&refresh_r);
                move || {
                    if let Some(ref f) = *refresh_cancel.borrow() {
                        f();
                    }
                }
            },
        );
    });

    let info_note = note.clone();
    let info_folders = folders.to_vec();
    let state_info = Rc::clone(state);
    let window_info = window.clone();
    let pop_info = ctx_popover.clone();
    ctx_info_btn.connect_clicked(move |_| {
        pop_info.popdown();
        let fresh_note = state_info
            .borrow()
            .vault
            .as_ref()
            .and_then(|v| v.load_note(&info_note.id).ok())
            .unwrap_or_else(|| info_note.clone());
        show_note_info_dialog(&window_info, &fresh_note, &info_folders, &state_info);
    });

    let del_note_id = note.id.clone();
    let state_del = Rc::clone(state);
    let refresh_del = Rc::clone(refresh_self);
    let pop_del = ctx_popover.clone();
    let cs_del = content_stack.clone();
    let te_del = editor_title_entry.clone();
    let buf_del = editor_buffer.clone();
    ctx_delete_btn.connect_clicked(move |_| {
        pop_del.popdown();
        flush_active_note(&state_del);
        let mut cleared_active = false;
        let mut next_open_note: Option<Note> = None;
        {
            let mut st = state_del.borrow_mut();
            if let Some(ref vault) = st.vault
                && vault.trash_note(&del_note_id, now_unix()).is_ok()
            {
                st.undo_stack.push(crate::state::SidebarAction::TrashNote {
                    note_id: del_note_id.clone(),
                });
                st.redo_stack.clear();
            }
            st.open_notes.retain(|(oid, _)| oid != &del_note_id);
            if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(del_note_id.as_str()) {
                st.active_note = None;
                cleared_active = true;
                if let Some((next_id, _)) = st.open_notes.last().cloned()
                    && let Some(ref vault) = st.vault
                    && let Ok(n) = vault.load_note(&next_id)
                {
                    st.active_note = Some(n.clone());
                    next_open_note = Some(n);
                }
            }
        }
        if let Some(n) = next_open_note {
            te_del.set_text(&n.title);
            crate::buffer_adapter::load_blocks_into_buffer(&buf_del, &n.blocks);
        } else if cleared_active {
            te_del.set_text("");
            buf_del.set_text("");
            cs_del.set_visible_child_name("welcome");
        }
        let tabs_cb = state_del.borrow().tabs_cb.clone();
        if let Some(ref f) = *tabs_cb.borrow() {
            f();
        }
        if let Some(ref f) = *refresh_del.borrow() {
            f();
        }
    });

    let drag_source = gtk4::DragSource::builder()
        .actions(gtk4::gdk::DragAction::MOVE)
        .build();
    let n_key = format!("note:{}", note.id);
    state.borrow_mut().visible_order.push(n_key.clone());
    if state.borrow().selected_items.contains(&n_key) {
        row.add_css_class("active-note-row");
    }
    attach_multi_select_click(&row, n_key.clone(), state);

    let n_drag_state = Rc::clone(state);
    let n_drag_key = n_key;
    drag_source.connect_prepare(move |_, _, _| {
        let st = n_drag_state.borrow();
        let payload = if st.selected_items.contains(&n_drag_key) && st.selected_items.len() > 1 {
            st.selected_items
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            n_drag_key.clone()
        };
        Some(gtk4::gdk::ContentProvider::for_value(&payload.to_value()))
    });
    attach_dynamic_drag_icon(
        &drag_source,
        "text-x-generic-symbolic",
        note.title.clone(),
        format!("note:{}", note.id),
        state,
    );
    row.add_controller(drag_source);

    let target_parent = note.folder_id.clone();
    let drop_on_note = gtk4::DropTarget::new(gtk4::glib::Type::STRING, gtk4::gdk::DragAction::MOVE);
    let state_n = Rc::clone(state);
    let refresh_n = Rc::clone(refresh_self);
    drop_on_note.connect_drop(move |_, value, _, _| {
        if let Ok(note_id) = value.get::<String>() {
            let moves = {
                let st = state_n.borrow();
                if let Some(ref vault) = st.vault {
                    let folders = vault.load_folders().unwrap_or_default();
                    let mut recorded = Vec::new();
                    for raw in note_id.lines().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        let old_parent = if let Some(fid) = raw.strip_prefix("folder:") {
                            folders
                                .iter()
                                .find(|f| f.id == fid)
                                .and_then(|f| f.parent_id.clone())
                        } else {
                            let nid = raw.strip_prefix("note:").unwrap_or(raw);
                            vault.load_note(nid).ok().and_then(|n| n.folder_id)
                        };
                        if old_parent != target_parent
                            && handle_single_drop(vault, raw, target_parent.clone())
                        {
                            recorded.push((raw.to_string(), old_parent, target_parent.clone()));
                        }
                    }
                    recorded
                } else {
                    Vec::new()
                }
            };
            if !moves.is_empty() {
                push_undo(&state_n, crate::state::SidebarAction::Move { moves });
            }
            if let Some(ref f) = *refresh_n.borrow() {
                f();
            }
            return true;
        }
        false
    });
    row.add_controller(drop_on_note);

    let open_note = note.clone();
    let state_c = Rc::clone(state);
    let stack_c = stack.clone();
    let cs_c = content_stack.clone();
    let title_c = editor_title_entry.clone();
    let buf_c = editor_buffer.clone();
    let refresh_c = Rc::clone(refresh_self);
    row.connect_activated(move |_| {
        flush_active_note(&state_c);
        // Reload: the row holds a snapshot that may be older than the file.
        let mut opened = state_c
            .borrow()
            .vault
            .as_ref()
            .and_then(|v| v.load_note(&open_note.id).ok())
            .unwrap_or_else(|| open_note.clone());
        opened.last_accessed_at = Some(now_unix());
        {
            let mut st = state_c.borrow_mut();
            if let Some(ref vault) = st.vault {
                let _ = vault.save_note(&opened);
            }
            st.selected_folder_id = None;
            st.active_note = Some(opened.clone());
            if let Some(entry) = st.open_notes.iter_mut().find(|(id, _)| id == &opened.id) {
                entry.1 = opened.title.clone();
            } else {
                st.open_notes
                    .push((opened.id.clone(), opened.title.clone()));
            }
        }
        title_c.set_text(&opened.title);
        crate::buffer_adapter::load_blocks_into_buffer(&buf_c, &opened.blocks);
        stack_c.set_visible_child_name("editor");
        cs_c.set_visible_child_name("editor");
        if let Some(ref f) = *refresh_c.borrow() {
            f();
        }
        let tabs_cb = state_c.borrow().tabs_cb.clone();
        if let Some(ref f) = *tabs_cb.borrow() {
            f();
        }
    });

    {
        let motion = gtk4::EventControllerMotion::new();
        let nid_enter = note.id.clone();
        let st_enter = Rc::clone(state);
        motion.connect_enter(move |_, _, _| {
            st_enter.borrow_mut().hovered_item = Some((true, nid_enter.clone()));
        });
        let nid_leave = note.id.clone();
        let st_leave = Rc::clone(state);
        motion.connect_leave(move |_| {
            let mut st = st_leave.borrow_mut();
            if st.hovered_item.as_ref() == Some(&(true, nid_leave.clone())) {
                st.hovered_item = None;
            }
        });
        row.add_controller(motion);
    }

    state
        .borrow_mut()
        .sidebar_note_rows
        .insert(note.id.clone(), row.clone());

    list.append(&row);
}
