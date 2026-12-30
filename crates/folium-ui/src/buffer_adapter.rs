thread_local! {
    static SHARED_RICH_CLIPBOARD: std::cell::RefCell<Option<(String, Vec<Block>)>> =
        const { std::cell::RefCell::new(None) };
}

pub fn set_shared_rich_clipboard(plain: String, blocks: Vec<Block>) {
    SHARED_RICH_CLIPBOARD.with(|c| *c.borrow_mut() = Some((plain, blocks)));
}

pub fn get_shared_rich_clipboard(expected_plain: &str) -> Option<Vec<Block>> {
    SHARED_RICH_CLIPBOARD.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(p, _)| p == expected_plain)
            .map(|(_, b)| b.clone())
    })
}
use folium_core::{Block, Span, TextAlign};
use gtk4::glib::translate::IntoGlib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Justification, TextBuffer, TextIter, TextTag, TextTagTable};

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

fn ensure_size_tag(table: &TextTagTable, points: f64) -> TextTag {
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

fn ensure_fg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("fg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).foreground(hex).build();
    table.add(&tag);
    tag
}

fn ensure_bg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("bg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).background(hex).build();
    table.add(&tag);
    tag
}

fn ensure_link_tag(table: &TextTagTable, url: &str) -> TextTag {
    let name = format!("link:{url}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder()
        .name(&name)
        .foreground("#3584e4")
        .underline(pango::Underline::Single)
        .build();
    table.add(&tag);
    tag
}

/// Returns the URL of a `link:<URL>` tag at `iter`, if present.
pub fn link_at_iter(iter: &TextIter) -> Option<String> {
    for tag in iter.tags() {
        if let Some(name) = tag.name()
            && let Some(url) = name.strip_prefix("link:")
        {
            return Some(url.to_string());
        }
    }
    None
}

/// Automatically detects `http://` and `https://` URLs in the buffer and applies `link:<URL>` tags.
pub fn autolink_buffer(buffer: &TextBuffer) {
    let table = buffer.tag_table();
    let line_count = buffer.line_count();
    for line in 0..line_count {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        remove_tags_with_prefix(buffer, &line_start, &line_end, "link:");
        let text = buffer.text(&line_start, &line_end, false).to_string();
        let mut search_from = 0usize;
        while search_from < text.len() {
            let slice = &text[search_from..];
            let next_http = slice.find("http://");
            let next_https = slice.find("https://");
            let rel_pos = match (next_http, next_https) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => break,
            };
            let url_byte_start = search_from + rel_pos;
            let rest = &text[url_byte_start..];
            let url_byte_len = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                .unwrap_or(rest.len());
            let raw_url = &rest[..url_byte_len];
            let url = raw_url.trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if !url.is_empty() {
                let char_start = text[..url_byte_start].chars().count() as i32;
                let char_len = url.chars().count() as i32;
                let mut s = line_start;
                s.forward_chars(char_start);
                let mut e = s;
                e.forward_chars(char_len);
                if link_at_iter(&s).as_deref() != Some(url) {
                    let tag = ensure_link_tag(&table, url);
                    buffer.apply_tag(&tag, &s, &e);
                }
            }
            search_from = url_byte_start + url_byte_len.max(1);
        }
    }
}

/// Returns true if the given line has the `block:divider` tag.
pub fn is_divider_line(buffer: &TextBuffer, line: i32) -> bool {
    let Some(iter) = buffer.iter_at_line(line) else {
        return false;
    };
    let tt = buffer.tag_table();
    let is_div = tt.lookup("block:divider").is_some_and(|t| iter.has_tag(&t));
    let is_tbl = tt.lookup("block:table").is_some_and(|t| iter.has_tag(&t));
    is_div || is_tbl
}

/// Returns true if the given line has the `block:table` tag.
pub fn is_table_line(buffer: &TextBuffer, line: i32) -> bool {
    let Some(iter) = buffer.iter_at_line(line) else {
        return false;
    };
    buffer
        .tag_table()
        .lookup("block:table")
        .is_some_and(|t| iter.has_tag(&t))
}

/// Deletes an entire divider line and clears the `block:divider` tag so the line is editable again.
pub fn delete_divider_line(buffer: &TextBuffer, line: i32) -> bool {
    if !is_divider_line(buffer, line) {
        return false;
    }
    let Some(mut start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if let Some(dt) = buffer.tag_table().lookup("block:divider") {
        buffer.remove_tag(&dt, &start, &end);
    }
    if let Some(tt) = buffer.tag_table().lookup("block:table") {
        buffer.remove_tag(&tt, &start, &end);
    }
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    buffer.end_user_action();
    true
}

/// Inserts a divider block at the current cursor position using a `TextChildAnchor`.
pub fn insert_divider(buffer: &TextBuffer) {
    let table = buffer.tag_table();
    let Some(tag) = table.lookup("block:divider") else {
        return;
    };
    buffer.begin_user_action();
    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    if iter.line_offset() > 0 {
        buffer.insert(&mut iter, "\n");
    }
    let start_off = iter.offset();
    let _anchor = buffer.create_child_anchor(&mut iter);
    let start = buffer.iter_at_offset(start_off);
    buffer.apply_tag(&tag, &start, &iter);
    buffer.insert(&mut iter, "\n");
    buffer.end_user_action();
}

/// Attaches a `gtk4::Separator` to every divider anchor in `buffer` that lacks one,
/// and sizes all divider separators to `inner_width` (between left and right margins).
pub fn sync_divider_widgets(text_view: &gtk4::TextView, inner_width: i32) {
    let buffer = text_view.buffer();
    let width = inner_width.max(1);
    let mut iter = buffer.start_iter();
    loop {
        if let Some(anchor) = iter.child_anchor() {
            if table::is_table_anchor(&iter, &buffer) {
                if !iter.forward_char() {
                    break;
                }
                continue;
            }
            let existing = anchor.widgets();
            if existing.is_empty() {
                let sep = gtk4::Separator::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .width_request(width)
                    .valign(gtk4::Align::Center)
                    .margin_top(6)
                    .margin_bottom(6)
                    .can_focus(false)
                    .build();
                text_view.add_child_at_anchor(&sep, &anchor);
            } else {
                for w in existing {
                    w.set_width_request(width);
                }
            }
        }
        if !iter.forward_char() {
            break;
        }
    }
    table::sync_table_widgets(text_view, inner_width);
}

fn remove_tags_with_prefix(buffer: &TextBuffer, start: &TextIter, end: &TextIter, prefix: &str) {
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

/// Strips an alphabetical list prefix matching the requested letter case.
fn strip_alpha_prefix_case(text: &str, uppercase: bool) -> Option<&str> {
    let dot_pos = text.find(". ")?;
    let alpha_part = &text[..dot_pos];
    let valid = !alpha_part.is_empty()
        && alpha_part.chars().all(|c| {
            if uppercase {
                c.is_ascii_uppercase()
            } else {
                c.is_ascii_lowercase()
            }
        });
    if valid {
        Some(&text[dot_pos + 2..])
    } else {
        None
    }
}

/// Strips any alphabetical list prefix (`a. ` or `A. `).
fn strip_alpha_prefix(text: &str) -> Option<&str> {
    strip_alpha_prefix_case(text, false).or_else(|| strip_alpha_prefix_case(text, true))
}

/// Converts a 1-based index into Excel-style letters (1 -> "a"/"A", 27 -> "aa"/"AA").
fn index_to_alpha(mut n: usize, uppercase: bool) -> String {
    let base = if uppercase { b'A' } else { b'a' };
    if n == 0 {
        return (base as char).to_string();
    }
    let mut chars = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        chars.push((base + rem as u8) as char);
        n = (n - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

/// Converts letters of the given case back to a 1-based index ("a"/"A" -> 1, "aa"/"AA" -> 27).
fn alpha_to_index(s: &str, uppercase: bool) -> Option<usize> {
    let base = if uppercase { b'A' } else { b'a' };
    let valid = !s.is_empty()
        && s.chars().all(|c| {
            if uppercase {
                c.is_ascii_uppercase()
            } else {
                c.is_ascii_lowercase()
            }
        });
    if !valid {
        return None;
    }
    let mut acc = 0usize;
    for b in s.bytes() {
        acc = acc * 26 + (b - base + 1) as usize;
    }
    Some(acc)
}

/// Returns the character length of any leading list/checklist prefix (handles stacked prefixes).
fn any_list_prefix_char_len(text: &str) -> usize {
    let mut rest = text;
    let mut total_chars = 0usize;
    loop {
        if let Some(after) = rest
            .strip_prefix("• ")
            .or_else(|| rest.strip_prefix("☐ "))
            .or_else(|| rest.strip_prefix("☑ "))
        {
            total_chars += 2;
            rest = after;
        } else if let Some(after) = strip_numbered_prefix(rest).or_else(|| strip_alpha_prefix(rest))
        {
            total_chars += rest.chars().count() - after.chars().count();
            rest = after;
        } else {
            break;
        }
    }
    total_chars
}

/// Inserts a list prefix carrying the tags of the text that follows it.
fn insert_prefix(buffer: &TextBuffer, iter: &mut TextIter, prefix: &str) {
    let tags = iter.tags();
    let start_offset = iter.offset();
    buffer.insert(iter, prefix);
    let start = buffer.iter_at_offset(start_offset);
    for tag in tags {
        buffer.apply_tag(&tag, &start, iter);
    }
}

/// Toggles an incremental alphabetical list (`a. ` or `A. `) on selected lines or cursor line.
pub fn toggle_alpha_list_with_case(buffer: &TextBuffer, uppercase: bool) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let mut all_alpha = true;
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        if strip_alpha_prefix_case(&line_text, uppercase).is_none() {
            all_alpha = false;
            break;
        }
    }

    buffer.begin_user_action();
    if all_alpha {
        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
        }
    } else {
        let mut next_idx = 1usize;
        if start_line > 0
            && let Some(prev_start) = buffer.iter_at_line(start_line - 1)
        {
            let mut prev_end = prev_start;
            if !prev_end.ends_line() {
                prev_end.forward_to_line_end();
            }
            let prev_text = buffer.text(&prev_start, &prev_end, false);
            if let Some(dot_pos) = prev_text.find(". ")
                && let Some(n) = alpha_to_index(&prev_text[..dot_pos], uppercase)
            {
                next_idx = n + 1;
            }
        }

        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
            let prefix = format!("{}. ", index_to_alpha(next_idx, uppercase));
            insert_prefix(buffer, &mut line_start, &prefix);
            next_idx += 1;
        }
    }
    buffer.end_user_action();
}

/// Toggles an incremental lowercase alphabetical list (`a. `, `b. `, `c. `).
pub fn toggle_alpha_list(buffer: &TextBuffer) {
    toggle_alpha_list_with_case(buffer, false);
}

/// Toggles an incremental uppercase alphabetical list (`A. `, `B. `, `C. `).
pub fn toggle_alpha_list_upper(buffer: &TextBuffer) {
    toggle_alpha_list_with_case(buffer, true);
}

/// Toggles a list prefix on selected lines or the cursor line, replacing any other list kind.
pub fn toggle_list_prefix(buffer: &TextBuffer, prefix: &str) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let is_checkbox_target = prefix == "☐ " || prefix == "☑ ";

    buffer.begin_user_action();
    for line in start_line..=end_line {
        let Some(mut line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        let existing_len = any_list_prefix_char_len(&line_text);
        let already_same = line_text.starts_with(prefix)
            || (is_checkbox_target && (line_text.starts_with("☐ ") || line_text.starts_with("☑ ")));
        let only_same = already_same && existing_len == prefix.chars().count();

        if existing_len > 0 {
            let mut prefix_end = line_start;
            prefix_end.forward_chars(existing_len as i32);
            buffer.delete(&mut line_start, &mut prefix_end);
        }
        if !only_same {
            insert_prefix(buffer, &mut line_start, prefix);
        }
    }
    buffer.end_user_action();
}

/// Toggles `☐` / `☑` when `iter` is over a checklist marker at line start.
pub fn toggle_checkbox_at_iter(buffer: &TextBuffer, iter: &TextIter) -> bool {
    let line = iter.line();
    let Some(mut line_start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let line_text = buffer.text(&line_start, &line_end, false);

    // Only toggle within the leading checkbox marker.
    if iter.line_offset() > 2 {
        return false;
    }

    let replacement = if line_text.starts_with("☐ ") {
        Some("☑ ")
    } else if line_text.starts_with("☑ ") {
        Some("☐ ")
    } else {
        None
    };

    if let Some(new_prefix) = replacement {
        let mut size_tags = Vec::new();
        for tag in line_start.tags() {
            if let Some(name) = tag.name()
                && name.starts_with("size:")
            {
                size_tags.push(tag.clone());
            }
        }
        let mut prefix_end = line_start;
        prefix_end.forward_chars(2);
        buffer.begin_user_action();
        let insert_offset = line_start.offset();
        buffer.delete(&mut line_start, &mut prefix_end);
        buffer.insert(&mut line_start, new_prefix);
        let new_start = buffer.iter_at_offset(insert_offset);
        let mut new_end = new_start;
        new_end.forward_chars(2);
        for tag in size_tags {
            buffer.apply_tag(&tag, &new_start, &new_end);
        }
        buffer.end_user_action();
        return true;
    }
    false
}

/// Strips a numeric list prefix (e.g. `12. `) and returns the remaining text.
fn strip_numbered_prefix(text: &str) -> Option<&str> {
    let dot_pos = text.find(". ")?;
    let num_part = &text[..dot_pos];
    if !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit()) {
        Some(&text[dot_pos + 2..])
    } else {
        None
    }
}

/// Toggles an incremental numbered list on selected lines or the cursor line.
pub fn toggle_numbered_list(buffer: &TextBuffer) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let mut all_numbered = true;
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        if strip_numbered_prefix(&line_text).is_none() {
            all_numbered = false;
            break;
        }
    }

    buffer.begin_user_action();
    if all_numbered {
        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            if let Some(rest) = strip_numbered_prefix(&line_text) {
                let prefix_len = line_text.chars().count() - rest.chars().count();
                let mut prefix_end = line_start;
                prefix_end.forward_chars(prefix_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
        }
    } else {
        let mut next_num = 1usize;
        if start_line > 0
            && let Some(prev_start) = buffer.iter_at_line(start_line - 1)
        {
            let mut prev_end = prev_start;
            if !prev_end.ends_line() {
                prev_end.forward_to_line_end();
            }
            let prev_text = buffer.text(&prev_start, &prev_end, false);
            if let Some(dot_pos) = prev_text.find(". ")
                && let Ok(n) = prev_text[..dot_pos].parse::<usize>()
            {
                next_num = n + 1;
            }
        }

        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);

            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
            let prefix = format!("{next_num}. ");
            insert_prefix(buffer, &mut line_start, &prefix);
            next_num += 1;
        }
    }
    buffer.end_user_action();
}

