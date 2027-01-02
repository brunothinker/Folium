#[test]
fn live_tables_is_never_removed_individually() {
    let src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    for line in src.lines() {
        if line.contains("LIVE_TABLES") {
            assert!(
                !line.contains(".remove("),
                "LIVE_TABLES must not remove individual entries during cut/delete (breaks Ctrl+Z): {line}"
            );
        }
    }
}

#[test]
fn typing_guard_and_paste_preservation_invariants() {
    let src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    assert!(
        src.contains("IS_TYPING_IN_CELL"),
        "IS_TYPING_IN_CELL must guard cursor_position_notify while typing tags are queued"
    );
    assert!(
        src.contains("if char_len > 1"),
        "connect_insert_text must skip multi-char inserts so pasted rich-text tags are preserved"
    );
    assert!(
        src.contains("if !ctrl && !shift && tv_c.is_focus()"),
        "wire_cell_nav must not steal focus when editing a focused cell TextView"
    );
    assert!(
        src.contains("pub fn active_buffer_or("),
        "active_buffer_or must stay exposed for color controls"
    );
}

#[test]
fn schedule_fit_width_clamps_to_a4_and_wraps_only_on_overflow() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let fit_fn = table_src
        .split("fn fit_cell_width(")
        .nth(1)
        .and_then(|s| s.split("fn bind_auto_width(").next())
        .expect("table.rs must define schedule_fit_width");

    let none_pos = fit_fn
        .find("tv.set_wrap_mode(gtk4::WrapMode::None);")
        .expect("schedule_fit_width must reset WrapMode::None before measuring");
    let measure_pos = fit_fn
        .find("content_width(tv)")
        .expect("schedule_fit_width must measure content_width(tv)");
    assert!(
        none_pos < measure_pos,
        "WrapMode::None must be set before content_width(tv) so cells can grow horizontally"
    );

    assert!(
        fit_fn.contains("let page_budget = (b.width_request() - grid_overhead).max(96);")
            && fit_fn.contains("max_cell_w = (page_budget - other_cols).max(96);"),
        "schedule_fit_width must clamp cell width to the remaining A4 page budget"
    );

    assert!(
        fit_fn.contains("if desired > max_cell_w {")
            && fit_fn.contains("tv.set_wrap_mode(gtk4::WrapMode::WordChar);"),
        "schedule_fit_width must enable WrapMode::WordChar only when overflowing max_cell_w"
    );
}

#[test]
fn multiselect_formatting_ignores_empty_cells_and_preserves_selection() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_font.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_blocks.rs"),
    );

    // toggle_tag_on_targets must filter out empty cells before computing `any_missing`
    let toggle_fn = table_src
        .split("pub fn toggle_tag_on_targets(")
        .nth(1)
        .expect("table.rs must define toggle_tag_on_targets");
    assert!(
        toggle_fn.contains("b.char_count() > 0"),
        "toggle_tag_on_targets must ignore empty cells so formatting buttons don't lock active"
    );
    assert!(
        toggle_fn.contains("target_buffers_or(main)"),
        "toggle_tag_on_targets must route through target_buffers_or(main)"
    );

    // Toolbar formatting and alignment must keep multi-cell selection alive
    let guards = editor_src
        .matches("if !buffer_adapter::table::has_selected_cells()")
        .count();
    assert!(
        guards >= 2,
        "editor/mod.rs must guard grab_active_or_main_focus with has_selected_cells() (found {guards})"
    );
}

#[test]
fn color_controls_target_active_cell_buffer() {
    let color_src = include_str!("../../ui/editor/color.rs");
    let calls = color_src
        .matches("buffer_adapter::table::target_buffers_or(&buf)")
        .count();
    assert!(
        calls >= 2,
        "color.rs must route both apply and clear color actions through active_buffer_or (found {calls})"
    );
}

