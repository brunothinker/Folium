# Folium

<img align="right" width="130" height="130" alt="Folium Logo" src="resources/icons/folium_icon.png" />

**Your notes. Your disk. Zero cloud.**

A fast, lightweight, local-first notes app for Linux (Ubuntu/GNOME), built with Rust and GTK4/Libadwaita.<br><br>
![Version v0.1.0](https://img.shields.io/badge/Version-v0.1.0-1E88E5?style=flat&labelColor=0B132B)
![Platform Ubuntu | GNOME](https://img.shields.io/badge/Platform-Ubuntu%20%7C%20GNOME-0D47A1?style=flat&labelColor=0B132B)
![Stack Rust | GTK4](https://img.shields.io/badge/Stack-Rust%20%7C%20Libadwaita-1565C0?style=flat&labelColor=0B132B)<br clear="right"/>

---

## Why Folium?

**Folium** keeps all your notes on your machine—no accounts, no sync servers, and no unnecessary bloat.

- **Local-First & Private:** Stores notes in `~/Documents/Folium` (or your localized Documents folder) with zero telemetry and no cloud dependency.
- **Safe Persistence:** Each note is stored as a UUID JSON file with atomic writes (`.tmp` + `fsync` + `rename`) and an internal `.trash/` folder.
- **Virtual Organization:** Nested folders/subfolders in `folders.json`, drag-and-drop, copy/paste/duplicate, and undo/redo without breaking file paths.
- **Native GNOME UX:** Collapsible sidebar, open-note tabs, formatting toolbar, customizable keyboard shortcuts, and localization (`en`, `pt-BR`).

---

## Features (v0.1.0)

### 🗂️ Organization & Vault
- **Vault Layout:** Independent `<uuid>.json` files in `notes/`, virtual folders in `folders.json`, and internal trash in `.trash/` with restore and permanent delete confirmations.
- **Config:** `~/.config/folium/config.json` with theme, language, autosave delay, sidebar size/width, and custom shortcuts.
- **Smart Saves:** Writes only when content actually changes, preserves folder moves made elsewhere, and flushes unsaved edits when switching notes or closing the window.

### ✍️ Editor & Formatting
- **Rich Text:** Bold, italic, underline, strikethrough, text/background colors (with recent colors & custom picker), font family, font size, alignment, bullets, numbered lists, checklists, quotes, code blocks, dividers, and autolinks.
- **Page Experience:** A4-proportioned page canvas, zoom (50%–250%), inline find-in-note (`Ctrl+F`), custom caret, and snapshot-based undo/redo (up to 100 steps).

---

## Architecture & Development

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the crate layout, save flow, and module breakdown.

- **Language:** Rust (Cargo Workspace: `folium-core` + `folium-ui`)
- **UI:** `gtk4-rs` + `libadwaita`
- **Persistence:** `serde`, `serde_json`, `thiserror`, `uuid`, `dirs`

Run with `cargo run`, run tests with `cargo test --workspace` (or `xvfb-run -a cargo test --workspace` without a graphical session), and lint with `cargo clippy --all-targets -- -D warnings`.
