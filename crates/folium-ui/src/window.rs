use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use folium_core::{AppConfig, AutoSaveMode, Folder, Note, TextAlign, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;

type RefreshCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Shared mutable UI state holding config, active vault, tree state, and current note.
struct AppState {
    config: AppConfig,
    config_path: PathBuf,
    vault: Option<Vault>,
    active_note: Option<Note>,
    current_folder: Option<String>,
    selected_folder_id: Option<String>,
    hovered_item: Option<(bool, String)>,
    expanded_folders: HashSet<String>,
    sidebar_note_rows: HashMap<String, adw::ActionRow>,
    sidebar_folder_rows: HashMap<String, adw::ActionRow>,
    i18n: Rc<I18n>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}




fn start_inline_rename(
    row: &adw::ActionRow,
    current_name: &str,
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
                if let Some(w) = e_ctrl.widget().and_then(|w| w.root()).and_then(|r| r.downcast::<gtk4::Window>().ok()) {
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
    let icon = gtk4::Image::from_icon_name("document-edit-symbolic");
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



fn format_captured_shortcut(key: gtk4::gdk::Key, mods: gtk4::gdk::ModifierType) -> Option<String> {
    use gtk4::gdk::Key;
    // Ignore standalone modifier keys.
    if matches!(
        key,
        Key::Control_L
            | Key::Control_R
            | Key::Shift_L
            | Key::Shift_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::Super_L
            | Key::Super_R
            | Key::ISO_Level3_Shift
    ) {
        return None;
    }

    let raw_name = key.name()?;
    let key_name = if raw_name.len() == 1 {
        raw_name.to_uppercase()
    } else {
        raw_name.to_string()
    };

    let mut parts = Vec::new();
    if mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK) {
        parts.push("Ctrl".to_string());
    }
    if mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK) {
        parts.push("Shift".to_string());
    }
    if mods.contains(gtk4::gdk::ModifierType::ALT_MASK) {
        parts.push("Alt".to_string());
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

fn key_matches_shortcut(
    key: gtk4::gdk::Key,
    mods: gtk4::gdk::ModifierType,
    shortcut: &str,
) -> bool {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return false;
    }

    let mut need_ctrl = false;
    let mut need_shift = false;
    let mut need_alt = false;
    let mut key_part = "";

    for part in trimmed.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => need_ctrl = true,
            "shift" => need_shift = true,
            "alt" => need_alt = true,
            _ => key_part = p,
        }
    }

    let has_ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
    let has_shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
    let has_alt = mods.contains(gtk4::gdk::ModifierType::ALT_MASK);

    if has_ctrl != need_ctrl || has_shift != need_shift || has_alt != need_alt {
        return false;
    }

    let Some(name) = key.name() else {
        return false;
    };

    name.eq_ignore_ascii_case(key_part)
        || (key_part.eq_ignore_ascii_case("delete") && name.eq_ignore_ascii_case("Delete"))
        || (key_part.eq_ignore_ascii_case("del") && name.eq_ignore_ascii_case("Delete"))
}

