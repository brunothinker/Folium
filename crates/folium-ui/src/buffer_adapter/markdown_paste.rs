use folium_core::{Block, Span, TableCell, TextAlign};
use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Returns `true` when `text` looks like it contains Markdown syntax worth converting.
fn looks_like_markdown(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    for line in trimmed.lines() {
        let l = line.trim_start();
        if l.starts_with('#')
            && l.chars().nth(l.chars().take_while(|c| *c == '#').count()) == Some(' ')
        {
            return true;
        }
        if l.starts_with("- ") || l.starts_with("* ") || l.starts_with("+ ") {
            return true;
        }
        if l.starts_with("> ") || l == "---" || l == "***" || l == "___" {
            return true;
        }
        if l.starts_with("```") {
            return true;
        }
        if let Some((num, rest)) = l.split_once(". ")
            && !num.is_empty()
            && num.chars().all(|c| c.is_ascii_digit())
            && !rest.is_empty()
        {
            return true;
        }
        if l.starts_with('|') && l.ends_with('|') && l.len() > 2 {
            return true;
        }
    }
    trimmed.contains("**")
        || trimmed.contains("__")
        || trimmed.contains("~~")
        || trimmed.contains("<u>")
        || trimmed.contains('`')
        || (trimmed.contains('[') && trimmed.contains("](") && trimmed.contains(')'))
        || (trimmed.contains('*') && trimmed.matches('*').count() >= 2)
}

#[derive(Clone, Default)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strikethrough: bool,
    underline: bool,
}

impl InlineStyle {
    fn to_span(&self, text: String) -> Span {
        Span {
            text,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            strikethrough: self.strikethrough,
            ..Span::default()
        }
    }
}

fn heading_font_size(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 22,
        HeadingLevel::H2 => 18,
        HeadingLevel::H3 => 15,
        HeadingLevel::H4 | HeadingLevel::H5 | HeadingLevel::H6 => 12,
    }
}

fn map_alignment(a: Alignment) -> TextAlign {
    match a {
        Alignment::Center => TextAlign::Center,
        Alignment::Right => TextAlign::Right,
        Alignment::Left | Alignment::None => TextAlign::Left,
    }
}

fn push_span(spans: &mut Vec<Span>, span: Span) {
    if span.text.is_empty() {
        return;
    }
    if let Some(prev) = spans.last_mut()
        && prev.bold == span.bold
        && prev.italic == span.italic
        && prev.underline == span.underline
        && prev.strikethrough == span.strikethrough
        && prev.font_size == span.font_size
        && prev.font_family == span.font_family
        && prev.link == span.link
        && prev.color == span.color
        && prev.highlight == span.highlight
    {
        prev.text.push_str(&span.text);
        return;
    }
    spans.push(span);
}

