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
        build_folder_row(
            folder,
            depth,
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