fn block_line_count(block: &Block) -> i32 {
    match block {
        Block::Code { code, .. } => code.lines().count().max(1) as i32,
        Block::Image { .. } => 0,
        _ => 1,
    }
}

/// Incrementally patches `buffer` from `current` to `target` without destroying unchanged
/// table widgets. Falls back to `load_blocks_into_buffer` for structural table changes.
pub fn patch_buffer_blocks(buffer: &TextBuffer, current: &[Block], target: &[Block]) {
    let mut prefix = 0usize;
    while prefix < current.len() && prefix < target.len() && current[prefix] == target[prefix] {
        prefix += 1;
    }
    if prefix == current.len() && current.len() == target.len() {
        return;
    }

    let mut suffix = 0usize;
    while suffix < current.len() - prefix
        && suffix < target.len() - prefix
        && current[current.len() - 1 - suffix] == target[target.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_mid = &current[prefix..current.len() - suffix];
    let new_mid = &target[prefix..target.len() - suffix];

    // Fast path 1: single table edited in place with identical dimensions.
    if old_mid.len() == 1
        && new_mid.len() == 1
        && matches!(old_mid[0], Block::Table { .. })
        && matches!(new_mid[0], Block::Table { .. })
    {
        let start_line: i32 = current[..prefix].iter().map(block_line_count).sum();
        if let Some(iter) = buffer.iter_at_line(start_line)
            && let Some(anchor) = iter.child_anchor()
            && table::patch_table_cells_in_place(&anchor, &old_mid[0], &new_mid[0])
        {
            return;
        }
    }

    // Fast path 2: no tables touched in the changed range; replace only the changed text lines.
    let touches_table = old_mid
        .iter()
        .chain(new_mid.iter())
        .any(|b| matches!(b, Block::Table { .. }));
    if !touches_table && !old_mid.is_empty() && !new_mid.is_empty() {
        let start_line: i32 = current[..prefix].iter().map(block_line_count).sum();
        let old_lines: i32 = old_mid.iter().map(block_line_count).sum();
        let end_line = start_line + old_lines;

        IS_LOADING_BUFFER.with(|c| c.set(true));
        if let Some(mut s) = buffer.iter_at_line(start_line) {
            let mut e = buffer
                .iter_at_line(end_line)
                .unwrap_or_else(|| buffer.end_iter());
            let had_trailing_nl =
                e.offset() < buffer.end_iter().offset() || (end_line < buffer.line_count());
            if had_trailing_nl {
                e.backward_char();
            }
            buffer.delete(&mut s, &mut e);

            let table = buffer.tag_table();
            let mut iter = s;
            let mut num_index = 1usize;
            for (idx, block) in new_mid.iter().enumerate() {
                if idx > 0 {
                    buffer.insert(&mut iter, "\n");
                }
                let line_start_offset = iter.offset();
                if !matches!(block, Block::NumberedItem { .. }) {
                    num_index = 1;
                }
                match block {
                    Block::Paragraph { align, spans } => {
                        insert_spans(buffer, &mut iter, spans);
                        let line_start = buffer.iter_at_offset(line_start_offset);
                        let align_tag = match align {
                            TextAlign::Left => None,
                            TextAlign::Center => table.lookup("align:center"),
                            TextAlign::Right => table.lookup("align:right"),
                            TextAlign::Justify => table.lookup("align:justify"),
                        };
                        if let Some(tag) = align_tag {
                            buffer.apply_tag(&tag, &line_start, &iter);
                        }
                    }
                    Block::BulletItem { spans } => {
                        insert_marker(buffer, &mut iter, "• ", spans);
                        insert_spans(buffer, &mut iter, spans);
                    }
                    Block::NumberedItem { spans } => {
                        let marker = format!("{num_index}. ");
                        num_index += 1;
                        insert_marker(buffer, &mut iter, &marker, spans);
                        insert_spans(buffer, &mut iter, spans);
                    }
                    Block::ChecklistItem { checked, spans } => {
                        let marker = if *checked { "☑ " } else { "☐ " };
                        insert_marker(buffer, &mut iter, marker, spans);
                        insert_spans(buffer, &mut iter, spans);
                    }
                    Block::Quote { spans } => {
                        insert_spans(buffer, &mut iter, spans);
                        let line_start = buffer.iter_at_offset(line_start_offset);
                        if let Some(tag) = table.lookup("block:quote") {
                            buffer.apply_tag(&tag, &line_start, &iter);
                        }
                    }
                    Block::Code { code, .. } => {
                        buffer.insert(&mut iter, code);
                        let line_start = buffer.iter_at_offset(line_start_offset);
                        if let Some(tag) = table.lookup("block:code") {
                            buffer.apply_tag(&tag, &line_start, &iter);
                        }
                    }
                    _ => {}
                }
            }
            for line in start_line..start_line + new_mid.iter().map(block_line_count).sum::<i32>() {
                sync_list_tab_indent_on_line(buffer, line);
            }
            IS_LOADING_BUFFER.with(|c| c.set(false));
            return;
        }
        IS_LOADING_BUFFER.with(|c| c.set(false));
    }

    // Fallback: structural change (inserted/deleted/resized table).
    load_blocks_into_buffer(buffer, target);
}

/// Loads `Block` entries into the `TextBuffer`, preserving inline styles and alignment.
pub fn load_blocks_into_buffer(buffer: &TextBuffer, blocks: &[Block]) {
    IS_LOADING_BUFFER.with(|c| c.set(true));
    table::clear_active_table_state();
    let start_pos = buffer.start_iter();
    buffer.place_cursor(&start_pos);
    let mut s = buffer.start_iter();
    let mut e = buffer.end_iter();
    buffer.delete(&mut s, &mut e);
    let table = buffer.tag_table();

    let mut iter = buffer.start_iter();
    let mut num_index = 1usize;
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            buffer.insert(&mut iter, "\n");
        }
        let line_start_offset = iter.offset();

        if !matches!(block, Block::NumberedItem { .. }) {
            num_index = 1;
        }

        match block {
            Block::Paragraph { align, spans } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            // Headings from older notes become bold text with an equivalent size.
            Block::Heading {
                level,
                align,
                spans,
            } => {
                let size = match level {
                    1 => 24,
                    2 => 19,
                    _ => 15,
                };
                let mut spans = spans.clone();
                for span in &mut spans {
                    span.bold = true;
                    span.font_size.get_or_insert(size);
                }
                insert_spans(buffer, &mut iter, &spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::BulletItem { spans } => {
                insert_marker(buffer, &mut iter, "• ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::NumberedItem { spans } => {
                insert_marker(buffer, &mut iter, &format!("{num_index}. "), spans);
                num_index += 1;
                insert_spans(buffer, &mut iter, spans);
            }
            Block::ChecklistItem { checked, spans } => {
                insert_marker(buffer, &mut iter, if *checked { "☑ " } else { "☐ " }, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Quote { spans } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:quote") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Code { code, .. } => {
                buffer.insert(&mut iter, code);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:code") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Divider => {
                let _anchor = buffer.create_child_anchor(&mut iter);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:divider") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Table { .. } => {
                let start_off = iter.offset();
                let anchor = buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:table") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                table::register_table_block(&anchor, block.clone());
            }
            Block::Image { .. } => {}
        }
    }
    for line in 0..buffer.line_count() {
        sync_list_tab_indent_on_line(buffer, line);
    }
    IS_LOADING_BUFFER.with(|c| c.set(false));
}

/// Inserts a list marker using the style of the item's first text span.
fn insert_marker(buffer: &TextBuffer, iter: &mut TextIter, marker: &str, spans: &[Span]) {
    let mut span = spans
        .iter()
        .find(|s| !s.text.is_empty())
        .cloned()
        .unwrap_or_default();
    span.text = marker.to_string();
    insert_spans(buffer, iter, &[span]);
}

fn insert_spans(buffer: &TextBuffer, iter: &mut TextIter, spans: &[Span]) {
    let table = buffer.tag_table();
    for span in spans {
        let start_offset = iter.offset();
        buffer.insert(iter, &span.text);
        let start = buffer.iter_at_offset(start_offset);

        if span.bold
            && let Some(tag) = table.lookup("bold")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.italic
            && let Some(tag) = table.lookup("italic")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.underline
            && let Some(tag) = table.lookup("underline")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.strikethrough
            && let Some(tag) = table.lookup("strikethrough")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref family) = span.font_family {
            let name = format!("font:{family}");
            let tag = if let Some(existing) = table.lookup(&name) {
                existing
            } else {
                let created = gtk4::TextTag::builder().name(&name).family(family).build();
                table.add(&created);
                created
            };
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(size) = span.font_size {
            let tag = ensure_size_tag(&table, size as f64);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref color) = span.color {
            let tag = ensure_fg_tag(&table, color);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref highlight) = span.highlight {
            let tag = ensure_bg_tag(&table, highlight);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref url) = span.link {
            let tag = ensure_link_tag(&table, url);
            buffer.apply_tag(&tag, &start, iter);
        }
    }
}

fn span_style_from_iter(iter: &TextIter) -> Span {
    let mut span = Span::default();
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "bold" => span.bold = true,
            "italic" => span.italic = true,
            "underline" => span.underline = true,
            "strikethrough" => span.strikethrough = true,
            n if n.starts_with("font:") => {
                span.font_family = Some(n["font:".len()..].to_string());
            }
            n if n.starts_with("size:") => {
                if let Ok(pts) = n["size:".len()..].parse::<u8>() {
                    span.font_size = Some(pts);
                }
            }
            n if n.starts_with("fg:") => {
                span.color = Some(n["fg:".len()..].to_string());
            }
            n if n.starts_with("bg:") => {
                span.highlight = Some(n["bg:".len()..].to_string());
            }
            n if n.starts_with("link:") => {
                span.link = Some(n["link:".len()..].to_string());
            }
            _ => {}
        }
    }
    span
}

fn align_from_iter(iter: &TextIter) -> TextAlign {
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "align:center" => return TextAlign::Center,
            "align:right" => return TextAlign::Right,
            "align:justify" => return TextAlign::Justify,
            _ => {}
        }
    }
    TextAlign::Left
}

