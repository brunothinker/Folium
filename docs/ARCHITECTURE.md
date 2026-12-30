# Folium Architecture

Local note-taking app for Linux (GTK4/Libadwaita), written in Rust. Click a file arrow to expand details.

## Overview

| Crate | Role | Depends on GTK? |
| --- | --- | --- |
| `folium-core` | Models, configuration, and disk persistence | No |
| `folium-ui` | Window, editor, sidebar, trash, and settings (binary `folium`) | Yes |

The dependency is strictly one-way: `folium-ui` uses `folium-core`.

## Repository Layout

```text
.
├── Cargo.toml
├── docs/
│   └── ARCHITECTURE.md
├── resources/
│   └── icons/folium_icon.png
└── crates/
    ├── folium-core/
    │   ├── src/
    │   │   ├── lib.rs
    │   │   ├── error.rs
    │   │   ├── config.rs
    │   │   ├── models/ (mod.rs, note.rs, folder.rs, block.rs)
    │   │   └── storage/ (mod.rs, vault.rs)
    │   └── tests/ (config.rs, vault_edges.rs, vault_flow.rs)
    └── folium-ui/
        ├── locales/ (en.json, pt-BR.json)
        └── src/
            ├── main.rs
            ├── window.rs
            ├── state.rs
            ├── buffer_adapter.rs
            ├── buffer_adapter/ (table.rs, tests.rs)
            ├── shortcuts.rs
            ├── shortcuts/tests.rs
            ├── i18n.rs
            └── ui/
                ├── mod.rs
                ├── sidebar.rs
                ├── sidebar/tests.rs
                ├── trash.rs
                ├── settings.rs
                ├── settings_shortcuts.rs
                └── editor/ (mod.rs, caret.rs, color.rs, css.rs, find.rs, zoom.rs)
```

## On-Disk Layout

```text
<Documents>/Folium/           vault (on Portuguese Linux, typically ~/Documentos)
├── notes/<uuid>.json         one note per file
├── folders.json              virtual folders linked by parent_id
└── .trash/
    ├── <uuid>.json           trashed notes
    └── folders.json          trashed folders

~/.config/folium/config.json  preferences
```

Moving a note only updates its `folder_id`. The file stays under `notes/`.

## Save Flow

```mermaid
flowchart LR
    A[Typing] -->|after autosave delay| C[save_active in window.rs]
    B[Leaving note: flush_active_note] --> C
    C --> D[save_buffer_to_blocks]
    D --> E[Vault::update_note_content]
    E -->|only if changed| F[notes/uuid.json]
```

Rules that must keep holding:

1. Call `flush_active_note` **before** switching or removing the active note.
2. Never call `flush_active_note` while `AppState` is borrowed (`borrow`), or the app will panic.
3. Saving starts from the on-disk copy so folder moves are not reverted.
4. A trashed note is never rewritten back into `notes/`.

## folium-core

<details>
<summary><code>src/lib.rs</code>: crate entry point</summary>

- Declares modules and re-exports core types (`AppConfig`, `ShortcutsConfig`, `SidebarSize`, `SortOrder`, `ThemeMode`, `FoliumError`, `Block`, `Folder`, `Note`, `Span`, `TableCell`, `TextAlign`, `Vault`).

</details>

<details>
<summary><code>src/error.rs</code>: core errors</summary>

- `FoliumError`: `Io` (with path), `Json`, `NoteNotFound`, and `FolderNotFound`.

</details>

<details>
<summary><code>src/config.rs</code>: user preferences</summary>

- `AppConfig`, `ShortcutsConfig`, `ThemeMode`, `SidebarSize`, `SortOrder`.
- `ShortcutsConfig` includes `editor_delete` (defaults to `Backspace`), scoped to the editor so it can coexist with the vault's `delete` shortcut (`Delete`).
- Missing fields fall back to defaults so older configs keep opening.
- Bounds: autosave 200 to 30000 ms; sidebar width 300 to 480.

</details>

<details>
<summary><code>src/models/mod.rs</code>: model index</summary>

