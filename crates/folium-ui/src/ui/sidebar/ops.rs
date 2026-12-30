use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{Folder, Note, Vault};

use crate::state::{AppState, flush_active_note, now_unix};

pub(super) fn is_descendant_folder(
    folders: &[Folder],
    folder_id: &str,
    potential_parent: &str,
) -> bool {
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

pub(super) fn handle_single_drop(
    vault: &Vault,
    item: &str,
    target_folder_id: Option<String>,
) -> bool {
    if let Some(folder_id) = item.strip_prefix("folder:") {
        if target_folder_id.as_deref() == Some(folder_id) {
            return false;
        }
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

    let note_id = item.strip_prefix("note:").unwrap_or(item);
    if let Ok(mut n) = vault.load_note(note_id) {
        if n.folder_id != target_folder_id {
            n.folder_id = target_folder_id;
            n.updated_at = now_unix();
            let _ = vault.save_note(&n);
        }
        return true;
    }
    false
}

pub fn unique_name(existing: &[String], base: &str, is_copy: bool, is_pt: bool) -> String {
    let candidate = if is_copy {
        let suffix = if is_pt { "cópia" } else { "copy" };
        format!("{base} ({suffix})")
    } else {
        base.to_string()
    };
    if !existing.iter().any(|n| n == &candidate) {
        return candidate;
    }
    if is_copy {
        let suffix = if is_pt { "cópia" } else { "copy" };
        for i in 2..1000 {
            let c = format!("{base} ({suffix} {i})");
            if !existing.iter().any(|n| n == &c) {
                return c;
            }
        }
    } else {
        for i in 2..1000 {
            let c = format!("{base} ({i})");
            if !existing.iter().any(|n| n == &c) {
                return c;
            }
        }
    }
    candidate
}

fn clone_folder_recursive(
    vault: &Vault,
    folders: &mut Vec<Folder>,
    all_notes: &[Note],
    source_id: &str,
    new_parent_id: Option<String>,
    is_copy_name: bool,
    is_pt: bool,
) -> Option<String> {
    let src = folders.iter().find(|f| f.id == source_id)?.clone();
    let sibling_names: Vec<String> = folders
        .iter()
        .filter(|f| f.parent_id == new_parent_id)
        .map(|f| f.name.clone())
        .collect();
    let new_name = unique_name(&sibling_names, &src.name, is_copy_name, is_pt);
    let new_folder = vault
        .create_folder(&new_name, new_parent_id, now_unix())
        .ok()?;
    let new_id = new_folder.id.clone();
    folders.push(new_folder);

    let child_folder_ids: Vec<String> = folders
        .iter()
        .filter(|f| f.parent_id.as_deref() == Some(source_id))
        .map(|f| f.id.clone())
        .collect();
    for cf_id in child_folder_ids {
        clone_folder_recursive(
            vault,
            folders,
            all_notes,
            &cf_id,
            Some(new_id.clone()),
            false,
            is_pt,
        );
    }

    for n in all_notes
        .iter()
        .filter(|n| n.folder_id.as_deref() == Some(source_id))
    {
        let mut cloned = n.clone();
        cloned.id = gtk4::glib::uuid_string_random().to_string();
        cloned.folder_id = Some(new_id.clone());
        let now = now_unix();
        cloned.created_at = now;
        cloned.updated_at = now;
        let _ = vault.save_note(&cloned);
    }

    Some(new_id)
}

pub(super) fn create_note_from_ctx(
    state: &Rc<RefCell<AppState>>,
    target_folder: Option<String>,
) -> bool {
    let mut st = state.borrow_mut();
    let is_pt = st.config.language.starts_with("pt");
    let base_name = st.i18n.t("editor.untitled_note").to_string();
    let Some(ref vault) = st.vault else {
        return false;
    };
    let existing: Vec<String> = vault
        .list_notes()
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.folder_id == target_folder)
        .map(|n| n.title)
        .collect();
    let name = unique_name(&existing, &base_name, false, is_pt);
    let mut note = folium_core::Note::new(&name, now_unix());
    note.folder_id = target_folder;
    if vault.save_note(&note).is_ok() {
        st.redo_stack.clear();
        return true;
    }
    false
}

pub(super) fn create_folder_from_ctx(
    state: &Rc<RefCell<AppState>>,
    target_folder: Option<String>,
) -> bool {
    let mut st = state.borrow_mut();
    let is_pt = st.config.language.starts_with("pt");
    let base_name = st.i18n.t("home.new_folder").to_string();
    let Some(ref vault) = st.vault else {
        return false;
    };
    let existing: Vec<String> = vault
        .load_folders()
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.parent_id == target_folder)
        .map(|f| f.name)
        .collect();
    let name = unique_name(&existing, &base_name, false, is_pt);
    if let Ok(_folder) = vault.create_folder(&name, target_folder, now_unix()) {
        st.redo_stack.clear();
        return true;
    }
    false
}