fn block_tag_from_iter(iter: &TextIter) -> Option<&'static str> {
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "block:quote" => return Some("block:quote"),
            "block:code" => return Some("block:code"),
            "block:divider" => return Some("block:divider"),
            "block:table" => return Some("block:table"),
            _ => {}
        }
    }
    None
}

/// Serializes the `TextBuffer` into `Vec<Block>`, returning `Err(line)` if a
/// `block:table` line fails to resolve to a live or pending table block.
pub fn try_save_buffer_to_blocks(buffer: &TextBuffer) -> Result<Vec<Block>, i32> {
    let mut blocks: Vec<Block> = Vec::new();
    let line_count = buffer.line_count();

    for line in 0..line_count {
        let Some(mut cur) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = cur;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let block_tag = block_tag_from_iter(&cur);
        if block_tag == Some("block:divider") {
            blocks.push(Block::Divider);
            continue;
        }
        if block_tag == Some("block:table") {
            if let Some(line_iter) = buffer.iter_at_line(line)
                && let Some(anchor) = line_iter.child_anchor()
                && let Some(tb) = table::save_table_at_anchor(&anchor)
            {
                blocks.push(tb);
                continue;
            }
            return Err(line);
        }
        if block_tag == Some("block:code") {
            let line_text = buffer.text(&cur, &line_end, true).to_string();
            if let Some(Block::Code { code, .. }) = blocks.last_mut() {
                code.push('\n');
                code.push_str(&line_text);
            } else {
                blocks.push(Block::Code {
                    language: None,
                    code: line_text,
                });
            }
            continue;
        }

        let align = align_from_iter(&cur);
        let mut spans: Vec<Span> = Vec::new();

        if cur.offset() == line_end.offset() {
            spans.push(Span::default());
        } else {
            while cur.offset() < line_end.offset() {
                let mut next = cur;
                if !next.forward_to_tag_toggle(None::<&TextTag>)
                    || next.offset() > line_end.offset()
                {
                    next = line_end;
                }
                let text = buffer.text(&cur, &next, true).to_string();
                if !text.is_empty() {
                    let mut seg = span_style_from_iter(&cur);
                    seg.text = text;
                    // Merge adjacent spans with identical styles.
                    if let Some(prev) = spans.last_mut() {
                        if prev.bold == seg.bold
                            && prev.italic == seg.italic
                            && prev.underline == seg.underline
                            && prev.strikethrough == seg.strikethrough
                            && prev.color == seg.color
                            && prev.highlight == seg.highlight
                            && prev.font_size == seg.font_size
                            && prev.font_family == seg.font_family
                            && prev.link == seg.link
                        {
                            prev.text.push_str(&seg.text);
                        } else {
                            spans.push(seg);
                        }
                    } else {
                        spans.push(seg);
                    }
                }
                cur = next;
            }
        }

        match block_tag {
            Some("block:quote") => blocks.push(Block::Quote { spans }),
            _ => {
                // Detect list prefixes on the first span.
                let first_text = spans.first().map(|s| s.text.as_str()).unwrap_or("");
                // Only a number that continues the sequence is a list item: the number
                // itself is not stored and is regenerated from 1 on load.
                let position = blocks
                    .iter()
                    .rev()
                    .take_while(|b| matches!(b, Block::NumberedItem { .. }))
                    .count();
                let marker = format!("{}. ", position + 1);
                if let Some(stripped) = first_text.strip_prefix("• ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::BulletItem { spans });
                } else if let Some(stripped) = first_text.strip_prefix(&marker) {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::NumberedItem { spans });
                } else if let Some(stripped) = first_text.strip_prefix("☑ ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::ChecklistItem {
                        checked: true,
                        spans,
                    });
                } else if let Some(stripped) = first_text.strip_prefix("☐ ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::ChecklistItem {
                        checked: false,
                        spans,
                    });
                } else {
                    blocks.push(Block::Paragraph { align, spans });
                }
            }
        }
    }

    Ok(blocks)
}

