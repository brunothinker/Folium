use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Folder, Note};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::state::{AppState, RefreshCallback, flush_active_note, now_unix};

use super::context_menu::make_ctx_item;
use super::info::{
    format_relative_short, format_timestamp_full, show_folder_info_dialog, show_note_info_dialog,
};
use super::ops::{
    create_folder_from_ctx, create_note_from_ctx, duplicate_selected_items, handle_single_drop,
    move_items_into, paste_items_into, push_undo,
};
use super::rename::{attach_rename_stack, start_inline_rename};

fn sync_selection_classes(st: &AppState) {
    for (id, row) in &st.sidebar_folder_rows {
        let key = format!("folder:{id}");
        if st.selected_items.contains(&key) {
            row.add_css_class("active-note-row");
        } else {
            row.remove_css_class("active-note-row");
        }
    }
    for (id, row) in &st.sidebar_note_rows {
        let key = format!("note:{id}");
        if st.selected_items.contains(&key) {
            row.add_css_class("active-note-row");
        } else {
            row.remove_css_class("active-note-row");
        }
    }
}

fn attach_multi_select_click(row: &adw::ActionRow, key: String, state: &Rc<RefCell<AppState>>) {
    let click = gtk4::GestureClick::builder()
        .button(1)
        .propagation_phase(gtk4::PropagationPhase::Capture)
        .build();
    let st_c = Rc::clone(state);
    let key_for_release = key.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        let mods = gesture.current_event_state();
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);

        let mut st = st_c.borrow_mut();
        if ctrl {
            if !st.selected_items.remove(&key) {
                st.selected_items.insert(key.clone());
            }
            st.selection_anchor = Some(key.clone());
            sync_selection_classes(&st);
            gesture.set_state(gtk4::EventSequenceState::Claimed);
        } else if shift {
            if let Some(anchor) = st.selection_anchor.clone()
                && let (Some(a), Some(b)) = (
                    st.visible_order.iter().position(|k| k == &anchor),
                    st.visible_order.iter().position(|k| k == &key),
                )
            {
                let (start, end) = if a <= b { (a, b) } else { (b, a) };
                st.selected_items.clear();
                for i in start..=end {
                    let k = st.visible_order[i].clone();
                    st.selected_items.insert(k);
                }
            } else {
                st.selected_items.clear();
                st.selected_items.insert(key.clone());
                st.selection_anchor = Some(key.clone());
            }
            sync_selection_classes(&st);
            gesture.set_state(gtk4::EventSequenceState::Claimed);
        } else if !st.selected_items.contains(&key) {
            st.selected_items.clear();
            st.selected_items.insert(key.clone());
            st.selection_anchor = Some(key.clone());
            sync_selection_classes(&st);
        }
    });
    let st_r = Rc::clone(state);
    let key_r = key_for_release;
    click.connect_released(move |gesture, _, _, _| {
        let mods = gesture.current_event_state();
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        if !ctrl && !shift {
            let mut st = st_r.borrow_mut();
            if st.selected_items.len() > 1 && st.selected_items.contains(&key_r) {
                st.selected_items.clear();
                st.selected_items.insert(key_r.clone());
                st.selection_anchor = Some(key_r.clone());
                sync_selection_classes(&st);
            }
        }
    });
    row.add_controller(click);
}

fn attach_dynamic_drag_icon(
    drag_source: &gtk4::DragSource,
    icon_name: &'static str,
    single_title: String,
    key: String,
    state: &Rc<RefCell<AppState>>,
) {
    let st_c = Rc::clone(state);
    drag_source.connect_drag_begin(move |ds, _| {
        let st = st_c.borrow();
        let is_pt = st.config.language.starts_with("pt");
        let label_text = if st.selected_items.contains(&key) && st.selected_items.len() > 1 {
            let n = st.selected_items.len();
            if is_pt {
                format!("{n} itens")
            } else {
                format!("{n} items")
            }
        } else {
            single_title.clone()
        };
        let drag_icon = gtk4::DragIcon::for_drag(&ds.drag().unwrap());
        let box_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(8)
            .margin_end(8)
            .css_classes(["card"])
            .build();
        let icon = gtk4::Image::from_icon_name(icon_name);
        let lbl = gtk4::Label::new(Some(&label_text));
        box_row.append(&icon);
        box_row.append(&lbl);
        drag_icon.set_child(Some(&box_row));
    });
}

