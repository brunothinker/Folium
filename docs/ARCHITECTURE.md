# Folium Architecture

Local note-taking app for Linux (GTK4 / Libadwaita), written in Rust.

## Overview

| Crate | Role | Depends on GTK? |
| --- | --- | --- |
| `folium-core` | Domain models, configuration, and atomic disk persistence | No |
| `folium-ui` | GTK4/Libadwaita window, editor, sidebar, trash, and settings (binary `folium`) | Yes |

The dependency is strictly one-way: `folium-ui` depends on `folium-core`, never the reverse.

```mermaid
flowchart TB
    subgraph UI["folium-ui (GTK4 / Libadwaita)"]
        W[window/*<br/>Assembly, tabs, global shortcuts]
        S[state.rs<br/>AppState & sidebar history]
        V[ui/*<br/>editor, sidebar, search, trash, settings]
        BA[buffer_adapter/*<br/>TextBuffer ↔ Block bridge + tables]
        W --> S
        W --> V
        V --> BA
        W --> BA
    end

    subgraph CORE["folium-core (pure Rust)"]
        M[models/*<br/>Note, Folder, Block, Span]
        C[config.rs<br/>AppConfig & ShortcutsConfig]
        ST[storage/vault.rs<br/>Vault & atomic JSON I/O]
    end

    BA --> M
    S --> C
    S --> ST
    ST --> M
```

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
    │   │   ├── search.rs
    │   │   ├── models/ (mod.rs, note.rs, folder.rs, block.rs)
    │   │   └── storage/ (mod.rs, vault.rs)
    │   └── tests/ (config.rs, vault_edges.rs, vault_flow.rs)
    └── folium-ui/
        ├── locales/ (en.json, pt-BR.json)
        └── src/
            ├── main.rs
            ├── state.rs
            ├── i18n.rs
            ├── shortcuts.rs
            ├── shortcuts/tests.rs
            ├── window/
            │   └── (mod.rs, sidebar_shell.rs, tabs.rs, shortcuts.rs, refresh.rs, create.rs, onboarding.rs)
            ├── buffer_adapter/
            │   ├── (mod.rs, serialize.rs, format.rs, lists.rs, links_dividers.rs, clipboard.rs, tests.rs)
            │   └── table/ (mod.rs, widget.rs, cell.rs, ops.rs, layout.rs, css.rs, tests.rs)
            └── ui/
                ├── mod.rs
                ├── search/ (mod.rs)
                ├── settings.rs
                ├── settings_shortcuts/ (mod.rs, modal.rs)
                ├── trash/ (mod.rs, list.rs)
                ├── sidebar/
                │   ├── (mod.rs, ops.rs, pin.rs, rail.rs, rename.rs, info.rs, context_menu.rs, tests.rs)
                │   └── tree/ (mod.rs, folder_row.rs, note_row.rs, interaction.rs)
                └── editor/
                    └── (mod.rs, cards.rs, layout.rs, history.rs, clipboard_keys.rs, toolbar_font.rs,
                         toolbar_blocks.rs, caret.rs, color.rs, css.rs, find.rs, zoom.rs)
```

## On-Disk Layout

```text
<Documents>/Folium/           Vault root (e.g., ~/Documentos/Folium on pt-BR Linux)
├── notes/<uuid>.json         One note per file
├── folders.json              Virtual folder tree linked by parent_id
└── .trash/
    ├── <uuid>.json           Trashed notes
    └── folders.json          Trashed folders

~/.config/folium/config.json  User preferences and keybindings
```

- **Atomic writes:** all JSON writes go through `write_json_atomic` (write `.tmp` → `fsync` → rename).
- **Virtual folders:** moving a note only updates its `folder_id`; the file stays in `notes/`.

## Core Flows

### Save Flow

```mermaid
flowchart LR
    A[User edits] -->|autosave debounce| C[save_active in window/tabs.rs]
    B[Switch / close note<br/>flush_active_note] --> C
    C --> D[try_save_buffer_to_blocks]
    D -->|Ok| E[Vault::update_note_content]
    D -->|Err: unresolved table anchor| X[Abort save]
    E -->|only if changed| F[notes/uuid.json]