pub fn copy_selected_items(state: &Rc<RefCell<AppState>>) {
    let mut st = state.borrow_mut();
    if !st.selected_items.is_empty() {
        st.clipboard_items = st.selected_items.iter().cloned().collect();
        st.clipboard_is_cut = false;
    }
}

pub fn cut_selected_items(state: &Rc<RefCell<AppState>>) {
    let mut st = state.borrow_mut();
    if !st.selected_items.is_empty() {
        st.clipboard_items = st.selected_items.iter().cloned().collect();
        st.clipboard_is_cut = true;
    }
}

pub fn move_items_into(
    state: &Rc<RefCell<AppState>>,
    items: &[String],
    target_folder_id: Option<String>,
) -> bool {
    if items.is_empty() {
        return false;
    }
    let st = state.borrow();
    let Some(ref vault) = st.vault else {
        return false;
    };
    let mut folders = vault.load_folders().unwrap_or_default();
    let mut moves: Vec<(String, Option<String>, Option<String>)> = Vec::new();
    let mut folders_changed = false;

    for raw in items {
        if let Some(fid) = raw.strip_prefix("folder:") {
            let inside_itself = target_folder_id
                .as_deref()
                .is_some_and(|t| is_descendant_folder(&folders, fid, t));
            if inside_itself {
                continue;
            }
            if let Some(f) = folders.iter_mut().find(|f| f.id == fid) {
                let old_parent = f.parent_id.clone();
                if old_parent != target_folder_id {
                    f.parent_id = target_folder_id.clone();
                    folders_changed = true;
                    moves.push((
                        format!("folder:{fid}"),
                        old_parent,
                        target_folder_id.clone(),
                    ));
                }
            }
        } else {
            let nid = raw.strip_prefix("note:").unwrap_or(raw);
            if let Ok(note) = vault.load_note(nid) {
                let old_parent = note.folder_id.clone();
                if old_parent != target_folder_id
                    && vault
                        .move_note_to_folder(nid, target_folder_id.clone(), now_unix())
                        .is_ok()
                {
                    moves.push((format!("note:{nid}"), old_parent, target_folder_id.clone()));
                }
            }
        }
    }
    if folders_changed {
        let _ = vault.save_folders(&folders);
    }
    drop(st);
    if !moves.is_empty() {
        push_undo(state, crate::state::SidebarAction::Move { moves });
        return true;
    }
    false
}

