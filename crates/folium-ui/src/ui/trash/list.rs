use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Folder, Note, SortOrder};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::{AppState, RefreshCallback, now_unix};
use crate::ui::sidebar::make_tree_guides;

use super::present_confirm_dialog;

/// Rebuilds the trash list widget from the vault's trashed folders and notes.
#[allow(clippy::too_many_arguments)]
pub fn refresh_trash_view(
    trash_list: &gtk4::ListBox,
    trash_search_entry: &gtk4::SearchEntry,
    tp_stack: &gtk4::Stack,
    tp_title: &gtk4::Label,
    tp_meta: &gtk4::Label,
    tp_buffer: &gtk4::TextBuffer,
    tp_nid: &Rc<RefCell<Option<String>>>,
    t_exp: &Rc<RefCell<HashSet<String>>>,
    state: &Rc<RefCell<AppState>>,
    refresh_self: &RefreshCallback,
    window: &adw::ApplicationWindow,
    i18n: &Rc<I18n>,
) {
    let (mut trashed_folders, mut trashed_notes) = {
        let st = state.borrow();
        let tf = st
            .vault
            .as_ref()
            .and_then(|v| match v.list_trashed_folders() {
                Ok(list) => Some(list),
                Err(err) => {
                    eprintln!("Failed to list trashed folders: {err}");
                    None
                }
            })
            .unwrap_or_default();
        let tn = st
            .vault
            .as_ref()
            .and_then(|v| match v.list_trashed_notes() {
                Ok(list) => Some(list),
                Err(err) => {
                    eprintln!("Failed to list trashed notes: {err}");
                    None
                }
            })
            .unwrap_or_default();
        (tf, tn)
    };

    let make_trash_note_row = |note: &Note, depth: i32| -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(&note.title)
            .activatable(true)
            .focusable(false)
            .build();

        let prefix_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .build();
        prefix_box.append(&make_tree_guides(depth));
        prefix_box.append(&gtk4::Image::from_icon_name("text-x-generic-symbolic"));
        row.add_prefix(&prefix_box);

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
            let st_c = Rc::clone(state);
            let rf_c = Rc::clone(refresh_self);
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
            let st_c = Rc::clone(state);
            let rf_c = Rc::clone(refresh_self);
            let win_c = window.clone();
            let i18n_c = Rc::clone(i18n);
            del_perm_btn.connect_clicked(move |_| {
                let nid = nid.clone();
                let st_c = Rc::clone(&st_c);
                let rf_c = Rc::clone(&rf_c);
                present_confirm_dialog(
                    &win_c,
                    &i18n_c,
                    "trash.confirm_delete_note_heading",
                    "trash.confirm_delete_note_body",
                    "delete",
                    "trash.confirm_delete_action",
                    adw::ResponseAppearance::Destructive,
                    move || {
                        if let Some(ref vault) = st_c.borrow().vault {
                            let _ = vault.delete_trashed_note(&nid);
                        }
                        if let Some(ref f) = *rf_c.borrow() {
                            f();
                        }
                    },
                );
            });
        }

        actions_box.append(&restore_btn);
        actions_box.append(&del_perm_btn);
        row.add_suffix(&actions_box);

        {
            let note_preview = note.clone();
            let tp_stack = tp_stack.clone();
            let tp_title = tp_title.clone();
            let tp_meta = tp_meta.clone();
            let tp_buffer = tp_buffer.clone();
            let tp_nid = Rc::clone(tp_nid);
            let i18n_p = Rc::clone(i18n);
            row.connect_activated(move |_| {
                *tp_nid.borrow_mut() = Some(note_preview.id.clone());
                tp_title.set_label(&note_preview.title);
                let del_ts = note_preview.deleted_at.unwrap_or(note_preview.updated_at);
                let date_str = gtk4::glib::DateTime::from_unix_local(del_ts)
                    .and_then(|dt| dt.format("%d/%m/%Y %H:%M"))
                    .map(|s| s.to_string())
                    .unwrap_or_else(|_| del_ts.to_string());
                tp_meta.set_label(&format!(
                    "{}: {} • {}",
                    i18n_p.t("trash.preview_deleted_at"),
                    date_str,
                    i18n_p.t("trash.preview_readonly")
                ));
                buffer_adapter::load_blocks_into_buffer(&tp_buffer, &note_preview.blocks);
                tp_stack.set_visible_child_name("preview");
            });
        }
        row
    };

    if trashed_folders.is_empty() && trashed_notes.is_empty() {
        *tp_nid.borrow_mut() = None;
        tp_stack.set_visible_child_name("empty");
        trash_list.append(
            &adw::ActionRow::builder()
                .title(i18n.t("trash.empty_title"))
                .subtitle(i18n.t("trash.empty_subtitle"))
                .build(),
        );
        return;
    }

    let trash_sort_order = state.borrow().config.sort_order;
    match trash_sort_order {
        SortOrder::UpdatedDesc => {
            trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        }
        SortOrder::AccessedDesc => {
            trashed_notes.sort_by(|a, b| {
                b.last_accessed_at
                    .unwrap_or(b.updated_at)
                    .cmp(&a.last_accessed_at.unwrap_or(a.updated_at))
            });
        }
        SortOrder::CreatedDesc => {
            trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        }
        SortOrder::NameAsc => {
            trashed_notes.sort_by_key(|a| a.title.to_lowercase());
        }
        SortOrder::NameDesc => {
            trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.title.to_lowercase()));
        }
    }
    match trash_sort_order {
        SortOrder::NameAsc => {
            trashed_folders.sort_by_key(|f| f.name.to_lowercase());
        }
        SortOrder::NameDesc => {
            trashed_folders.sort_by_key(|f| std::cmp::Reverse(f.name.to_lowercase()));
        }
        SortOrder::UpdatedDesc | SortOrder::AccessedDesc | SortOrder::CreatedDesc => {
            trashed_folders.sort_by_key(|f| std::cmp::Reverse(f.created_at));
        }
    }
    let trashed_folder_ids: Vec<&str> = trashed_folders.iter().map(|f| f.id.as_str()).collect();

    #[allow(clippy::too_many_arguments)]
    fn append_trashed_folder_tree(
        parent_id: Option<&str>,
        depth: i32,
        trashed_folders: &[Folder],
        trashed_notes: &[Note],
        trashed_folder_ids: &[&str],
        trash_query: &str,
        trash_list: &gtk4::ListBox,
        t_exp: &Rc<RefCell<HashSet<String>>>,
        state: &Rc<RefCell<AppState>>,
        refresh_self: &RefreshCallback,
        window: &adw::ApplicationWindow,
        i18n: &Rc<I18n>,
        make_trash_note_row: &dyn Fn(&Note, i32) -> adw::ActionRow,
    ) {
        let children: Vec<&Folder> = trashed_folders
            .iter()
            .filter(|f| match parent_id {
                None => match f.parent_id.as_deref() {
                    None => true,
                    Some(pid) => !trashed_folder_ids.contains(&pid),
                },
                Some(pid) => f.parent_id.as_deref() == Some(pid),
            })
            .collect();

        fn subtree_matches(
            fid: &str,
            trashed_folders: &[Folder],
            trashed_notes: &[Note],
            q: &str,
        ) -> bool {
            if q.is_empty() {
                return true;
            }
            if let Some(f) = trashed_folders.iter().find(|f| f.id == fid)
                && f.name.to_lowercase().contains(q)
            {
                return true;
            }
            if trashed_notes
                .iter()
                .any(|n| n.folder_id.as_deref() == Some(fid) && n.title.to_lowercase().contains(q))
            {
                return true;
            }
            trashed_folders
                .iter()
                .filter(|f| f.parent_id.as_deref() == Some(fid))
                .any(|sub| subtree_matches(&sub.id, trashed_folders, trashed_notes, q))
        }

        for folder in children {
            if !subtree_matches(&folder.id, trashed_folders, trashed_notes, trash_query) {
                continue;
            }

            let is_expanded = t_exp.borrow().contains(&folder.id);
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
            prefix_box.append(&gtk4::Image::from_icon_name(if is_expanded {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            }));
            prefix_box.append(&gtk4::Image::from_icon_name(if is_expanded {
                "folder-open-symbolic"
            } else {
                "folder-symbolic"
            }));
            row.add_prefix(&prefix_box);

            {
                let fid_toggle = folder.id.clone();
                let t_exp_c = Rc::clone(t_exp);
                let rf_c = Rc::clone(refresh_self);
                row.connect_activated(move |_| {
                    {
                        let mut set = t_exp_c.borrow_mut();
                        if set.contains(&fid_toggle) {
                            set.remove(&fid_toggle);
                        } else {
                            set.insert(fid_toggle.clone());
                        }
                    }
                    if let Some(ref f) = *rf_c.borrow() {
                        f();
                    }
                });
            }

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
                let st_c = Rc::clone(state);
                let rf_c = Rc::clone(refresh_self);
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
                let st_c = Rc::clone(state);
                let rf_c = Rc::clone(refresh_self);
                let win_c = window.clone();
                let i18n_c = Rc::clone(i18n);
                del_f_btn.connect_clicked(move |_| {
                    let fid = fid.clone();
                    let st_c = Rc::clone(&st_c);
                    let rf_c = Rc::clone(&rf_c);
                    present_confirm_dialog(
                        &win_c,
                        &i18n_c,
                        "trash.confirm_delete_folder_heading",
                        "trash.confirm_delete_folder_body",
                        "delete",
                        "trash.confirm_delete_action",
                        adw::ResponseAppearance::Destructive,
                        move || {
                            if let Some(ref vault) = st_c.borrow().vault {
                                let _ = vault.delete_trashed_folder(&fid);
                            }
                            if let Some(ref f) = *rf_c.borrow() {
                                f();
                            }
                        },
                    );
                });
            }

            actions_box.append(&restore_f_btn);
            actions_box.append(&del_f_btn);
            row.add_suffix(&actions_box);

            trash_list.append(&row);

            if is_expanded {
                append_trashed_folder_tree(
                    Some(&folder.id),
                    depth + 1,
                    trashed_folders,
                    trashed_notes,
                    trashed_folder_ids,
                    trash_query,
                    trash_list,
                    t_exp,
                    state,
                    refresh_self,
                    window,
                    i18n,
                    make_trash_note_row,
                );

                for note in trashed_notes
                    .iter()
                    .filter(|n| n.folder_id.as_deref() == Some(folder.id.as_str()))
                {
                    if !trash_query.is_empty() && !note.title.to_lowercase().contains(trash_query) {
                        continue;
                    }
                    trash_list.append(&make_trash_note_row(note, depth + 1));
                }
            }
        }
    }

    let trash_query = trash_search_entry.text().to_string().to_lowercase();
    append_trashed_folder_tree(
        None,
        0,
        &trashed_folders,
        &trashed_notes,
        &trashed_folder_ids,
        &trash_query,
        trash_list,
        t_exp,
        state,
        refresh_self,
        window,
        i18n,
        &make_trash_note_row,
    );

    for note in trashed_notes.iter().filter(|n| {
        n.folder_id
            .as_deref()
            .map(|fid| !trashed_folder_ids.contains(&fid))
            .unwrap_or(true)
    }) {
        if !trash_query.is_empty() && !note.title.to_lowercase().contains(&trash_query) {
            continue;
        }
        trash_list.append(&make_trash_note_row(note, 0));
    }
}
