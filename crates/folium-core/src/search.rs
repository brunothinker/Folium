use crate::models::block::{Block, Span};
use crate::models::note::Note;

/// A single matched text excerpt inside a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSnippet {
    /// Text immediately before the match.
    pub prefix: String,
    /// Exact substring matched (preserving original casing).
    pub matched: String,
    /// Text immediately after the match.
    pub suffix: String,
    /// Zero-based occurrence index inside the note's extracted body text.
    pub match_index: usize,
}

/// Aggregated search matches for a single note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub note_id: String,
    pub title: String,
    pub title_matched: bool,
    pub total_matches: usize,
    pub snippets: Vec<SearchSnippet>,
}

fn push_spans(out: &mut String, spans: &[Span]) {
    for span in spans {
        out.push_str(&span.text);
    }
}

/// Flattens all textual content of a note into a single string for searching.
pub fn extract_note_text(note: &Note) -> String {
    let mut out = String::new();
    for block in &note.blocks {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        match block {
            Block::Paragraph { spans, .. }
            | Block::Heading { spans, .. }
            | Block::BulletItem { spans }
            | Block::NumberedItem { spans }
            | Block::ChecklistItem { spans, .. }
            | Block::Quote { spans } => push_spans(&mut out, spans),
            Block::Code { code, .. } => out.push_str(code),
            Block::Table { rows, .. } => {
                for row in rows {
                    for (idx, cell) in row.iter().enumerate() {
                        if idx > 0 {
                            out.push(' ');
                        }
                        push_spans(&mut out, &cell.spans);
                    }
                    out.push('\n');
                }
            }
            Block::Image { alt: Some(alt), .. } => out.push_str(alt),
            Block::Divider | Block::Image { alt: None, .. } => {}
        }
    }
    out
}

/// Searches notes case-insensitively across titles and body text.
pub fn search_notes(
    notes: &[Note],
    query: &str,
    max_snippets_per_note: usize,
    context_chars: usize,
) -> Vec<SearchResult> {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return Vec::new();
    }
    let q_lower = q_trimmed.to_lowercase();
    let mut results = Vec::new();

    for note in notes {
        let title_lower = note.title.to_lowercase();
        let title_matched = title_lower.contains(&q_lower);

        let body = extract_note_text(note);
        let body_lower = body.to_lowercase();

        let mut snippets = Vec::new();
        let mut total_matches = 0usize;
        let mut search_from = 0usize;

        while let Some(rel_pos) = body_lower[search_from..].find(&q_lower) {
            let start = search_from + rel_pos;
            let end = start + q_lower.len();
            if snippets.len() < max_snippets_per_note {
                let prefix_start = body[..start]
                    .char_indices()
                    .rev()
                    .nth(context_chars.saturating_sub(1))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let suffix_end = body[end..]
                    .char_indices()
                    .nth(context_chars)
                    .map(|(i, _)| end + i)
                    .unwrap_or(body.len());

                let prefix = body[prefix_start..start].replace('\n', " ");
                let matched = body[start..end].to_string();
                let suffix = body[end..suffix_end].replace('\n', " ");

                snippets.push(SearchSnippet {
                    prefix,
                    matched,
                    suffix,
                    match_index: total_matches,
                });
            }
            total_matches += 1;
            search_from = end;
        }

        if title_matched || total_matches > 0 {
            results.push(SearchResult {
                note_id: note.id.clone(),
                title: note.title.clone(),
                title_matched,
                total_matches,
                snippets,
            });
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::block::TableCell;

    fn make_note(id: &str, title: &str, blocks: Vec<Block>) -> Note {
        Note {
            id: id.to_string(),
            title: title.to_string(),
            folder_id: None,
            pinned: false,
            archived: false,
            locked: false,
            card_color: None,
            tags: Vec::new(),
            created_at: 0,
            updated_at: 0,
            last_accessed_at: None,
            deleted_at: None,
            trashed_with_folder: None,
            blocks,
        }
    }

    #[test]
    fn finds_matches_in_paragraph_code_and_table() {
        let note = make_note(
            "n1",
            "Folium Notes",
            vec![
                Block::Paragraph {
                    align: Default::default(),
                    spans: vec![Span {
                        text: "Hello Rust world".to_string(),
                        ..Default::default()
                    }],
                },
                Block::Code {
                    language: Some("rs".to_string()),
                    code: "let rust_val = 42;".to_string(),
                },
                Block::Table {
                    align: Default::default(),
                    has_header: false,
                    rows: vec![vec![TableCell {
                        align: Default::default(),
                        spans: vec![Span {
                            text: "RUST cell".to_string(),
                            ..Default::default()
                        }],
                    }]],
                },
            ],
        );

        let hits = search_notes(&[note], "rust", 5, 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].total_matches, 3);
        assert_eq!(hits[0].snippets.len(), 3);
        assert_eq!(hits[0].snippets[0].matched, "Rust");
        assert_eq!(hits[0].snippets[1].matched, "rust");
        assert_eq!(hits[0].snippets[2].matched, "RUST");
    }
}
