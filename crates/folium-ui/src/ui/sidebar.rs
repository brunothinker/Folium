use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Block, Folder, Note, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::state::{AppState, RefreshCallback, now_unix};

fn format_relative_short(
    ts: i64,
    now: i64,
    now_label: &str,
    week_unit: &str,
    month_unit: &str,
    year_unit: &str,
) -> String {
    let diff = (now - ts).max(0);
    if diff < 60 {
        now_label.to_string()
    } else if diff < 3_600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3_600)
    } else if diff < 604_800 {
        format!("{}d", diff / 86_400)
    } else if diff < 2_592_000 {
        format!("{}{week_unit}", diff / 604_800)
    } else if diff < 31_536_000 {
        format!("{}{month_unit}", diff / 2_592_000)
    } else {
        format!("{}{year_unit}", diff / 31_536_000)
    }
}

fn format_timestamp_full(ts: i64) -> String {
    gtk4::glib::DateTime::from_unix_local(ts)
        .and_then(|dt| dt.format("%d/%m/%Y %H:%M"))
        .map(|s| s.to_string())
        .unwrap_or_else(|_| ts.to_string())
}

fn count_note_stats(note: &Note) -> (usize, usize) {
    let mut words = 0usize;
    let mut chars = 0usize;
    for block in &note.blocks {
        match block {
            Block::Paragraph { spans, .. }
            | Block::Heading { spans, .. }
            | Block::BulletItem { spans }
            | Block::NumberedItem { spans }
            | Block::ChecklistItem { spans, .. }
            | Block::Quote { spans } => {
                for span in spans {
                    words += span.text.split_whitespace().count();
                    chars += span.text.chars().count();
                }
            }
            Block::Code { code, .. } => {
                words += code.split_whitespace().count();
                chars += code.chars().count();
            }
            Block::Divider | Block::Image { .. } => {}
        }
    }
    (words, chars)
}