pub fn make_tree_guides(depth: i32) -> gtk4::Box {
    let guides = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(0)
        .build();

    for _ in 0..depth {
        let spacer = gtk4::Box::builder().width_request(14).build();
        let line = gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Vertical)
            .margin_top(2)
            .margin_bottom(2)
            .css_classes(["dim-label"])
            .build();
        let tail = gtk4::Box::builder().width_request(10).build();
        guides.append(&spacer);
        guides.append(&line);
        guides.append(&tail);
    }

    guides
}

#[allow(clippy::too_many_arguments)]
pub fn populate_tree_level(
    parent_id: Option<&str>,
    depth: i32,
    folders: &[Folder],
    notes: &[Note],
    expanded: &HashSet<String>,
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
    let child_folders: Vec<&Folder> = folders
        .iter()
        .filter(|f| f.parent_id.as_deref() == parent_id)
        .collect();

    for folder in child_folders {
        let is_expanded = expanded.contains(&folder.id);
        let row = adw::ActionRow::builder()
            .title(&folder.name)
            .activatable(true)
            .focusable(false)
            .build();
        row.add_css_class("folium-tree-row");

        let prefix_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .build();

        prefix_box.append(&make_tree_guides(depth));

        let chevron = gtk4::Image::from_icon_name(if is_expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        });
        let folder_icon = gtk4::Image::from_icon_name(if is_expanded {
            "folder-open-symbolic"
        } else {
            "folder-symbolic"
        });
        prefix_box.append(&chevron);
        prefix_box.append(&folder_icon);
        attach_rename_stack(&prefix_box, &folder.name);
        row.add_prefix(&prefix_box);

        let fid_toggle = folder.id.clone();
        let state_c = Rc::clone(state);
        let refresh_c = Rc::clone(refresh_self);
        row.connect_activated(move |_| {
            {
                let mut st = state_c.borrow_mut();
                st.selected_folder_id = Some(fid_toggle.clone());
                if st.expanded_folders.contains(&fid_toggle) {
                    st.expanded_folders.remove(&fid_toggle);
                } else {
                    st.expanded_folders.insert(fid_toggle.clone());
                }
            }
            if let Some(ref f) = *refresh_c.borrow() {
                f();
            }
        });

        let drop_target =
            gtk4::DropTarget::new(gtk4::glib::Type::STRING, gtk4::gdk::DragAction::MOVE);
        let fid_drop = folder.id.clone();
        let state_d = Rc::clone(state);
        let refresh_d = Rc::clone(refresh_self);
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                let moves = {
                    let st = state_d.borrow();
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
                            if old_parent != Some(fid_drop.clone())
                                && handle_single_drop(vault, raw, Some(fid_drop.clone()))
                            {
                                recorded.push((
                                    raw.to_string(),
                                    old_parent,
                                    Some(fid_drop.clone()),
                                ));
                            }
                        }
                        recorded
                    } else {
                        Vec::new()
                    }
                };
                if !moves.is_empty() {
                    push_undo(&state_d, crate::state::SidebarAction::Move { moves });
                }
                state_d
                    .borrow_mut()
                    .expanded_folders
                    .insert(fid_drop.clone());
                if let Some(ref f) = *refresh_d.borrow() {
                    f();
                }
                return true;
            }
            false
        });
        row.add_controller(drop_target);

        let f_drag_src = gtk4::DragSource::builder()
            .actions(gtk4::gdk::DragAction::MOVE)
            .build();
        let f_key = format!("folder:{}", folder.id);
        state.borrow_mut().visible_order.push(f_key.clone());
        if state.borrow().selected_items.contains(&f_key) {
            row.add_css_class("active-note-row");
        }
        attach_multi_select_click(&row, f_key.clone(), state);

        let f_drag_state = Rc::clone(state);
        let f_drag_key = f_key;
        f_drag_src.connect_prepare(move |_, _, _| {
            let st = f_drag_state.borrow();
            let payload = if st.selected_items.contains(&f_drag_key) && st.selected_items.len() > 1
            {
                st.selected_items
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                f_drag_key.clone()
            };
            Some(gtk4::gdk::ContentProvider::for_value(&payload.to_value()))
        });
        attach_dynamic_drag_icon(
            &f_drag_src,
            "folder-symbolic",
            folder.name.clone(),
            format!("folder:{}", folder.id),
            state,
        );
        row.add_controller(f_drag_src);

        let f_popover = gtk4::Popover::new();
        f_popover.set_parent(&row);
        f_popover.set_has_arrow(false);
        f_popover.set_halign(gtk4::Align::End);
        f_popover.set_position(gtk4::PositionType::Bottom);
        {
            let pop_cleanup = f_popover.clone();
            row.connect_destroy(move |_| {
                pop_cleanup.unparent();
            });
        }
        let f_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .width_request(210)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(4)
            .margin_end(4)
            .build();

        let (
            f_lbl_new_note,
            f_lbl_new_folder,
            f_sc_new_note,
            f_sc_new_folder,
            f_lbl_cut,
            f_lbl_copy,
            f_lbl_paste,
            f_lbl_dup,
            f_lbl_rename,
            f_lbl_info,
            f_lbl_delete,
            f_sc_rename,
            f_sc_delete,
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
                st.i18n.t("ctx.rename").to_string(),
                st.i18n.t("ctx.info").to_string(),
                st.i18n.t("ctx.delete").to_string(),
                st.config.shortcuts.rename.clone(),
                st.config.shortcuts.delete.clone(),
            )
        };
        let f_new_note_btn = make_ctx_item(&f_lbl_new_note, &f_sc_new_note);
        let f_new_folder_btn = make_ctx_item(&f_lbl_new_folder, &f_sc_new_folder);
        let f_cut_btn = make_ctx_item(&f_lbl_cut, "Ctrl+X");
        let f_copy_btn = make_ctx_item(&f_lbl_copy, "Ctrl+C");
        let f_paste_btn = make_ctx_item(&f_lbl_paste, "Ctrl+V");
        let f_dup_btn = make_ctx_item(&f_lbl_dup, "Ctrl+D");
        let f_rename_btn = make_ctx_item(&f_lbl_rename, &f_sc_rename);
        let f_info_btn = make_ctx_item(&f_lbl_info, "Alt+Enter");
        let f_delete_btn = make_ctx_item(&f_lbl_delete, &f_sc_delete);
        {
            let st_in = Rc::clone(state);
            let win_in = window.clone();
            let pop_in = f_popover.clone();
            let folder_in = folder.clone();
            f_info_btn.connect_clicked(move |_| {
                pop_in.popdown();
                let folders_all = st_in
                    .borrow()
                    .vault
                    .as_ref()
                    .and_then(|v| v.load_folders().ok())
                    .unwrap_or_default();
                show_folder_info_dialog(&win_in, &folder_in, &folders_all, &st_in);
            });
        }

        {
            let st_nn = Rc::clone(state);
            let rf_nn = Rc::clone(refresh_self);
            let pop_nn = f_popover.clone();
            let fid_nn = folder.id.clone();
            f_new_note_btn.connect_clicked(move |_| {
                pop_nn.popdown();
                if create_note_from_ctx(&st_nn, Some(fid_nn.clone()))
                    && let Some(ref f) = *rf_nn.borrow()
                {
                    f();
                }
            });
        }
        {
            let st_nf = Rc::clone(state);
            let rf_nf = Rc::clone(refresh_self);
            let pop_nf = f_popover.clone();
            let fid_nf = folder.id.clone();
            f_new_folder_btn.connect_clicked(move |_| {
                pop_nf.popdown();
                if create_folder_from_ctx(&st_nf, Some(fid_nf.clone()))
                    && let Some(ref f) = *rf_nf.borrow()
                {
                    f();
                }
            });
        }
        {
            let st_ct = Rc::clone(state);
            let pop_ct = f_popover.clone();
            let k_ct = format!("folder:{}", folder.id);
            f_cut_btn.connect_clicked(move |_| {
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
            let pop_cp = f_popover.clone();
            let k_cp = format!("folder:{}", folder.id);
            f_copy_btn.connect_clicked(move |_| {
                pop_cp.popdown();
                let mut st = st_cp.borrow_mut();
                if !st.selected_items.contains(&k_cp) {
                    st.selected_items.clear();
                    st.selected_items.insert(k_cp.clone());
                }
                st.clipboard_items = st.selected_items.iter().cloned().collect();
                st.clipboard_is_cut = false;
            });
        }
        {
            let st_ps = Rc::clone(state);
            let rf_ps = Rc::clone(refresh_self);
            let pop_ps = f_popover.clone();
            let fid_ps = folder.id.clone();
            f_paste_btn.connect_clicked(move |_| {
                pop_ps.popdown();
                let (items, is_cut) = {
                    let st = st_ps.borrow();
                    (st.clipboard_items.clone(), st.clipboard_is_cut)
                };
                let ok = if is_cut {
                    let moved = move_items_into(&st_ps, &items, Some(fid_ps.clone()));
                    if moved {
                        let mut st = st_ps.borrow_mut();
                        st.clipboard_items.clear();
                        st.clipboard_is_cut = false;
                    }
                    moved
                } else {
                    paste_items_into(&st_ps, &items, Some(fid_ps.clone()))
                };
                if ok && let Some(ref f) = *rf_ps.borrow() {
                    f();
                }
            });
        }
        {
            let st_dp = Rc::clone(state);
            let rf_dp = Rc::clone(refresh_self);
            let pop_dp = f_popover.clone();
            let k_dp = format!("folder:{}", folder.id);
            f_dup_btn.connect_clicked(move |_| {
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

        f_box.append(&f_new_note_btn);
        f_box.append(&f_new_folder_btn);
        f_box.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .margin_top(2)
                .margin_bottom(2)
                .build(),
        );
        f_box.append(&f_cut_btn);
        f_box.append(&f_copy_btn);
        f_box.append(&f_paste_btn);
        f_box.append(&f_dup_btn);
        f_box.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .margin_top(2)
                .margin_bottom(2)
                .build(),
        );
        f_box.append(&f_rename_btn);
        f_box.append(&f_info_btn);
        f_box.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .margin_top(2)
                .margin_bottom(2)
                .build(),
        );
        f_box.append(&f_delete_btn);
        f_popover.set_child(Some(&f_box));

        let f_right_click = gtk4::GestureClick::builder().button(3).build();
        let f_pop_rc = f_popover.clone();
        {
            let fid_rc = folder.id.clone();
            let st_rc = Rc::clone(state);
            f_right_click.connect_pressed(move |_, _, _, _| {
                st_rc.borrow_mut().selected_folder_id = Some(fid_rc.clone());
                f_pop_rc.popup();
            });
        }
        row.add_controller(f_right_click);

        let f_id_rename = folder.id.clone();
        let f_current_name = folder.name.clone();
        let f_state = Rc::clone(state);
        let f_refresh = Rc::clone(refresh_self);
        let f_pop_r = f_popover.clone();
        let row_f = row.clone();
        f_rename_btn.connect_clicked(move |_| {
            f_pop_r.popdown();
            let state_c = Rc::clone(&f_state);
            let refresh_c = Rc::clone(&f_refresh);
            let fid = f_id_rename.clone();
            start_inline_rename(
                &row_f,
                &f_current_name,
                "folder-symbolic",
                move |new_name| {
                    if let Some(ref vault) = state_c.borrow().vault {
                        let _ = vault.rename_folder(&fid, &new_name);
                    }
                    if let Some(ref f) = *refresh_c.borrow() {
                        f();
                    }
                },
                {
                    let refresh_cancel = Rc::clone(&f_refresh);
                    move || {
                        if let Some(ref f) = *refresh_cancel.borrow() {
                            f();
                        }
                    }
                },
            );
        });

        let f_id_del = folder.id.clone();
        let f_state_del = Rc::clone(state);
        let f_refresh_del = Rc::clone(refresh_self);
        let f_pop_del = f_popover.clone();
        let f_cs_del = content_stack.clone();
        let f_te_del = editor_title_entry.clone();
        let f_buf_del = editor_buffer.clone();
        f_delete_btn.connect_clicked(move |_| {
            f_pop_del.popdown();
            flush_active_note(&f_state_del);
            let mut cleared_active = false;
            let mut next_open_note: Option<Note> = None;
            {
                let mut st = f_state_del.borrow_mut();
                if let Some(ref vault) = st.vault
                    && vault.delete_folder(&f_id_del, now_unix()).is_ok()
                {
                    st.undo_stack
                        .push(crate::state::SidebarAction::TrashFolder {
                            folder_id: f_id_del.clone(),
                        });
                    st.redo_stack.clear();
                }
                if st.current_folder.as_deref() == Some(f_id_del.as_str()) {
                    st.current_folder = None;
                }
                st.expanded_folders.remove(&f_id_del);
                let alive_open: Vec<(String, String)> = st
                    .open_notes
                    .iter()
                    .filter(|(id, _)| st.vault.as_ref().is_some_and(|v| v.load_note(id).is_ok()))
                    .cloned()
                    .collect();
                st.open_notes = alive_open;
                let active_still_exists = st
                    .active_note
                    .as_ref()
                    .and_then(|n| st.vault.as_ref().and_then(|v| v.load_note(&n.id).ok()))
                    .is_some();
                if !active_still_exists {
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
                f_te_del.set_text(&n.title);
                crate::buffer_adapter::load_blocks_into_buffer(&f_buf_del, &n.blocks);
            } else if cleared_active {
                f_te_del.set_text("");
                f_buf_del.set_text("");
                f_cs_del.set_visible_child_name("welcome");
            }
            let tabs_cb = f_state_del.borrow().tabs_cb.clone();
            if let Some(ref f) = *tabs_cb.borrow() {
                f();
            }
            if let Some(ref f) = *f_refresh_del.borrow() {
                f();
            }
        });

        {
            let motion = gtk4::EventControllerMotion::new();
            let fid_enter = folder.id.clone();
            let st_enter = Rc::clone(state);
            motion.connect_enter(move |_, _, _| {
                st_enter.borrow_mut().hovered_item = Some((false, fid_enter.clone()));
            });
            let fid_leave = folder.id.clone();
            let st_leave = Rc::clone(state);
            motion.connect_leave(move |_| {
                let mut st = st_leave.borrow_mut();
                if st.hovered_item.as_ref() == Some(&(false, fid_leave.clone())) {
                    st.hovered_item = None;
                }
            });
            row.add_controller(motion);
        }

        state
            .borrow_mut()
            .sidebar_folder_rows
            .insert(folder.id.clone(), row.clone());

        list.append(&row);

        if is_expanded {
            populate_tree_level(
                Some(&folder.id),
                depth + 1,
                folders,
                notes,
                expanded,
                active_note_id,
                list,
                window,
                state,
                refresh_self,
                stack,
                content_stack,
                editor_title_entry,
                editor_buffer,
            );
        }
    }

    let child_notes: Vec<&Note> = notes
        .iter()
        .filter(|n| n.folder_id.as_deref() == parent_id)
        .collect();

    for note in child_notes {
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
            let payload = if st.selected_items.contains(&n_drag_key) && st.selected_items.len() > 1
            {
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
        let drop_on_note =
            gtk4::DropTarget::new(gtk4::glib::Type::STRING, gtk4::gdk::DragAction::MOVE);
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
}
