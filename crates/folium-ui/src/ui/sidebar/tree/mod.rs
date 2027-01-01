mod folder_row;
mod interaction;
mod note_row;

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Folder, Note};
use gtk4::prelude::*;
use libadwaita as adw;

use crate::state::{AppState, RefreshCallback};

use folder_row::build_folder_row;
use note_row::build_note_row;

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

fn append_section_header(list: &gtk4::ListBox, text: &str) {
    let header_label = gtk4::Label::builder()
        .label(text)
        .halign(gtk4::Align::Start)
        .margin_start(10)
        .margin_top(6)
        .margin_bottom(2)
        .css_classes(["caption-heading", "dim-label"])
        .build();
    let header_row = gtk4::ListBoxRow::builder()
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .child(&header_label)
        .build();
    list.append(&header_row);
}

fn append_section_separator(list: &gtk4::ListBox) {
    let sep = gtk4::Separator::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .margin_start(10)
        .margin_end(10)
        .margin_top(4)
        .margin_bottom(2)
        .valign(gtk4::Align::Center)
        .build();
    let sep_row = gtk4::ListBoxRow::builder()
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .height_request(1)
        .css_classes(["folium-tree-separator"])
        .child(&sep)
        .build();
    list.append(&sep_row);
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
    if parent_id.is_none() && folders.is_empty() && notes.is_empty() {
        let msg = {
            let st = state.borrow();
            st.i18n.t("sidebar.no_matching_notes").to_string()
        };
        let label = gtk4::Label::builder()
            .label(&msg)
            .halign(gtk4::Align::Center)
            .justify(gtk4::Justification::Center)
            .wrap(true)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["dim-label", "caption"])
            .build();
        let row = gtk4::ListBoxRow::builder()
            .selectable(false)
            .activatable(false)
            .focusable(false)
            .child(&label)
            .build();
        list.append(&row);
        return;
    }

    if parent_id.is_none() {
        let pinned_folders: Vec<&Folder> = folders.iter().filter(|f| f.pinned).collect();
        let pinned_notes: Vec<&Note> = notes.iter().filter(|n| n.pinned).collect();
        if !pinned_folders.is_empty() || !pinned_notes.is_empty() {
            let (pinned_header, all_header) = {
                let st = state.borrow();
                (
                    st.i18n.t("sidebar.pinned").to_string(),
                    st.i18n.t("sidebar.all").to_string(),
                )
            };
            append_section_header(list, &pinned_header);

            for folder in pinned_folders {
                build_folder_row(
                    folder,
                    0,
                    true,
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

            for note in pinned_notes {
                build_note_row(
                    note,
                    0,
                    true,
                    folders,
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

            let has_other_items = folders.iter().any(|f| f.parent_id.is_none())
                || notes.iter().any(|n| n.folder_id.is_none());
            if has_other_items {
                append_section_separator(list);
                append_section_header(list, &all_header);
            }
        }
    }

    let child_folders: Vec<&Folder> = folders
        .iter()
        .filter(|f| f.parent_id.as_deref() == parent_id)
        .collect();

    for folder in child_folders {
        build_folder_row(
            folder,
            depth,
            false,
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

    let child_notes: Vec<&Note> = notes
        .iter()
        .filter(|n| n.folder_id.as_deref() == parent_id)
        .collect();

    for note in child_notes {
        build_note_row(
            note,
            depth,
            false,
            folders,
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