fn show_note_info_dialog(
    window: &adw::ApplicationWindow,
    note: &Note,
    folders: &[Folder],
    state: &Rc<RefCell<AppState>>,
) {
    let (
        title_txt,
        lbl_name,
        lbl_location,
        lbl_root,
        lbl_size,
        lbl_words,
        lbl_chars,
        lbl_created,
        lbl_modified,
        lbl_accessed,
        lbl_close,
        size_bytes,
    ) = {
        let st = state.borrow();
        let size_bytes = st
            .vault
            .as_ref()
            .and_then(|v| std::fs::metadata(v.notes_dir().join(format!("{}.json", note.id))).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        (
            st.i18n.t("info.title").to_string(),
            st.i18n.t("info.name").to_string(),
            st.i18n.t("info.location").to_string(),
            st.i18n.t("info.vault_root").to_string(),
            st.i18n.t("info.size").to_string(),
            st.i18n.t("info.words").to_string(),
            st.i18n.t("info.chars").to_string(),
            st.i18n.t("info.created").to_string(),
            st.i18n.t("info.modified").to_string(),
            st.i18n.t("info.last_accessed").to_string(),
            st.i18n.t("info.close").to_string(),
            size_bytes,
        )
    };

    let size_str = if size_bytes < 1024 {
        format!("{size_bytes} B")
    } else if size_bytes < 1024 * 1024 {
        format!("{:.1} KB", size_bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", size_bytes as f64 / (1024.0 * 1024.0))
    };
    let (words, chars) = count_note_stats(note);

    let location = note
        .folder_id
        .as_deref()
        .and_then(|fid| folders.iter().find(|f| f.id == fid).map(|f| f.name.clone()))
        .unwrap_or(lbl_root);

    let accessed_ts = note.last_accessed_at.unwrap_or(note.updated_at);

    let dlg = adw::Window::builder()
        .title(&title_txt)
        .transient_for(window)
        .modal(true)
        .default_width(380)
        .resizable(false)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    let close_btn = gtk4::Button::builder()
        .label(&lbl_close)
        .css_classes(["suggested-action"])
        .build();
    header.pack_end(&close_btn);
    toolbar.add_top_bar(&header);

    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .css_classes(["boxed-list"])
        .margin_top(16)
        .margin_bottom(20)
        .margin_start(16)
        .margin_end(16)
        .build();

    let add_row = |title: &str, value: String| {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(&value)
            .subtitle_selectable(true)
            .build();
        list.append(&row);
    };

    add_row(&lbl_name, note.title.clone());
    add_row(&lbl_location, location);
    add_row(
        &lbl_size,
        format!("{size_str} • {words} {lbl_words} • {chars} {lbl_chars}"),
    );
    add_row(&lbl_created, format_timestamp_full(note.created_at));
    add_row(&lbl_modified, format_timestamp_full(note.updated_at));
    add_row(&lbl_accessed, format_timestamp_full(accessed_ts));

    toolbar.set_content(Some(&list));
    dlg.set_content(Some(&toolbar));

    let dlg_c = dlg.clone();
    close_btn.connect_clicked(move |_| dlg_c.close());
    dlg.present();
}

pub fn start_inline_rename(
    row: &adw::ActionRow,
    current_name: &str,
    icon_name: &str,
    on_commit: impl Fn(String) + 'static,
    on_cancel: impl Fn() + 'static,
) {
    let entry = gtk4::Entry::builder()
        .text(current_name)
        .hexpand(true)
        .valign(gtk4::Align::Center)
        .margin_top(2)
        .margin_bottom(2)
        .margin_end(8)
        .build();
    entry.select_region(0, -1);

    let committed = Rc::new(RefCell::new(false));
    let on_commit = Rc::new(on_commit);
    let on_cancel = Rc::new(on_cancel);

    {
        let committed_c = Rc::clone(&committed);
        let on_commit_c = Rc::clone(&on_commit);
        let on_cancel_c = Rc::clone(&on_cancel);
        entry.connect_activate(move |e| {
            if *committed_c.borrow() {
                return;
            }
            *committed_c.borrow_mut() = true;
            let text = e.text().trim().to_string();
            if let Some(root) = e.root().and_then(|r| r.downcast::<gtk4::Window>().ok()) {
                gtk4::prelude::GtkWindowExt::set_focus(&root, None::<&gtk4::Widget>);
            }
            if !text.is_empty() {
                on_commit_c(text);
            } else {
                on_cancel_c();
            }
        });
    }

    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let committed_c = Rc::clone(&committed);
        let on_cancel_c = Rc::clone(&on_cancel);
        key_ctrl.connect_key_pressed(move |e_ctrl, key, _, _| {
            if key == gtk4::gdk::Key::Escape && !*committed_c.borrow() {
                *committed_c.borrow_mut() = true;
                if let Some(w) = e_ctrl
                    .widget()
                    .and_then(|w| w.root())
                    .and_then(|r| r.downcast::<gtk4::Window>().ok())
                {
                    gtk4::prelude::GtkWindowExt::set_focus(&w, None::<&gtk4::Widget>);
                }
                on_cancel_c();
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        entry.add_controller(key_ctrl);
    }

    {
        let focus_ctrl = gtk4::EventControllerFocus::new();
        let has_entered = Rc::new(RefCell::new(false));
        {
            let entered = Rc::clone(&has_entered);
            focus_ctrl.connect_enter(move |_| {
                *entered.borrow_mut() = true;
            });
        }
        let committed_c = Rc::clone(&committed);
        let on_cancel_c = Rc::clone(&on_cancel);
        let entered_l = Rc::clone(&has_entered);
        focus_ctrl.connect_leave(move |_| {
            if *entered_l.borrow() && !*committed_c.borrow() {
                *committed_c.borrow_mut() = true;
                let cancel = Rc::clone(&on_cancel_c);
                gtk4::glib::idle_add_local_once(move || {
                    cancel();
                });
            }
        });
        entry.add_controller(focus_ctrl);
    }

    let edit_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_start(12)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    let icon = gtk4::Image::from_icon_name(icon_name);
    edit_box.append(&icon);
    edit_box.append(&entry);
    row.set_child(Some(&edit_box));

    let entry_focus = entry.clone();
    gtk4::glib::idle_add_local_once(move || {
        entry_focus.grab_focus();
        entry_focus.select_region(0, -1);
    });
}

fn make_ctx_item(label: &str, shortcut: &str, destructive: bool) -> gtk4::Button {
    let row_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(32)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .hexpand(true)
        .build();

    let lbl = gtk4::Label::builder()
        .label(label)
        .xalign(0.0)
        .hexpand(true)
        .build();

    let sc = gtk4::Label::builder()
        .label(shortcut)
        .xalign(1.0)
        .css_classes(["dim-label"])
        .build();

    row_box.append(&lbl);
    row_box.append(&sc);

    let classes: &[&str] = if destructive {
        &["flat", "destructive-action"]
    } else {
        &["flat"]
    };

    gtk4::Button::builder()
        .child(&row_box)
        .css_classes(classes)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .build()
}

pub fn set_drag_icon_label(drag_source: &gtk4::DragSource, icon_name: &str, title: String) {
    let icon_owned = icon_name.to_string();
    drag_source.connect_drag_begin(move |_, drag| {
        let drag_icon = gtk4::DragIcon::for_drag(drag);
        let box_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(10)
            .margin_end(10)
            .css_classes(["card"])
            .build();
        box_row.append(&gtk4::Image::from_icon_name(&icon_owned));
        box_row.append(&gtk4::Label::builder().label(&title).build());
        drag_icon.set_child(Some(&box_row));
    });
}

fn is_descendant_folder(folders: &[Folder], folder_id: &str, potential_parent: &str) -> bool {
    let mut current = Some(potential_parent);
    while let Some(cur) = current {
        if cur == folder_id {
            return true;
        }
        current = folders
            .iter()
            .find(|f| f.id == cur)
            .and_then(|f| f.parent_id.as_deref());
    }
    false
}

pub fn handle_note_drop(vault: &Vault, payload: &str, target_folder_id: Option<String>) -> bool {
    if let Some(folder_id) = payload.strip_prefix("folder:") {
        if let Ok(mut folders) = vault.load_folders() {
            if let Some(ref target) = target_folder_id
                && is_descendant_folder(&folders, folder_id, target)
            {
                return false;
            }
            if let Some(f) = folders.iter_mut().find(|f| f.id == folder_id) {
                if f.parent_id != target_folder_id {
                    f.parent_id = target_folder_id;
                    let _ = vault.save_folders(&folders);
                }
                return true;
            }
        }
        return false;
    }

    if let Ok(mut n) = vault.load_note(payload) {
        if n.folder_id != target_folder_id {
            n.folder_id = target_folder_id;
            n.updated_at = now_unix();
            let _ = vault.save_note(&n);
        }
        return true;
    }
    false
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
                if let Some(ref vault) = state_d.borrow().vault {
                    handle_note_drop(vault, &note_id, Some(fid_drop.clone()));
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
        let f_drag_payload = format!("folder:{}", folder.id);
        f_drag_src.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(
                &f_drag_payload.to_value(),
            ))
        });
        set_drag_icon_label(&f_drag_src, "folder-symbolic", folder.name.clone());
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

        let (f_lbl_rename, f_lbl_delete, f_sc_rename, f_sc_delete) = {
            let st = state.borrow();
            (
                st.i18n.t("ctx.rename").to_string(),
                st.i18n.t("ctx.delete").to_string(),
                st.config.shortcuts.rename.clone(),
                st.config.shortcuts.delete.clone(),
            )
        };
        let f_rename_btn = make_ctx_item(&f_lbl_rename, &f_sc_rename, false);
        let f_delete_btn = make_ctx_item(&f_lbl_delete, &f_sc_delete, true);
        f_box.append(&f_rename_btn);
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
        f_delete_btn.connect_clicked(move |_| {
            f_pop_del.popdown();
            let mut st = f_state_del.borrow_mut();
            if let Some(ref vault) = st.vault {
                let _ = vault.delete_folder(&f_id_del, now_unix());
            }
            if st.current_folder.as_deref() == Some(f_id_del.as_str()) {
                st.current_folder = None;
            }
            st.expanded_folders.remove(&f_id_del);
            let active_still_exists = st
                .active_note
                .as_ref()
                .and_then(|n| st.vault.as_ref().and_then(|v| v.load_note(&n.id).ok()))
                .is_some();
            if !active_still_exists {
                st.active_note = None;
            }
            drop(st);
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

        let ctx_rename_btn = make_ctx_item(&lbl_rename, &sc_rename, false);
        let ctx_info_btn = make_ctx_item(&lbl_info, "", false);
        let ctx_delete_btn = make_ctx_item(&lbl_delete, &sc_delete, true);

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
                    if let Some(ref u) = updated
                        && st.active_note.as_ref().map(|a| a.id.as_str()) == Some(u.id.as_str())
                    {
                        st.active_note = Some(u.clone());
                        te_c.set_text(&u.title);
                    }
                    drop(st);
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
            show_note_info_dialog(&window_info, &info_note, &info_folders, &state_info);
        });

        let del_note_id = note.id.clone();
        let state_del = Rc::clone(state);
        let refresh_del = Rc::clone(refresh_self);
        let pop_del = ctx_popover.clone();
        ctx_delete_btn.connect_clicked(move |_| {
            pop_del.popdown();
            let mut st = state_del.borrow_mut();
            if let Some(ref vault) = st.vault {
                let _ = vault.trash_note(&del_note_id, now_unix());
            }
            if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(del_note_id.as_str()) {
                st.active_note = None;
            }
            drop(st);
            if let Some(ref f) = *refresh_del.borrow() {
                f();
            }
        });

        let drag_source = gtk4::DragSource::builder()
            .actions(gtk4::gdk::DragAction::MOVE)
            .build();
        let drag_id = note.id.clone();
        drag_source.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(&drag_id.to_value()))
        });
        set_drag_icon_label(&drag_source, "text-x-generic-symbolic", note.title.clone());
        row.add_controller(drag_source);

        let target_parent = note.folder_id.clone();
        let drop_on_note =
            gtk4::DropTarget::new(gtk4::glib::Type::STRING, gtk4::gdk::DragAction::MOVE);
        let state_n = Rc::clone(state);
        let refresh_n = Rc::clone(refresh_self);
        drop_on_note.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_n.borrow().vault {
                    handle_note_drop(vault, &note_id, target_parent.clone());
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
            let mut opened = open_note.clone();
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

pub const SIDEBAR_WIDTH_MIN: i32 = 240;
pub const SIDEBAR_WIDTH_MAX: i32 = 480;

/// Clamps and applies a fixed pixel width to an `OverlaySplitView` sidebar.
pub fn apply_overlay_split_width(split: &adw::OverlaySplitView, width: i32) {
    let w = width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX) as f64;
    split.set_min_sidebar_width(w);
    split.set_max_sidebar_width(w);
    split.set_sidebar_width_fraction(0.0);
}

/// Clamps and applies a fixed pixel width to a `NavigationSplitView` sidebar.
pub fn apply_nav_split_width(split: &adw::NavigationSplitView, width: i32) {
    let w = width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX) as f64;
    split.set_min_sidebar_width(w);
    split.set_max_sidebar_width(w);
}
