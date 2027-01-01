use std::cell::RefCell;
use std::rc::Rc;

use folium_core::Note;
use gtk4::prelude::*;

use crate::i18n::I18n;
use crate::state::{AppState, flush_active_note, now_unix};
use crate::ui::sidebar::start_inline_rename;

#[allow(clippy::too_many_arguments)]
pub(super) fn make_open_create_modal(
    state: &Rc<RefCell<AppState>>,
    stack: &gtk4::Stack,
    content_stack: &gtk4::Stack,
    editor_title_entry: &gtk4::Entry,
    editor_buffer: &gtk4::TextBuffer,
    refresh_lists_impl: &Rc<dyn Fn()>,
    i18n: &Rc<I18n>,
) -> Rc<dyn Fn(bool)> {
    let state = Rc::clone(state);
    let stack = stack.clone();
    let content_stack = content_stack.clone();
    let editor_title_entry = editor_title_entry.clone();
    let editor_buffer = editor_buffer.clone();
    let refresh = Rc::clone(refresh_lists_impl);
    let i18n = Rc::clone(i18n);

    Rc::new(move |is_note: bool| {
        if is_note {
            flush_active_note(&state);
            let base_name = i18n.t("editor.untitled_note").to_string();
            let default_name = {
                let st = state.borrow();
                if let Some(ref vault) = st.vault {
                    let existing: Vec<String> = vault
                        .list_notes()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|n| n.folder_id == st.current_folder)
                        .map(|n| n.title)
                        .collect();
                    crate::ui::sidebar::unique_name(
                        &existing,
                        &base_name,
                        false,
                        st.config.language.starts_with("pt"),
                    )
                } else {
                    base_name
                }
            };
            let mut note = Note::new(&default_name, now_unix());
            {
                let mut st = state.borrow_mut();
                note.folder_id = st.current_folder.clone();
                if let Some(ref vault) = st.vault {
                    let _ = vault.save_note(&note);
                }
                st.active_note = Some(note.clone());
                if !st.open_notes.iter().any(|(id, _)| id == &note.id) {
                    st.open_notes.push((note.id.clone(), note.title.clone()));
                }
            }
            editor_title_entry.set_text(&note.title);
            editor_buffer.set_text("");
            stack.set_visible_child_name("editor");
            content_stack.set_visible_child_name("editor");

            refresh();

            let tabs_cb = state.borrow().tabs_cb.clone();

            if let Some(ref f) = *tabs_cb.borrow() {
                f();
            }

            let row_opt = state.borrow().sidebar_note_rows.get(&note.id).cloned();
            if let Some(row_n) = row_opt {
                let nid = note.id.clone();
                let state_r = Rc::clone(&state);
                let refresh_r = Rc::clone(&refresh);
                let te_r = editor_title_entry.clone();
                start_inline_rename(
                    &row_n,
                    &default_name,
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
                            if let Some(slot) = st.open_notes.iter_mut().find(|(id, _)| id == &u.id)
                            {
                                slot.1 = u.title.clone();
                            }
                            if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(u.id.as_str())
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
                st.vault.as_ref().and_then(|v| {
                    let existing: Vec<String> = v
                        .load_folders()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|f| f.parent_id == st.current_folder)
                        .map(|f| f.name)
                        .collect();
                    let unique = crate::ui::sidebar::unique_name(
                        &existing,
                        &default_name,
                        false,
                        st.config.language.starts_with("pt"),
                    );
                    v.create_folder(&unique, st.current_folder.clone(), now_unix())
                        .ok()
                })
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
                        "folder-symbolic",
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
}
