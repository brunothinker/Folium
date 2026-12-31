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
        W[window.rs<br/>Wiring, tabs, shortcuts]
        S[state.rs<br/>AppState & sidebar history]
        V[ui/*<br/>editor, sidebar, trash, settings]
        BA[buffer_adapter<br/>TextBuffer ↔ Block bridge + tables]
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
    A[User edits] -->|autosave debounce| C[save_active in window.rs]
    B[Switch / close note<br/>flush_active_note] --> C
    C --> D[try_save_buffer_to_blocks]
    D -->|Ok| E[Vault::update_note_content]
    D -->|Err: unresolved table anchor| X[Abort save]
    E -->|only if changed| F[notes/uuid.json]
```

### Editor & Table Bridge

- The rich-text editor uses a GTK `TextBuffer` with named `TextTag`s (`bold`, `size:18`, `fg:#rrggbb`, `link:url`, `list-tab:N`).
- Interactive tables are GTK4 `Grid` widgets embedded via `TextChildAnchor`s tagged `block:table` and tracked in `LIVE_TABLES`.
- Undo/redo is **snapshot-based** at the editor level (up to 100 entries). Restoring a snapshot uses `patch_buffer_blocks` to diff and patch changed text lines or table cells in place, falling back to a full reload only on structural changes.

## Load-Bearing Invariants

Breaking any of these rules causes panics, data loss, or subtle regressions:

1. **Flush before switching:** always call `flush_active_note` before switching, closing, or deleting the active note.
2. **Never flush while `AppState` is borrowed:** calling `flush_active_note` while holding an `AppState` borrow will panic (`RefCell` re-entrancy).
3. **Never overwrite concurrent metadata:** saving reloads from disk via `Vault::update_note_content` so folder moves are not reverted, and trashed notes are never written back to `notes/`.
4. **Guard saves during load:** `save_active` skips while `is_loading_buffer()` is true and aborts if `try_save_buffer_to_blocks` encounters an unresolved `block:table` anchor.
5. **Retain `LIVE_TABLES` entries:** never remove entries from `LIVE_TABLES` on anchor cut/delete; otherwise `Ctrl+Z` restores an empty table.
6. **Unified undo stack:** table cell `TextBuffer`s must keep GTK's native undo disabled (`set_enable_undo(false)`) so `Ctrl+Z` / `Ctrl+Y` inside cells share the editor's snapshot stack.
7. **Shortcuts single source of truth:** every shortcut shown in tooltips, menus, or handled by the app must come from `ShortcutsConfig` (`config.json`), validated per `ShortcutScope` (`Vault` vs `Editor`), never hardcoded in source or locale files.
8. **Locale parity:** `en.json` and `pt-BR.json` must contain the exact same keys (enforced by tests).

## Module Map

### `folium-core`

<details>
<summary><code>src/lib.rs</code> & <code>src/error.rs</code>: public API and error types</summary>

- Re-exports core types (`AppConfig`, `ShortcutsConfig`, `Note`, `Folder`, `Block`, `Span`, `TableCell`, `TextAlign`, `Vault`, `FoliumError`).
- `FoliumError` covers `Io` (with path), `Json`, `NoteNotFound`, and `FolderNotFound`.

</details>

<details>
<summary><code>src/config.rs</code>: user preferences and keybindings</summary>

- Defines `AppConfig`, `ShortcutsConfig`, `ThemeMode`, `SidebarSize`, and `SortOrder`.
- `ShortcutsConfig` includes scoped shortcuts such as `editor_delete` (default `Backspace`), allowing coexistence with vault `delete` (`Delete`).
- Missing fields fall back to defaults for backward compatibility with older configs.
- Enforces bounds: autosave `200..=30000` ms; sidebar width `300..=480` px.

</details>

<details>
<summary><code>src/models/</code>: domain models</summary>

- `note.rs`: `Note` (id, title, `folder_id`, timestamps, tags, `blocks`).
- `folder.rs`: `Folder` (id, name, `parent_id`, color, order, creation timestamp).
- `block.rs`: `Block` variants (paragraph, lists, quote, code, divider, `Table` with `TableCell`, legacy `Heading`, reserved `Image`), `Span`, and `TextAlign`.

</details>

<details>
<summary><code>src/storage/</code>: persistence and vault operations</summary>

- `mod.rs`: `write_json_atomic` and `read_json`.
- `vault.rs`: `Vault` CRUD for notes and folders, recursive trash/restore/permanent delete (propagating corrupt `.trash/folders.json` errors), and `update_note_content` for the editor save path.

</details>

### `folium-ui`

<details>
<summary><code>src/main.rs</code> & <code>src/window.rs</code>: app entry point and wiring</summary>

- `main.rs`: initializes `adw::Application`, defaults `GSK_RENDERER` to `cairo` if unset, and calls `window::build_ui`.
- `window.rs`: assembles views, tabs, search, sorting, global shortcuts, window close flush, inline title/sidebar rename wiring, `Alt+Enter` Properties dialogs, and language/shortcut syncing with `table.rs`.

</details>

<details>
<summary><code>src/state.rs</code>: shared UI state</summary>

- `AppState`: config, vault, active note, open tabs, selection, and sidebar clipboard (`clipboard_items`, `clipboard_is_cut`).
- `SidebarAction`: sidebar undo/redo history (including batch deletion via `TrashBatch`).
- Helpers: `flush_active_note` and `now_unix`.

</details>

<details>
<summary><code>src/buffer_adapter.rs</code>: TextBuffer ↔ Block conversion</summary>

- Converts between `Vec<Block>` and GTK `TextBuffer` (`load_blocks_into_buffer`, `try_save_buffer_to_blocks`, `save_buffer_to_blocks`).
- Handles inline styles, alignment, autolinks, dividers, list prefixes/indentation (`list-tab:N` + hidden leading tabs), and `SHARED_RICH_CLIPBOARD` for rich copy/paste across the main editor and table cells.
- Implements incremental `patch_buffer_blocks` for undo/redo without destroying unaffected `TextChildAnchor`s.

</details>

<details>
<summary><code>src/buffer_adapter/table.rs</code>: interactive tables</summary>

- Embeds a GTK4 `Grid` in a `TextChildAnchor` with multi-cell selection, keyboard navigation, and A4-budget-clamped cell auto-width/wrapping.
- Provides a per-table 3-dot `PopoverMenu` (row/column ops, table-only alignment decoupled from the text toolbar, copy/cut/delete).
- Routes formatting and colors across single cells, multi-cell selections, or whole selected tables (`target_buffers_or`, `toggle_tag_on_targets`).
- Separates `BackSpace` (clears text, preserves structure) from `Delete` (structural removal) and coordinates frame-synced relayouts (`is_relayouting()`) and scroll preservation.

</details>

<details>
<summary><code>src/shortcuts.rs</code> & <code>src/i18n.rs</code>: keybindings and translations</summary>

- `shortcuts.rs`: shortcut capture, normalization, comparison, and `ShortcutScope`-aware conflict detection.
- `i18n.rs`: compile-time embedded `en.json` and `pt-BR.json` with key-name fallback.

</details>

<details>
<summary><code>src/ui/editor/</code>: rich-text editor</summary>

- `mod.rs`: formatting toolbar, Insert Table popover, tabs, custom context menu (reflecting `ShortcutsConfig`), debounced autosave, snapshot undo/redo with anchor-offset compensation, list `Tab`/`Shift+Tab` indenting, and scroll-to-focus guards.
- `caret.rs`: custom white caret tracking font size/zoom; suppressed during table relayouts.
- `color.rs`: text/highlight color palette, recents, and picker routed through `table::target_buffers_or`.
- `css.rs`: global styles for page, sidebar densities, tabs, native `.folium-menu` popovers, and Properties lists.
- `find.rs`: in-note search and match navigation.
- `zoom.rs`: 50%–250% page zoom, synced with list indentation and tab stops.

</details>

<details>
<summary><code>src/ui/sidebar.rs</code>, <code>trash.rs</code>, <code>settings.rs</code>, <code>settings_shortcuts.rs</code>: secondary views</summary>

- `sidebar.rs`: folder/note tree, drag-and-drop, context menus (including empty-area menu), cut/copy/paste/duplicate with undo/redo, inline rename, and Properties dialogs with recursive folder stats.
- `trash.rs`: trashed item list, search, sorting, read-only preview, restore, and confirmed permanent deletion.
- `settings.rs` & `settings_shortcuts.rs`: General, Appearance, and scoped Shortcuts configuration tabs.

</details>

## Known Limitations

- `vault_path` in `AppConfig` is currently unused; the app always opens the default vault.
- `Block::Heading` is legacy-only and converted to bold text by the editor.
- `Block::Image` is reserved in `folium-core` and not yet displayed or preserved by the editor.
- The welcome screen exists, but its action buttons are not wired yet.

## Testing & Running

```bash
cargo run
cargo test                  # GTK tests require a display session
xvfb-run -a cargo test      # Headless / CI
cargo test -- --ignored     # Known failing tests
cargo clippy --all-targets -- -D warnings
```

| Test Suite | Scope |
| --- | --- |
| `folium-core/tests/vault_flow.rs` | End-to-end note/folder lifecycle and config persistence |
| `folium-core/tests/vault_edges.rs` | Trash, folders, saving edge cases, and corrupt files |
| `folium-core/tests/config.rs` | Defaults, legacy configs, bounds, scoped duplicates, atomic writes |
| `folium-ui/src/buffer_adapter/tests.rs` | Block/style roundtrips, `patch_buffer_blocks`, lists, links, clipboard |
| `folium-ui/src/buffer_adapter/table.rs` | Table invariants (`LIVE_TABLES`, clamping, formatting, undo, relayout, alignment) |
| `folium-ui/src/shortcuts/tests.rs` | Shortcut capture, normalization, and scoped conflict detection |
| `folium-ui/src/ui/sidebar/tests.rs` | Tree ops, clipboard, `TrashBatch` undo/redo, inline rename, Properties stats |
| `folium-ui/src/i18n.rs` | Locale key parity and missing-key fallback |

**Not automatically tested yet:** full window assembly, trash view, settings UI, menus, and pointer click flows.

## Keeping This File Up to Date

- **Added, renamed, or removed a file:** update the Repository Layout and Module Map.
- **Changed persistence or state rules:** update On-Disk Layout, Core Flows, or Load-Bearing Invariants.
- **Resolved a limitation:** remove it from Known Limitations (and un-ignore any corresponding test).