use gtk4::glib::translate::IntoGlib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Justification, TextBuffer, TextTag, TextTagTable};

mod clipboard;
pub mod code_block;
mod format;
mod links_dividers;
mod lists;
mod markdown_paste;
mod serialize;
pub mod table;

pub use clipboard::*;
pub use format::*;
pub use links_dividers::*;
pub use lists::*;
pub use markdown_paste::*;
pub use serialize::*;

thread_local! {
    static IS_LOADING_BUFFER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CURRENT_ZOOM_FACTOR: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

/// Returns `true` while `load_blocks_into_buffer` is populating the GTK buffer.
pub fn is_loading_buffer() -> bool {
    IS_LOADING_BUFFER.with(|c| c.get())
}

/// Visually scales all `size:<pts>` tags in the buffer's tag table by `factor`
/// without altering tag names (so saved JSON values remain unchanged).
pub fn scale_font_tags(buffer: &TextBuffer, factor: f64) {
    CURRENT_ZOOM_FACTOR.with(|c| c.set(factor));
    let table = buffer.tag_table();
    table.foreach(|tag| {
        let Some(name) = tag.name() else {
            return;
        };
        if let Some(raw) = name.strip_prefix("size:")
            && let Ok(base_pts) = raw.parse::<f64>()
        {
            tag.set_size_points((base_pts * factor).max(1.0));
        }
    });
}

/// Initializes static tags in the editor `TextTagTable`.
/// Dynamic tags (`size:N`, `fg:#RRGGBB`, `bg:#RRGGBB`) are created on demand.
pub fn init_tag_table(table: &TextTagTable) {
    let ensure = |tag: TextTag| {
        if let Some(name) = tag.name()
            && table.lookup(&name).is_none()
        {
            table.add(&tag);
        }
    };

    ensure(
        TextTag::builder()
            .name("bold")
            .weight(pango::Weight::Bold.into_glib())
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("italic")
            .style(pango::Style::Italic)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("underline")
            .underline(pango::Underline::Single)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("strikethrough")
            .strikethrough(true)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:center")
            .justification(Justification::Center)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:right")
            .justification(Justification::Right)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:justify")
            .justification(Justification::Fill)
            .build(),
    );
    for level in 1..=8i32 {
        let px = 144 + level * 27;
        ensure(
            TextTag::builder()
                .name(format!("list-tab:{level}"))
                .left_margin(px)
                .indent(-18)
                .build(),
        );
    }
    ensure(
        TextTag::builder()
            .name("list-tab:hidden")
            .invisible(true)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:quote")
            .style(pango::Style::Italic)
            .left_margin(64)
            .foreground("#9a9996")
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:code")
            .family("monospace")
            .background_rgba(&gtk4::gdk::RGBA::new(0.5, 0.5, 0.5, 0.14))
            .left_margin(56)
            .right_margin(48)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:divider")
            .justification(Justification::Center)
            .foreground("#77767b")
            .size_points(12.0)
            .editable(false)
            .pixels_above_lines(8)
            .pixels_below_lines(8)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:table")
            .editable(false)
            .build(),
    );
}

#[cfg(test)]
use folium_core::{Block, Span, TextAlign};
#[cfg(test)]
use lists::{alpha_to_index, any_list_prefix_char_len, index_to_alpha};

#[cfg(test)]
mod tests;
