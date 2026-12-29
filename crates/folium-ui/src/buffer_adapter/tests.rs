use super::*;

fn buffer(text: &str) -> TextBuffer {
    let table = TextTagTable::new();
    init_tag_table(&table);
    let buf = TextBuffer::new(Some(&table));
    buf.set_text(text);
    buf
}

fn text(buf: &TextBuffer) -> String {
    buf.text(&buf.start_iter(), &buf.end_iter(), false)
        .to_string()
}

fn select_all(buf: &TextBuffer) {
    buf.select_range(&buf.start_iter(), &buf.end_iter());
}

fn span(t: &str) -> Span {
    Span {
        text: t.to_string(),
        ..Default::default()
    }
}

fn roundtrip(blocks: Vec<Block>) {
    let buf = buffer("");
    load_blocks_into_buffer(&buf, &blocks);
    assert_eq!(save_buffer_to_blocks(&buf), blocks);
}

#[test]
fn alpha_index_roundtrip() {
    for (n, lower) in [(1, "a"), (26, "z"), (27, "aa"), (702, "zz"), (703, "aaa")] {
        assert_eq!(index_to_alpha(n, false), lower);
        assert_eq!(alpha_to_index(lower, false), Some(n));
    }
    assert_eq!(index_to_alpha(27, true), "AA");
    assert_eq!(alpha_to_index("a", true), None);
}

#[test]
fn stacked_list_prefixes_are_measured() {
    assert_eq!(any_list_prefix_char_len("• 1. ☐ Item"), 7);
    assert_eq!(any_list_prefix_char_len("a. B. ☑ Done"), 8);
    assert_eq!(any_list_prefix_char_len("Plain text"), 0);
}

#[gtk4::test]
fn every_inline_style_survives_a_roundtrip() {
    roundtrip(vec![Block::Paragraph {
        align: TextAlign::Center,
        spans: vec![
            Span {
                bold: true,
                italic: true,
                font_size: Some(18),
                ..span("um ")
            },
            Span {
                underline: true,
                strikethrough: true,
                font_family: Some("Serif".into()),
                color: Some("#ff7800".into()),
                highlight: Some("#f9f06b".into()),
                ..span("dois")
            },
        ],
    }]);
}

#[gtk4::test]
fn lists_quote_code_and_divider_survive_a_roundtrip() {
    roundtrip(vec![
        Block::BulletItem {
            spans: vec![span("ponto")],
        },
        Block::NumberedItem {
            spans: vec![span("um")],
        },
        Block::NumberedItem {
            spans: vec![span("dois")],
        },
        Block::ChecklistItem {
            checked: true,
            spans: vec![span("feito")],
        },
        Block::ChecklistItem {
            checked: false,
            spans: vec![span("a fazer")],
        },
        Block::Quote {
            spans: vec![span("citação")],
        },
        Block::Code {
            language: None,
            code: "let a = 1;\nlet b = 2;".into(),
        },
        Block::Divider,
    ]);
}

#[gtk4::test]
fn only_sequential_numbers_become_list_items() {
    let original = "1999. Um bom ano\n1. a\n2. b\n5. c";
    let buf = buffer(original);
    let blocks = save_buffer_to_blocks(&buf);
    assert!(matches!(blocks[0], Block::Paragraph { .. }));
    assert!(matches!(blocks[1], Block::NumberedItem { .. }));
    assert!(matches!(blocks[2], Block::NumberedItem { .. }));
    assert!(matches!(blocks[3], Block::Paragraph { .. }));
    load_blocks_into_buffer(&buf, &blocks);
    assert_eq!(text(&buf), original);
}

#[gtk4::test]
fn old_headings_become_bold_sized_text() {
    let buf = buffer("");
    load_blocks_into_buffer(
        &buf,
        &[Block::Heading {
            level: 1,
            align: TextAlign::Left,
            spans: vec![span("Antigo")],
        }],
    );
    assert_eq!(
        save_buffer_to_blocks(&buf),
        vec![Block::Paragraph {
            align: TextAlign::Left,
            spans: vec![Span {
                bold: true,
                font_size: Some(24),
                ..span("Antigo")
            }],
        }]
    );
}

