use std::cell::RefCell;
use std::rc::Rc;

use folium_core::Note;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::shortcuts::key_matches_shortcut;
use crate::state::{AppState, flush_active_note, now_unix};
use crate::ui::editor::EditorView;
use crate::ui::sidebar::start_inline_rename;

#[allow(clippy::too_many_arguments)]
pub(super) fn install_global_shortcuts(
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    stack: &gtk4::Stack,
    open_create_modal: &Rc<dyn Fn(bool)>,
    refresh_lists_impl: &Rc<dyn Fn()>,
    editor: &EditorView,
    content_stack: &gtk4::Stack,
    toggle_sidebar: &Rc<dyn Fn()>,
) {
    // Global keyboard shortcuts.
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let state_k = Rc::clone(state);
        let stack_k = stack.clone();
        let open_create_k = Rc::clone(open_create_modal);
        let refresh_k = Rc::clone(refresh_lists_impl);
        let window_k = window.clone();
        let title_entry_k = editor.title_entry.clone();
        let buffer_k = editor.buffer.clone();
        let content_stack_k = content_stack.clone();
        let save_btn_k = editor.save_btn.clone();
        let active_fmt_k = Rc::clone(&editor.active_format);
        let fmt_ov_k = Rc::clone(&editor.format_override);
        let sync_fmt_k = Rc::clone(&editor.sync_format_ui);
        let zoom_in_k = editor.zoom_in_btn.clone();
        let zoom_out_k = editor.zoom_out_btn.clone();
        let zoom_reset_k = editor.zoom_reset_btn.clone();
        let find_entry_k = editor.find_entry.clone();

        let toggle_sidebar_k = Rc::clone(toggle_sidebar);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let in_text_input = gtk4::prelude::GtkWindowExt::focus(&window_k)
                .map(|w| w.is::<gtk4::Entry>() || w.is::<gtk4::TextView>())
                .unwrap_or(false);

            let pointer_in_sidebar = state_k.borrow().pointer_in_sidebar;
            if (!in_text_input || pointer_in_sidebar)
                && mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
            {
                let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
                if (key == gtk4::gdk::Key::z || key == gtk4::gdk::Key::Z)
                    && !shift
                    && crate::ui::sidebar::undo_sidebar_action(&state_k)
                {
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
                if (key == gtk4::gdk::Key::y
                    || key == gtk4::gdk::Key::Y
                    || ((key == gtk4::gdk::Key::z || key == gtk4::gdk::Key::Z) && shift))
                    && crate::ui::sidebar::redo_sidebar_action(&state_k)
                {
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
            }

            let focused_is_inline_rename = {
                let mut cur = gtk4::prelude::GtkWindowExt::focus(&window_k);
                let mut found = false;
                while let Some(w) = cur {
                    if w.has_css_class("folium-inline-rename") {
                        found = true;
                        break;
                    }
                    cur = w.parent();
                }
                found
            };
            if (!in_text_input || pointer_in_sidebar)
                && !focused_is_inline_rename
                && mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
            {
                let select_hover_or_selection = || {
                    let mut st = state_k.borrow_mut();
                    let hovered_key = st.hovered_item.as_ref().map(|(is_note, id)| {
                        if *is_note {
                            format!("note:{id}")
                        } else {
                            format!("folder:{id}")
                        }
                    });
                    if let Some(hk) = hovered_key
                        && !st.selected_items.contains(&hk)
                    {
                        st.selected_items.clear();
                        st.selected_items.insert(hk);
                    }
                };
                if key == gtk4::gdk::Key::x || key == gtk4::gdk::Key::X {
                    select_hover_or_selection();
                    crate::ui::sidebar::cut_selected_items(&state_k);
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::c || key == gtk4::gdk::Key::C {
                    select_hover_or_selection();
                    crate::ui::sidebar::copy_selected_items(&state_k);
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::v || key == gtk4::gdk::Key::V {
                    let (items, is_cut, target) = {
                        let st = state_k.borrow();
                        let target = match st.hovered_item.as_ref() {
                            Some((false, fid)) => Some(fid.clone()),
                            Some((true, nid)) => st
                                .vault
                                .as_ref()
                                .and_then(|v| v.load_note(nid).ok())
                                .and_then(|n| n.folder_id),
                            None => st
                                .selected_folder_id
                                .clone()
                                .or_else(|| st.current_folder.clone()),
                        };
                        (st.clipboard_items.clone(), st.clipboard_is_cut, target)
                    };
                    let ok = if is_cut {
                        let moved = crate::ui::sidebar::move_items_into(&state_k, &items, target);
                        if moved {
                            let mut st = state_k.borrow_mut();
                            st.clipboard_items.clear();
                            st.clipboard_is_cut = false;
                        }
                        moved
                    } else {
                        crate::ui::sidebar::paste_items_into(&state_k, &items, target)
                    };
                    if ok {
                        refresh_k();
                    }
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::d || key == gtk4::gdk::Key::D {
                    select_hover_or_selection();
                    if crate::ui::sidebar::duplicate_selected_items(&state_k) {
                        refresh_k();
                    }
                    return gtk4::glib::Propagation::Stop;
                }
            }

            if key == gtk4::gdk::Key::Escape {
                if matches!(
                    stack_k.visible_child_name().as_deref(),
                    Some("settings") | Some("trash")
                ) {
                    refresh_k();
                    stack_k.set_visible_child_name("editor");
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }

            let shortcuts = state_k.borrow().config.shortcuts.clone();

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
            if key_matches_shortcut(key, mods, &shortcuts.find_in_note) {
                find_entry_k.grab_focus();
                find_entry_k.select_region(0, -1);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_in) {
                zoom_in_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_out) {
                zoom_out_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_reset) {
                zoom_reset_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.bold) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next =
                    buffer_adapter::table::toggle_tag_on_targets(&buffer_k, "bold", fmt.bold);
                fmt.bold = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.italic) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next =
                    buffer_adapter::table::toggle_tag_on_targets(&buffer_k, "italic", fmt.italic);
                fmt.italic = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.underline) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::table::toggle_tag_on_targets(
                    &buffer_k,
                    "underline",
                    fmt.underline,
                );
                fmt.underline = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.strikethrough) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::table::toggle_tag_on_targets(
                    &buffer_k,
                    "strikethrough",
                    fmt.strikethrough,
                );
                fmt.strikethrough = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }

            let focused_widget = gtk4::prelude::GtkWindowExt::focus(&window_k);
            let focused_is_entry = focused_widget
                .as_ref()
                .map(|w| w.is::<gtk4::Entry>())
                .unwrap_or(false);
            let has_hovered = state_k.borrow().hovered_item.is_some();
            let is_rename_key = key_matches_shortcut(key, mods, &shortcuts.rename);
            let is_properties_key = mods.contains(gtk4::gdk::ModifierType::ALT_MASK)
                && !mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter);
            if is_properties_key {
                enum PropTarget {
                    Folder(folium_core::Folder, Vec<folium_core::Folder>),
                    Note(folium_core::Note, Vec<folium_core::Folder>),
                }
                let target = {
                    let st = state_k.borrow();
                    let folder_id = match st.hovered_item.as_ref() {
                        Some((false, id)) => Some(id.clone()),
                        Some((true, _)) => None,
                        None => st
                            .selected_items
                            .iter()
                            .find_map(|raw| raw.strip_prefix("folder:").map(str::to_string)),
                    };
                    if let (Some(fid), Some(vault)) = (folder_id, st.vault.as_ref()) {
                        let folders = vault.load_folders().unwrap_or_default();
                        folders
                            .iter()
                            .find(|f| f.id == fid)
                            .cloned()
                            .map(|f| PropTarget::Folder(f, folders))
                    } else {
                        let note_id = match st.hovered_item.as_ref() {
                            Some((true, id)) => Some(id.clone()),
                            _ => st
                                .selected_items
                                .iter()
                                .find_map(|raw| raw.strip_prefix("note:").map(str::to_string))
                                .or_else(|| st.active_note.as_ref().map(|n| n.id.clone())),
                        };
                        if let (Some(id), Some(vault)) = (note_id, st.vault.as_ref()) {
                            let note = vault.load_note(&id).ok();
                            let folders = vault.load_folders().unwrap_or_default();
                            note.map(|n| PropTarget::Note(n, folders))
                        } else {
                            None
                        }
                    }
                };
                match target {
                    Some(PropTarget::Folder(folder, folders)) => {
                        crate::ui::sidebar::show_folder_info_dialog(
                            &window_k, &folder, &folders, &state_k,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    Some(PropTarget::Note(note, folders)) => {
                        crate::ui::sidebar::show_note_info_dialog(
                            &window_k, &note, &folders, &state_k,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    None => {}
                }
            }

            if focused_is_inline_rename {
                if is_rename_key {
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }
            if focused_is_entry && is_rename_key && has_hovered {
                // Do not clear window focus here; start_inline_rename will grab focus on idle.
            } else if focused_is_entry || (in_text_input && !has_hovered) {
                return gtk4::glib::Propagation::Proceed;
            }

            if key_matches_shortcut(key, mods, &shortcuts.delete) {
                let (hovered, selected) = {
                    let st = state_k.borrow();
                    (st.hovered_item.clone(), st.selected_items.clone())
                };
                let targets: Vec<(bool, String)> = if selected.len() > 1
                    || hovered
                        .as_ref()
                        .map(|(is_note, id)| {
                            let key = if *is_note {
                                format!("note:{id}")
                            } else {
                                format!("folder:{id}")
                            };
                            selected.contains(&key)
                        })
                        .unwrap_or(false)
                {
                    selected
                        .into_iter()
                        .map(|raw| {
                            if let Some(fid) = raw.strip_prefix("folder:") {
                                (false, fid.to_string())
                            } else {
                                (true, raw.strip_prefix("note:").unwrap_or(&raw).to_string())
                            }
                        })
                        .collect()
                } else if let Some(h) = hovered {
                    vec![h]
                } else {
                    Vec::new()
                };

                if !targets.is_empty() {
                    flush_active_note(&state_k);
                    let mut trashed_note_ids = Vec::new();
                    let mut trashed_folder_ids = Vec::new();
                    let mut cleared_active = false;
                    let mut next_open_note: Option<Note> = None;

                    {
                        let mut st = state_k.borrow_mut();
                        let now = now_unix();
                        for (is_note, id) in targets {
                            if is_note {
                                if let Some(ref vault) = st.vault
                                    && vault.trash_note(&id, now).is_ok()
                                {
                                    trashed_note_ids.push(id.clone());
                                }
                                st.open_notes.retain(|(oid, _)| oid != &id);
                                if st.active_note.as_ref().map(|n| n.id.as_str())
                                    == Some(id.as_str())
                                {
                                    cleared_active = true;
                                }
                            } else {
                                if let Some(ref vault) = st.vault
                                    && vault.delete_folder(&id, now).is_ok()
                                {
                                    trashed_folder_ids.push(id.clone());
                                }
                                if st.current_folder.as_deref() == Some(id.as_str()) {
                                    st.current_folder = None;
                                }
                                if st.selected_folder_id.as_deref() == Some(id.as_str()) {
                                    st.selected_folder_id = None;
                                }
                                st.expanded_folders.remove(&id);
                            }
                        }

                        if !trashed_note_ids.is_empty() || !trashed_folder_ids.is_empty() {
                            st.undo_stack.push(crate::state::SidebarAction::TrashBatch {
                                note_ids: trashed_note_ids,
                                folder_ids: trashed_folder_ids,
                            });
                            st.redo_stack.clear();
                        }

                        if cleared_active {
                            st.active_note = None;
                            if let Some((next_id, _)) = st.open_notes.last().cloned()
                                && let Some(ref vault) = st.vault
                                && let Ok(n) = vault.load_note(&next_id)
                            {
                                st.active_note = Some(n.clone());
                                next_open_note = Some(n);
                            }
                        } else if let Some(ref active) = st.active_note.clone()
                            && let Some(ref vault) = st.vault
                            && vault.load_note(&active.id).is_err()
                        {
                            st.open_notes.retain(|(oid, _)| oid != &active.id);
                            st.active_note = None;
                            cleared_active = true;
                        }
                    }

                    if let Some(n) = next_open_note {
                        title_entry_k.set_text(&n.title);
                        crate::buffer_adapter::load_blocks_into_buffer(&buffer_k, &n.blocks);
                    } else if cleared_active {
                        title_entry_k.set_text("");
                        buffer_k.set_text("");
                        content_stack_k.set_visible_child_name("welcome");
                    }

                    let tabs_cb = state_k.borrow().tabs_cb.clone();
                    if let Some(ref f) = *tabs_cb.borrow() {
                        f();
                    }
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
            }

            if key_matches_shortcut(key, mods, &shortcuts.toggle_sidebar) {
                toggle_sidebar_k();
                return gtk4::glib::Propagation::Stop;
            }

            if key_matches_shortcut(key, mods, &shortcuts.pin) {
                let hovered = state_k.borrow().hovered_item.clone();
                let refresh_opt: crate::state::RefreshCallback =
                    Rc::new(RefCell::new(Some(Rc::clone(&refresh_k))));
                match hovered {
                    Some((false, fid)) => {
                        crate::ui::sidebar::pin::toggle_pin_folders(
                            &state_k,
                            std::slice::from_ref(&fid),
                            &refresh_opt,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    Some((true, nid)) => {
                        crate::ui::sidebar::pin::toggle_pin_notes(
                            &state_k,
                            std::slice::from_ref(&nid),
                            &refresh_opt,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    None => {
                        let target_ids: Vec<String> =
                            state_k.borrow().selected_items.iter().cloned().collect();
                        if !target_ids.is_empty() {
                            crate::ui::sidebar::pin::toggle_pin_notes(
                                &state_k,
                                &target_ids,
                                &refresh_opt,
                            );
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
                        let refresh_c = Rc::clone(&refresh_k);
                        let te_r = title_entry_k.clone();
                        gtk4::glib::idle_add_local_once(move || {
                            start_inline_rename(
                                &row_n,
                                &current_title,
                                "text-x-generic-symbolic",
                                move |new_title| {
                                    let mut st = state_r.borrow_mut();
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
                                        if let Some(slot) =
                                            st.open_notes.iter_mut().find(|(id, _)| id == &u.id)
                                        {
                                            slot.1 = u.title.clone();
                                        }
                                        if st.active_note.as_ref().map(|a| a.id.as_str())
                                            == Some(u.id.as_str())
                                        {
                                            st.active_note = Some(u.clone());
                                            te_r.set_text(&u.title);
                                        }
                                    }
                                    drop(st);
                                    if let Some(cb) = tabs_cb {
                                        cb();
                                    }
                                    refresh_r();
                                },
                                {
                                    let refresh_cancel = Rc::clone(&refresh_c);
                                    move || {
                                        refresh_cancel();
                                    }
                                },
                            );
                        });
                        return gtk4::glib::Propagation::Stop;
                    }
                }

                let folder_target = {
                    let st = state_k.borrow();
                    let fid_opt = match hovered {
                        Some((false, fid)) => Some(fid),
                        _ => None,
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
                        "folder-symbolic",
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
            }

            gtk4::glib::Propagation::Proceed
        });

        window.add_controller(key_ctrl);
    }
}
