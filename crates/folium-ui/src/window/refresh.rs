use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Folder, Note, SortOrder};
use gtk4::prelude::*;
use libadwaita as adw;

use crate::state::{AppState, RefreshCallback};
use crate::ui::sidebar::populate_tree_level;
use crate::ui::trash::refresh_trash_view;

#[allow(clippy::too_many_arguments)]
pub(super) fn make_refresh_lists(
    state: &Rc<RefCell<AppState>>,
    refresh_lists: &RefreshCallback,
    sidebar_list: &gtk4::ListBox,
    sidebar_search_entry: &gtk4::SearchEntry,
    trash_list: &gtk4::ListBox,
    trash_search_entry: &gtk4::SearchEntry,
    tp_stack: &gtk4::Stack,
    tp_title: &gtk4::Label,
    tp_meta: &gtk4::Label,
    tp_buffer: &gtk4::TextBuffer,
    trash_preview_note_id: &Rc<RefCell<Option<String>>>,
    trash_expanded_folders: &Rc<RefCell<HashSet<String>>>,
    content_stack: &gtk4::Stack,
    stack: &gtk4::Stack,
    editor_title_entry: &gtk4::Entry,
    editor_buffer: &gtk4::TextBuffer,
    window: &adw::ApplicationWindow,
) -> Rc<dyn Fn()> {
    let state = Rc::clone(state);
    let sidebar_list = sidebar_list.clone();
    let sidebar_search_entry = sidebar_search_entry.clone();
    let trash_list = trash_list.clone();
    let trash_search_entry = trash_search_entry.clone();
    let tp_stack = tp_stack.clone();
    let tp_title = tp_title.clone();
    let tp_meta = tp_meta.clone();
    let tp_buffer = tp_buffer.clone();
    let content_stack = content_stack.clone();
    let stack = stack.clone();
    let editor_title_entry = editor_title_entry.clone();
    let editor_buffer = editor_buffer.clone();
    let window = window.clone();

    let refresh_self = Rc::clone(refresh_lists);
    let tp_nid = Rc::clone(trash_preview_note_id);
    let t_exp = Rc::clone(trash_expanded_folders);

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
            st.visible_order.clear();
        }

        let (notes, folders, active_id, _current_folder, expanded, i18n) = {
            let st = state.borrow();
            let mut notes = st
                .vault
                .as_ref()
                .and_then(|v| match v.list_notes() {
                    Ok(list) => Some(list),
                    Err(err) => {
                        eprintln!("Failed to list vault notes: {err}");
                        None
                    }
                })
                .unwrap_or_default();
            match st.config.sort_order {
                SortOrder::UpdatedDesc => notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at)),
                SortOrder::AccessedDesc => notes.sort_by(|a, b| {
                    b.last_accessed_at
                        .unwrap_or(b.updated_at)
                        .cmp(&a.last_accessed_at.unwrap_or(a.updated_at))
                }),
                SortOrder::CreatedDesc => notes.sort_by_key(|a| std::cmp::Reverse(a.created_at)),
                SortOrder::NameAsc => notes.sort_by_key(|a| a.title.to_lowercase()),
                SortOrder::NameDesc => {
                    notes.sort_by_key(|a| std::cmp::Reverse(a.title.to_lowercase()))
                }
            }
            crate::ui::sidebar::pin::promote_pinned_notes(&mut notes);
            let mut folders: Vec<Folder> = st
                .vault
                .as_ref()
                .and_then(|v| match v.load_folders() {
                    Ok(list) => Some(list),
                    Err(err) => {
                        eprintln!("Failed to load vault folders: {err}");
                        None
                    }
                })
                .unwrap_or_default();
            match st.config.sort_order {
                SortOrder::NameAsc => {
                    folders.sort_by_key(|f| f.name.to_lowercase());
                }
                SortOrder::NameDesc => {
                    folders.sort_by_key(|f| std::cmp::Reverse(f.name.to_lowercase()));
                }
                SortOrder::UpdatedDesc | SortOrder::AccessedDesc | SortOrder::CreatedDesc => {
                    folders.sort_by_key(|f| std::cmp::Reverse(f.created_at));
                }
            }
            let active = st.active_note.as_ref().map(|n| n.id.clone());
            let cur_folder = st.current_folder.clone();
            let expanded = st.expanded_folders.clone();
            (
                notes,
                folders,
                active,
                cur_folder,
                expanded,
                Rc::clone(&st.i18n),
            )
        };

        refresh_trash_view(
            &trash_list,
            &trash_search_entry,
            &tp_stack,
            &tp_title,
            &tp_meta,
            &tp_buffer,
            &tp_nid,
            &t_exp,
            &state,
            &refresh_self,
            &window,
            &i18n,
        );

        if !folders.is_empty() || !notes.is_empty() {
            let query = sidebar_search_entry.text().trim().to_lowercase();
            if query.is_empty() {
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
}