fn set_drag_icon_label(drag_source: &gtk4::DragSource, icon_name: &str, title: String) {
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

fn handle_note_drop(
    vault: &Vault,
    payload: &str,
    target_folder_id: Option<String>,
) -> bool {
    if let Some(folder_id) = payload.strip_prefix("folder:") {
        if let Ok(mut folders) = vault.load_folders() {
            if let Some(ref target) = target_folder_id {
                if is_descendant_folder(&folders, folder_id, target) {
                    return false;
                }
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

    if let Some(note_id) = payload.strip_prefix("trash:") {
        if let Ok(mut n) = vault.restore_note(note_id, now_unix()) {
            n.folder_id = target_folder_id;
            n.updated_at = now_unix();
            let _ = vault.save_note(&n);
            return true;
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

fn make_tree_guides(depth: i32) -> gtk4::Box {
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
fn populate_tree_level(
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

        let drop_target = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
        let fid_drop = folder.id.clone();
        let state_d = Rc::clone(state);
        let refresh_d = Rc::clone(refresh_self);
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_d.borrow().vault {
                    handle_note_drop(vault, &note_id, Some(fid_drop.clone()));
                }
                state_d.borrow_mut().expanded_folders.insert(fid_drop.clone());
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
            Some(gtk4::gdk::ContentProvider::for_value(&f_drag_payload.to_value()))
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
            // Clear active note if it was moved to trash with the folder.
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
            row.add_css_class("accent");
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

        let (lbl_rename, lbl_delete, sc_rename, sc_delete) = {
            let st = state.borrow();
            (
                st.i18n.t("ctx.rename").to_string(),
                st.i18n.t("ctx.delete").to_string(),
                st.config.shortcuts.rename.clone(),
                st.config.shortcuts.delete.clone(),
            )
        };

        let ctx_rename_btn = make_ctx_item(&lbl_rename, &sc_rename, false);
        let ctx_delete_btn = make_ctx_item(&lbl_delete, &sc_delete, true);

        ctx_box.append(&ctx_rename_btn);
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
                move |new_title| {
                    let mut st = state_c.borrow_mut();
                    let mut updated = None;
                    if let Some(ref vault) = st.vault {
                        if let Ok(mut n) = vault.load_note(&nid) {
                            n.title = new_title.clone();
                            n.updated_at = now_unix();
                            let _ = vault.save_note(&n);
                            updated = Some(n);
                        }
                    }
                    if let Some(ref u) = updated {
                        if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(u.id.as_str()) {
                            st.active_note = Some(u.clone());
                            te_c.set_text(&u.title);
                        }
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
        let drop_on_note = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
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
            title_c.set_text(&open_note.title);
            buffer_adapter::load_blocks_into_buffer(&buf_c, &open_note.blocks);
            {
                let mut st = state_c.borrow_mut();
                st.selected_folder_id = None;
                st.active_note = Some(open_note.clone());
            }
            stack_c.set_visible_child_name("editor");
            cs_c.set_visible_child_name("editor");
            if let Some(ref f) = *refresh_c.borrow() {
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

/// Builds the main application window with onboarding, editor, and settings views.
pub fn build_ui(app: &adw::Application) {
    build_ui_at(app, None);
}

fn build_ui_at(app: &adw::Application, initial_page: Option<&str>) {
    let config_path = AppConfig::default_config_path()
        .unwrap_or_else(|| PathBuf::from(".folium-config.json"));
    let config = AppConfig::load_from(&config_path).unwrap_or_default();
    let i18n = Rc::new(I18n::load(&config.language));
    let initial_vault = config
        .vault_path
        .as_ref()
        .and_then(|p| Vault::open(p).ok());

    let state = Rc::new(RefCell::new(AppState {
        config,
        config_path,
        vault: initial_vault,
        active_note: None,
        current_folder: None,
        selected_folder_id: None,
        hovered_item: None,
        expanded_folders: HashSet::new(),
        sidebar_note_rows: HashMap::new(),
        sidebar_folder_rows: HashMap::new(),
        i18n: Rc::clone(&i18n),
    }));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n.t("app.title"))
        .default_width(980)
        .default_height(660)
        .build();

    let stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .build();

    // --- 1. Onboarding View ---
    let onboarding_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .spacing(16)
        .margin_top(32)
        .margin_bottom(48)
        .margin_start(32)
        .margin_end(32)
        .build();

    let ob_title = gtk4::Label::builder()
        .label(i18n.t("onboarding.title"))
        .css_classes(["title-1"])
        .build();
    let ob_desc = gtk4::Label::builder()
        .label(i18n.t("onboarding.desc"))
        .css_classes(["dim-label"])
        .build();

    let ob_default_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.use_default"))
        .css_classes(["suggested-action", "pill"])
        .build();
    let ob_choose_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.choose_folder"))
        .css_classes(["pill"])
        .build();

    onboarding_box.append(&ob_title);
    onboarding_box.append(&ob_desc);
    onboarding_box.append(&ob_default_btn);
    onboarding_box.append(&ob_choose_btn);
    stack.add_named(&onboarding_box, Some("onboarding"));

    // --- 3. Editor View (with collapsible tree sidebar) ---
    let split_view = adw::NavigationSplitView::builder()
        .min_sidebar_width(280.0)
        .max_sidebar_width(420.0)
        .sidebar_width_fraction(0.24)
        .build();

    let sidebar_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["navigation-sidebar"])
        .build();
    let sidebar_empty_zone = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .height_request(48)
        .build();
    let sidebar_inner_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_inner_box.append(&sidebar_list);
    sidebar_inner_box.append(&sidebar_empty_zone);

    let sidebar_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&sidebar_inner_box)
        .vexpand(true)
        .build();

    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::builder()
        .show_title(false)
        .build();

    let sidebar_vault_name_label = gtk4::Label::builder()
        .label(i18n.t("app.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
        .build();

    let sidebar_switch_vault_btn = gtk4::Button::builder()
        .icon_name("pan-down-symbolic")
        .tooltip_text(i18n.t("home.switch_vault"))
        .css_classes(["flat", "circular"])
        .build();

    sidebar_header.pack_start(&sidebar_vault_name_label);
    sidebar_header.pack_end(&sidebar_switch_vault_btn);
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_actions_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(8)
        .build();

    let sidebar_search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("sidebar.search_placeholder"))
        .hexpand(true)
        .build();

    let sidebar_new_note_btn = gtk4::Button::builder()
        .icon_name("document-new-symbolic")
        .tooltip_text(i18n.t("home.new_note"))
        .css_classes(["flat"])
        .build();

    let sidebar_new_folder_btn = gtk4::Button::builder()
        .icon_name("folder-new-symbolic")
        .tooltip_text(i18n.t("home.new_folder"))
        .css_classes(["flat"])
        .build();

    let sidebar_trash_btn = gtk4::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(i18n.t("sidebar.trash"))
        .css_classes(["flat"])
        .build();

    sidebar_actions_row.append(&sidebar_search_entry);
    sidebar_actions_row.append(&sidebar_new_note_btn);
    sidebar_actions_row.append(&sidebar_new_folder_btn);

    let top_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    top_bars_size_group.add_widget(&sidebar_actions_row);

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let settings_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    settings_btn_content.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    settings_btn_content.append(
        &gtk4::Label::builder()
            .label(i18n.t("home.settings"))
            .xalign(0.0)
            .build(),
    );

    let sidebar_settings_btn = gtk4::Button::builder()
        .child(&settings_btn_content)
        .tooltip_text(i18n.t("home.settings"))
        .css_classes(["flat"])
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .build();

    sidebar_trash_btn.set_css_classes(&["flat"]);
    sidebar_trash_btn.set_tooltip_text(Some(i18n.t("sidebar.trash")));

    let footer_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .build();
    footer_row.append(&sidebar_settings_btn);
    footer_row.append(&sidebar_trash_btn);
    sidebar_footer.append(&footer_row);

    let sidebar_content_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_content_box.append(&sidebar_actions_row);
    sidebar_content_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_content_box.append(&sidebar_scroll);
    sidebar_content_box.append(&sidebar_footer);

    sidebar_toolbar.set_content(Some(&sidebar_content_box));

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.sidebar_title"))
        .child(&sidebar_toolbar)
        .build();

    // Editor formatting toolbar.
    let editor_topbar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(16)
        .margin_end(16)
        .build();

    let editor_title_entry = gtk4::Entry::builder()
        .placeholder_text(i18n.t("editor.note_title_placeholder"))
        .width_chars(14)
        .max_width_chars(16)
        .hexpand(false)
        .visible(false)
        .css_classes(["title-4", "flat"])
        .build();

    let topbar_sep = gtk4::Separator::builder()
        .orientation(gtk4::Orientation::Vertical)
        .margin_top(4)
        .margin_bottom(4)
        .visible(false)
        .build();

    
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
        colorchooser {
            min-width: 340px;
            min-height: 280px;
        }
        colorchooser .color-editor,
        colorchooser colorswatch {
            min-height: 22px;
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

    let editor_buffer = gtk4::TextBuffer::new(None);
    buffer_adapter::init_tag_table(&editor_buffer.tag_table());
    let editor_text_view = gtk4::TextView::builder()
        .buffer(&editor_buffer)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(32)
        .bottom_margin(48)
        .left_margin(40)
        .right_margin(40)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["folium-page-view"])
        .build();

    // Toggle checklist marker when clicking at the start of a line.
    {
        let click = gtk4::GestureClick::builder().button(1).build();
        let tv_c = editor_text_view.clone();
        let buf_c = editor_buffer.clone();
        click.connect_pressed(move |_, _, x, y| {
            let (bx, by) = tv_c.window_to_buffer_coords(gtk4::TextWindowType::Widget, x as i32, y as i32);
            if let Some(iter) = tv_c.iter_at_location(bx, by) {
                buffer_adapter::toggle_checkbox_at_iter(&buf_c, &iter);
            }
        });
        editor_text_view.add_controller(click);
    }

    let editor_toolbar_slot = gtk4::Box::builder()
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

    // History (Undo / Redo).
    let btn_undo = make_tb_btn("edit-undo-symbolic", "toolbar.undo");
    let btn_redo = make_tb_btn("edit-redo-symbolic", "toolbar.redo");
    {
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_undo.connect_clicked(move |_| {
            buf.undo();
            tv.grab_focus();
        });
    }
    {
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_redo.connect_clicked(move |_| {
            buf.redo();
            tv.grab_focus();
        });
    }
    editor_toolbar_slot.append(&btn_undo);
    editor_toolbar_slot.append(&btn_redo);
    editor_toolbar_slot.append(&make_sep());

    // Inline styles.
    for (icon, tip, tag) in [
        ("format-text-bold-symbolic", "toolbar.bold", "bold"),
        ("format-text-italic-symbolic", "toolbar.italic", "italic"),
        ("format-text-underline-symbolic", "toolbar.underline", "underline"),
        ("format-text-strikethrough-symbolic", "toolbar.strikethrough", "strikethrough"),
    ] {
        let btn = make_tb_btn(icon, tip);
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn.connect_clicked(move |_| {
            buffer_adapter::toggle_inline_tag(&buf, tag);
            tv.grab_focus();
        });
        editor_toolbar_slot.append(&btn);
    }
    editor_toolbar_slot.append(&make_sep());

    // Font size controls.
    let format_font_size = |val: f64| -> String {
        if val.fract().abs() < 0.001 {
            format!("{}", val.round() as i32)
        } else {
            format!("{val:.1}")
        }
    };
    let current_font_size = Rc::new(RefCell::new(14.0f64));
    let btn_font_dec = make_tb_btn("value-decrease-symbolic", "toolbar.font_dec");
    let btn_font_inc = make_tb_btn("value-increase-symbolic", "toolbar.font_inc");

    let font_size_label = gtk4::Label::builder()
        .label("14")
        .width_chars(3)
        .css_classes(["numeric"])
        .build();
    let font_size_pop = gtk4::Popover::new();
    let font_size_btn = gtk4::MenuButton::builder()
        .child(&font_size_label)
        .tooltip_text("Tamanho da fonte")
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

    // Store current size to revert hover preview on dismiss.
    let original_font_size = Rc::new(RefCell::new(14.0f64));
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
        let buf = editor_buffer.clone();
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
        8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 60.0, 72.0, 96.0, 120.0, 144.0,
    ];
    for &pts in preset_sizes {
        let item = gtk4::Button::builder()
            .label(&format_font_size(pts))
            .css_classes(["flat"])
            .build();

        // Live preview on hover.
        let motion = gtk4::EventControllerMotion::new();
        {
            let buf = editor_buffer.clone();
            let lbl = font_size_label.clone();
            motion.connect_enter(move |_, _, _| {
                lbl.set_label(&format_font_size(pts));
                buffer_adapter::apply_font_size(&buf, pts);
            });
        }
        item.add_controller(motion);

        // Commit selected size and close popover.
        let sz = Rc::clone(&current_font_size);
        let comm = Rc::clone(&committed_size);
        let lbl = font_size_label.clone();
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        let pop = font_size_pop.clone();
        item.connect_clicked(move |_| {
            *comm.borrow_mut() = true;
            *sz.borrow_mut() = pts;
            lbl.set_label(&format_font_size(pts));
            buffer_adapter::apply_font_size(&buf, pts);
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
        let lbl = font_size_label.clone();
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_font_dec.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v - 1.0).max(8.0);
            lbl.set_label(&format_font_size(*v));
            buffer_adapter::apply_font_size(&buf, *v);
            tv.grab_focus();
        });
    }
    {
        let sz = Rc::clone(&current_font_size);
        let lbl = font_size_label.clone();
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_font_inc.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v + 1.0).min(144.0);
            lbl.set_label(&format_font_size(*v));
            buffer_adapter::apply_font_size(&buf, *v);
            tv.grab_focus();
        });
    }

    editor_toolbar_slot.append(&btn_font_dec);
    editor_toolbar_slot.append(&font_size_btn);
    editor_toolbar_slot.append(&btn_font_inc);
    editor_toolbar_slot.append(&make_sep());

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

    // Default 9x5 color palette and in-memory recent colors.
    let default_colors: &[&str] = &[
        
        "#99c1f1", "#8ff0a4", "#f9f06b", "#ffbe6f", "#f66151", "#dc8add", "#cdab8f", "#ffffff", "#77767b",
        
        "#62a0ea", "#57e389", "#f8e45c", "#ffa348", "#ed333b", "#c061cb", "#b5835a", "#f6f5f4", "#5e5c64",
        
        "#3584e4", "#33d17a", "#f6d32d", "#ff7800", "#e01b24", "#9141ac", "#986a44", "#deddda", "#3d3846",
        
        "#1c71d8", "#2ec27e", "#f5c211", "#e66100", "#c01c28", "#813d9c", "#865e3c", "#c0bfbc", "#241f31",
        
        "#1a5fb4", "#26a269", "#e5a50a", "#c64600", "#a51d2d", "#613583", "#63452c", "#9a9996", "#000000",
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

    let open_custom_color_window = {
        let window_parent = window.clone();
        let push_recent = Rc::clone(&push_recent);
        move |is_fg: bool,
              buf: gtk4::TextBuffer,
              tv: gtk4::TextView,
              rebuild_ref: Rc<RefCell<Option<Rc<dyn Fn()>>>>| {
            let dlg = adw::Window::builder()
                .title("Escolher cor")
                .transient_for(&window_parent)
                .modal(true)
                .default_width(480)
                .default_height(380)
                .resizable(true)
                .build();

            let toolbar = adw::ToolbarView::new();
            let header = adw::HeaderBar::builder().show_end_title_buttons(false).build();
            let cancel_btn = gtk4::Button::builder().label("Cancelar").build();
            let select_btn = gtk4::Button::builder()
                .label("Selecionar")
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

    let rebuild_color_popovers: Rc<RefCell<Option<Rc<dyn Fn()>>>> =
        Rc::new(RefCell::new(None));
    let rebuild_impl: Rc<dyn Fn()> = {
        let fg_pop = fg_pop.clone();
        let bg_pop = bg_pop.clone();
        let buf_fg = editor_buffer.clone();
        let buf_bg = editor_buffer.clone();
        let tv_fg = editor_text_view.clone();
        let tv_bg = editor_text_view.clone();
        let recent_colors = Rc::clone(&recent_colors);
        let push_recent = Rc::clone(&push_recent);
        let open_custom = Rc::clone(&open_custom_color_window);
        let rebuild_self = Rc::clone(&rebuild_color_popovers);

        Rc::new(move || {
            let recents = recent_colors.borrow().clone();

            let build_palette = |is_fg: bool, pop: &gtk4::Popover, buf: &gtk4::TextBuffer, tv: &gtk4::TextView| {
                let container = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .spacing(6)
                    .margin_top(8)
                    .margin_bottom(8)
                    .margin_start(8)
                    .margin_end(8)
                    .build();

                // Recent colors.
                if !recents.is_empty() {
                    container.append(
                        &gtk4::Label::builder()
                            .label("Recentes")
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

                // Main 9x5 color grid.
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

                // Footer actions.
                let actions = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(6)
                    .margin_top(2)
                    .build();

                let clear_btn = gtk4::Button::builder()
                    .label(if is_fg { "× Remover cor" } else { "× Remover marca-texto" })
                    .css_classes(["flat"])
                    .hexpand(true)
                    .build();
                {
                    let b = buf.clone();
                    let t = tv.clone();
                    let p = pop.clone();
                    clear_btn.connect_clicked(move |_| {
                        buffer_adapter::clear_color(&b, if is_fg { "fg:" } else { "bg:" });
                        p.popdown();
                        t.grab_focus();
                    });
                }

                let add_btn = gtk4::Button::builder()
                    .label("+ Personalizada")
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

    // Text color and highlight.
    let btn_fg = gtk4::MenuButton::builder()
        .icon_name("color-select-symbolic")
        .tooltip_text(i18n.t("toolbar.fg_color"))
        .css_classes(["flat", "circular"])
        .popover(&fg_pop)
        .build();

    let btn_bg = gtk4::MenuButton::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text(i18n.t("toolbar.bg_color"))
        .css_classes(["flat", "circular"])
        .popover(&bg_pop)
        .build();

    editor_toolbar_slot.append(&btn_fg);
    editor_toolbar_slot.append(&btn_bg);
    editor_toolbar_slot.append(&make_sep());

    // Alignment.
    for (icon, tip, align) in [
        ("format-justify-left-symbolic", "toolbar.align_left", TextAlign::Left),
        ("format-justify-center-symbolic", "toolbar.align_center", TextAlign::Center),
        ("format-justify-right-symbolic", "toolbar.align_right", TextAlign::Right),
        ("format-justify-fill-symbolic", "toolbar.align_justify", TextAlign::Justify),
    ] {
        let btn = make_tb_btn(icon, tip);
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn.connect_clicked(move |_| {
            buffer_adapter::apply_alignment(&buf, align);
            tv.grab_focus();
        });
        editor_toolbar_slot.append(&btn);
    }
    editor_toolbar_slot.append(&make_sep());

    // Lists.
    let btn_bullet = make_tb_btn("view-list-bullet-symbolic", "toolbar.list_bullet");
    {
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_bullet.connect_clicked(move |_| {
            buffer_adapter::toggle_list_prefix(&buf, "• ");
            tv.grab_focus();
        });
    }
    let btn_numbered = make_tb_btn("view-list-ordered-symbolic", "toolbar.list_numbered");
    {
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_numbered.connect_clicked(move |_| {
            buffer_adapter::toggle_numbered_list(&buf);
            tv.grab_focus();
        });
    }
    let btn_check = make_tb_btn("checkbox-checked-symbolic", "toolbar.list_check");
    {
        let buf = editor_buffer.clone();
        let tv = editor_text_view.clone();
        btn_check.connect_clicked(move |_| {
            buffer_adapter::toggle_list_prefix(&buf, "☐ ");
            tv.grab_focus();
        });
    }
    editor_toolbar_slot.append(&btn_bullet);
    editor_toolbar_slot.append(&btn_numbered);
    editor_toolbar_slot.append(&btn_check);

    editor_topbar.append(&editor_title_entry);
    editor_topbar.append(&topbar_sep);
    editor_topbar.append(&editor_toolbar_slot);
    editor_topbar.set_margin_top(0);
    editor_topbar.set_margin_bottom(0);
    top_bars_size_group.add_widget(&editor_topbar);

    let topbar_bottom_sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    let editor_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    editor_box.append(&editor_topbar);
    editor_box.append(&topbar_bottom_sep);
    editor_box.append(
        &gtk4::ScrolledWindow::builder()
            .child(&{
            let page_frame = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .halign(gtk4::Align::Center)
                .hexpand(true)
                .vexpand(true)
                .width_request(1080)
                .margin_top(36)
                .margin_bottom(48)
                .margin_start(32)
                .margin_end(32)
                .css_classes(["folium-page"])
                .build();
            page_frame.append(&editor_text_view);
            page_frame
        })
            .vexpand(true)
            .build(),
    );

    let editor_toolbar = adw::ToolbarView::new();
    let editor_header = adw::HeaderBar::new();
    let save_btn = gtk4::Button::builder()
        .label(i18n.t("editor.save"))
        .css_classes(["suggested-action"])
        .build();
    // Auto-save menu.
    let auto_save_mode: Rc<RefCell<AutoSaveMode>> =
        Rc::new(RefCell::new(state.borrow().config.auto_save));
    let auto_save_delay_ms: Rc<RefCell<u64>> =
        Rc::new(RefCell::new(state.borrow().config.auto_save_delay_ms.clamp(200, 30_000)));
    let auto_save_source: Rc<RefCell<Option<gtk4::glib::SourceId>>> =
        Rc::new(RefCell::new(None));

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
            .label("Salvamento automático")
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );

    let chk_off = gtk4::CheckButton::with_label("Não salvar automaticamente");
    let chk_on_close = gtk4::CheckButton::with_label("Salvar ao fechar");
    chk_on_close.set_group(Some(&chk_off));
    let chk_on_type = gtk4::CheckButton::with_label("Salvar enquanto escreve");
    chk_on_type.set_group(Some(&chk_off));

    match *auto_save_mode.borrow() {
        AutoSaveMode::Off => chk_off.set_active(true),
        AutoSaveMode::OnClose => chk_on_close.set_active(true),
        AutoSaveMode::OnType => chk_on_type.set_active(true),
    }

    let bind_autosave_radio = |chk: &gtk4::CheckButton, mode: AutoSaveMode| {
        let asm = Rc::clone(&auto_save_mode);
        let st = Rc::clone(&state);
        let pop = save_opts_pop.clone();
        chk.connect_toggled(move |b| {
            if b.is_active() {
                *asm.borrow_mut() = mode;
                let mut s = st.borrow_mut();
                let cfg_path = s.config_path.clone();
                let _ = s.config.set_auto_save(mode, &cfg_path);
                let p = pop.clone();
                gtk4::glib::idle_add_local_once(move || p.popdown());
            }
        });
    };
    bind_autosave_radio(&chk_off, AutoSaveMode::Off);
    bind_autosave_radio(&chk_on_close, AutoSaveMode::OnClose);
    bind_autosave_radio(&chk_on_type, AutoSaveMode::OnType);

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

    // Debounced auto-save while typing.
    {
        let asm = Rc::clone(&auto_save_mode);
        let delay = Rc::clone(&auto_save_delay_ms);
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        editor_buffer.connect_changed(move |_| {
            if *asm.borrow() != AutoSaveMode::OnType {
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

    // Auto-save on window close.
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

    editor_header.pack_end(&save_split);
    editor_toolbar.add_top_bar(&editor_header);
    editor_toolbar.set_content(Some(&editor_box));

    // --- Trash View (card layout inside editor right pane so sidebar stays visible for DnD) ---
    let trash_toolbar = adw::ToolbarView::new();
    let trash_header = adw::HeaderBar::builder().show_title(false).build();
    trash_toolbar.add_top_bar(&trash_header);

    let trash_card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .css_classes(["card"])
        .spacing(0)
        .margin_top(36)
        .margin_bottom(24)
        .margin_start(32)
        .margin_end(32)
        .valign(gtk4::Align::Start)
        .build();

    let trash_card_header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(12)
        .build();

    let trash_card_title = gtk4::Label::builder()
        .label(i18n.t("trash.title"))
        .css_classes(["title-4"])
        .xalign(0.0)
        .hexpand(true)
        .build();

    let trash_empty_btn = gtk4::Button::builder()
        .label(i18n.t("trash.empty_btn"))
        .css_classes(["destructive-action"])
        .build();

    let trash_close_btn = gtk4::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text(i18n.t("trash.close"))
        .css_classes(["flat", "circular"])
        .build();

    trash_card_header.append(&trash_card_title);
    trash_card_header.append(&trash_empty_btn);
    trash_card_header.append(&trash_close_btn);

    let trash_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["boxed-list"])
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();

    trash_card.append(&trash_card_header);
    trash_card.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    trash_card.append(&trash_list);

    let trash_clamp = adw::Clamp::builder()
        .maximum_size(680)
        .child(&trash_card)
        .build();
    let trash_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&trash_clamp)
        .vexpand(true)
        .build();
    trash_toolbar.set_content(Some(&trash_scroll));

    let welcome_toolbar = adw::ToolbarView::new();
    let welcome_header = adw::HeaderBar::builder().show_title(false).build();
    welcome_toolbar.add_top_bar(&welcome_header);

    let welcome_page = adw::StatusPage::builder()
        .icon_name("document-edit-symbolic")
        .title("Bem-vindo ao Folium")
        .description("Selecione uma nota na barra lateral para começar a editar,
ou passe o mouse sobre um item e use F2 para renomear e Delete para excluir.")
        .build();
    welcome_toolbar.set_content(Some(&welcome_page));

    let content_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .build();
    content_stack.add_named(&welcome_toolbar, Some("welcome"));
    content_stack.add_named(&editor_toolbar, Some("editor"));
    content_stack.add_named(&trash_toolbar, Some("trash"));
    content_stack.set_visible_child_name("welcome");

    let content_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.title"))
        .child(&content_stack)
        .build();

    split_view.set_sidebar(Some(&sidebar_page));
    split_view.set_content(Some(&content_page));
    stack.add_named(&split_view, Some("editor"));

    // --- Settings View ---
    let settings_toolbar = adw::ToolbarView::new();
    let settings_header = adw::HeaderBar::new();
    let settings_back_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("settings.back"))
        .build();
    settings_header.pack_start(&settings_back_btn);

    let settings_view_stack = adw::ViewStack::new();
    let settings_switcher = adw::ViewSwitcher::builder()
        .stack(&settings_view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    settings_header.set_title_widget(Some(&settings_switcher));
    settings_toolbar.add_top_bar(&settings_header);

    // General settings page.
    let general_page = adw::PreferencesPage::new();

    // Active vault group.
    let vault_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.active_vault"))
        .build();
    let vault_row = adw::ActionRow::builder()
        .title(i18n.t("settings.active_vault"))
        .subtitle(i18n.t("settings.not_configured"))
        .build();
    let vault_path_label = gtk4::Label::builder()
        .visible(false)
        .build();
    {
        
        let vr = vault_row.clone();
        vault_path_label.connect_label_notify(move |lbl| {
            vr.set_subtitle(&lbl.label());
        });
    }
    let change_vault_btn = gtk4::Button::builder()
        .label(i18n.t("settings.switch_vault"))
        .valign(gtk4::Align::Center)
        .build();
    vault_row.add_suffix(&change_vault_btn);
    vault_group.add(&vault_row);
    general_page.add(&vault_group);

    // Language group.
    let lang_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.language"))
        .build();
    let lang_row = adw::ActionRow::builder()
        .title(i18n.t("settings.language"))
        .build();
    let lang_dropdown = gtk4::DropDown::from_strings(&["English", "Português (Brasil)"]);
    lang_dropdown.set_valign(gtk4::Align::Center);
    lang_dropdown.set_selected(if state.borrow().config.language.starts_with("pt") { 1 } else { 0 });
    lang_row.add_suffix(&lang_dropdown);
    lang_group.add(&lang_row);
    general_page.add(&lang_group);

    // Auto-save group.
    let autosave_group = adw::PreferencesGroup::builder()
        .title("Salvamento automático")
        .description("As alterações nas configurações são salvas automaticamente.")
        .build();

    let cfg_chk_off = gtk4::CheckButton::new();
    let cfg_chk_on_close = gtk4::CheckButton::new();
    cfg_chk_on_close.set_group(Some(&cfg_chk_off));
    let cfg_chk_on_type = gtk4::CheckButton::new();
    cfg_chk_on_type.set_group(Some(&cfg_chk_off));

    match *auto_save_mode.borrow() {
        AutoSaveMode::Off => cfg_chk_off.set_active(true),
        AutoSaveMode::OnClose => cfg_chk_on_close.set_active(true),
        AutoSaveMode::OnType => cfg_chk_on_type.set_active(true),
    }

    let make_autosave_row = |title: &str, subtitle: &str, chk: &gtk4::CheckButton| {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(subtitle)
            .activatable_widget(chk)
            .build();
        row.add_prefix(chk);
        row
    };

    autosave_group.add(&make_autosave_row(
        "Não salvar automaticamente",
        "Salva apenas ao clicar em Salvar ou pressionar Ctrl+S.",
        &cfg_chk_off,
    ));
    autosave_group.add(&make_autosave_row(
        "Salvar ao fechar",
        "Salva as alterações automaticamente quando o aplicativo for fechado.",
        &cfg_chk_on_close,
    ));
    autosave_group.add(&make_autosave_row(
        "Salvar enquanto escreve",
        "Salva automaticamente após uma pausa na digitação.",
        &cfg_chk_on_type,
    ));

    let init_secs = (*auto_save_delay_ms.borrow() as f64) / 1000.0;
    let delay_adj = gtk4::Adjustment::new(init_secs, 0.5, 10.0, 0.5, 1.0, 0.0);
    let delay_spin = gtk4::SpinButton::builder()
        .adjustment(&delay_adj)
        .digits(1)
        .numeric(true)
        .valign(gtk4::Align::Center)
        .width_chars(5)
        .build();
    let delay_row = adw::ActionRow::builder()
        .title("Tempo de espera após digitar (segundos)")
        .subtitle("Define a pausa antes de salvar automaticamente. Padrão: 1,0 s.")
        .build();
    delay_row.add_suffix(&delay_spin);
    delay_row.set_sensitive(*auto_save_mode.borrow() == AutoSaveMode::OnType);
    autosave_group.add(&delay_row);

    general_page.add(&autosave_group);

    let bind_cfg_autosave = |chk: &gtk4::CheckButton, mode: AutoSaveMode, mirror: &gtk4::CheckButton| {
        let asm = Rc::clone(&auto_save_mode);
        let st = Rc::clone(&state);
        let m = mirror.clone();
        chk.connect_toggled(move |b| {
            if b.is_active() {
                *asm.borrow_mut() = mode;
                m.set_active(true);
                let mut s = st.borrow_mut();
                let cfg_path = s.config_path.clone();
                let _ = s.config.set_auto_save(mode, &cfg_path);
            }
        });
    };
    bind_cfg_autosave(&cfg_chk_off, AutoSaveMode::Off, &chk_off);
    bind_cfg_autosave(&cfg_chk_on_close, AutoSaveMode::OnClose, &chk_on_close);
    bind_cfg_autosave(&cfg_chk_on_type, AutoSaveMode::OnType, &chk_on_type);

    {
        let d_row = delay_row.clone();
        cfg_chk_on_type.connect_toggled(move |b| {
            d_row.set_sensitive(b.is_active());
        });
    }
    {
        let delay_mem = Rc::clone(&auto_save_delay_ms);
        let st = Rc::clone(&state);
        delay_spin.connect_value_changed(move |spin| {
            let ms = (spin.value() * 1000.0).round() as u64;
            *delay_mem.borrow_mut() = ms;
            let mut s = st.borrow_mut();
            let cfg_path = s.config_path.clone();
            let _ = s.config.set_auto_save_delay_ms(ms, &cfg_path);
        });
    }

    settings_view_stack.add_titled_with_icon(
        &general_page,
        Some("general"),
        i18n.t("settings.tab_general"),
        "emblem-system-symbolic",
    );

    // Shortcuts settings page.
    let (sc_save_init, sc_rename_init, sc_delete_init, sc_new_note_init, sc_new_folder_init) = {
        let st = state.borrow();
        (
            st.config.shortcuts.save_note.clone(),
            st.config.shortcuts.rename.clone(),
            st.config.shortcuts.delete.clone(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
        )
    };

    let shortcuts_page = adw::PreferencesPage::new();
    let shortcuts_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.tab_shortcuts"))
        .description("Clique em um atalho para gravar (Esc cancela) ou na lixeira para remover.")
        .build();

    let sc_rename_val = Rc::new(RefCell::new(sc_rename_init));
    let sc_delete_val = Rc::new(RefCell::new(sc_delete_init));
    let sc_save_val = Rc::new(RefCell::new(sc_save_init));
    let sc_new_note_val = Rc::new(RefCell::new(sc_new_note_init));
    let sc_new_folder_val = Rc::new(RefCell::new(sc_new_folder_init));

    let save_shortcuts_now: Rc<dyn Fn()> = Rc::new({
        let state_sc = Rc::clone(&state);
        let v_rename = Rc::clone(&sc_rename_val);
        let v_delete = Rc::clone(&sc_delete_val);
        let v_save = Rc::clone(&sc_save_val);
        let v_note = Rc::clone(&sc_new_note_val);
        let v_folder = Rc::clone(&sc_new_folder_val);
        move || {
            let mut st = state_sc.borrow_mut();
            let config_path = st.config_path.clone();
            let updated = folium_core::ShortcutsConfig {
                rename: v_rename.borrow().clone(),
                delete: v_delete.borrow().clone(),
                save_note: v_save.borrow().clone(),
                new_note: v_note.borrow().clone(),
                new_folder: v_folder.borrow().clone(),
            };
            let _ = st.config.set_shortcuts(updated, &config_path);
        }
    });

    let display_sc = |s: &str| -> String {
        if s.trim().is_empty() {
            "Adicionar atalho".to_string()
        } else {
            s.to_string()
        }
    };

    let open_shortcut_modal = {
        let parent_win = window.clone();
        Rc::new(
            move |action_label: String,
                  value_rc: Rc<RefCell<String>>,
                  btn_ref: gtk4::Button,
                  save_fn: Rc<dyn Fn()>| {
                let dlg = adw::Window::builder()
                    .title(format!("Definir atalho — {action_label}"))
                    .transient_for(&parent_win)
                    .modal(true)
                    .default_width(420)
                    .resizable(false)
                    .build();

                let toolbar = adw::ToolbarView::new();
                let header = adw::HeaderBar::builder()
                    .show_start_title_buttons(false)
                    .show_end_title_buttons(false)
                    .build();
                let cancel_btn = gtk4::Button::builder().label("Cancelar").build();
                let confirm_btn = gtk4::Button::builder()
                    .label("Confirmar")
                    .css_classes(["suggested-action"])
                    .sensitive(false)
                    .build();
                header.pack_start(&cancel_btn);
                header.pack_end(&confirm_btn);
                toolbar.add_top_bar(&header);

                let content = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .spacing(16)
                    .margin_top(20)
                    .margin_bottom(24)
                    .margin_start(24)
                    .margin_end(24)
                    .build();

                let desc = gtk4::Label::builder()
                    .label("Pressione a tecla ou combinação de teclas desejada para esta ação. Você poderá conferir o resultado abaixo antes de confirmar.")
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["dim-label"])
                    .build();

                let current = value_rc.borrow().clone();
                let preview_label = gtk4::Label::builder()
                    .label(if current.trim().is_empty() {
                        "Aguardando teclas..."
                    } else {
                        &current
                    })
                    .css_classes(["title-2"])
                    .halign(gtk4::Align::Center)
                    .valign(gtk4::Align::Center)
                    .margin_top(18)
                    .margin_bottom(18)
                    .margin_start(16)
                    .margin_end(16)
                    .build();

                let preview_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .css_classes(["card"])
                    .halign(gtk4::Align::Fill)
                    .build();
                preview_box.append(&preview_label);

                let hint = gtk4::Label::builder()
                    .label("Dica: combine Ctrl, Shift ou Alt com outra tecla (ex.: Ctrl+Alt+S). Pressione Esc para cancelar.")
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["caption", "dim-label"])
                    .build();

                content.append(&desc);
                content.append(&preview_box);
                content.append(&hint);
                toolbar.set_content(Some(&content));
                dlg.set_content(Some(&toolbar));

                let captured: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

                let key_ctrl = gtk4::EventControllerKey::new();
                key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
                {
                    let d = dlg.clone();
                    let cap = Rc::clone(&captured);
                    let lbl = preview_label.clone();
                    let ok_btn = confirm_btn.clone();
                    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
                        if key == gtk4::gdk::Key::Escape {
                            d.close();
                            return gtk4::glib::Propagation::Stop;
                        }
                        if let Some(formatted) = format_captured_shortcut(key, mods) {
                            *cap.borrow_mut() = Some(formatted.clone());
                            lbl.set_label(&formatted);
                            ok_btn.set_sensitive(true);
                        }
                        gtk4::glib::Propagation::Stop
                    });
                }
                dlg.add_controller(key_ctrl);

                {
                    let d = dlg.clone();
                    cancel_btn.connect_clicked(move |_| d.close());
                }
                {
                    let d = dlg.clone();
                    let cap = Rc::clone(&captured);
                    let val = Rc::clone(&value_rc);
                    let b = btn_ref.clone();
                    let save = Rc::clone(&save_fn);
                    confirm_btn.connect_clicked(move |_| {
                        if let Some(new_sc) = cap.borrow().clone() {
                            *val.borrow_mut() = new_sc.clone();
                            b.set_label(&new_sc);
                            save();
                        }
                        d.close();
                    });
                }

                dlg.present();
            },
        )
    };

    let make_shortcut_row = |label: &str, value_rc: Rc<RefCell<String>>| {
        let initial = display_sc(&value_rc.borrow());
        let btn = gtk4::Button::builder()
            .label(&initial)
            .valign(gtk4::Align::Center)
            .tooltip_text("Clique para definir um atalho")
            .build();

        let clear_btn = gtk4::Button::builder()
            .icon_name("user-trash-symbolic")
            .valign(gtk4::Align::Center)
            .tooltip_text("Remover este atalho")
            .css_classes(["flat", "circular", "destructive-action"])
            .build();

        let row = adw::ActionRow::builder()
            .title(label)
            .activatable_widget(&btn)
            .build();

        {
            let opener = Rc::clone(&open_shortcut_modal);
            let lbl_owned = label.to_string();
            let val = Rc::clone(&value_rc);
            let b_ref = btn.clone();
            let save_fn = Rc::clone(&save_shortcuts_now);
            btn.connect_clicked(move |_| {
                opener(
                    lbl_owned.clone(),
                    Rc::clone(&val),
                    b_ref.clone(),
                    Rc::clone(&save_fn),
                );
            });
        }

        {
            let val = Rc::clone(&value_rc);
            let b_ref = btn.clone();
            let save_fn = Rc::clone(&save_shortcuts_now);
            clear_btn.connect_clicked(move |_| {
                *val.borrow_mut() = String::new();
                b_ref.remove_css_class("suggested-action");
                b_ref.set_label("Adicionar atalho");
                save_fn();
            });
        }

        row.add_suffix(&btn);
        row.add_suffix(&clear_btn);
        (row, btn)
    };

    let (row_rename, btn_rename) =
        make_shortcut_row(i18n.t("settings.shortcut_rename"), Rc::clone(&sc_rename_val));
    let (row_delete, btn_delete) =
        make_shortcut_row(i18n.t("settings.shortcut_delete"), Rc::clone(&sc_delete_val));
    let (row_save, btn_save) =
        make_shortcut_row(i18n.t("settings.shortcut_save"), Rc::clone(&sc_save_val));
    let (row_new_note, btn_new_note) =
        make_shortcut_row(i18n.t("settings.shortcut_new_note"), Rc::clone(&sc_new_note_val));
    let (row_new_folder, btn_new_folder) =
        make_shortcut_row(i18n.t("settings.shortcut_new_folder"), Rc::clone(&sc_new_folder_val));

    shortcuts_group.add(&row_rename);
    shortcuts_group.add(&row_delete);
    shortcuts_group.add(&row_save);
    shortcuts_group.add(&row_new_note);
    shortcuts_group.add(&row_new_folder);
    shortcuts_page.add(&shortcuts_group);

    let reset_group = adw::PreferencesGroup::new();
    let reset_btn = gtk4::Button::builder()
        .label("Restaurar padrões")
        .valign(gtk4::Align::Center)
        .css_classes(["destructive-action"])
        .build();
    let reset_row = adw::ActionRow::builder()
        .title("Restaurar atalhos padrão")
        .subtitle("Reverte todos os atalhos acima para a configuração original do Folium.")
        .build();
    reset_row.add_suffix(&reset_btn);
    reset_group.add(&reset_row);
    shortcuts_page.add(&reset_group);

    {
        let parent_win = window.clone();
        let save_fn = Rc::clone(&save_shortcuts_now);
        let v_rename = Rc::clone(&sc_rename_val);
        let v_delete = Rc::clone(&sc_delete_val);
        let v_save = Rc::clone(&sc_save_val);
        let v_note = Rc::clone(&sc_new_note_val);
        let v_folder = Rc::clone(&sc_new_folder_val);
        let br = btn_rename.clone();
        let bd = btn_delete.clone();
        let bs = btn_save.clone();
        let bn = btn_new_note.clone();
        let bf = btn_new_folder.clone();

        reset_btn.connect_clicked(move |_| {
            let dlg = adw::MessageDialog::builder()
                .transient_for(&parent_win)
                .modal(true)
                .heading("Restaurar atalhos padrão?")
                .body("Todos os atalhos personalizados serão substituídos pelos valores originais.")
                .build();
            dlg.add_response("cancel", "Cancelar");
            dlg.add_response("reset", "Restaurar");
            dlg.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            dlg.set_default_response(Some("cancel"));
            dlg.set_close_response("cancel");

            let save_fn = Rc::clone(&save_fn);
            let v_rename = Rc::clone(&v_rename);
            let v_delete = Rc::clone(&v_delete);
            let v_save = Rc::clone(&v_save);
            let v_note = Rc::clone(&v_note);
            let v_folder = Rc::clone(&v_folder);
            let br = br.clone();
            let bd = bd.clone();
            let bs = bs.clone();
            let bn = bn.clone();
            let bf = bf.clone();

            dlg.connect_response(None, move |_, resp| {
                if resp == "reset" {
                    let def = folium_core::ShortcutsConfig::default();
                    for (val, btn, new_label) in [
                        (&v_rename, &br, &def.rename),
                        (&v_delete, &bd, &def.delete),
                        (&v_save, &bs, &def.save_note),
                        (&v_note, &bn, &def.new_note),
                        (&v_folder, &bf, &def.new_folder),
                    ] {
                        *val.borrow_mut() = new_label.clone();
                        btn.remove_css_class("suggested-action");
                        btn.set_label(new_label);
                    }
                    save_fn();
                }
            });
            dlg.present();
        });
    }

    settings_view_stack.add_titled_with_icon(
        &shortcuts_page,
        Some("shortcuts"),
        i18n.t("settings.tab_shortcuts"),
        "preferences-desktop-keyboard-shortcuts-symbolic",
    );

    settings_toolbar.set_content(Some(&settings_view_stack));
    stack.add_named(&settings_toolbar, Some("settings"));

    window.set_content(Some(&stack));

    // --- Refresh Helpers ---
    let refresh_lists: RefreshCallback = Rc::new(RefCell::new(None));
    let refresh_lists_impl: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        let refresh_self = Rc::clone(&refresh_lists);
        let sidebar_list = sidebar_list.clone();
        let sidebar_search_entry = sidebar_search_entry.clone();
        let trash_list = trash_list.clone();
        let content_stack = content_stack.clone();
        let stack = stack.clone();
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let vault_path_label = vault_path_label.clone();
        let sidebar_vault_name_label = sidebar_vault_name_label.clone();
        let window = window.clone();

        Rc::new(move || {
            while let Some(child) = sidebar_list.first_child() {
                sidebar_list.remove(&child);
            }
            while let Some(child) = trash_list.first_child() {
                trash_list.remove(&child);
            }
            {
                let mut st = state.borrow_mut();
                st.sidebar_note_rows.clear();
                st.sidebar_folder_rows.clear();
                st.hovered_item = None;
            }

            let (notes, folders, active_id, current_folder, vault_name, expanded, i18n) = {
                let st = state.borrow();
                let mut v_name = st.i18n.t("app.title").to_string();
                if let Some(ref p) = st.config.vault_path {
                    vault_path_label.set_label(&p.display().to_string());
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        v_name = name.to_string();
                    }
                }
                let notes = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.list_notes().ok())
                    .unwrap_or_default();
                let folders: Vec<Folder> = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.load_folders().ok())
                    .unwrap_or_default();
                let active = st.active_note.as_ref().map(|n| n.id.clone());
                let cur_folder = st.current_folder.clone();
                let expanded = st.expanded_folders.clone();
                (notes, folders, active, cur_folder, v_name, expanded, Rc::clone(&st.i18n))
            };

            if current_folder.is_none() {
                sidebar_vault_name_label.set_label(&vault_name);
            }

            // Populate Trash view (folders grouped with their notes + loose notes)
            let (trashed_folders, trashed_notes) = {
                let st = state.borrow();
                let tf = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.list_trashed_folders().ok())
                    .unwrap_or_default();
                let tn = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.list_trashed_notes().ok())
                    .unwrap_or_default();
                (tf, tn)
            };

            let make_trash_note_row = |note: &Note, indented: bool| -> adw::ActionRow {
                let row = adw::ActionRow::builder().title(&note.title).build();
                let icon = gtk4::Image::from_icon_name("text-x-generic-symbolic");
                if indented {
                    icon.set_margin_start(28);
                }
                row.add_prefix(&icon);

                let actions_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(6)
                    .valign(gtk4::Align::Center)
                    .build();

                let restore_btn = gtk4::Button::builder()
                    .label(i18n.t("trash.restore"))
                    .css_classes(["flat"])
                    .build();
                let del_perm_btn = gtk4::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(i18n.t("trash.delete_perm"))
                    .css_classes(["flat", "destructive-action"])
                    .build();

                {
                    let nid = note.id.clone();
                    let st_c = Rc::clone(&state);
                    let rf_c = Rc::clone(&refresh_self);
                    restore_btn.connect_clicked(move |_| {
                        if let Some(ref vault) = st_c.borrow().vault {
                            let _ = vault.restore_note(&nid, now_unix());
                        }
                        if let Some(ref f) = *rf_c.borrow() {
                            f();
                        }
                    });
                }
                {
                    let nid = note.id.clone();
                    let st_c = Rc::clone(&state);
                    let rf_c = Rc::clone(&refresh_self);
                    del_perm_btn.connect_clicked(move |_| {
                        if let Some(ref vault) = st_c.borrow().vault {
                            let _ = vault.delete_trashed_note(&nid);
                        }
                        if let Some(ref f) = *rf_c.borrow() {
                            f();
                        }
                    });
                }

                actions_box.append(&restore_btn);
                actions_box.append(&del_perm_btn);
                row.add_suffix(&actions_box);

                let drag_src = gtk4::DragSource::builder()
                    .actions(gtk4::gdk::DragAction::MOVE)
                    .build();
                let drag_payload = format!("trash:{}", note.id);
                drag_src.connect_prepare(move |_, _, _| {
                    Some(gtk4::gdk::ContentProvider::for_value(&drag_payload.to_value()))
                });
                set_drag_icon_label(&drag_src, "text-x-generic-symbolic", note.title.clone());
                row.add_controller(drag_src);
                row
            };

            if trashed_folders.is_empty() && trashed_notes.is_empty() {
                trash_list.append(
                    &adw::ActionRow::builder()
                        .title(i18n.t("trash.empty_title"))
                        .subtitle(i18n.t("trash.empty_subtitle"))
                        .build(),
                );
            } else {
                let trashed_folder_ids: Vec<&str> =
                    trashed_folders.iter().map(|f| f.id.as_str()).collect();

                for folder in &trashed_folders {
                    let exp = adw::ExpanderRow::builder()
                        .title(&folder.name)
                        .expanded(true)
                        .build();
                    exp.add_prefix(&gtk4::Image::from_icon_name("folder-symbolic"));

                    let actions_box = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Horizontal)
                        .spacing(6)
                        .valign(gtk4::Align::Center)
                        .build();

                    let restore_f_btn = gtk4::Button::builder()
                        .label(i18n.t("trash.restore"))
                        .css_classes(["flat"])
                        .build();
                    let del_f_btn = gtk4::Button::builder()
                        .icon_name("user-trash-symbolic")
                        .tooltip_text(i18n.t("trash.delete_perm"))
                        .css_classes(["flat", "destructive-action"])
                        .build();

                    {
                        let fid = folder.id.clone();
                        let st_c = Rc::clone(&state);
                        let rf_c = Rc::clone(&refresh_self);
                        restore_f_btn.connect_clicked(move |_| {
                            if let Some(ref vault) = st_c.borrow().vault {
                                let _ = vault.restore_folder(&fid, now_unix());
                            }
                            if let Some(ref f) = *rf_c.borrow() {
                                f();
                            }
                        });
                    }
                    {
                        let fid = folder.id.clone();
                        let st_c = Rc::clone(&state);
                        let rf_c = Rc::clone(&refresh_self);
                        del_f_btn.connect_clicked(move |_| {
                            if let Some(ref vault) = st_c.borrow().vault {
                                let _ = vault.delete_trashed_folder(&fid);
                            }
                            if let Some(ref f) = *rf_c.borrow() {
                                f();
                            }
                        });
                    }

                    actions_box.append(&restore_f_btn);
                    actions_box.append(&del_f_btn);
                    exp.add_suffix(&actions_box);

                    for note in trashed_notes
                        .iter()
                        .filter(|n| n.folder_id.as_deref() == Some(folder.id.as_str()))
                    {
                        exp.add_row(&make_trash_note_row(note, true));
                    }

                    trash_list.append(&exp);
                }

                // Loose trashed notes.
                for note in trashed_notes.iter().filter(|n| {
                    n.folder_id
                        .as_deref()
                        .map(|fid| !trashed_folder_ids.contains(&fid))
                        .unwrap_or(true)
                }) {
                    trash_list.append(&make_trash_note_row(note, false));
                }
            }

            if !folders.is_empty() || !notes.is_empty() {
                let query = sidebar_search_entry.text().trim().to_lowercase();
                if query.is_empty() {
                    // Editor sidebar tree (mirrors the exact same folder hierarchy)
                    populate_tree_level(
                        None,
                        0,
                        &folders,
                        &notes,
                        &expanded,
                        active_id.as_deref(),
                        &sidebar_list,
                        &window,
                        &state,
                        &refresh_self,
                        &stack,
                        &content_stack,
                        &editor_title_entry,
                        &editor_buffer,
                    );
                } else {
                    let filtered_notes: Vec<Note> = notes
                        .iter()
                        .filter(|n| n.title.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    populate_tree_level(
                        None,
                        0,
                        &[],
                        &filtered_notes,
                        &expanded,
                        active_id.as_deref(),
                        &sidebar_list,
                        &window,
                        &state,
                        &refresh_self,
                        &stack,
                        &content_stack,
                        &editor_title_entry,
                        &editor_buffer,
                    );
                }
            }
        })
    };
    *refresh_lists.borrow_mut() = Some(Rc::clone(&refresh_lists_impl));

    let open_vault_and_go_home: Rc<dyn Fn(PathBuf)> = {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);

        Rc::new(move |path: PathBuf| {
            let mut st = state.borrow_mut();
            let config_path = st.config_path.clone();
            if st.config.set_vault(path.clone(), &config_path).is_ok() {
                if let Ok(vault) = Vault::open(&path) {
                    st.vault = Some(vault);
                    st.current_folder = None;
                }
            }
            drop(st);
            refresh();
            stack.set_visible_child_name("editor");
        })
    };

    let prompt_folder_dialog: Rc<dyn Fn()> = {
        let window = window.clone();
        let open_vault = Rc::clone(&open_vault_and_go_home);
        let i18n = Rc::clone(&i18n);
        Rc::new(move || {
            let dialog = gtk4::FileDialog::builder()
                .title(i18n.t("dialog.select_vault"))
                .build();
            let open_vault = Rc::clone(&open_vault);
            dialog.select_folder(Some(&window), None::<&gtk4::gio::Cancellable>, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        open_vault(path);
                    }
                }
            });
        })
    };

    // DropTargets on empty zones and card to move notes back to vault root
    for target_widget in [
        sidebar_empty_zone.upcast_ref::<gtk4::Widget>(),
    ] {
        let drop = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
        let state_z = Rc::clone(&state);
        let refresh_z = Rc::clone(&refresh_lists_impl);
        drop.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_z.borrow().vault {
                    handle_note_drop(vault, &note_id, None);
                }
                refresh_z();
                return true;
            }
            false
        });
        target_widget.add_controller(drop);
    }

    // --- Signals ---
    {
        let state = Rc::clone(&state);
        let app_c = app.clone();
        let window_c = window.clone();
        lang_dropdown.connect_selected_notify(move |dd| {
            let code = if dd.selected() == 1 { "pt-BR" } else { "en" };
            let changed = {
                let mut st = state.borrow_mut();
                if st.config.language != code {
                    let config_path = st.config_path.clone();
                    let _ = st.config.set_language(code, &config_path);
                    true
                } else {
                    false
                }
            };
            if changed {
                let app_reload = app_c.clone();
                let win_old = window_c.clone();
                gtk4::glib::idle_add_local_once(move || {
                    build_ui_at(&app_reload, Some("settings"));
                    win_old.close();
                });
            }
        });
    }
    {
        let open_vault = Rc::clone(&open_vault_and_go_home);
        ob_default_btn.connect_clicked(move |_| {
            if let Some(path) = AppConfig::default_vault_path() {
                open_vault(path);
            }
        });
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        ob_choose_btn.connect_clicked(move |_| prompt());
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        change_vault_btn.connect_clicked(move |_| prompt());
    }
    {
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        settings_back_btn.connect_clicked(move |_| {
            refresh();
            stack.set_visible_child_name("editor");
        });
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        sidebar_switch_vault_btn.connect_clicked(move |_| prompt());
    }
    {
        let stack = stack.clone();
        sidebar_settings_btn.connect_clicked(move |_| {
            stack.set_visible_child_name("settings");
        });
    }

    let open_create_modal: Rc<dyn Fn(bool)> = {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let content_stack = content_stack.clone();
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);

        Rc::new(move |is_note: bool| {
            if is_note {
                let default_name = i18n.t("editor.untitled_note").to_string();
                let mut note = Note::new(&default_name, now_unix());
                {
                    let mut st = state.borrow_mut();
                    note.folder_id = st.current_folder.clone();
                    if let Some(ref vault) = st.vault {
                        let _ = vault.save_note(&note);
                    }
                    st.active_note = Some(note.clone());
                }
                editor_title_entry.set_text(&note.title);
                editor_buffer.set_text("");
                stack.set_visible_child_name("editor");
                content_stack.set_visible_child_name("editor");
                refresh();

                // Enter inline rename in the sidebar.
                let row_opt = state.borrow().sidebar_note_rows.get(&note.id).cloned();
                if let Some(row_n) = row_opt {
                    let nid = note.id.clone();
                    let state_r = Rc::clone(&state);
                    let refresh_r = Rc::clone(&refresh);
                    let te_r = editor_title_entry.clone();
                    start_inline_rename(
                        &row_n,
                        &default_name,
                        move |new_title| {
                            let mut st = state_r.borrow_mut();
                            let mut updated = None;
                            if let Some(ref vault) = st.vault {
                                if let Ok(mut n) = vault.load_note(&nid) {
                                    n.title = new_title.clone();
                                    n.updated_at = now_unix();
                                    let _ = vault.save_note(&n);
                                    updated = Some(n);
                                }
                            }
                            if let Some(ref u) = updated {
                                if st.active_note.as_ref().map(|a| a.id.as_str())
                                    == Some(u.id.as_str())
                                {
                                    st.active_note = Some(u.clone());
                                    te_r.set_text(&u.title);
                                }
                            }
                            drop(st);
                            refresh_r();
                        },
                        {
                            let refresh_cancel = Rc::clone(&refresh);
                            move || {
                                refresh_cancel();
                            }
                        },
                    );
                }
            } else {
                let default_name = i18n.t("dialog.default_folder_name").to_string();
                let created_folder = {
                    let st = state.borrow();
                    st.vault
                        .as_ref()
                        .and_then(|v| v.create_folder(&default_name, st.current_folder.clone(), now_unix()).ok())
                };
                refresh();

                if let Some(folder) = created_folder {
                    let row_opt = state.borrow().sidebar_folder_rows.get(&folder.id).cloned();
                    if let Some(row_f) = row_opt {
                        let fid = folder.id.clone();
                        let state_r = Rc::clone(&state);
                        let refresh_r = Rc::clone(&refresh);
                        start_inline_rename(
                            &row_f,
                            &default_name,
                            move |new_name| {
                                if let Some(ref vault) = state_r.borrow().vault {
                                    let _ = vault.rename_folder(&fid, &new_name);
                                }
                                refresh_r();
                            },
                            {
                                let refresh_cancel = Rc::clone(&refresh);
                                move || {
                                    refresh_cancel();
                                }
                            },
                        );
                    }
                }
            }
        })
    };

    {
        let refresh = Rc::clone(&refresh_lists_impl);
        sidebar_search_entry.connect_search_changed(move |_| {
            refresh();
        });
    }
    {
        let cs = content_stack.clone();
        let rf = Rc::clone(&refresh_lists_impl);
        sidebar_trash_btn.connect_clicked(move |_| {
            rf();
            cs.set_visible_child_name("trash");
        });
    }
    {
        let cs = content_stack.clone();
        let st = Rc::clone(&state);
        trash_close_btn.connect_clicked(move |_| {
            if st.borrow().active_note.is_some() {
                cs.set_visible_child_name("editor");
            } else {
                cs.set_visible_child_name("welcome");
            }
        });
    }
    {
        let st_c = Rc::clone(&state);
        let rf_c = Rc::clone(&refresh_lists_impl);
        trash_empty_btn.connect_clicked(move |_| {
            if let Some(ref vault) = st_c.borrow().vault {
                if let Ok(items) = vault.list_trashed_notes() {
                    for n in items {
                        let _ = vault.delete_trashed_note(&n.id);
                    }
                }
                let _ = vault.clear_trashed_folders();
            }
            rf_c();
        });
    }
    {
        let open = Rc::clone(&open_create_modal);
        sidebar_new_note_btn.connect_clicked(move |_| open(true));
    }
    {
        let open = Rc::clone(&open_create_modal);
        sidebar_new_folder_btn.connect_clicked(move |_| open(false));
    }

    {
        let state = Rc::clone(&state);
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);
        let window_s = window.clone();

        save_btn.connect_clicked(move |_| {
            let title = editor_title_entry.text().to_string();

            {
                let mut st = state.borrow_mut();
                let mut updated = None;
                if let Some(ref mut note) = st.active_note {
                    note.title = if title.trim().is_empty() {
                        i18n.t("editor.untitled_note").to_string()
                    } else {
                        title
                    };
                    note.blocks = buffer_adapter::save_buffer_to_blocks(&editor_buffer);
                    note.updated_at = now_unix();
                    updated = Some(note.clone());
                }
                if let (Some(vault), Some(note)) = (st.vault.as_ref(), updated.as_ref()) {
                    let _ = vault.save_note(note);
                }
            }
            if !gtk4::prelude::GtkWindowExt::focus(&window_s).is_some_and(|w| w.is::<gtk4::Entry>()) {
                refresh();
            }
        });
    }


    // --- Global Keyboard Shortcuts (Esc, F2, Delete, Ctrl+S, Ctrl+N, Ctrl+Shift+N) ---
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let state_k = Rc::clone(&state);
        let stack_k = stack.clone();
        let open_create_k = Rc::clone(&open_create_modal);
        let refresh_k = Rc::clone(&refresh_lists_impl);
        let window_k = window.clone();
        let title_entry_k = editor_title_entry.clone();
        let buffer_k = editor_buffer.clone();
        let save_btn_k = save_btn.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            // Do not intercept typing inside text inputs.
            let in_text_input = gtk4::prelude::GtkWindowExt::focus(&window_k)
                .map(|w| w.is::<gtk4::Entry>() || w.is::<gtk4::TextView>())
                .unwrap_or(false);

            // Escape returns from settings to editor.
            if key == gtk4::gdk::Key::Escape {
                if stack_k.visible_child_name().as_deref() == Some("settings") {
                    refresh_k();
                    stack_k.set_visible_child_name("editor");
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }

            let shortcuts = state_k.borrow().config.shortcuts.clone();

            // Primary shortcuts work even inside text inputs.
            if key_matches_shortcut(key, mods, &shortcuts.save_note) {
                save_btn_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.new_note) {
                open_create_k(true);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.new_folder) {
                open_create_k(false);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, "Ctrl+B") {
                buffer_adapter::toggle_inline_tag(&buffer_k, "bold");
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, "Ctrl+I") {
                buffer_adapter::toggle_inline_tag(&buffer_k, "italic");
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, "Ctrl+U") {
                buffer_adapter::toggle_inline_tag(&buffer_k, "underline");
                return gtk4::glib::Propagation::Stop;
            }

            // Delete and rename only trigger outside text inputs.
            if in_text_input {
                return gtk4::glib::Propagation::Proceed;
            }

            if key_matches_shortcut(key, mods, &shortcuts.delete) {
                let hovered = state_k.borrow().hovered_item.clone();
                match hovered {
                    Some((false, fid)) => {
                        let mut st = state_k.borrow_mut();
                        if let Some(ref vault) = st.vault {
                            let _ = vault.delete_folder(&fid, now_unix());
                        }
                        if st.current_folder.as_deref() == Some(fid.as_str()) {
                            st.current_folder = None;
                        }
                        if st.selected_folder_id.as_deref() == Some(fid.as_str()) {
                            st.selected_folder_id = None;
                        }
                        st.expanded_folders.remove(&fid);
                        let active_still_exists = st
                            .active_note
                            .as_ref()
                            .and_then(|n| st.vault.as_ref().and_then(|v| v.load_note(&n.id).ok()))
                            .is_some();
                        if !active_still_exists {
                            st.active_note = None;
                            drop(st);
                            title_entry_k.set_text("");
                            buffer_k.set_text("");
                        } else {
                            drop(st);
                        }
                        refresh_k();
                        return gtk4::glib::Propagation::Stop;
                    }
                    Some((true, nid)) => {
                        let mut st = state_k.borrow_mut();
                        if let Some(ref vault) = st.vault {
                            let _ = vault.trash_note(&nid, now_unix());
                        }
                        let cleared_active = st
                            .active_note
                            .as_ref()
                            .map(|n| n.id.as_str())
                            == Some(nid.as_str());
                        if cleared_active {
                            st.active_note = None;
                        }
                        drop(st);
                        if cleared_active {
                            title_entry_k.set_text("");
                            buffer_k.set_text("");
                        }
                        refresh_k();
                        return gtk4::glib::Propagation::Stop;
                    }
                    None => {
                        let active_id = state_k.borrow().active_note.as_ref().map(|n| n.id.clone());
                        if let Some(nid) = active_id {
                            let mut st = state_k.borrow_mut();
                            if let Some(ref vault) = st.vault {
                                let _ = vault.trash_note(&nid, now_unix());
                            }
                            st.active_note = None;
                            drop(st);
                            title_entry_k.set_text("");
                            buffer_k.set_text("");
                            refresh_k();
                            return gtk4::glib::Propagation::Stop;
                        }
                    }
                }
            }

            if key_matches_shortcut(key, mods, &shortcuts.rename) {
                let hovered = state_k.borrow().hovered_item.clone();
                if let Some((true, ref nid)) = hovered {
                    let note_target = {
                        let st = state_k.borrow();
                        st.sidebar_note_rows.get(nid).map(|row| {
                            let title = row.title().to_string();
                            (nid.clone(), title, row.clone())
                        })
                    };
                    if let Some((nid, current_title, row_n)) = note_target {
                        let state_r = Rc::clone(&state_k);
                        let refresh_r = Rc::clone(&refresh_k);
                        let te_r = title_entry_k.clone();
                        start_inline_rename(
                            &row_n,
                            &current_title,
                            move |new_title| {
                                let mut st = state_r.borrow_mut();
                                let mut updated = None;
                                if let Some(ref vault) = st.vault {
                                    if let Ok(mut n) = vault.load_note(&nid) {
                                        n.title = new_title.clone();
                                        n.updated_at = now_unix();
                                        let _ = vault.save_note(&n);
                                        updated = Some(n);
                                    }
                                }
                                if let Some(ref u) = updated {
                                    if st.active_note.as_ref().map(|a| a.id.as_str())
                                        == Some(u.id.as_str())
                                    {
                                        st.active_note = Some(u.clone());
                                        te_r.set_text(&u.title);
                                    }
                                }
                                drop(st);
                                refresh_r();
                            },
                            {
                                let refresh_cancel = Rc::clone(&refresh_k);
                                move || {
                                    refresh_cancel();
                                }
                            },
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                }

                let folder_target = {
                    let st = state_k.borrow();
                    let fid_opt = match hovered {
                        Some((false, fid)) => Some(fid),
                        _ => st.selected_folder_id.clone(),
                    };
                    fid_opt.and_then(|fid| {
                        let row = st.sidebar_folder_rows.get(&fid)?.clone();
                        let name = row.title().to_string();
                        Some((fid, name, row))
                    })
                };
                if let Some((fid, current_name, row_f)) = folder_target {
                    let state_r = Rc::clone(&state_k);
                    let refresh_r = Rc::clone(&refresh_k);
                    start_inline_rename(
                        &row_f,
                        &current_name,
                        move |new_name| {
                            if let Some(ref vault) = state_r.borrow().vault {
                                let _ = vault.rename_folder(&fid, &new_name);
                            }
                            refresh_r();
                        },
                        {
                            let refresh_cancel = Rc::clone(&refresh_k);
                            move || {
                                refresh_cancel();
                            }
                        },
                    );
                    return gtk4::glib::Propagation::Stop;
                }

                let note_target = {
                    let st = state_k.borrow();
                    st.active_note.as_ref().and_then(|note| {
                        st.sidebar_note_rows
                            .get(&note.id)
                            .map(|row| (note.id.clone(), note.title.clone(), row.clone()))
                    })
                };
                if let Some((nid, current_title, row_n)) = note_target {
                    let state_r = Rc::clone(&state_k);
                    let refresh_r = Rc::clone(&refresh_k);
                    let te_r = title_entry_k.clone();
                    start_inline_rename(
                        &row_n,
                        &current_title,
                        move |new_title| {
                            let mut st = state_r.borrow_mut();
                            let mut updated = None;
                            if let Some(ref vault) = st.vault {
                                if let Ok(mut n) = vault.load_note(&nid) {
                                    n.title = new_title.clone();
                                    n.updated_at = now_unix();
                                    let _ = vault.save_note(&n);
                                    updated = Some(n);
                                }
                            }
                            if let Some(ref u) = updated {
                                if st.active_note.as_ref().map(|a| a.id.as_str())
                                    == Some(u.id.as_str())
                                {
                                    st.active_note = Some(u.clone());
                                    te_r.set_text(&u.title);
                                }
                            }
                            drop(st);
                            refresh_r();
                        },
                        {
                            let refresh_cancel = Rc::clone(&refresh_k);
                            move || {
                                refresh_cancel();
                            }
                        },
                    );
                    return gtk4::glib::Propagation::Stop;
                }
            }

            gtk4::glib::Propagation::Proceed
        });

        window.add_controller(key_ctrl);
    }

    if state.borrow().vault.is_some() {
        refresh_lists_impl();
        stack.set_visible_child_name(initial_page.unwrap_or("editor"));
    } else {
        stack.set_visible_child_name("onboarding");
    }

    window.maximize();
    window.present();
    gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
}