- Re-exports `Note`, `Folder`, `Block`, `Span`, `TableCell`, and `TextAlign`.

</details>

<details>
<summary><code>src/models/note.rs</code>: note document</summary>

- `Note`: id, title, folder, timestamps, tags, and `blocks`.

</details>

<details>
<summary><code>src/models/folder.rs</code>: virtual folder</summary>

- `Folder`: id, name, `parent_id`, color, order, and creation timestamp.

</details>

<details>
<summary><code>src/models/block.rs</code>: rich-text content</summary>

- `Block`: paragraph, lists, quote, code, divider, table (`Table` with `TableCell`), heading, and image.
- `Span`: text run sharing a single style.
- `Heading` exists only for legacy notes. The editor converts it into bold text.
- `Image` is reserved: the editor does not display or preserve it yet.

</details>

<details>
<summary><code>src/storage/mod.rs</code>: JSON read/write</summary>

- `write_json_atomic`: writes to `.tmp`, calls `fsync`, and renames.
- `read_json`: reads and deserializes.

</details>

<details>
<summary><code>src/storage/vault.rs</code>: vault operations</summary>

- `Vault`: save, load, list, and move notes.
- Create, rename, trash, and restore folders along with their contents.
- Trash: soft-delete, restore, and permanently delete (`delete_folder` propagates `list_trashed_folders` errors instead of overwriting a corrupt `.trash/folders.json`).
- `update_note_content`: used by the editor save path.

</details>

## folium-ui

<details>
<summary><code>src/main.rs</code>: application entry point</summary>

- Creates `adw::Application` and calls `window::build_ui`.
- Defaults to the `cairo` renderer if `GSK_RENDERER` is unset.

</details>

<details>
<summary><code>src/window.rs</code>: window assembly and wiring</summary>