/// Serializes the `TextBuffer` into `Vec<Block>` using tag-toggle line sweeps.
/// Logs an error if a `block:table` anchor cannot be resolved.
pub fn save_buffer_to_blocks(buffer: &TextBuffer) -> Vec<Block> {
    match try_save_buffer_to_blocks(buffer) {
        Ok(blocks) => blocks,
        Err(line) => {
            eprintln!("Failed to resolve block:table anchor at line {line}");
            Vec::new()
        }
    }
}

/// Scales `list-tab:N` left margins to match the current page margin and zoom scale.
pub fn scale_list_tags(buffer: &TextBuffer, page_left_margin: i32, render_scale: f64) {
    let table = buffer.tag_table();
    let step = (18.0 * render_scale).round() as i32;
    let marker_offset = (12.0 * render_scale).round() as i32;
    for level in 1..=8i32 {
        if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
            // Subtract marker_offset from left_margin so the bullet aligns exactly
            // with plain-text tab stops (page_left_margin + level * step).
            tag.set_left_margin(page_left_margin + level * step);
            tag.set_indent(-marker_offset);
        }
    }
}

/// Returns a `TabArray` matching the exact pixel step used by `list-tab:N`.
pub fn build_list_tab_array(render_scale: f64) -> gtk4::pango::TabArray {
    let step = (18.0 * render_scale).round() as i32;
    let mut tabs = gtk4::pango::TabArray::new(1, true);
    tabs.set_tab(0, gtk4::pango::TabAlign::Left, step);
    tabs
}

