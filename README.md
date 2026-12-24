# Folium

<img align="right" width="130" height="130" alt="Folium Logo" src="resources/icons/folium_icon.png" />

**Your notes. Your disk. Zero cloud.**

A fast, lightweight, local-first notes app for Ubuntu/GNOME, built with Rust and GTK4/Libadwaita.<br><br>
![Status WIP](https://img.shields.io/badge/Status-Early%20WIP-1E88E5?style=flat&labelColor=0B132B)
![Platform Ubuntu | GNOME](https://img.shields.io/badge/Platform-Ubuntu%20%7C%20GNOME-0D47A1?style=flat&labelColor=0B132B)
![Stack Rust | GTK4](https://img.shields.io/badge/Stack-Rust%20%7C%20Libadwaita-1565C0?style=flat&labelColor=0B132B)<br clear="right"/>

---

## Why Folium?

Inspired by Samsung Notes and built around local ownership, **Folium** keeps everything on your machine—no accounts, no sync servers, and no unnecessary bloat.

- **Local-First & Private:** User-selected vault (defaulting to `~/Documents/Notas`), zero telemetry, no cloud dependency.
- **Safe Persistence:** Each note is stored as a UUID JSON file with atomic writes (`.tmp` + `fsync` + `rename`) and an internal `.trash/` folder.
- **Virtual Organization:** Cards home screen, folders/subfolders in `folders.json`, and note moves without breaking file paths.
- **Native GNOME UX:** Collapsible sidebars, top formatting bar, keyboard shortcuts, and XDG-compliant config/cache paths.
- **Sandbox-Ready:** Structured early for Flatpak (`org.gnome.Platform`) packaging.

---

## What It Plans to Do

### 🗂️ Organization & Vault
Manage notes as cards, organize them with virtual folders, and recover deleted items safely.

<details>
<summary><strong>Vault layout & planned details</strong></summary>

- **Vault Structure:** Independent `<uuid>.json` files inside `notes/`, virtual folders in `folders.json`, internal trash in `.trash/`, and an `assets/` slot reserved for future media.
- **XDG Paths:** Global settings in `~/.config/<app>/config.toml` and a rebuildable search/listing cache under `~/.cache/<app>/index.json`.
- **Safe Saves:** Temporary-file writes followed by `fsync` and `rename` to reduce corruption risk.
</details>

### ✍️ Editor & Formatting
Start with a clean UI and plain-text loop, then layer rich formatting incrementally.

<details>
<summary><strong>Planned blocks & inline spans</strong></summary>

- **Blocks:** `paragraph`, `heading` (1–3), `bullet_item`, `numbered_item`, `checklist_item`, `quote`, `code`, `divider`, and a reserved `image` variant.
- **Inline Spans:** Non-overlapping runs supporting `text`, `bold`, `italic`, `underline`, `strikethrough`, `color`, `highlight`, `font_size`, and `link`.
- **Adapter Boundary:** `buffer_adapter.rs` translates between `GtkTextBuffer` and `Vec<Block>` / `Vec<Span>`.
</details>

### 🧭 Non-Goals (MVP)
- Mobile app.
- Built-in cloud sync (OAuth / Google Drive).
- Embedded binary images/attachments.
- Native Markdown/Obsidian format compatibility.

---

## Architecture & Stack

- **Language:** Rust (Cargo Workspace)
- **UI:** `gtk4-rs` + `libadwaita`
- **Persistence:** `serde` + `serde_json`, `thiserror`, `uuid`
- **Paths:** `dirs` (XDG)
- **Packaging:** Flatpak (`org.gnome.Platform`)
