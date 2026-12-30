use folium_core::TextAlign;
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter, TextTag, TextTagTable};

use super::CURRENT_ZOOM_FACTOR;

/// Persistent inline formatting state applied to newly typed text (Google Docs style).
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveFormat {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub font_size: f64,
    pub font_family: Option<String>,
    pub fg_color: Option<String>,
    pub bg_color: Option<String>,
}

impl Default for ActiveFormat {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            font_size: 12.0,
            font_family: None,
            fg_color: None,
            bg_color: None,
        }
    }
}

impl ActiveFormat {
    pub fn set_tag(&mut self, tag_name: &str, active: bool) {
        match tag_name {
            "bold" => self.bold = active,
            "italic" => self.italic = active,
            "underline" => self.underline = active,
            "strikethrough" => self.strikethrough = active,
            _ => {}
        }
    }

    pub fn from_iter(iter: &TextIter) -> Self {
        let mut fmt = Self::default();
        for tag in iter.tags() {
            let Some(name) = tag.name() else { continue };
            match name.as_str() {
                "bold" => fmt.bold = true,
                "italic" => fmt.italic = true,
                "underline" => fmt.underline = true,
                "strikethrough" => fmt.strikethrough = true,
                n if n.starts_with("font:") => {
                    fmt.font_family = Some(n["font:".len()..].to_string());
                }
                n if n.starts_with("size:") => {
                    if let Ok(pts) = n["size:".len()..].parse::<f64>() {
                        fmt.font_size = pts;
                    }
                }
                n if n.starts_with("fg:") => {
                    fmt.fg_color = Some(n["fg:".len()..].to_string());
                }
                n if n.starts_with("bg:") => {
                    fmt.bg_color = Some(n["bg:".len()..].to_string());
                }
                _ => {}
            }
        }
        fmt
    }
}

/// Applies the full `ActiveFormat` to `[start, end)` in the buffer.
pub fn apply_active_format_range(
    buffer: &TextBuffer,
    start: &TextIter,
    end: &TextIter,
    fmt: &ActiveFormat,
) {
    let table = buffer.tag_table();
    for (name, on) in [
        ("bold", fmt.bold),
        ("italic", fmt.italic),
        ("underline", fmt.underline),
        ("strikethrough", fmt.strikethrough),
    ] {
        if let Some(tag) = table.lookup(name) {
            if on {
                buffer.apply_tag(&tag, start, end);
            } else {
                buffer.remove_tag(&tag, start, end);
            }
        }
    }

    remove_tags_with_prefix(buffer, start, end, "font:");
    if let Some(ref family) = fmt.font_family {
        let tag_name = format!("font:{family}");
        let tag = if let Some(existing) = table.lookup(&tag_name) {
            existing
        } else {
            let created = gtk4::TextTag::builder()
                .name(&tag_name)
                .family(family)
                .build();
            table.add(&created);
            created
        };
        buffer.apply_tag(&tag, start, end);
    }

    apply_font_size_range(buffer, start, end, fmt.font_size);

    remove_tags_with_prefix(buffer, start, end, "fg:");
    if let Some(ref hex) = fmt.fg_color {
        let tag = ensure_fg_tag(&table, hex);
        buffer.apply_tag(&tag, start, end);
    }

    remove_tags_with_prefix(buffer, start, end, "bg:");
    if let Some(ref hex) = fmt.bg_color {
        let tag = ensure_bg_tag(&table, hex);
        buffer.apply_tag(&tag, start, end);
    }
}