```

### Editor & Table Bridge

- The rich-text editor uses a GTK `TextBuffer` with named `TextTag`s (`bold`, `size:18`, `fg:#rrggbb`, `link:url`, `list-tab:N`).
- Interactive tables are GTK4 `Grid` widgets embedded via `TextChildAnchor`s tagged `block:table` and tracked in `LIVE_TABLES`.
- Undo/redo is **snapshot-based** in `ui/editor/history.rs` (up to 100 entries). Restoring a snapshot uses `patch_buffer_blocks` (`buffer_adapter/serialize.rs`) to diff and patch changed text lines or table cells in place, falling back to a full reload only on structural changes.

## Load-Bearing Invariants

Breaking any of these rules causes panics, data loss, or subtle regressions:

1. **Flush before switching:** always call `flush_active_note` before switching, closing, or deleting the active note.
2. **Never flush while `AppState` is borrowed:** calling `flush_active_note` while holding an `AppState` borrow will panic (`RefCell` re-entrancy).
3. **Never overwrite concurrent metadata:** saving reloads from disk via `Vault::update_note_content` so folder moves are not reverted, and trashed notes are never written back to `notes/`.
4. **Guard saves during load:** `save_active` skips while `is_loading_buffer()` is true and aborts if `try_save_buffer_to_blocks` encounters an unresolved `block:table` anchor.
5. **Retain `LIVE_TABLES` entries:** never remove entries from `LIVE_TABLES` on anchor cut/delete; otherwise `Ctrl+Z` restores an empty table.
6. **Unified undo stack:** table cell `TextBuffer`s must keep GTK's native undo disabled (`set_enable_undo(false)`) and structural table mutations must call `notify_table_changed()` so `Ctrl+Z` / `Ctrl+Y` share the editor's snapshot stack.
7. **Shortcuts single source of truth:** every shortcut shown in tooltips, menus, or handled by the app must come from `ShortcutsConfig` (`config.json`), validated per `ShortcutScope` (`Vault` vs `Editor`), never hardcoded in source or locale files.
8. **Locale parity:** `en.json` and `pt-BR.json` must contain the exact same keys (enforced by tests).

## Module Map

### `folium-core`

<details>
<summary><code>src/lib.rs</code> & <code>src/error.rs</code>: public API and error types</summary>

- Re-exports core types (`AppConfig`, `ShortcutsConfig`, `SidebarSize`, `SortOrder`, `TabsMode`, `ThemeMode`, `Note`, `Folder`, `Block`, `Span`, `TableCell`, `TextAlign`, `Vault`, `FoliumError`).
- `FoliumError` covers `Io` (with path), `Json`, `NoteNotFound`, and `FolderNotFound`.

</details>

<details>
<summary><code>src/config.rs</code>: user preferences and keybindings</summary>

- Defines `AppConfig`, `ShortcutsConfig`, `ThemeMode`, `TabsMode` (`Classic` | `Cards`), `SidebarSize`, and `SortOrder`.
- Includes `set_tabs_mode` and scoped shortcuts such as `pin` (`Alt+P`), `toggle_sidebar` (`Alt+B`), and `editor_delete` (default `Backspace`, allowing coexistence with vault `delete` (`Delete`)).
- Missing fields fall back to defaults for backward compatibility; enforces bounds (autosave `200..=30000` ms, sidebar width `300..=480` px).

</details>

<details>
<summary><code>src/search.rs</code>: case-insensitive vault search</summary>