#[test]
fn delete_vs_backspace_and_cut_undo_invariants() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        include_str!("../../ui/editor/toolbar_font.rs"),
        include_str!("../../ui/editor/toolbar_blocks.rs"),
        "\n",
        include_str!("../../ui/editor/history.rs"),
        "\n",
        include_str!("../../ui/editor/clipboard_keys.rs")
    );
    let ba_src = include_str!("../links_dividers.rs");

    // buffer_adapter must distinguish tables from dividers
    assert!(
        ba_src.contains("pub fn is_table_line("),
        "buffer_adapter.rs must expose is_table_line"
    );

    let compact: String = table_src.split_whitespace().collect();

    // copy_selected_cells(true) must reuse delete_selected_cells()
    assert!(
        compact.contains("ifcut{delete_selected_cells();}"),
        "copy_selected_cells(true) must delegate structural deletion to delete_selected_cells()"
    );

    // delete_selected_cells must notify undo on both idle (full table) and sync paths
    assert!(
        compact.contains("delete_divider_line(&buf,line);notify_table_changed();"),
        "full-table idle deletion must call notify_table_changed() after delete_divider_line"
    );
    assert!(
        compact.contains("rebuild_grid(&live);}notify_table_changed();true"),
        "sync delete_selected_cells paths must call notify_table_changed() before returning"
    );

    // Context menu delete accelerator must show Delete (not BackSpace)
    assert!(
        table_src
            .contains(r#"del_item.set_attribute_value("accel", Some(&"Delete".to_variant()));"#),
        "table.delete menu item accelerator must be Delete"
    );

    // editor/mod.rs must intercept table Delete/BackSpace before is_focus() and avoid sync rec_clip on Ctrl+X / Delete
    let del_pos = editor_src
        .find("buffer_adapter::table::delete_selected_cells()")
        .expect("editor/mod.rs must call delete_selected_cells()");
    let focus_pos = editor_src
        .find("if !tv_clip.is_focus()")
        .expect("editor/mod.rs must check !tv_clip.is_focus()");
    assert!(
        del_pos < focus_pos,
        "Delete/BackSpace table interception must run before !tv_clip.is_focus()"
    );
    assert!(
        editor_src.contains("!buffer_adapter::is_table_line(&buf_clip, cur_line)"),
        "BackSpace on a table line must be guarded by !is_table_line"
    );
    assert!(
        editor_src.contains("!buffer_adapter::is_table_line(&buf_clip, cur_line - 1)"),
        "BackSpace after a table line must be guarded by !is_table_line"
    );
}

#[test]
fn cell_edits_schedule_undo_snapshot() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    assert!(
        table_src.contains("notify_changed();"),
        "bind_auto_width must schedule notify_table_changed on connect_changed"
    );
    assert!(
        table_src.contains("notify_tag_apply();"),
        "bind_auto_width must schedule notify_table_changed on connect_apply_tag"
    );
    assert!(
        table_src.contains("notify_tag_remove();"),
        "bind_auto_width must schedule notify_table_changed on connect_remove_tag"
    );
}

#[test]
fn unified_debounced_undo_invariants() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        include_str!("../../ui/editor/toolbar_font.rs"),
        include_str!("../../ui/editor/toolbar_blocks.rs"),
        "\n",
        include_str!("../../ui/editor/history.rs"),
        "\n",
        include_str!("../../ui/editor/clipboard_keys.rs")
    );

    // Both make_cell_view and rebuild_grid must disable GTK's native per-cell undo
    let disabled_undo = table_src
        .matches("tv.buffer().set_enable_undo(false);")
        .count();
    assert!(
        disabled_undo >= 2,
        "both make_cell_view and rebuild_grid must call set_enable_undo(false) (found {disabled_undo})"
    );

    // Table edits must flow through the debounced schedule_snapshot, not raw record_snapshot
    assert!(
        editor_src.contains(
            "buffer_adapter::table::set_on_change(Rc::clone(&history.schedule_snapshot));"
        ),
        "editor/mod.rs must wire table::set_on_change to schedule_snapshot"
    );
    assert!(
        editor_src.contains("is_alphanumeric()"),
        "schedule_snapshot must guard against splitting words mid-word"
    );
}

#[test]
fn editor_viewport_disables_scroll_to_focus() {
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_font.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_blocks.rs"),
    );
    assert!(
        editor_src.contains("vp.set_scroll_to_focus(false);"),
        "editor ScrolledWindow Viewport must disable scroll_to_focus to prevent jumping to top on focus"
    );
}

#[test]
fn backspace_clears_text_selection_and_selected_table_lines() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        include_str!("../../ui/editor/toolbar_font.rs"),
        include_str!("../../ui/editor/toolbar_blocks.rs"),
        "\n",
        include_str!("../../ui/editor/history.rs"),
        "\n",
        include_str!("../../ui/editor/clipboard_keys.rs")
    );

    // clear_selected_cells must check active cell text selection before clearing whole cells
    let clear_fn = table_src
        .split("pub fn clear_selected_cells()")
        .nth(1)
        .expect("table.rs must define clear_selected_cells");
    let active_pos = clear_fn
        .find("ACTIVE_CELL_BUFFER")
        .expect("clear_selected_cells must inspect ACTIVE_CELL_BUFFER");
    let sel_pos = clear_fn
        .find("live.selected_cells")
        .expect("clear_selected_cells must fall back to live.selected_cells");
    assert!(
        active_pos < sel_pos,
        "clear_selected_cells must prioritize active cell text selection over whole-cell selection"
    );

    // clear_tables_in_selection must exist and be wired to BackSpace in editor/mod.rs
    assert!(
        table_src.contains("pub fn clear_tables_in_selection("),
        "table.rs must expose clear_tables_in_selection"
    );
    assert!(
        editor_src.contains("buffer_adapter::table::clear_tables_in_selection(&buf_clip)"),
        "editor/mod.rs must call clear_tables_in_selection on BackSpace"
    );
}