#[gtk4::test]
fn bullet_prefix_toggles_and_replaces_other_lists() {
    let buf = buffer("1. item");
    toggle_list_prefix(&buf, "• ");
    assert_eq!(text(&buf), "• item");
    toggle_list_prefix(&buf, "• ");
    assert_eq!(text(&buf), "item");
}

#[gtk4::test]
fn numbered_and_alpha_lists_toggle_on_selection() {
    let buf = buffer("x\ny");
    select_all(&buf);
    toggle_numbered_list(&buf);
    assert_eq!(text(&buf), "1. x\n2. y");
    select_all(&buf);
    toggle_alpha_list(&buf);
    assert_eq!(text(&buf), "a. x\nb. y");
    select_all(&buf);
    toggle_alpha_list(&buf);
    assert_eq!(text(&buf), "x\ny");
}

#[gtk4::test]
fn enter_continues_a_list_and_leaves_it_on_an_empty_item() {
    let buf = buffer("1. um");
    buf.place_cursor(&buf.end_iter());
    assert!(handle_list_enter(&buf));
    assert_eq!(text(&buf), "1. um\n2. ");
    assert!(handle_list_enter(&buf));
    assert_eq!(text(&buf), "1. um\n");
}

#[gtk4::test]
fn checkbox_toggles_only_on_its_marker() {
    let buf = buffer("☐ tarefa");
    assert!(!toggle_checkbox_at_iter(&buf, &buf.iter_at_offset(5)));
    assert!(toggle_checkbox_at_iter(&buf, &buf.start_iter()));
    assert_eq!(text(&buf), "☑ tarefa");
}

#[gtk4::test]
fn inline_style_toggles_on_selection() {
    let buf = buffer("abc");
    select_all(&buf);
    assert!(toggle_inline_tag_state(&buf, "bold", false));
    assert!(ActiveFormat::from_iter(&buf.start_iter()).bold);
    assert!(!toggle_inline_tag_state(&buf, "bold", true));
    assert!(!ActiveFormat::from_iter(&buf.start_iter()).bold);
}

#[gtk4::test]
fn alignment_is_applied_and_removed() {
    let buf = buffer("abc");
    apply_alignment(&buf, TextAlign::Right);
    assert_eq!(current_line_alignment(&buf), TextAlign::Right);
    apply_alignment(&buf, TextAlign::Left);
    assert_eq!(current_line_alignment(&buf), TextAlign::Left);
}

#[gtk4::test]
fn copied_selection_keeps_its_style_when_pasted() {
    let buf = buffer("abc");
    select_all(&buf);
    toggle_inline_tag_state(&buf, "italic", false);
    let (plain, blocks) = extract_selection_blocks(&buf).unwrap();
    assert_eq!(plain, "abc");
    let other = buffer("");
    insert_blocks_at_cursor(&other, &blocks);
    assert_eq!(save_buffer_to_blocks(&other), blocks);
}

#[gtk4::test]
fn divider_can_be_inserted_and_deleted() {
    let buf = buffer("");
    insert_divider(&buf);
    assert!(is_divider_line(&buf, 0));
    assert!(delete_divider_line(&buf, 0));
    assert!(!is_divider_line(&buf, 0));
}

#[gtk4::test]
fn autolink_ignores_trailing_punctuation() {
    let buf = buffer("See https://example.com, and http://rust-lang.org.");
    autolink_buffer(&buf);
    assert_eq!(
        link_at_iter(&buf.iter_at_offset(5)).as_deref(),
        Some("https://example.com")
    );
    assert_eq!(
        link_at_iter(&buf.iter_at_offset(30)).as_deref(),
        Some("http://rust-lang.org")
    );
}

#[gtk4::test]
fn link_typed_in_steps_points_to_the_full_url() {
    let buf = buffer("http://ex");
    autolink_buffer(&buf);
    buf.insert(&mut buf.end_iter(), "ample.com");
    autolink_buffer(&buf);
    assert_eq!(
        link_at_iter(&buf.start_iter()).as_deref(),
        Some("http://example.com")
    );
}

