use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{Block, Folder, Note};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::state::AppState;

pub(super) fn format_relative_short(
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

pub(super) fn format_timestamp_full(ts: i64) -> String {
    gtk4::glib::DateTime::from_unix_local(ts)
        .and_then(|dt| dt.format("%d/%m/%Y %H:%M"))
        .map(|s| s.to_string())
        .unwrap_or_else(|_| ts.to_string())
}

pub(super) fn count_note_stats(note: &Note) -> (usize, usize) {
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