- Defines `SearchSnippet` and `SearchResult`.
- `extract_note_text`: flattens textual content across paragraphs, headings, lists, quotes, code blocks, tables, and image alt text.
- `search_notes`: performs case-insensitive matching across titles and body text, returning match counts and contextual snippets.

</details>

<details>
<summary><code>src/models/</code>: domain models</summary>

- `note.rs`: `Note` (id, title, `folder_id`, `pinned`, timestamps, tags, `blocks`).
- `folder.rs`: `Folder` (id, name, `parent_id`, color, order, `pinned`, creation timestamp).
- `block.rs`: `Block` variants (paragraph, lists, quote, code, divider, `Table` with `TableCell`, legacy `Heading`, reserved `Image`), `Span`, and `TextAlign`.

</details>

<details>
<summary><code>src/storage/</code>: persistence and vault operations</summary>

- `mod.rs`: `write_json_atomic` and `read_json`.
- `vault.rs`: `Vault` CRUD for notes and folders, `set_note_pinned`/`set_folder_pinned`, recursive trash/restore/permanent delete, and `update_note_content` for the editor save path.

</details>

### `folium-ui`

<details>
<summary><code>src/main.rs</code>, <code>src/state.rs</code>, <code>src/shortcuts.rs</code>, <code>src/i18n.rs</code>: core UI plumbing</summary>

- `main.rs`: initializes `adw::Application`, defaults `GSK_RENDERER` to `cairo` if unset, and calls `window::build_ui`.
- `state.rs`: `AppState` (config, vault, active note, open tabs, selection, sidebar clipboard), `SidebarAction` undo/redo history, `flush_active_note`, and `now_unix`.
- `shortcuts.rs`: shortcut capture, normalization, comparison, and `ShortcutScope`-aware conflict detection.
- `i18n.rs`: compile-time embedded `en.json` and `pt-BR.json` with key-name fallback.

</details>

<details>
<summary><code>src/window/</code>: window assembly and top-level wiring</summary>

- `mod.rs`: `build_ui` entry point composing the split view, editor, search results view, trash, settings, global `Esc` capture handler to exit search, and window close flush (including bottom-bar `SizeGroup` alignment for the collapsed rail footer).
- `sidebar_shell.rs`: builds `SidebarShell` (header with collapse button, search, sort, tree container, footer controls, and expanded/collapsed `Stack` switching via `toggle_sidebar`).
- `tabs.rs`: `wire_tabs_title_and_save` — switches between Classic tabs and the Cards rail (`TabsMode`), shares `switch_to_note`/`close_note` callbacks, caches inactive card stats (`NoteStatsCache`), handles vertical-only `GestureDrag` card reordering (with a 6px drag threshold), inline title rename, and `save_active`.
- `shortcuts.rs`: `install_global_shortcuts` — global vault/editor keybindings, `Alt+B` toggle sidebar, `Alt+P` pin/unpin, `F2` rename, `Alt+Enter` Properties, and sidebar clipboard routing.
- `refresh.rs`: `make_refresh_lists` — rebuilds sidebar and trash views from vault state (promoting pinned notes first).
- `create.rs`: `make_open_create_modal` — note and folder creation dialogs.
- `onboarding.rs`: `build_onboarding` — welcome/empty-state view.

</details>

<details>
<summary><code>src/buffer_adapter/</code>: TextBuffer ↔ Block bridge</summary>

- `mod.rs`: tag table initialization (`init_tag_table`), font tag scaling (`scale_font_tags`), and `is_loading_buffer` guard.
- `serialize.rs`: `load_blocks_into_buffer`, `try_save_buffer_to_blocks`, `save_buffer_to_blocks`, and incremental `patch_buffer_blocks`.
- `format.rs`: `ActiveFormat` and inline/block formatting helpers (bold/italic/underline/strike, font family/size, fg/bg colors, alignment).
- `lists.rs`: bullet, numbered, alphabetical, and checkbox lists; indentation (`indent_list_block`, `list-tab:N`), zoom scaling, and `Enter` continuation.
- `links_dividers.rs`: autolinking, link lookup, and horizontal divider widgets.
- `clipboard.rs`: `SHARED_RICH_CLIPBOARD`, `extract_selection_blocks`, and `insert_blocks_at_cursor`.