/// Parses Markdown text into Folium `Block`s.
/// Returns `None` if the input does not appear to contain Markdown formatting.
pub fn parse_markdown_to_blocks(input: &str) -> Option<Vec<Block>> {
    if !looks_like_markdown(input) {
        return None;
    }

    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    let parser = Parser::new_ext(input, options);

    let mut blocks: Vec<Block> = Vec::new();
    let mut style = InlineStyle::default();
    let mut pending_link_url: Option<String> = None;

    let mut cur_spans: Vec<Span> = Vec::new();
    let mut heading_size: Option<u8> = None;
    let mut in_quote = false;

    let mut list_stack: Vec<bool> = Vec::new(); // true = numbered, false = bullet
    let mut in_list_item = false;
    let mut item_checked: Option<bool> = None;

    let mut in_code_block = false;
    let mut code_lang: Option<String> = None;
    let mut code_buf = String::new();

    // Table state
    let mut in_table = false;
    let mut table_alignments: Vec<TextAlign> = Vec::new();
    let mut table_rows: Vec<Vec<TableCell>> = Vec::new();
    let mut current_row: Vec<TableCell> = Vec::new();
    let mut in_cell = false;
    let mut cell_spans: Vec<Span> = Vec::new();
    let mut cell_col_idx: usize = 0;

    let flush_spans = |spans: &mut Vec<Span>,
                       blocks: &mut Vec<Block>,
                       heading_size: Option<u8>,
                       in_quote: bool,
                       in_list_item: bool,
                       list_stack: &[bool],
                       item_checked: &mut Option<bool>| {
        if spans.is_empty() {
            return;
        }
        let mut taken = std::mem::take(spans);
        if let Some(size) = heading_size {
            for s in &mut taken {
                s.bold = true;
                s.font_size = Some(size);
            }
            blocks.push(Block::Paragraph {
                align: TextAlign::Left,
                spans: taken,
            });
        } else if let Some(checked) = item_checked.take() {
            blocks.push(Block::ChecklistItem {
                checked,
                spans: taken,
            });
        } else if in_list_item {
            if list_stack.last().copied().unwrap_or(false) {
                blocks.push(Block::NumberedItem { spans: taken });
            } else {
                blocks.push(Block::BulletItem { spans: taken });
            }
        } else if in_quote {
            blocks.push(Block::Quote { spans: taken });
        } else {
            blocks.push(Block::Paragraph {
                align: TextAlign::Left,
                spans: taken,
            });
        }
    };

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    if !in_list_item && !in_table {
                        cur_spans.clear();
                    }
                }
                Tag::Heading { level, .. } => {
                    heading_size = Some(heading_font_size(level));
                    cur_spans.clear();
                }
                Tag::BlockQuote(_) => {
                    in_quote = true;
                }
                Tag::List(first_num) => {
                    if in_list_item && !cur_spans.is_empty() {
                        flush_spans(
                            &mut cur_spans,
                            &mut blocks,
                            None,
                            false,
                            true,
                            &list_stack,
                            &mut item_checked,
                        );
                    }
                    list_stack.push(first_num.is_some());
                }
                Tag::Item => {
                    in_list_item = true;
                    item_checked = None;
                    cur_spans.clear();
                }
                Tag::CodeBlock(kind) => {
                    in_code_block = true;
                    code_buf.clear();
                    code_lang = match kind {
                        pulldown_cmark::CodeBlockKind::Fenced(lang) => {
                            let l = lang.trim();
                            if l.is_empty() {
                                None
                            } else {
                                Some(l.to_string())
                            }
                        }
                        pulldown_cmark::CodeBlockKind::Indented => None,
                    };
                }
                Tag::Strong => style.bold = true,
                Tag::Emphasis => style.italic = true,
                Tag::Strikethrough => style.strikethrough = true,
                Tag::Link { dest_url, .. } => {
                    pending_link_url = Some(dest_url.to_string());
                }
                Tag::Table(aligns) => {
                    in_table = true;
                    table_alignments = aligns.into_iter().map(map_alignment).collect();
                    table_rows.clear();
                }
                Tag::TableHead | Tag::TableRow => {
                    current_row.clear();
                    cell_col_idx = 0;
                }
                Tag::TableCell => {
                    in_cell = true;
                    cell_spans.clear();
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Paragraph => {
                    if !in_list_item && !in_table {
                        flush_spans(
                            &mut cur_spans,
                            &mut blocks,
                            heading_size,
                            in_quote,
                            false,
                            &list_stack,
                            &mut item_checked,
                        );
                    }
                }
                TagEnd::Heading(_) => {
                    flush_spans(
                        &mut cur_spans,
                        &mut blocks,
                        heading_size,
                        false,
                        false,
                        &list_stack,
                        &mut item_checked,
                    );
                    heading_size = None;
                }
                TagEnd::BlockQuote(_) => {
                    flush_spans(
                        &mut cur_spans,
                        &mut blocks,
                        None,
                        true,
                        false,
                        &list_stack,
                        &mut item_checked,
                    );
                    in_quote = false;
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::Item => {
                    flush_spans(
                        &mut cur_spans,
                        &mut blocks,
                        None,
                        false,
                        true,
                        &list_stack,
                        &mut item_checked,
                    );
                    in_list_item = false;
                }
                TagEnd::CodeBlock => {
                    let code = code_buf.trim_end_matches('\n').to_string();
                    blocks.push(Block::Code {
                        language: code_lang.take(),
                        code,
                    });
                    in_code_block = false;
                    code_buf.clear();
                }
                TagEnd::Strong => style.bold = false,
                TagEnd::Emphasis => style.italic = false,
                TagEnd::Strikethrough => style.strikethrough = false,
                TagEnd::Link => {
                    if let Some(url) = pending_link_url.take() {
                        let target = if in_cell {
                            &mut cell_spans
                        } else {
                            &mut cur_spans
                        };
                        let last_text = target.last().map(|s| s.text.as_str()).unwrap_or("");
                        if !url.is_empty() && !last_text.contains(&url) {
                            let span = style.to_span(format!(" ({url})"));
                            push_span(target, span);
                        }
                    }
                }
                TagEnd::TableCell => {
                    let align = table_alignments
                        .get(cell_col_idx)
                        .copied()
                        .unwrap_or(TextAlign::Left);
                    current_row.push(TableCell {
                        align,
                        spans: std::mem::take(&mut cell_spans),
                    });
                    in_cell = false;
                    cell_col_idx += 1;
                }
                TagEnd::TableHead | TagEnd::TableRow => {
                    if !current_row.is_empty() {
                        table_rows.push(std::mem::take(&mut current_row));
                    }
                }
                TagEnd::Table => {
                    if !table_rows.is_empty() {
                        blocks.push(Block::Table {
                            align: TextAlign::Left,
                            has_header: true,
                            rows: std::mem::take(&mut table_rows),
                        });
                    }
                    in_table = false;
                    table_alignments.clear();
                }
                _ => {}
            },
            Event::Text(text) => {
                if in_code_block {
                    code_buf.push_str(&text);
                } else {
                    let span = style.to_span(text.to_string());
                    if in_cell {
                        push_span(&mut cell_spans, span);
                    } else {
                        push_span(&mut cur_spans, span);
                    }
                }
            }
            Event::Code(text) => {
                let span = style.to_span(text.to_string());
                if in_cell {
                    push_span(&mut cell_spans, span);
                } else {
                    push_span(&mut cur_spans, span);
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                let h = html.trim().to_ascii_lowercase();
                if h == "<u>" {
                    style.underline = true;
                } else if h == "</u>" {
                    style.underline = false;
                } else {
                    let mut plain = String::new();
                    let mut in_tag = false;
                    for ch in html.chars() {
                        match ch {
                            '<' => in_tag = true,
                            '>' => in_tag = false,
                            _ if !in_tag => plain.push(ch),
                            _ => {}
                        }
                    }
                    let trimmed = plain.trim();
                    if !trimmed.is_empty() {
                        let span = style.to_span(trimmed.to_string());
                        if in_cell {
                            push_span(&mut cell_spans, span);
                        } else {
                            push_span(&mut cur_spans, span);
                        }
                    }
                }
            }
            Event::TaskListMarker(checked) => {
                item_checked = Some(checked);
            }
            Event::SoftBreak | Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else if in_cell {
                    push_span(&mut cell_spans, style.to_span(" ".to_string()));
                } else {
                    push_span(&mut cur_spans, style.to_span(" ".to_string()));
                }
            }
            Event::Rule => {
                flush_spans(
                    &mut cur_spans,
                    &mut blocks,
                    heading_size,
                    in_quote,
                    in_list_item,
                    &list_stack,
                    &mut item_checked,
                );
                blocks.push(Block::Divider);
            }
            _ => {}
        }
    }

    flush_spans(
        &mut cur_spans,
        &mut blocks,
        heading_size,
        in_quote,
        in_list_item,
        &list_stack,
        &mut item_checked,
    );

    if blocks.is_empty() {
        None
    } else {
        Some(blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_returns_none() {
        assert!(parse_markdown_to_blocks("just a normal sentence").is_none());
    }

    #[test]
    fn parses_headings_lists_styles_and_table() {
        let md = "\
# Title
**bold** *italic* ~~strike~~ <u>under</u>

- bullet
1. numbered
- [x] done

| Name | Score |
| :--- | ---: |
| **Ana** | 10 |
";
        let blocks = parse_markdown_to_blocks(md).expect("should parse markdown");
        assert!(matches!(blocks[0], Block::Paragraph { .. }));
        if let Block::Paragraph { spans, .. } = &blocks[0] {
            assert_eq!(spans[0].font_size, Some(22));
            assert!(spans[0].bold);
        }
        assert!(
            blocks.iter().any(
                |b| matches!(b, Block::Table { has_header: true, rows, .. } if rows.len() == 2)
            )
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::ChecklistItem { checked: true, .. }))
        );
    }
}
