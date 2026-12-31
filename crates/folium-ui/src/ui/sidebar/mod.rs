mod context_menu;
mod info;
mod ops;
pub mod pin;
pub mod rail;
mod rename;
mod tree;

use libadwaita as adw;

pub use context_menu::install_empty_area_context_menu;
pub(crate) use info::{show_folder_info_dialog, show_note_info_dialog};
pub use ops::{
    copy_selected_items, cut_selected_items, duplicate_selected_items, handle_note_drop,
    move_items_into, paste_items_into, redo_sidebar_action, undo_sidebar_action, unique_name,
};
pub use rename::start_inline_rename;
pub use tree::{make_tree_guides, populate_tree_level};

pub use folium_core::config::MAX_SIDEBAR_WIDTH as SIDEBAR_WIDTH_MAX;
pub use folium_core::config::MIN_SIDEBAR_WIDTH as SIDEBAR_WIDTH_MIN;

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