fn is_list_line_text(line_text: &str) -> bool {
    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    let body = &line_text[leading_tabs..];
    body.starts_with("• ")
        || body.starts_with("☐ ")
        || body.starts_with("☑ ")
        || strip_numbered_prefix(body).is_some()
        || strip_alpha_prefix(body).is_some()
}

fn line_text_at(buffer: &TextBuffer, line: i32) -> Option<String> {
    let line_start = buffer.iter_at_line(line)?;
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    Some(buffer.text(&line_start, &line_end, true).to_string())
}

/// Returns `(first_line, last_line)` of the contiguous list block containing `line`.
fn list_block_bounds(buffer: &TextBuffer, line: i32) -> Option<(i32, i32)> {
    let text = line_text_at(buffer, line)?;
    if !is_list_line_text(&text) {
        return None;
    }
    let mut first = line;
    while first > 0 {
        match line_text_at(buffer, first - 1) {
            Some(t) if is_list_line_text(&t) => first -= 1,
            _ => break,
        }
    }
    let last_possible = (buffer.line_count() - 1).max(0);
    let mut last = line;
    while last < last_possible {
        match line_text_at(buffer, last + 1) {
            Some(t) if is_list_line_text(&t) => last += 1,
            _ => break,
        }
    }
    Some((first, last))
}