pub fn paste_items_into(
    state: &Rc<RefCell<AppState>>,
    items: &[String],
    target_folder_id: Option<String>,
) -> bool {
    if items.is_empty() {
        return false;
    }
    let st = state.borrow();
    let is_pt = st.config.language.starts_with("pt");
    let Some(ref vault) = st.vault else {
        return false;
    };
    let mut folders = vault.load_folders().unwrap_or_default();
    let mut notes = vault.list_notes().unwrap_or_default();
    let mut did_any = false;

    for raw in items {
        if let Some(fid) = raw.strip_prefix("folder:") {
            let src_parent = folders
                .iter()
                .find(|f| f.id == fid)
                .and_then(|f| f.parent_id.clone());
            // Pasting a folder into itself or a subfolder would copy forever: paste beside it.
            let inside_itself = target_folder_id
                .as_deref()
                .is_some_and(|t| is_descendant_folder(&folders, fid, t));
            let dest = if inside_itself {
                src_parent.clone()
            } else {
                target_folder_id.clone()
            };
            let same_parent = src_parent == dest;
            if clone_folder_recursive(vault, &mut folders, &notes, fid, dest, same_parent, is_pt)
                .is_some()
            {
                did_any = true;
            }
        } else {
            let nid = raw.strip_prefix("note:").unwrap_or(raw);
            if let Ok(src) = vault.load_note(nid) {
                let sibling_titles: Vec<String> = notes
                    .iter()
                    .filter(|n| n.folder_id == target_folder_id)
                    .map(|n| n.title.clone())
                    .collect();
                let need_copy_suffix = sibling_titles.iter().any(|t| t == &src.title);
                let new_title = unique_name(&sibling_titles, &src.title, need_copy_suffix, is_pt);
                let mut cloned = src;
                cloned.id = gtk4::glib::uuid_string_random().to_string();
                cloned.title = new_title;
                cloned.folder_id = target_folder_id.clone();
                let now = now_unix();
                cloned.created_at = now;
                cloned.updated_at = now;
                if vault.save_note(&cloned).is_ok() {
                    notes.push(cloned);
                    did_any = true;
                }
            }
        }
    }
    drop(st);
    did_any
}

pub fn duplicate_selected_items(state: &Rc<RefCell<AppState>>) -> bool {
    let items: Vec<String> = state.borrow().selected_items.iter().cloned().collect();
    if items.is_empty() {
        return false;
    }
    let st = state.borrow();
    let is_pt = st.config.language.starts_with("pt");
    let Some(ref vault) = st.vault else {
        return false;
    };
    let mut folders = vault.load_folders().unwrap_or_default();
    let mut notes = vault.list_notes().unwrap_or_default();
    let mut did_any = false;

    for raw in &items {
        if let Some(fid) = raw.strip_prefix("folder:") {
            let parent = folders
                .iter()
                .find(|f| f.id == fid)
                .and_then(|f| f.parent_id.clone());
            if clone_folder_recursive(vault, &mut folders, &notes, fid, parent, true, is_pt)
                .is_some()
            {
                did_any = true;
            }
        } else {
            let nid = raw.strip_prefix("note:").unwrap_or(raw);
            if let Ok(src) = vault.load_note(nid) {
                let sibling_titles: Vec<String> = notes
                    .iter()
                    .filter(|n| n.folder_id == src.folder_id)
                    .map(|n| n.title.clone())
                    .collect();
                let new_title = unique_name(&sibling_titles, &src.title, true, is_pt);
                let mut cloned = src;
                cloned.id = gtk4::glib::uuid_string_random().to_string();
                cloned.title = new_title;
                let now = now_unix();
                cloned.created_at = now;
                cloned.updated_at = now;
                if vault.save_note(&cloned).is_ok() {
                    notes.push(cloned);
                    did_any = true;
                }
            }
        }
    }
    drop(st);
    did_any
}

pub fn push_undo(state: &Rc<RefCell<AppState>>, action: crate::state::SidebarAction) {
    let mut st = state.borrow_mut();
    st.undo_stack.push(action);
    st.redo_stack.clear();
}