#[gtk4::test]
fn a_sentence_ending_in_a_word_is_not_a_list() {
    let buf = buffer("casa. Depois");
    buf.place_cursor(&buf.end_iter());
    assert!(!handle_list_enter(&buf));
}

#[gtk4::test]
fn is_table_line_distinguishes_table_from_divider_and_text() {
    let buf = buffer("plain\ndiv\ntbl\n");
    let tag_table = buf.tag_table();
    let tbl_tag = tag_table.lookup("block:table").expect("block:table tag");
    let div_tag = tag_table
        .lookup("block:divider")
        .expect("block:divider tag");

    let s1 = buf.iter_at_line(1).unwrap();
    let e1 = buf.iter_at_line(2).unwrap();
    buf.apply_tag(&div_tag, &s1, &e1);

    let s2 = buf.iter_at_line(2).unwrap();
    let e2 = buf.iter_at_line(3).unwrap();
    buf.apply_tag(&tbl_tag, &s2, &e2);

    assert!(!super::is_table_line(&buf, 0));
    assert!(!super::is_table_line(&buf, 1));
    assert!(super::is_divider_line(&buf, 1));
    assert!(super::is_table_line(&buf, 2));
    assert!(super::is_divider_line(&buf, 2));
}

#[gtk4::test]
fn load_blocks_table_does_not_add_extra_newlines_across_roundtrips() {
    let blocks = vec![
        Block::Table {
            rows: vec![vec![folium_core::TableCell::default()]],
            align: TextAlign::Left,
            has_header: false,
        },
        Block::Paragraph {
            spans: vec![Span {
                text: "after table".to_string(),
                ..Default::default()
            }],
            align: TextAlign::Left,
        },
    ];

    let buf = TextBuffer::new(None);
    init_tag_table(&buf.tag_table());

    load_blocks_into_buffer(&buf, &blocks);
    let lines_first = buf.line_count();

    let saved = save_buffer_to_blocks(&buf);
    load_blocks_into_buffer(&buf, &saved);
    let lines_second = buf.line_count();

    assert_eq!(lines_first, 2, "Expected 1 table line + 1 paragraph line");
    assert_eq!(
        lines_second, lines_first,
        "Roundtrip must not append ghost lines"
    );
}

#[gtk4::test]
fn list_block_indent_and_hidden_tabs_invariants() {
    let buf = buffer("");
    let table = buf.tag_table();

    buf.set_text("Intro\n• item 1\n• item 2\n• item 3\nOutro");

    // Cursor on the middle item of the list.
    let iter = buf.iter_at_line(2).unwrap();
    buf.place_cursor(&iter);

    // Indent entire contiguous list block.
    assert!(indent_list_block(&buf, false));
    assert_eq!(
        buf.text(&buf.start_iter(), &buf.end_iter(), true).as_str(),
        "Intro\n\t• item 1\n\t• item 2\n\t• item 3\nOutro"
    );

    let l1_start = buf.iter_at_line(1).unwrap();
    let hidden = table.lookup("list-tab:hidden").unwrap();
    let tab1 = table.lookup("list-tab:1").unwrap();
    assert!(l1_start.has_tag(&hidden));
    assert!(l1_start.has_tag(&tab1));

    // Non-list line must remain unaffected.
    let intro_start = buf.iter_at_line(0).unwrap();
    assert!(!intro_start.has_tag(&hidden));
    assert!(!intro_start.has_tag(&tab1));

    // Enter preserves hidden leading tabs on the new list item.
    let mut end_l2 = buf.iter_at_line(2).unwrap();
    end_l2.forward_to_line_end();
    buf.place_cursor(&end_l2);
    assert!(handle_list_enter(&buf));
    assert_eq!(
        buf.text(&buf.start_iter(), &buf.end_iter(), true).as_str(),
        "Intro\n\t• item 1\n\t• item 2\n\t• \n\t• item 3\nOutro"
    );
    let new_item_start = buf.iter_at_line(3).unwrap();
    assert!(new_item_start.has_tag(&hidden));
    assert!(new_item_start.has_tag(&tab1));

    // Enter on empty indented item removes tabs + prefix and clears tags.
    assert!(handle_list_enter(&buf));
    assert_eq!(
        buf.text(&buf.start_iter(), &buf.end_iter(), true).as_str(),
        "Intro\n\t• item 1\n\t• item 2\n\n\t• item 3\nOutro"
    );
    let cleared_start = buf.iter_at_line(3).unwrap();
    assert!(!cleared_start.has_tag(&hidden));
    assert!(!cleared_start.has_tag(&tab1));

    // Outdent contiguous block back to level 0.
    let iter_l1 = buf.iter_at_line(1).unwrap();
    buf.place_cursor(&iter_l1);
    assert!(indent_list_block(&buf, true));
    assert_eq!(
        buf.text(&buf.start_iter(), &buf.end_iter(), true).as_str(),
        "Intro\n• item 1\n• item 2\n\n\t• item 3\nOutro"
    );
    let l1_after = buf.iter_at_line(1).unwrap();
    assert!(!l1_after.has_tag(&hidden));
    assert!(!l1_after.has_tag(&tab1));
}

