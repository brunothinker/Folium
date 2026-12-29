use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Block, Folder, Note, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::state::{AppState, RefreshCallback, flush_active_note, now_unix};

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
            Block::Table { rows, .. } => {
                for row in rows {
                    for cell in row {
                        for span in &cell.spans {
                            words += span.text.split_whitespace().count();
                            chars += span.text.chars().count();
                        }
                    }
                }
            }
            Block::Divider | Block::Image { .. } => {}
        }
    }
    (words, chars)
}

pub(crate) fn show_note_info_dialog(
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
        .css_classes(["boxed-list", "folium-info-list"])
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

    let key_ctrl = gtk4::EventControllerKey::builder()
        .propagation_phase(gtk4::PropagationPhase::Capture)
        .build();
    let dlg_esc = dlg.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape {
            dlg_esc.close();
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    dlg.add_controller(key_ctrl);

    close_btn.grab_focus();
    dlg.present();
}

pub(crate) struct FolderStats {
    pub notes: usize,
    pub subfolders: usize,
    pub size_bytes: u64,
    pub words: usize,
    pub chars: usize,
}

pub(crate) fn compute_folder_stats(
    vault: &folium_core::Vault,
    folders: &[Folder],
    folder_id: &str,
) -> FolderStats {
    let mut folder_ids = std::collections::HashSet::new();
    let mut stack = vec![folder_id.to_string()];
    while let Some(cur) = stack.pop() {
        if folder_ids.insert(cur.clone()) {
            for f in folders {
                if f.parent_id.as_deref() == Some(cur.as_str()) {
                    stack.push(f.id.clone());
                }
            }
        }
    }
    let subfolders = folder_ids.len().saturating_sub(1);
    let mut notes = 0usize;
    let mut size_bytes = 0u64;
    let mut words = 0usize;
    let mut chars = 0usize;

    for note in vault.list_notes().unwrap_or_default() {
        if let Some(ref fid) = note.folder_id
            && folder_ids.contains(fid)
        {
            notes += 1;
            if let Ok(m) = std::fs::metadata(vault.notes_dir().join(format!("{}.json", note.id))) {
                size_bytes += m.len();
            }
            let (w, c) = count_note_stats(&note);
            words += w;
            chars += c;
        }
    }

    FolderStats {
        notes,
        subfolders,
        size_bytes,
        words,
        chars,
    }
}

pub(crate) fn show_folder_info_dialog(
    window: &adw::ApplicationWindow,
    folder: &Folder,
    folders: &[Folder],
    state: &Rc<RefCell<AppState>>,
) {
    let (
        title_txt,
        lbl_name,
        lbl_location,
        lbl_root,
        lbl_contents,
        lbl_notes,
        lbl_subfolders,
        lbl_size,
        lbl_words,
        lbl_chars,
        lbl_created,
        lbl_close,
        stats,
    ) = {
        let st = state.borrow();
        let stats = st
            .vault
            .as_ref()
            .map(|v| compute_folder_stats(v, folders, &folder.id))
            .unwrap_or(FolderStats {
                notes: 0,
                subfolders: 0,
                size_bytes: 0,
                words: 0,
                chars: 0,
            });
        (
            st.i18n.t("info.title").to_string(),
            st.i18n.t("info.name").to_string(),
            st.i18n.t("info.location").to_string(),
            st.i18n.t("info.vault_root").to_string(),
            st.i18n.t("info.contents").to_string(),
            st.i18n.t("info.notes").to_string(),
            st.i18n.t("info.subfolders").to_string(),
            st.i18n.t("info.size").to_string(),
            st.i18n.t("info.words").to_string(),
            st.i18n.t("info.chars").to_string(),
            st.i18n.t("info.created").to_string(),
            st.i18n.t("info.close").to_string(),
            stats,
        )
    };

    let size_str = if stats.size_bytes < 1024 {
        format!("{} B", stats.size_bytes)
    } else if stats.size_bytes < 1024 * 1024 {
        format!("{:.1} KB", stats.size_bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", stats.size_bytes as f64 / (1024.0 * 1024.0))
    };

    let location = folder
        .parent_id
        .as_deref()
        .and_then(|pid| folders.iter().find(|f| f.id == pid))
        .map(|f| f.name.clone())
        .unwrap_or(lbl_root);

    let dlg = adw::Window::builder()
        .transient_for(window)
        .modal(true)
        .title(&title_txt)
        .default_width(380)
        .resizable(false)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder()
        .show_end_title_buttons(false)
        .show_start_title_buttons(false)
        .build();
    let close_btn = gtk4::Button::builder()
        .label(&lbl_close)
        .css_classes(["suggested-action"])
        .build();
    header.pack_end(&close_btn);
    toolbar.add_top_bar(&header);

    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .css_classes(["boxed-list", "folium-info-list"])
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

    add_row(&lbl_name, folder.name.clone());
    add_row(&lbl_location, location);
    add_row(
        &lbl_contents,
        format!(
            "{} {} • {} {}",
            stats.notes, lbl_notes, stats.subfolders, lbl_subfolders
        ),
    );
    add_row(
        &lbl_size,
        format!(
            "{size_str} • {} {lbl_words} • {} {lbl_chars}",
            stats.words, stats.chars
        ),
    );
    add_row(&lbl_created, format_timestamp_full(folder.created_at));

    toolbar.set_content(Some(&list));
    dlg.set_content(Some(&toolbar));

    let dlg_c = dlg.clone();
    close_btn.connect_clicked(move |_| dlg_c.close());

    let key_ctrl = gtk4::EventControllerKey::builder()
        .propagation_phase(gtk4::PropagationPhase::Capture)
        .build();
    let dlg_esc = dlg.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape {
            dlg_esc.close();
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    dlg.add_controller(key_ctrl);

    close_btn.grab_focus();
    dlg.present();
}

fn attach_rename_stack(prefix_box: &gtk4::Box, text: &str) -> gtk4::Stack {
    let stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::None)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .css_classes(["folium-rename-stack"])
        .build();

    let label = gtk4::Label::builder()
        .label(text)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .valign(gtk4::Align::Center)
        .css_classes(["title"])
        .build();

    let edit_slot = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .css_classes(["folium-inline-rename-slot"])
        .build();

    stack.add_named(&label, Some("view"));
    stack.add_named(&edit_slot, Some("edit"));
    stack.set_visible_child_name("view");

    // Appending the stack inside prefix_box keeps tree guides and the icon
    // anchored in place instead of replacing the ActionRow child.
    prefix_box.set_hexpand(true);
    prefix_box.append(&stack);
    stack
}

fn find_rename_stack(widget: &gtk4::Widget) -> Option<gtk4::Stack> {
    if widget.has_css_class("folium-rename-stack") {
        return widget.clone().downcast::<gtk4::Stack>().ok();
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(found) = find_rename_stack(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

pub fn start_inline_rename(
    row: &adw::ActionRow,
    current_name: &str,
    _icon_name: &str,
    on_commit: impl Fn(String) + 'static,
    on_cancel: impl Fn() + 'static,
) {
    let Some(stack) = find_rename_stack(row.upcast_ref::<gtk4::Widget>()) else {
        on_cancel();
        return;
    };
    let Some(edit_slot) = stack
        .child_by_name("edit")
        .and_then(|w| w.downcast::<gtk4::Box>().ok())
    else {
        on_cancel();
        return;
    };

    while let Some(child) = edit_slot.first_child() {
        edit_slot.remove(&child);
    }

    let entry = gtk4::Entry::builder()
        .text(current_name)
        .width_chars(1)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .margin_top(0)
        .margin_bottom(0)
        .margin_start(0)
        .margin_end(0)
        .build();
    entry.add_css_class("folium-inline-rename");
    entry.select_region(0, -1);

    let committed = Rc::new(RefCell::new(false));
    let on_commit = Rc::new(on_commit);
    let on_cancel = Rc::new(on_cancel);

    let finish_view = {
        let stack_c = stack.clone();
        let slot_c = edit_slot.clone();
        move || {
            stack_c.set_visible_child_name("view");
            while let Some(child) = slot_c.first_child() {
                slot_c.remove(&child);
            }
        }
    };

    {
        let committed_c = Rc::clone(&committed);
        let on_commit_c = Rc::clone(&on_commit);
        let on_cancel_c = Rc::clone(&on_cancel);
        let finish_c = finish_view.clone();
        entry.connect_activate(move |e| {
            if *committed_c.borrow() {
                return;
            }
            *committed_c.borrow_mut() = true;
            let text = e.text().trim().to_string();
            if let Some(root) = e.root().and_then(|r| r.downcast::<gtk4::Window>().ok()) {
                gtk4::prelude::GtkWindowExt::set_focus(&root, None::<&gtk4::Widget>);
            }
            finish_c();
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
        let finish_c = finish_view.clone();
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
                finish_c();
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
        let entry_l = entry.clone();
        let finish_c = finish_view;
        focus_ctrl.connect_leave(move |_| {
            if *entered_l.borrow() && !*committed_c.borrow() {
                let committed_idle = Rc::clone(&committed_c);
                let cancel = Rc::clone(&on_cancel_c);
                let entry_idle = entry_l.clone();
                let finish_idle = finish_c.clone();
                gtk4::glib::idle_add_local_once(move || {
                    if entry_idle.has_focus() || *committed_idle.borrow() {
                        return;
                    }
                    *committed_idle.borrow_mut() = true;
                    finish_idle();
                    cancel();
                });
            }
        });
        entry.add_controller(focus_ctrl);
    }

    edit_slot.append(&entry);
    stack.set_visible_child_name("edit");
    entry.grab_focus();

    let entry_focus = entry.clone();
    gtk4::glib::idle_add_local_once(move || {
        if !entry_focus.has_focus() {
            entry_focus.grab_focus();
        }
        entry_focus.select_region(0, -1);
    });
}

fn make_ctx_item(label: &str, shortcut: &str) -> gtk4::Button {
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

    let classes: &[&str] = &["flat"];

    gtk4::Button::builder()
        .child(&row_box)
        .css_classes(classes)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .build()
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

fn handle_single_drop(vault: &Vault, item: &str, target_folder_id: Option<String>) -> bool {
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

fn create_note_from_ctx(state: &Rc<RefCell<AppState>>, target_folder: Option<String>) -> bool {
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
    let id = note.id.clone();
    if vault.save_note(&note).is_ok() {
        st.undo_stack.push(crate::state::SidebarAction::Create {
            note_ids: vec![id],
            folder_ids: Vec::new(),
        });
        st.redo_stack.clear();
        return true;
    }
    false
}

fn create_folder_from_ctx(state: &Rc<RefCell<AppState>>, target_folder: Option<String>) -> bool {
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
    if let Ok(folder) = vault.create_folder(&name, target_folder, now_unix()) {
        st.undo_stack.push(crate::state::SidebarAction::Create {
            note_ids: Vec::new(),
            folder_ids: vec![folder.id],
        });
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
    let mut created_notes = Vec::new();
    let mut created_folders = Vec::new();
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
            if let Some(new_fid) =
                clone_folder_recursive(vault, &mut folders, &notes, fid, dest, same_parent, is_pt)
            {
                created_folders.push(new_fid);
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
                    created_notes.push(cloned.id.clone());
                    notes.push(cloned);
                    did_any = true;
                }
            }
        }
    }
    drop(st);
    if !created_notes.is_empty() || !created_folders.is_empty() {
        push_undo(
            state,
            crate::state::SidebarAction::Create {
                note_ids: created_notes,
                folder_ids: created_folders,
            },
        );
    }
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
    let mut created_notes = Vec::new();
    let mut created_folders = Vec::new();
    let mut did_any = false;

    for raw in &items {
        if let Some(fid) = raw.strip_prefix("folder:") {
            let parent = folders
                .iter()
                .find(|f| f.id == fid)
                .and_then(|f| f.parent_id.clone());
            if let Some(new_fid) =
                clone_folder_recursive(vault, &mut folders, &notes, fid, parent, true, is_pt)
            {
                created_folders.push(new_fid);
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
                    created_notes.push(cloned.id.clone());
                    notes.push(cloned);
                    did_any = true;
                }
            }
        }
    }
    drop(st);
    if !created_notes.is_empty() || !created_folders.is_empty() {
        push_undo(
            state,
            crate::state::SidebarAction::Create {
                note_ids: created_notes,
                folder_ids: created_folders,
            },
        );
    }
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
        crate::state::SidebarAction::Create {
            note_ids,
            folder_ids,
        } => {
            for nid in &note_ids {
                let _ = vault.trash_note(nid, now);
            }
            for fid in &folder_ids {
                let _ = vault.delete_folder(fid, now);
            }
            true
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
        crate::state::SidebarAction::Create {
            note_ids,
            folder_ids,
        } => {
            for fid in &folder_ids {
                let _ = vault.restore_folder(fid, now);
            }
            for nid in &note_ids {
                let _ = vault.restore_note(nid, now);
            }
            true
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

pub const SIDEBAR_WIDTH_MIN: i32 = 300;
pub const SIDEBAR_WIDTH_MAX: i32 = 480;

pub fn install_empty_area_context_menu(
    target: &impl IsA<gtk4::Widget>,
    state: &Rc<RefCell<AppState>>,
    refresh: &Rc<dyn Fn()>,
) {
    let popover = gtk4::Popover::builder()
        .has_arrow(false)
        .halign(gtk4::Align::Start)
        .css_classes(["folium-menu"])
        .build();
    popover.set_parent(target);

    let box_menu = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();

    let (lbl_new_note, lbl_new_folder, sc_new_note, sc_new_folder, lbl_paste) = {
        let st = state.borrow();
        (
            st.i18n.t("home.new_note").to_string(),
            st.i18n.t("home.new_folder").to_string(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
            st.i18n.t("ctx.paste").to_string(),
        )
    };
    let btn_new_note = make_ctx_item(&lbl_new_note, &sc_new_note);
    let btn_new_folder = make_ctx_item(&lbl_new_folder, &sc_new_folder);
    let btn_paste = make_ctx_item(&lbl_paste, "Ctrl+V");

    {
        let st_nn = Rc::clone(state);
        let rf_nn = Rc::clone(refresh);
        let pop_nn = popover.clone();
        btn_new_note.connect_clicked(move |_| {
            pop_nn.popdown();
            let target_folder = st_nn.borrow().current_folder.clone();
            if create_note_from_ctx(&st_nn, target_folder) {
                rf_nn();
            }
        });
    }
    {
        let st_nf = Rc::clone(state);
        let rf_nf = Rc::clone(refresh);
        let pop_nf = popover.clone();
        btn_new_folder.connect_clicked(move |_| {
            pop_nf.popdown();
            let target_folder = st_nf.borrow().current_folder.clone();
            if create_folder_from_ctx(&st_nf, target_folder) {
                rf_nf();
            }
        });
    }
    {
        let st_ps = Rc::clone(state);
        let rf_ps = Rc::clone(refresh);
        let pop_ps = popover.clone();
        btn_paste.connect_clicked(move |_| {
            pop_ps.popdown();
            let (items, is_cut, target_folder) = {
                let st = st_ps.borrow();
                (
                    st.clipboard_items.clone(),
                    st.clipboard_is_cut,
                    st.current_folder.clone(),
                )
            };
            let ok = if is_cut {
                let moved = move_items_into(&st_ps, &items, target_folder);
                if moved {
                    let mut st = st_ps.borrow_mut();
                    st.clipboard_items.clear();
                    st.clipboard_is_cut = false;
                }
                moved
            } else {
                paste_items_into(&st_ps, &items, target_folder)
            };
            if ok {
                rf_ps();
            }
        });
    }

    box_menu.append(&btn_new_note);
    box_menu.append(&btn_new_folder);
    box_menu.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(2)
            .margin_bottom(2)
            .build(),
    );
    box_menu.append(&btn_paste);
    popover.set_child(Some(&box_menu));

    let right_click = gtk4::GestureClick::builder().button(3).build();
    let st_rc = Rc::clone(state);
    let pop_rc = popover.clone();
    right_click.connect_pressed(move |_, _, x, y| {
        if st_rc.borrow().hovered_item.is_some() {
            return;
        }
        let rect = gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        pop_rc.set_pointing_to(Some(&rect));
        pop_rc.popup();
    });
    target.add_controller(right_click);
}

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

#[cfg(test)]
mod tests;