- Builds views, open-note tabs (falling back to `welcome` when closing or deleting the last tab), search, and sorting.
- Defines `save_active` (skips while `is_loading_buffer()` is true and aborts via `try_save_buffer_to_blocks` if a `block:table` anchor cannot be resolved), connects `window.connect_close_request` to call `flush_active_note` before closing, and wires note/folder creation and global shortcuts.
- Wires `Alt+Enter` to open the Properties dialog for the hovered/selected folder (`show_folder_info_dialog`) or note (`show_note_info_dialog`).
- Wires `editor.title_entry` for inline rename parity (`Enter` commits, updates `open_notes`, calls `tabs_cb`, and returns focus to the editor `TextView`; `Esc` and focus-leave revert).
- Defers `F2` inline rename via `idle_add_local_once` (matching context-menu rename timing) and ignores duplicate `F2` presses while `.folium-inline-rename` is focused.
- Gates sidebar `Ctrl+X`/`Ctrl+C`/`Ctrl+V`/`Ctrl+D` on `(!in_text_input || pointer_in_sidebar)` and walks widget parents to detect `.folium-inline-rename` (so GTK4's inner `Text` keeps text copy/paste working during rename); resolves `hovered_item` or existing selection as target for cut/copy/duplicate and paste, moving items when `clipboard_is_cut` is set.
- Installs `install_empty_area_context_menu` on `sidebar_scroll` so right-clicking empty sidebar space opens New Note, New Folder, and Paste.
- Syncs `table::set_language` and `table::set_editor_delete` on startup and on language change.
- Always opens the default vault; `vault_path` in config is currently unused.
- The welcome screen exists, though its buttons are not wired yet.

</details>

<details>
<summary><code>src/state.rs</code>: shared UI state</summary>

- `AppState`: config, vault, active note, tabs, selection, and clipboard (`clipboard_items`, `clipboard_is_cut`).
- `SidebarAction`: sidebar undo/redo history (including batch deletion via `TrashBatch`).
- `flush_active_note` and `now_unix`.

</details>

<details>
<summary><code>src/buffer_adapter.rs</code>: bridge between editor and blocks</summary>

- `load_blocks_into_buffer`, `try_save_buffer_to_blocks` (returns `Err(line)` on unresolved `block:table` anchors), and `save_buffer_to_blocks`.
- Styles are `TextTag`s with names such as `bold`, `size:18`, `fg:#rrggbb`, and `link:url`.
- Lists are text prefixes (`• `, `1. `, `☐ `). Numbers only form a list when sequential from 1.
- Indented list blocks use `list-tab:N` (`left_margin = page_left_margin + level * step`, hanging `indent = -marker_offset`) and `list-tab:hidden` to hide leading `\t` characters while preserving them on save/copy (`save_buffer_to_blocks`, `extract_selection_blocks`).
- Exposes `indent_list_block`, `sync_list_tab_indent_on_line`, `scale_list_tags`, and `build_list_tab_array` so wrapped list lines and plain-text tab stops share the exact same scaled pixel step (`18.0 * render_scale`).
- Alignment, autolinks, divider, table (`block:table`), and rich copy/paste.
- Maintains `SHARED_RICH_CLIPBOARD` for copying/pasting rich blocks (including tables) between cells and the main editor.
- Exposes `is_table_line` to distinguish table anchors from dividers.
- `load_blocks_into_buffer` inserts `Block::Table` anchors without a trailing `\n` to prevent cumulative blank lines across undo/redo roundtrips.
- `patch_buffer_blocks` diffs `current` vs `target` by common prefix/suffix, patching changed table cells in place (`table::patch_table_cells_in_place`) when dimensions match, replacing only changed text lines when no tables are touched (preserving existing `TextChildAnchor`s), and falling back to `load_blocks_into_buffer` for structural changes.

</details>

<details>
<summary><code>src/buffer_adapter/table.rs</code>: interactive tables</summary>

- GTK4 `Grid` (with `Overflow::Hidden`) embedded in a `TextChildAnchor` tagged `block:table`.
- `LIVE_TABLES` holds live cell state keyed by anchor — **never remove** individual entries on anchor `cut`/`delete`, or `Ctrl+Z` restores an empty table.
- Multi-cell selection (250ms single-click delay, `Ctrl`+click, `Shift`+click/arrows), keyboard navigation, and per-cell auto width.
- **Width clamping & wrapping**: `fit_cell_width` measures unwrapped width first (`WrapMode::None`), clamps it to the remaining A4 page budget (`inner_width` minus 3-dot menu and grid overhead), and enables `WrapMode::WordChar` only on overflow.
- **3-dot menu**: stacked `PopoverMenu` with `.folium-menu` (add/remove row/column, alignment via `toolbar.align*` locale keys and `tbl.align_*` actions, copy, cut, and delete table). Stays transparent (`opacity(0.0)`) on the initial map frame via `add_tick_callback` so Wayland finishes anchoring it before showing (preventing a `(0, 0)` flash).
- `set_language` syncs menu translations and `set_editor_delete` syncs the editor delete accelerator with `window.rs`.
- **Format sync & multi-cell targets**: `notify_cell_format_changed` updates `ACTIVE_CELL_FORMAT` and notifies the toolbar via `TABLE_ON_FORMAT_CHANGE`. `target_buffers_or` resolves active targets (multi-selected cells, whole tables in the main buffer selection, or active cell/main buffer), `has_selected_cells` keeps multi-cell selection alive across toolbar actions, and `toggle_tag_on_targets` ignores empty cells when computing `any_missing` so blank cells do not lock formatting buttons on.
- **Typing & paste guards**: `IS_TYPING_IN_CELL` suppresses `cursor_position_notify` during the `idle_add_local_once` in `connect_insert_text` (preventing style loss after the first typed char), and multi-char inserts (`char_len > 1`) are skipped to preserve pasted rich-text tags.
- **Focus & mouse selection**: when a cell `TextView` already has focus (`tv_c.is_focus()`), single clicks and drags behave purely as text selection — never stealing focus to the `Grid` or firing the cell-selection timer.
- **Unified Undo/Redo**: `make_cell_view` and `rebuild_grid` disable GTK's native per-cell undo (`tv.buffer().set_enable_undo(false)`) so `Ctrl+Z`/`Ctrl+Y` inside cells share the editor's global stack.
- **BackSpace vs Delete**: `BackSpace` only clears text — `clear_selected_cells` prioritizes active cell text selection (`ACTIVE_CELL_BUFFER`) before clearing cells in `selected_cells`, and `clear_tables_in_selection` clears tables selected in the main buffer while preserving structure. `Delete` performs structural removal (rows, columns, or whole table). `copy_selected_cells(true)` delegates structural deletion to `delete_selected_cells()`.
- **Scroll**: focus transitions (`focus_cell_at`, `wire_cell_nav`) use `preserve_scroll_value` / `restore_scroll_value` alongside `vp.set_scroll_to_focus(false)` on the editor's `Viewport` to prevent jumping to the top.
- **Table alignment & menu positioning**: `outer` stays full-width (`width_request(width)`, `hexpand(true)`) because GTK `TextChildAnchor` ignores child `halign`; an `inner` `GtkBox` wraps `[grid, menu_btn]` and receives `halign`/`hexpand` so the 3-dot button follows the table across Left/Center/Right/Justify. Table alignment is controlled exclusively by the 3-dot menu (decoupled from the toolbar alignment button). `bind_auto_width` and `make_cell_view` keep cell `TextView` justification synced with `align:*` tags.
- **Active buffer**: `active_buffer_or` exposes the active cell `TextBuffer` for external controls.
- **Frame-synced fit & reveal**: cells are pre-fit before `add_child_at_anchor` (with an immediate `pixels_below_lines` invalidation right after), then `schedule_table_fit_and_reveal` tracks active relayouts via `RELAYOUT_PENDING` / `is_relayouting()`, keeps `outer` at `opacity(0.0)`, fits cell widths on frame 2, invalidates line heights (`pixels_below_lines` toggle + `queue_resize()`) on frame 3, and decrements `RELAYOUT_PENDING`, resets cursor blink, redraws, and reveals `opacity(1.0)` on frame 4.

</details>

<details>
<summary><code>src/shortcuts.rs</code>: keyboard shortcuts</summary>

- Capture, comparison, normalization, and conflict detection.
- `ShortcutScope` (`Vault`, `Editor`) and `find_shortcut_conflict_in_scope` allow reusing the same key across different scopes (e.g., `Delete` in vault vs editor) while catching intra-scope conflicts.

</details>

<details>
<summary><code>src/i18n.rs</code>: translations</summary>

- `I18n::load` and `t(key)`. Falls back to the key name if missing.

</details>

<details>
<summary><code>locales/en.json and locales/pt-BR.json</code>: UI strings</summary>

- Embedded at compile time. Both files must share the exact same keys (enforced by a test).
- Includes table menu strings, `ctx.cut` / `ctx.select_all`, `settings.shortcut_editor_delete`, and renamed `ctx.info` / `info.title` (`Properties` / `Propriedades`).

</details>

<details>
<summary><code>src/ui/mod.rs</code>: view module index</summary>

- Declares `editor`, `settings`, `settings_shortcuts`, `sidebar`, and `trash`.

</details>

<details>
<summary><code>src/ui/sidebar.rs</code>: folder and note tree</summary>

- `populate_tree_level`: renders the tree, context menus (without red destructive styling on reversible trash actions), and drag-and-drop.
- Cut (`cut_selected_items` / `move_items_into`), copy, paste, duplicate, undo, redo, and context-menu creation (`create_note_from_ctx` / `create_folder_from_ctx`) on folders, notes, and empty sidebar space (`install_empty_area_context_menu`).
- Inline rename (via `gtk4::Stack` inside `prefix_box`, keeping tree guides, icon, and timestamp fixed; re-checks `has_focus()` on idle before cancelling on focus-leave and syncs `open_notes` + `tabs_cb` on commit).
- `show_note_info_dialog` and `show_folder_info_dialog` (Properties dialogs, also reachable via `Alt+Enter` and folder/note context menus) count words/chars (including `Block::Table` cells; folders aggregate recursively via `compute_folder_stats` across subfolders, notes, disk bytes, words, and chars), close on `Escape` (capture-phase key controller), tag their list `.folium-info-list`, and focus the Close button on open.

</details>

<details>
<summary><code>src/ui/trash.rs</code>: trash view</summary>

- List, search, sorting, and read-only preview.
- Restore or permanently delete one item or all items, with confirmation dialogs for permanent deletion.

</details>

<details>
<summary><code>src/ui/settings.rs</code>: settings view</summary>

- General, Appearance, and Shortcuts tabs.
- Language, autosave, theme, sidebar size/width, and app info.

</details>

<details>
<summary><code>src/ui/settings_shortcuts.rs</code>: shortcuts tab</summary>

- Captures a new shortcut, checks conflicts per `ShortcutScope`, warns on conflicts, and restores defaults (including `editor_delete`).
- **General rule**: every shortcut shown in tooltips, menus, or handled by the app must come from `ShortcutsConfig` (`config.json`), never hardcoded in source or translations.

</details>

<details>
<summary><code>src/ui/editor/mod.rs</code>: text editor</summary>

- `build_editor_view`: formatting bar (including the Insert Table popover), text area, tabs, and bottom bar.
- Custom context menu for the main `TextView` so displayed shortcuts always reflect `config.shortcuts` (including `editor_delete`, `undo`, and `redo`) instead of GTK's hardcoded labels.
- Snapshot-based undo and redo (up to 100 entries).
- Debounced autosave and unconditional save on window close.
- Routes `Tab` / `Shift+Tab` inside contiguous list blocks to `buffer_adapter::indent_list_block`.
- Wires `table::set_on_change` to `schedule_snapshot` (500ms debounce with `is_alphanumeric()` word-boundary guard) and `table::set_on_format_change` to the toolbar, clearing `format_override` when the cursor moves inside a cell.
- Formatting buttons route through `table::toggle_tag_on_targets` and guard `grab_active_or_main_focus` with `!table::has_selected_cells()` to preserve multi-cell selection.
- Toolbar alignment aligns text only (leaving table alignment to the table's 3-dot menu) and syncs UI state from `table::active_buffer_or`.
- Disables `vp.set_scroll_to_focus(false)` on the editor `ScrolledWindow`'s `Viewport` to prevent automatic scroll jumps when focusing tables or the editor, and queues a resize via `editor_scroll.connect_map` (`idle_add_local_once`) so the initial `vadjustment` upper bound reflects the full note height.
- Routes `BackSpace` on table lines selected in the main buffer to `table::clear_tables_in_selection` and intercepts table `Delete`/`BackSpace` before `!tv_clip.is_focus()`.
- Uses `offset_with_anchors` in undo/redo to compensate for `TextChildAnchor` slots (omitted by `buffer.text(..., false)`) so the caret lands on the exact changed character instead of shifting left when tables precede it.

</details>

<details>
<summary><code>src/ui/editor/caret.rs</code>: custom-drawn caret</summary>

- Tracks font size and zoom, blinks, and keeps the active line visible.
- Draws and handles navigation only when `tv.is_focus()` is true and skips drawing while `buffer_adapter::table::is_relayouting()` is true (preventing caret flashes during table relayout frames); moves left/right via `backward_char()` / `forward_char()`.
- Fixed white color.

</details>

<details>
<summary><code>src/ui/editor/color.rs</code>: text and highlight colors</summary>

- Palette, recent colors, and custom picker.
- Routes both apply and clear actions through `buffer_adapter::table::target_buffers_or(&buf)` so colors work on the main editor, active cell, multi-selected cells, or whole selected tables.

</details>

<details>
<summary><code>src/ui/editor/css.rs</code>: visual styles</summary>

- `install_editor_css`: page, sidebar (three densities), tabs, standardized menus (`.folium-menu` and `.folium-page-view popover.menu`, min-width `210px`, no arrow), and `.folium-info-list label` (`caret-color: transparent;` so selectable Properties text remains copyable without a blinking caret).

</details>

<details>
<summary><code>src/ui/editor/find.rs</code>: in-note search</summary>

- Highlights matches and navigates between them.

</details>

<details>
<summary><code>src/ui/editor/zoom.rs</code>: page zoom</summary>

- 50% to 250%, via buttons, slider, or Ctrl+scroll.
- Syncs list indentation (`buffer_adapter::scale_list_tags`) and `TextView` tab stops (`tv.set_tabs(&buffer_adapter::build_list_tab_array(render_scale))`) on zoom changes.

</details>

## Shortcut and Menu Rules

- **Single source of truth**: every shortcut (including `Undo`, `Redo`, and `editor_delete`) is defined in `ShortcutsConfig` (`config.json`), validated per `ShortcutScope`, and synced to tooltips/labels via `sync_shortcut_tooltips` (in `editor/mod.rs`).
- **Native menus**: context popovers share the global `.folium-menu` class (GNOME/Nautilus style: stacked submenus, min-width `210px`, `12px` radius, no red danger styling on reversible actions like *Move to trash*).

## Tests

<details>
<summary><code>folium-core/tests/vault_flow.rs</code>: full vault flows</summary>

- Note and folder lifecycle, plus config persistence.

</details>

<details>
<summary><code>folium-core/tests/vault_edges.rs</code>: vault edge cases</summary>

- Trash, folders, saving, and corrupt files.

</details>

<details>
<summary><code>folium-core/tests/config.rs</code>: configuration</summary>

- Defaults, legacy/invalid files (including legacy configs without `editor_delete`), no duplicate defaults per scope, bounds, and atomic writes.

</details>

<details>
<summary><code>folium-ui/src/buffer_adapter/tests.rs</code>: editor and blocks</summary>

- Style and block roundtrips (including table roundtrips without extra newlines), incremental `patch_buffer_blocks` anchor preservation and structural fallback, `is_table_line` vs divider distinction, list block indent/outdent and hidden tabs (`list-tab:N`, `list-tab:hidden`), `scale_list_tags` + save tab preservation, lists, links, and copy/paste.

</details>

<details>
<summary><code>folium-ui/src/buffer_adapter/table.rs (tests module)</code>: interactive table invariants</summary>

- `LIVE_TABLES` retention, typing/paste guards, `fit_cell_width` A4 clamping & overflow wrapping, multi-cell formatting ignoring empty cells and preserving selection, color routing via `target_buffers_or`, `Delete` vs `BackSpace` and cut undo, cell edit snapshots, unified debounced undo, viewport `scroll_to_focus`, `BackSpace` text/table-line clearing, caret relayout frame/guard invariants, and table alignment menu/layout invariants.

</details>

<details>
<summary><code>folium-ui/src/shortcuts/tests.rs</code>: shortcuts</summary>

- Capture, comparison, and scoped conflict detection (`scoped_conflict_allows_same_key_across_scopes`).

</details>

<details>
<summary><code>folium-ui/src/ui/sidebar/tests.rs</code>: sidebar</summary>

- Move, cut/move with undo/redo, paste, duplicate (with undo/redo), `TrashBatch` undo/redo, inline rename focus/tabs sync invariants, sidebar `Ctrl+X`/`C`/`V`/`D` hover and inline-rename invariants, empty-area/context-menu invariants, Properties dialog `Escape`/caret invariants, recursive folder stats (`folder_stats_count_recursively`), and helpers.

</details>

<details>
<summary><code>folium-ui/src/i18n.rs (tests module)</code>: translations</summary>

- Matching keys across both locales and missing-key fallback.

</details>

## Running

```bash
cargo run
cargo test                 # some tests use GTK and require a display session
cargo test -- --ignored    # known bugs; expected to fail until fixed
cargo clippy --all-targets -- -D warnings
```

Headless (CI): `xvfb-run -a cargo test`.

## Not Automatically Tested Yet

Window, trash, settings, menus, and click interactions.

## Keeping This File Up to Date

- Added, renamed, or removed a file: update its `<details>` entry.
- Fixed a bug: remove `#[ignore]` from the test and remove it from the list above.
- Changed how data is persisted: review "On-Disk Layout" and "Save Flow".