/// Applies `list-tab:N` margin tags so wrapped list lines align with the item indent.
pub fn sync_list_tab_indent_on_line(buffer: &TextBuffer, line: i32) {
    let Some(line_start) = buffer.iter_at_line(line) else {
        return;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let table = buffer.tag_table();
    for level in 1..=8i32 {
        if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
            buffer.remove_tag(&tag, &line_start, &line_end);
        }
    }
    if let Some(hidden) = table.lookup("list-tab:hidden") {
        buffer.remove_tag(&hidden, &line_start, &line_end);
    }
    let line_text = buffer.text(&line_start, &line_end, true).to_string();
    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    if leading_tabs == 0 || !is_list_line_text(&line_text) {
        return;
    }
    let level = leading_tabs.min(8);
    if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
        buffer.apply_tag(&tag, &line_start, &line_end);
    }
    if let Some(hidden) = table.lookup("list-tab:hidden") {
        let mut tabs_end = line_start;
        tabs_end.forward_chars(leading_tabs as i32);
        buffer.apply_tag(&hidden, &line_start, &tabs_end);
    }
}

/// Indents or outdents the entire contiguous list block containing the cursor.
pub fn indent_list_block(buffer: &TextBuffer, outdent: bool) -> bool {
    let cursor = buffer.iter_at_offset(buffer.cursor_position());
    let Some((first, last)) = list_block_bounds(buffer, cursor.line()) else {
        return false;
    };
    buffer.begin_user_action();
    for line in first..=last {
        let Some(mut line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        if outdent {
            let mut next = line_start;
            if next.forward_char() && buffer.text(&line_start, &next, true) == "\t" {
                buffer.delete(&mut line_start, &mut next);
            }
        } else {
            buffer.insert(&mut line_start, "\t");
        }
        sync_list_tab_indent_on_line(buffer, line);
    }
    buffer.end_user_action();
    true
}

/// Handles Enter inside list items:
/// - Empty item: strips the prefix and exits the list.
/// - Non-empty item: inserts a newline with the next sequential prefix.
///
/// Returns `true` if the event was handled.
pub fn handle_list_enter(buffer: &TextBuffer) -> bool {
    let cursor = buffer.iter_at_offset(buffer.cursor_position());
    let line = cursor.line();
    let Some(mut line_start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let line_text = buffer.text(&line_start, &line_end, true).to_string();

    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    let indent = "\t".repeat(leading_tabs);
    let body = &line_text[indent.len()..];

    let next_prefix: Option<(usize, String)> = if body.starts_with("• ") {
        Some(("• ".chars().count(), "• ".to_string()))
    } else if body.starts_with("☐ ") || body.starts_with("☑ ") {
        Some((2, "☐ ".to_string()))
    } else if let Some((head, _)) = body.split_once(". ") {
        let marker_chars = head.chars().count() + 2;
        if !head.is_empty() && head.bytes().all(|b| b.is_ascii_digit()) {
            let n: usize = head.parse().unwrap_or(1);
            Some((marker_chars, format!("{}. ", n + 1)))
        } else if !head.is_empty()
            && head.len() <= 2
            && head.bytes().all(|b| b.is_ascii_lowercase())
        {
            let idx = alpha_to_index(head, false).unwrap_or(1);
            Some((
                marker_chars,
                format!("{}. ", index_to_alpha(idx + 1, false)),
            ))
        } else if !head.is_empty()
            && head.len() <= 2
            && head.bytes().all(|b| b.is_ascii_uppercase())
        {
            let idx = alpha_to_index(head, true).unwrap_or(1);
            Some((marker_chars, format!("{}. ", index_to_alpha(idx + 1, true))))
        } else {
            None
        }
    } else {
        None
    };

    let Some((marker_chars, next)) = next_prefix else {
        return false;
    };

    let prefix_chars = leading_tabs + marker_chars;
    let after_prefix = line_text.chars().skip(prefix_chars).collect::<String>();
    if after_prefix.trim().is_empty() {
        let mut del_end = line_start;
        del_end.forward_chars(prefix_chars as i32);
        buffer.begin_user_action();
        buffer.delete(&mut line_start, &mut del_end);
        buffer.end_user_action();
        sync_list_tab_indent_on_line(buffer, line);
        return true;
    }

    let mut ins = cursor;
    let insert_text = format!("\n{indent}{next}");
    buffer.begin_user_action();
    buffer.insert(&mut ins, &insert_text);
    buffer.end_user_action();
    sync_list_tab_indent_on_line(buffer, line + 1);
    true
}

/// Extracts the current selection as plain text and rich `Block`s.
pub fn extract_selection_blocks(buffer: &TextBuffer) -> Option<(String, Vec<Block>)> {
    let (start, end) = buffer.selection_bounds()?;
    let plain_text = buffer.text(&start, &end, false).to_string();
    if plain_text.is_empty() {
        return None;
    }

    let mut blocks = Vec::new();
    let mut line = start.line();
    let end_line = end.line();

    while line <= end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            break;
        };
        let btag = block_tag_from_iter(&line_start);
        if btag == Some("block:table") {
            if let Some(anchor) = line_start.child_anchor()
                && let Some(tb) = table::save_table_at_anchor(&anchor)
            {
                blocks.push(tb);
            }
            line += 1;
            continue;
        }
        if btag == Some("block:divider") {
            blocks.push(Block::Divider);
            line += 1;
            continue;
        }
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let seg_start = if line == start.line() {
            start
        } else {
            line_start
        };
        let seg_end = if line == end_line { end } else { line_end };

        let align = align_from_iter(&line_start);
        let mut spans: Vec<Span> = Vec::new();
        let mut cur = seg_start;

        while cur.offset() < seg_end.offset() {
            let mut next = cur;
            if !next.forward_to_tag_toggle(None::<&TextTag>) || next.offset() > seg_end.offset() {
                next = seg_end;
            }
            let text = buffer.text(&cur, &next, true).to_string();
            if !text.is_empty() {
                let mut seg = span_style_from_iter(&cur);
                seg.text = text;
                if let Some(prev) = spans.last_mut() {
                    if prev.bold == seg.bold
                        && prev.italic == seg.italic
                        && prev.underline == seg.underline
                        && prev.strikethrough == seg.strikethrough
                        && prev.color == seg.color
                        && prev.highlight == seg.highlight
                        && prev.font_size == seg.font_size
                        && prev.font_family == seg.font_family
                        && prev.link == seg.link
                    {
                        prev.text.push_str(&seg.text);
                    } else {
                        spans.push(seg);
                    }
                } else {
                    spans.push(seg);
                }
            }
            cur = next;
        }

        if spans.is_empty() {
            spans.push(Span::default());
        }
        blocks.push(Block::Paragraph { align, spans });
        line += 1;
    }

    Some((plain_text, blocks))
}