#[test]
fn table_alignment_menu_and_layout_invariants() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let editor_src = concat!(
        include_str!("../../ui/editor/mod.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_font.rs"),
        "\n",
        include_str!("../../ui/editor/toolbar_blocks.rs"),
    );

    // Submenu must use i18n locale keys (no hardcoded labels)
    for key in [
        r#"tr("toolbar.align")"#,
        r#"tr("toolbar.align_left")"#,
        r#"tr("toolbar.align_center")"#,
        r#"tr("toolbar.align_right")"#,
        r#"tr("toolbar.align_justify")"#,
    ] {
        assert!(
            table_src.contains(key),
            "table.rs alignment submenu must use locale key {key}"
        );
    }

    // Actions must be registered and wired
    for act in [
        "tbl.align_left",
        "tbl.align_center",
        "tbl.align_right",
        "tbl.align_justify",
    ] {
        assert!(
            table_src.contains(act),
            "table.rs menu model must reference action {act}"
        );
    }

    // Layout invariant: outer stays full-width while inner wraps grid + menu_btn
    assert!(
        table_src.contains("inner.append(&grid);")
            && table_src.contains("overlay.add_overlay(&menu_btn);")
            && table_src.contains("g.compute_bounds(&ov)")
            && table_src.contains("outer.append(&inner);"),
        "table.rs must wrap grid and menu_btn inside `inner` so the 3-dot button follows table alignment"
    );
    assert!(
        table_src.contains("wrapper.set_width_request(width);")
            && table_src.contains("let inner = wrapper.first_child();"),
        "apply_table_alignment must keep wrapper full-width and align `inner`"
    );

    // Toolbar alignment only aligns text; table alignment stays in the 3-dot menu
    assert!(
        !editor_src.contains(
            "buffer_adapter::table::apply_alignment_to_tables_in_selection(&buf, align);"
        ),
        "toolbar alignment in editor/mod.rs must align text only, leaving table alignment to the 3-dot menu"
    );
    assert!(
        editor_src.contains("buffer_adapter::table::active_buffer_or(&buf_al)"),
        "editor/mod.rs sync_align_ui_slot must inspect active_buffer_or"
    );
}

#[test]
fn caret_relayout_frames_and_guard_invariants() {
    let table_src = concat!(
        include_str!("mod.rs"),
        "\n",
        include_str!("css.rs"),
        "\n",
        include_str!("layout.rs"),
        "\n",
        include_str!("ops.rs"),
        "\n",
        include_str!("cell.rs"),
        "\n",
        include_str!("widget.rs")
    );
    let caret_src = include_str!("../../ui/editor/caret.rs");

    // RELAYOUT_PENDING / is_relayouting guard
    assert!(
        table_src.contains("pub fn is_relayouting() -> bool")
            && table_src.contains("RELAYOUT_PENDING.with(|c| c.set(c.get() + 1));")
            && table_src.contains("RELAYOUT_PENDING.with(|c| c.set(c.get().saturating_sub(1)));"),
        "table.rs must expose is_relayouting() and balance RELAYOUT_PENDING"
    );

    // fit_cell_width must happen in frame 2, and pixels_below_lines invalidation in frame 3
    let sched_fn = table_src
        .split("fn schedule_table_fit_and_reveal(")
        .nth(1)
        .and_then(|s| s.split("fn bind_auto_width(").next())
        .expect("table.rs must define schedule_table_fit_and_reveal");
    let fit_pos = sched_fn.find("fit_cell_width(&cell_tv);").unwrap();
    let f3_pos = sched_fn.find("if f == 3 {").unwrap();
    let pbl_pos = sched_fn
        .find("tv_relayout.set_pixels_below_lines(p + 1);")
        .unwrap();
    assert!(
        fit_pos < f3_pos && f3_pos < pbl_pos,
        "pixels_below_lines invalidation must run in frame 3, after fit_cell_width in frame 2"
    );

    let compact: String = table_src.split_whitespace().collect();
    // Immediate invalidation right after add_child_at_anchor
    assert!(
        compact.contains(
            "text_view.add_child_at_anchor(&outer,&anchor);letp=text_view.pixels_below_lines();"
        ),
        "sync_table_widgets must invalidate line heights immediately after add_child_at_anchor"
    );

    // Custom caret must skip drawing while a table is relayouting
    assert!(
        caret_src.contains("buffer_adapter::table::is_relayouting()"),
        "caret.rs must suppress drawing while table::is_relayouting() is true"
    );
}