pub(super) fn ensure_size_tag(table: &TextTagTable, points: f64) -> TextTag {
    let clean = format!("{points:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string();
    let name = format!("size:{clean}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder()
        .name(&name)
        .size_points((points * CURRENT_ZOOM_FACTOR.with(|c| c.get())).max(1.0))
        .build();
    table.add(&tag);
    tag
}

pub(super) fn ensure_fg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("fg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).foreground(hex).build();
    table.add(&tag);
    tag
}

pub(super) fn ensure_bg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("bg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).background(hex).build();
    table.add(&tag);
    tag
}

pub(super) fn remove_tags_with_prefix(
    buffer: &TextBuffer,
    start: &TextIter,
    end: &TextIter,
    prefix: &str,
) {
    let table = buffer.tag_table();
    let mut to_remove = Vec::new();
    table.foreach(|tag| {
        if let Some(name) = tag.name()
            && name.starts_with(prefix)
        {
            to_remove.push(tag.clone());
        }
    });
    for tag in to_remove {
        buffer.remove_tag(&tag, start, end);
    }
}

/// Toggles an inline tag on the selection (if any) and returns the new active state.
pub fn toggle_inline_tag_state(buffer: &TextBuffer, tag_name: &str, current: bool) -> bool {
    let Some((start, end)) = buffer.selection_bounds() else {
        return !current;
    };
    let Some(tag) = buffer.tag_table().lookup(tag_name) else {
        return current;
    };
    if start.has_tag(&tag) {
        buffer.remove_tag(&tag, &start, &end);
        false
    } else {
        buffer.apply_tag(&tag, &start, &end);
        true
    }
}

/// Applies a font family (`font:Name`), replacing any previous `font:*` tag.
pub fn apply_font_family(buffer: &TextBuffer, family: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    let name = format!("font:{family}");
    let table = buffer.tag_table();
    let tag = if let Some(existing) = table.lookup(&name) {
        existing
    } else {
        let created = gtk4::TextTag::builder().name(&name).family(family).build();
        table.add(&created);
        created
    };
    remove_tags_with_prefix(buffer, &start, &end, "font:");
    buffer.apply_tag(&tag, &start, &end);
}

/// Applies a numeric font size (`size:N`), replacing any previous `size:*` tag.
pub fn apply_font_size(buffer: &TextBuffer, points: f64) {
    if let Some((start, end)) = buffer.selection_bounds() {
        apply_font_size_range(buffer, &start, &end, points);
        return;
    }
    // No selection: if the cursor is on an empty line with a trailing newline,
    // tag the newline so the caret height updates immediately.
    let mut line_start = buffer.iter_at_offset(buffer.cursor_position());
    line_start.set_line_offset(0);
    if line_start.ends_line() && !line_start.is_end() {
        let mut line_end = line_start;
        line_end.forward_char();
        remove_tags_with_prefix(buffer, &line_start, &line_end, "size:");
        let tag = ensure_size_tag(&buffer.tag_table(), points);
        buffer.apply_tag(&tag, &line_start, &line_end);
    }
}

/// Applies a font size over an explicit range, keeping leading checklist markers aligned.
pub fn apply_font_size_range(buffer: &TextBuffer, start: &TextIter, end: &TextIter, points: f64) {
    let table = buffer.tag_table();
    let divider_tag = table.lookup("block:divider");
    let tag = ensure_size_tag(&table, points);

    let start_line = start.line();
    let end_line = end.line();
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        if let Some(ref dt) = divider_tag
            && line_start.has_tag(dt)
        {
            continue;
        }
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let seg_start = if line == start_line {
            *start
        } else {
            line_start
        };
        let seg_end = if line == end_line { *end } else { line_end };
        remove_tags_with_prefix(buffer, &seg_start, &seg_end, "size:");
        buffer.apply_tag(&tag, &seg_start, &seg_end);

        let line_text = buffer.text(&line_start, &line_end, false);
        if line_text.starts_with("☐ ") || line_text.starts_with("☑ ") {
            let mut prefix_end = line_start;
            prefix_end.forward_chars(2);
            remove_tags_with_prefix(buffer, &line_start, &prefix_end, "size:");
            buffer.apply_tag(&tag, &line_start, &prefix_end);
        }
    }
}

/// Applies foreground color (`fg:#RRGGBB`), replacing any previous `fg:*` tag.
pub fn apply_foreground(buffer: &TextBuffer, hex: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, "fg:");
    let tag = ensure_fg_tag(&buffer.tag_table(), hex);
    buffer.apply_tag(&tag, &start, &end);
}

/// Applies highlight color (`bg:#RRGGBB`), replacing any previous `bg:*` tag.
pub fn apply_background(buffer: &TextBuffer, hex: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, "bg:");
    let tag = ensure_bg_tag(&buffer.tag_table(), hex);
    buffer.apply_tag(&tag, &start, &end);
}

/// Removes all tags matching `prefix` from the current selection.
pub fn clear_color(buffer: &TextBuffer, prefix: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, prefix);
}

/// Applies paragraph alignment to selected lines or the cursor line.
pub fn apply_alignment(buffer: &TextBuffer, align: TextAlign) {
    let (mut start, mut end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    start.set_line_offset(0);
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    // Include the trailing newline so empty lines still carry the alignment tag
    // and the cursor renders at the aligned position instead of snapping left.
    if end.ends_line() && !end.is_end() {
        end.forward_char();
    }

    remove_tags_with_prefix(buffer, &start, &end, "align:");

    let tag_name = match align {
        TextAlign::Left => return,
        TextAlign::Center => "align:center",
        TextAlign::Right => "align:right",
        TextAlign::Justify => "align:justify",
    };

    if let Some(tag) = buffer.tag_table().lookup(tag_name) {
        buffer.apply_tag(&tag, &start, &end);
    }
}

/// Returns the paragraph alignment of the line at `buffer`'s cursor position.
pub fn current_line_alignment(buffer: &TextBuffer) -> TextAlign {
    let mut line_start = buffer.iter_at_offset(buffer.cursor_position());
    line_start.set_line_offset(0);
    for tag in line_start.tags() {
        let Some(name) = tag.name() else { continue };
        match name.as_str() {
            "align:center" => return TextAlign::Center,
            "align:right" => return TextAlign::Right,
            "align:justify" => return TextAlign::Justify,
            _ => {}
        }
    }
    TextAlign::Left
}