</details>

<details>
<summary><code>src/buffer_adapter/table/</code>: interactive embedded tables</summary>

- `mod.rs`: `LiveTable` state, callbacks (`set_on_change`, `set_on_format_change`), language/shortcut sync, and anchor lookup.
- `widget.rs`: `sync_table_widgets` — embeds the GTK4 `Grid` in `TextChildAnchor`s and wires the 3-dot `PopoverMenu` (add/remove row/col, table alignment, copy/cut/delete).
- `cell.rs`: `make_cell_view`, `rebuild_grid`, cell keyboard navigation (`wire_cell_nav`), focus management, and multi-cell selection.
- `ops.rs`: target buffer resolution (`target_buffers_or`, `active_buffer_or`), formatting toggles, `BackSpace` text clearing vs `Delete` structural removal, copy/cut, serialization, and in-place cell patching.
- `layout.rs`: A4-clamped `fit_cell_width`, frame-synced relayout/reveal (`is_relayouting`), scroll preservation, and table alignment.
- `css.rs`: table-specific CSS rules.

</details>

<details>
<summary><code>src/ui/editor/</code>: rich-text editor</summary>

- `mod.rs`: `EditorView` and `build_editor_view` wiring toolbar, buffer, tabs, cards rail (aligned with topbar/status bar via vertical `SizeGroup`s), live active-card stats updates, and autosave.
- `cards.rs`: `NoteCardsRail`, `CardProps`, `build_note_cards_rail` (with scroll-wheel note switching), `build_card_widget_with_slot`, `note_stats`, and localized `format_relative_time`.
- `layout.rs`: `EditorChrome` and `build_chrome` (page container, scroll viewport, and bars).
- `history.rs`: `HistoryControls` — snapshot undo/redo stack (up to 100 entries) and anchor-aware cursor diffing (`offset_with_anchors`, `find_diff_offset`).
- `clipboard_keys.rs`: `attach_clipboard_and_keys` — custom context menu, editor shortcuts, list `Tab`/`Shift+Tab`, and table `Delete`/`BackSpace` routing.
- `toolbar_font.rs`: font family and font size controls.
- `toolbar_blocks.rs`: alignment, lists, divider, and Insert Table popover.
- `caret.rs`: custom white caret tracking font size/zoom; suppressed during table relayouts.
- `color.rs`: text/highlight color palette, recents, and picker routed through `table::target_buffers_or`.
- `css.rs`: global styles for page, sidebar densities, collapsed rail, tabs, note cards (including dragging highlight), native `.folium-menu` popovers, and Properties lists.
- `find.rs`: in-note search and match navigation.
- `zoom.rs`: 50%–250% page zoom, synced with font tags, list indentation, and tab stops.

</details>

<details>
<summary><code>src/ui/sidebar/</code>: folder and note tree</summary>

- `mod.rs`: sidebar split-width helpers and module exports.
- `tree/mod.rs`, `tree/folder_row.rs`, `tree/note_row.rs`, `tree/interaction.rs`: recursive tree rendering with Pinned/All sections, tree guides, multi-select, and drag-and-drop.
- `ops.rs`: create, move, cut/copy/paste/duplicate, drag-and-drop handling, and sidebar undo/redo.
- `pin.rs`: stable pinned-first sorting (`promote_pinned_notes`), localized menu label key (`pin_menu_key`), pin indicator icon (`make_pin_icon`), and pin/unpin toggles for notes and folders (`toggle_pin_notes`, `toggle_pin_folders`).
- `rail.rs`: `CollapsedRail` and `build_collapsed_rail` (narrow 48px sidebar rail with logo/expand crossfade, trash, and settings buttons).
- `rename.rs`: inline rename stack (`start_inline_rename`).
- `info.rs`: Note and Folder Properties dialogs (`show_note_info_dialog`, `show_folder_info_dialog`) and recursive `compute_folder_stats`.
- `context_menu.rs`: shared menu item builder and empty-area context menu.