/// Inserts rich `Block`s at the current cursor position (replacing any active selection).
pub fn insert_blocks_at_cursor(buffer: &TextBuffer, blocks: &[Block]) {
    if blocks.is_empty() {
        return;
    }
    let table = buffer.tag_table();
    buffer.begin_user_action();
    if let Some((mut s, mut e)) = buffer.selection_bounds() {
        buffer.delete(&mut s, &mut e);
    }

    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            buffer.insert(&mut iter, "\n");
        }
        let line_start_offset = iter.offset();
        match block {
            Block::Paragraph { align, spans } | Block::Heading { align, spans, .. } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::BulletItem { spans } => {
                insert_marker(buffer, &mut iter, "• ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::NumberedItem { spans } => {
                insert_marker(buffer, &mut iter, "1. ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::ChecklistItem { checked, spans } => {
                insert_marker(buffer, &mut iter, if *checked { "☑ " } else { "☐ " }, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Quote { spans } => {
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Code { code, .. } => {
                buffer.insert(&mut iter, code);
            }
            Block::Table { .. } => {
                let start_off = iter.offset();
                let anchor = buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:table") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                table::register_table_block(&anchor, block.clone());
            }
            Block::Divider => {
                let start_off = iter.offset();
                buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:divider") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                buffer.insert(&mut iter, "\n");
            }
            Block::Image { .. } => {}
        }
    }
    buffer.end_user_action();
}

pub mod table;

#[cfg(test)]
mod tests;