pub fn undo_sidebar_action(state: &Rc<RefCell<AppState>>) -> bool {
    flush_active_note(state);
    let action = {
        let mut st = state.borrow_mut();
        st.undo_stack.pop()
    };
    let Some(action) = action else {
        return false;
    };
    let st = state.borrow();
    let Some(ref vault) = st.vault else {
        return false;
    };
    let now = now_unix();
    let ok = match action.clone() {
        crate::state::SidebarAction::Move { moves } => {
            let mut folders = vault.load_folders().unwrap_or_default();
            let mut folder_dirty = false;
            for (key, old_parent, _) in &moves {
                if let Some(fid) = key.strip_prefix("folder:") {
                    if let Some(f) = folders.iter_mut().find(|f| f.id == fid) {
                        f.parent_id = old_parent.clone();
                        folder_dirty = true;
                    }
                } else {
                    let nid = key.strip_prefix("note:").unwrap_or(key);
                    if let Ok(mut n) = vault.load_note(nid) {
                        n.folder_id = old_parent.clone();
                        n.updated_at = now;
                        let _ = vault.save_note(&n);
                    }
                }
            }
            if folder_dirty {
                let _ = vault.save_folders(&folders);
            }
            true
        }
        crate::state::SidebarAction::TrashNote { note_id } => {
            vault.restore_note(&note_id, now).is_ok()
        }
        crate::state::SidebarAction::TrashFolder { folder_id } => {
            vault.restore_folder(&folder_id, now).is_ok()
        }
        crate::state::SidebarAction::TrashBatch {
            note_ids,
            folder_ids,
        } => {
            let mut ok = true;
            for fid in &folder_ids {
                if vault.restore_folder(fid, now).is_err() {
                    ok = false;
                }
            }
            for nid in &note_ids {
                match vault.restore_note(nid, now) {
                    Ok(_) | Err(folium_core::FoliumError::NoteNotFound(_)) => {}
                    Err(_) => ok = false,
                }
            }
            ok
        }
    };
    drop(st);
    if ok {
        state.borrow_mut().redo_stack.push(action);
    }
    ok
}

pub fn redo_sidebar_action(state: &Rc<RefCell<AppState>>) -> bool {
    flush_active_note(state);
    let action = {
        let mut st = state.borrow_mut();
        st.redo_stack.pop()
    };
    let Some(action) = action else {
        return false;
    };
    let st = state.borrow();
    let Some(ref vault) = st.vault else {
        return false;
    };
    let now = now_unix();
    let ok = match action.clone() {
        crate::state::SidebarAction::Move { moves } => {
            let mut folders = vault.load_folders().unwrap_or_default();
            let mut folder_dirty = false;
            for (key, _, new_parent) in &moves {
                if let Some(fid) = key.strip_prefix("folder:") {
                    if let Some(f) = folders.iter_mut().find(|f| f.id == fid) {
                        f.parent_id = new_parent.clone();
                        folder_dirty = true;
                    }
                } else {
                    let nid = key.strip_prefix("note:").unwrap_or(key);
                    if let Ok(mut n) = vault.load_note(nid) {
                        n.folder_id = new_parent.clone();
                        n.updated_at = now;
                        let _ = vault.save_note(&n);
                    }
                }
            }
            if folder_dirty {
                let _ = vault.save_folders(&folders);
            }
            true
        }
        crate::state::SidebarAction::TrashNote { note_id } => {
            vault.trash_note(&note_id, now).is_ok()
        }
        crate::state::SidebarAction::TrashFolder { folder_id } => {
            vault.delete_folder(&folder_id, now).is_ok()
        }
        crate::state::SidebarAction::TrashBatch {
            note_ids,
            folder_ids,
        } => {
            let mut ok = true;
            for nid in &note_ids {
                if vault.trash_note(nid, now).is_err() {
                    ok = false;
                }
            }
            for fid in &folder_ids {
                if vault.delete_folder(fid, now).is_err() {
                    ok = false;
                }
            }
            ok
        }
    };
    drop(st);
    if ok {
        state.borrow_mut().undo_stack.push(action);
    }
    ok
}

pub fn handle_note_drop(vault: &Vault, payload: &str, target_folder_id: Option<String>) -> bool {
    let mut moved_any = false;
    for raw in payload.lines() {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        if handle_single_drop(vault, item, target_folder_id.clone()) {
            moved_any = true;
        }
    }
    moved_any
}