</details>

<details>
<summary><code>src/ui/search/</code>: vault search results view</summary>

- `mod.rs`: `SearchResultsView` and `OnOpenMatch` callback using a flat `libadwaita::HeaderBar` (`pack_start` title + universal end window controls), localized `i18n` labels/tooltips, and a `libadwaita::StatusPage` empty state.
- Renders single-column result cards with real `buffer_adapter` formatting tags, match highlighting, `Viewport` scroll forwarding, and `jump_to` navigation across matches (compensating `top_margin`).

</details>

<details>
<summary><code>src/ui/trash/</code>, <code>src/ui/settings.rs</code>, <code>src/ui/settings_shortcuts/</code>: secondary views</summary>

- `trash/mod.rs` & `trash/list.rs`: `TrashView`, search, sorting, read-only preview, restore, and confirmed permanent deletion.
- `settings.rs`: General and Appearance settings tabs (including the `TabsMode` dropdown and restore-defaults handling).
- `settings_shortcuts/mod.rs` & `settings_shortcuts/modal.rs`: scoped Shortcuts settings tab (including `pin` and `toggle_sidebar`) and key-capture modal.

</details>

## Known Limitations

- `vault_path` in `AppConfig` is currently unused; the app always opens the default vault.
- `Block::Heading` is legacy-only and converted to bold text by the editor.
- `Block::Image` is reserved in `folium-core` and not yet displayed or preserved by the editor.
- The welcome/onboarding screen exists, but its action buttons are not wired yet.

## Testing & Running

```bash
cargo run
cargo test                  # GTK tests require a display session
xvfb-run -a cargo test      # Headless / CI
cargo test -- --ignored     # Known failing tests
cargo clippy --all-targets -- -D warnings
```

| Test Suite | Tests | Scope |
| --- | :---: | --- |
| `folium-core/tests/vault_flow.rs` | 6 | End-to-end note/folder lifecycle and config persistence |
| `folium-core/tests/vault_edges.rs` | 11 | Trash, folders, saving edge cases, and corrupt files |
| `folium-core/tests/config.rs` | 9 | Defaults, legacy configs, bounds, scoped duplicates, atomic writes |
| `folium-core/src/search.rs` | 1 | Case-insensitive search across paragraphs, code blocks, and tables |
| `folium-ui/src/buffer_adapter/tests.rs` | 2 | Block/style roundtrips, `patch_buffer_blocks`, lists, links, clipboard |
| `folium-ui/src/buffer_adapter/table/tests.rs` | 12 | Table invariants (`LIVE_TABLES`, clamping, formatting, undo, relayout, alignment) |
| `folium-ui/src/ui/editor/history.rs` | 1 | Undo cursor offset compensation with `TextChildAnchor`s |
| `folium-ui/src/shortcuts/tests.rs` | 8 | Shortcut capture, normalization, and scoped conflict detection |
| `folium-ui/src/ui/sidebar/tests.rs` | 16 | Tree ops, clipboard, `TrashBatch` undo/redo, inline rename, Properties stats |
| `folium-ui/src/i18n.rs` | 2 | Locale key parity and missing-key fallback |

**Not automatically tested yet:** full window assembly, trash view, settings UI, menus, and pointer click flows.

## Keeping This File Up to Date

- **Added, renamed, or removed a file:** update Repository Layout and Module Map.
- **Changed persistence or state rules:** update On-Disk Layout, Core Flows, or Load-Bearing Invariants.
- **Resolved a limitation:** remove it from Known Limitations (and un-ignore any corresponding test).