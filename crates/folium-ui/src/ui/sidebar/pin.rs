use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{FoliumError, Note, Vault};

use crate::state::{AppState, RefreshCallback};

/// Moves pinned notes to the top while preserving the relative order produced by `SortOrder`.
pub fn promote_pinned_notes(notes: &mut [Note]) {
    notes.sort_by_key(|n| !n.pinned);
}

/// Returns the locale key for the pin/unpin context menu action.
pub fn pin_menu_key(all_pinned: bool) -> &'static str {
    if all_pinned { "note.unpin" } else { "note.pin" }
}

/// Builds the right-aligned pin indicator icon used in the Pinned sidebar section.
pub fn make_pin_icon() -> gtk4::Image {
    gtk4::Image::builder()
        .icon_name("view-pin-symbolic")
        .pixel_size(12)
        .margin_start(4)
        .margin_end(2)
        .valign(gtk4::Align::Center)
        .css_classes(["dim-label"])
        .build()
}

fn toggle_pin_batch(
    state: &Rc<RefCell<AppState>>,
    ids: &[String],
    refresh_self: &RefreshCallback,
    kind: &str,
    get_pinned: impl Fn(&Vault, &str) -> Option<bool>,
    set_pinned: impl Fn(&Vault, &str, bool) -> Result<(), FoliumError>,
) {
    if ids.is_empty() {
        return;
    }

    let changed = {
        let st = state.borrow();
        let Some(ref vault) = st.vault else {
            return;
        };

        let mut found_any = false;
        let all_pinned = ids.iter().all(|id| match get_pinned(vault, id) {
            Some(pinned) => {
                found_any = true;
                pinned
            }
            None => true,
        });

        if !found_any {
            return;
        }

        let target = !all_pinned;
        let mut ok = true;
        for id in ids {
            if let Err(err) = set_pinned(vault, id, target) {
                eprintln!("Failed to update pin state for {kind} {id}: {err}");
                ok = false;
            }
        }
        ok
    };

    if changed && let Some(ref f) = *refresh_self.borrow() {
        f();
    }
}

/// Toggles `pinned` for the given note IDs: if all are pinned, unpins them; otherwise pins all.
pub fn toggle_pin_notes(
    state: &Rc<RefCell<AppState>>,
    note_ids: &[String],
    refresh_self: &RefreshCallback,
) {
    toggle_pin_batch(
        state,
        note_ids,
        refresh_self,
        "note",
        |vault, id| vault.load_note(id).ok().map(|n| n.pinned),
        |vault, id, target| vault.set_note_pinned(id, target).map(|_| ()),
    );
}

/// Toggles `pinned` for the given folder IDs: if all are pinned, unpins them; otherwise pins all.
pub fn toggle_pin_folders(
    state: &Rc<RefCell<AppState>>,
    folder_ids: &[String],
    refresh_self: &RefreshCallback,
) {
    let folders_cache = {
        let st = state.borrow();
        st.vault.as_ref().and_then(|v| v.load_folders().ok())
    };
    let Some(folders) = folders_cache else {
        return;
    };

    toggle_pin_batch(
        state,
        folder_ids,
        refresh_self,
        "folder",
        |_vault, id| folders.iter().find(|f| f.id == id).map(|f| f.pinned),
        |vault, id, target| vault.set_folder_pinned(id, target).map(|_| ()),
    );
}