#[gtk4::test]
fn scale_list_tags_and_save_preserve_tabs() {
    let buf = buffer("");
    let table = buf.tag_table();

    scale_list_tags(&buf, 144, 1.5);
    let tab1 = table.lookup("list-tab:1").unwrap();
    assert_eq!(tab1.left_margin(), 144 + 27);
    assert_eq!(tab1.indent(), -18);

    buf.set_text("• item");
    buf.place_cursor(&buf.start_iter());
    assert!(indent_list_block(&buf, false));

    let blocks = save_buffer_to_blocks(&buf);
    assert_eq!(blocks.len(), 1);
    match &blocks[0] {
        Block::Paragraph { spans, .. } => {
            let text: String = spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(text, "\t• item");
        }
        other => panic!("Expected Paragraph, got {other:?}"),
    }
}

#[gtk4::test]
fn patch_buffer_blocks_preserves_table_anchor_on_text_edit() {
    let initial = vec![
        Block::Table {
            rows: vec![vec![folium_core::TableCell::default()]],
            align: TextAlign::Left,
            has_header: false,
        },
        Block::Paragraph {
            spans: vec![Span {
                text: "before".to_string(),
                ..Default::default()
            }],
            align: TextAlign::Left,
        },
    ];
    let updated = vec![
        initial[0].clone(),
        Block::Paragraph {
            spans: vec![Span {
                text: "after".to_string(),
                ..Default::default()
            }],
            align: TextAlign::Left,
        },
    ];

    let buf = TextBuffer::new(None);
    init_tag_table(&buf.tag_table());
    load_blocks_into_buffer(&buf, &initial);

    let anchor_before = buf
        .iter_at_line(0)
        .and_then(|it| it.child_anchor())
        .expect("table anchor must exist before patch");

    patch_buffer_blocks(&buf, &initial, &updated);

    let anchor_after = buf
        .iter_at_line(0)
        .and_then(|it| it.child_anchor())
        .expect("table anchor must exist after patch");
    assert_eq!(
        anchor_before, anchor_after,
        "text edit outside table must preserve the existing TextChildAnchor"
    );

    let line1 = buf.iter_at_line(1).unwrap();
    let mut line1_end = line1;
    line1_end.forward_to_line_end();
    assert_eq!(buf.text(&line1, &line1_end, true).as_str(), "after");
}

#[gtk4::test]
fn patch_buffer_blocks_falls_back_on_structural_change() {
    let initial = vec![Block::Paragraph {
        spans: vec![Span {
            text: "only text".to_string(),
            ..Default::default()
        }],
        align: TextAlign::Left,
    }];
    let with_table = vec![
        Block::Table {
            rows: vec![vec![folium_core::TableCell::default()]],
            align: TextAlign::Left,
            has_header: false,
        },
        initial[0].clone(),
    ];

    let buf = TextBuffer::new(None);
    init_tag_table(&buf.tag_table());
    load_blocks_into_buffer(&buf, &initial);

    patch_buffer_blocks(&buf, &initial, &with_table);
    assert!(
        buf.iter_at_line(0)
            .and_then(|it| it.child_anchor())
            .is_some(),
        "structural patch adding a table must create its anchor"
    );
    assert_eq!(buf.line_count(), 2);
}
