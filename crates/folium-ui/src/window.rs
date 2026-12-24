use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use folium_core::{AppConfig, Block, Folder, Note, Span, TextAlign, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;

type RefreshCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Shared mutable UI state holding config, active vault, tree state, and current note.
struct AppState {
    config: AppConfig,
    config_path: PathBuf,
    vault: Option<Vault>,
    active_note: Option<Note>,
    current_folder: Option<String>,
    expanded_folders: HashSet<String>,
    sidebar_note_rows: HashMap<String, adw::ActionRow>,
    i18n: Rc<I18n>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn note_to_plain_text(note: &Note) -> String {
    note.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph { spans, .. }
            | Block::Heading { spans, .. }
            | Block::BulletItem { spans }
            | Block::NumberedItem { spans }
            | Block::ChecklistItem { spans, .. }
            | Block::Quote { spans } => Some(
                spans
                    .iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>(),
            ),
            Block::Code { code, .. } => Some(code.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain_text_to_blocks(text: &str) -> Vec<Block> {
    text.lines()
        .map(|line| Block::Paragraph {
            align: TextAlign::Left,
            spans: vec![Span {
                text: line.to_string(),
                ..Default::default()
            }],
        })
        .collect()
}


fn start_inline_rename(
    row: &adw::ActionRow,
    current_name: &str,
    on_commit: impl Fn(String) + 'static,
    on_cancel: impl Fn() + 'static,
) {
    let entry = gtk4::Entry::builder()
        .text(current_name)
        .hexpand(true)
        .valign(gtk4::Align::Center)
        .margin_top(2)
        .margin_bottom(2)
        .margin_end(8)
        .build();
    entry.select_region(0, -1);

    let committed = Rc::new(RefCell::new(false));
    let on_commit = Rc::new(on_commit);
    let on_cancel = Rc::new(on_cancel);

    {
        let committed_c = Rc::clone(&committed);
        let on_commit_c = Rc::clone(&on_commit);
        let on_cancel_c = Rc::clone(&on_cancel);
        entry.connect_activate(move |e| {
            if *committed_c.borrow() {
                return;
            }
            *committed_c.borrow_mut() = true;
            let text = e.text().trim().to_string();
            if !text.is_empty() {
                on_commit_c(text);
            } else {
                on_cancel_c();
            }
        });
    }

    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let committed_c = Rc::clone(&committed);
        let on_cancel_c = Rc::clone(&on_cancel);
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape && !*committed_c.borrow() {
                *committed_c.borrow_mut() = true;
                on_cancel_c();
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        entry.add_controller(key_ctrl);
    }

    row.set_title("");
    row.add_suffix(&entry);
    entry.grab_focus();
}

fn make_ctx_item(label: &str, shortcut: &str, destructive: bool) -> gtk4::Button {
    let row_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(32)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .hexpand(true)
        .build();

    let lbl = gtk4::Label::builder()
        .label(label)
        .xalign(0.0)
        .hexpand(true)
        .build();

    let sc = gtk4::Label::builder()
        .label(shortcut)
        .xalign(1.0)
        .css_classes(["dim-label"])
        .build();

    row_box.append(&lbl);
    row_box.append(&sc);

    let classes: &[&str] = if destructive {
        &["flat", "destructive-action"]
    } else {
        &["flat"]
    };

    gtk4::Button::builder()
        .child(&row_box)
        .css_classes(classes)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .build()
}


fn key_matches_shortcut(
    key: gtk4::gdk::Key,
    mods: gtk4::gdk::ModifierType,
    shortcut: &str,
) -> bool {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return false;
    }

    let mut need_ctrl = false;
    let mut need_shift = false;
    let mut need_alt = false;
    let mut key_part = "";

    for part in trimmed.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => need_ctrl = true,
            "shift" => need_shift = true,
            "alt" => need_alt = true,
            _ => key_part = p,
        }
    }

    let has_ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
    let has_shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
    let has_alt = mods.contains(gtk4::gdk::ModifierType::ALT_MASK);

    if has_ctrl != need_ctrl || has_shift != need_shift || has_alt != need_alt {
        return false;
    }

    let Some(name) = key.name() else {
        return false;
    };

    name.eq_ignore_ascii_case(key_part)
        || (key_part.eq_ignore_ascii_case("delete") && name.eq_ignore_ascii_case("Delete"))
        || (key_part.eq_ignore_ascii_case("del") && name.eq_ignore_ascii_case("Delete"))
}

fn make_tree_guides(depth: i32) -> gtk4::Box {
    let guides = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(0)
        .build();

    for _ in 0..depth {
        let spacer = gtk4::Box::builder().width_request(14).build();
        let line = gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Vertical)
            .margin_top(2)
            .margin_bottom(2)
            .css_classes(["dim-label"])
            .build();
        let tail = gtk4::Box::builder().width_request(10).build();
        guides.append(&spacer);
        guides.append(&line);
        guides.append(&tail);
    }

    guides
}

#[allow(clippy::too_many_arguments)]
fn populate_tree_level(
    parent_id: Option<&str>,
    depth: i32,
    folders: &[Folder],
    notes: &[Note],
    expanded: &HashSet<String>,
    active_note_id: Option<&str>,
    list: &gtk4::ListBox,
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    refresh_self: &RefreshCallback,
    stack: &gtk4::Stack,
    editor_title_entry: &gtk4::Entry,
    editor_buffer: &gtk4::TextBuffer,
) {
    let child_folders: Vec<&Folder> = folders
        .iter()
        .filter(|f| f.parent_id.as_deref() == parent_id)
        .collect();

    for folder in child_folders {
        let is_expanded = expanded.contains(&folder.id);
        let row = adw::ActionRow::builder()
            .title(&folder.name)
            .activatable(true)
            .build();

        let prefix_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .build();

        prefix_box.append(&make_tree_guides(depth));

        let chevron = gtk4::Image::from_icon_name(if is_expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        });
        let folder_icon = gtk4::Image::from_icon_name(if is_expanded {
            "folder-open-symbolic"
        } else {
            "folder-symbolic"
        });
        prefix_box.append(&chevron);
        prefix_box.append(&folder_icon);
        row.add_prefix(&prefix_box);

        let fid_toggle = folder.id.clone();
        let state_c = Rc::clone(state);
        let refresh_c = Rc::clone(refresh_self);
        row.connect_activated(move |_| {
            {
                let mut st = state_c.borrow_mut();
                if st.expanded_folders.contains(&fid_toggle) {
                    st.expanded_folders.remove(&fid_toggle);
                } else {
                    st.expanded_folders.insert(fid_toggle.clone());
                }
            }
            if let Some(ref f) = *refresh_c.borrow() {
                f();
            }
        });

        let drop_target = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
        let fid_drop = folder.id.clone();
        let state_d = Rc::clone(state);
        let refresh_d = Rc::clone(refresh_self);
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_d.borrow().vault {
                    if let Ok(mut n) = vault.load_note(&note_id) {
                        n.folder_id = Some(fid_drop.clone());
                        n.updated_at = now_unix();
                        let _ = vault.save_note(&n);
                    }
                }
                state_d.borrow_mut().expanded_folders.insert(fid_drop.clone());
                if let Some(ref f) = *refresh_d.borrow() {
                    f();
                }
                return true;
            }
            false
        });
        row.add_controller(drop_target);

        let f_popover = gtk4::Popover::new();
        f_popover.set_parent(&row);
        f_popover.set_has_arrow(false);
        f_popover.set_halign(gtk4::Align::End);
        f_popover.set_position(gtk4::PositionType::Bottom);
        {
            let pop_cleanup = f_popover.clone();
            row.connect_destroy(move |_| {
                pop_cleanup.unparent();
            });
        }
        let f_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .width_request(210)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(4)
            .margin_end(4)
            .build();

        let (f_lbl_rename, f_lbl_delete, f_sc_rename, f_sc_delete) = {
            let st = state.borrow();
            (
                st.i18n.t("ctx.rename").to_string(),
                st.i18n.t("ctx.delete").to_string(),
                st.config.shortcuts.rename.clone(),
                st.config.shortcuts.delete.clone(),
            )
        };
        let f_rename_btn = make_ctx_item(&f_lbl_rename, &f_sc_rename, false);
        let f_delete_btn = make_ctx_item(&f_lbl_delete, &f_sc_delete, true);
        f_box.append(&f_rename_btn);
        f_box.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .margin_top(2)
                .margin_bottom(2)
                .build(),
        );
        f_box.append(&f_delete_btn);
        f_popover.set_child(Some(&f_box));

        let f_right_click = gtk4::GestureClick::builder().button(3).build();
        let f_pop_rc = f_popover.clone();
        f_right_click.connect_pressed(move |_, _, _, _| {
            f_pop_rc.popup();
        });
        row.add_controller(f_right_click);

        let f_id_rename = folder.id.clone();
        let f_current_name = folder.name.clone();
        let f_state = Rc::clone(state);
        let f_refresh = Rc::clone(refresh_self);
        let f_pop_r = f_popover.clone();
        let row_f = row.clone();
        f_rename_btn.connect_clicked(move |_| {
            f_pop_r.popdown();
            let state_c = Rc::clone(&f_state);
            let refresh_c = Rc::clone(&f_refresh);
            let fid = f_id_rename.clone();
            start_inline_rename(
                &row_f,
                &f_current_name,
                move |new_name| {
                    if let Some(ref vault) = state_c.borrow().vault {
                        let _ = vault.rename_folder(&fid, &new_name);
                    }
                    if let Some(ref f) = *refresh_c.borrow() {
                        f();
                    }
                },
                {
                    let refresh_cancel = Rc::clone(&f_refresh);
                    move || {
                        if let Some(ref f) = *refresh_cancel.borrow() {
                            f();
                        }
                    }
                },
            );
        });

        let f_id_del = folder.id.clone();
        let f_state_del = Rc::clone(state);
        let f_refresh_del = Rc::clone(refresh_self);
        let f_pop_del = f_popover.clone();
        f_delete_btn.connect_clicked(move |_| {
            f_pop_del.popdown();
            let mut st = f_state_del.borrow_mut();
            if let Some(ref vault) = st.vault {
                let _ = vault.delete_folder(&f_id_del, now_unix());
            }
            if st.current_folder.as_deref() == Some(f_id_del.as_str()) {
                st.current_folder = None;
            }
            st.expanded_folders.remove(&f_id_del);
            // Se a nota ativa foi movida para a lixeira junto com a pasta, limpa a seleção
            let active_still_exists = st
                .active_note
                .as_ref()
                .and_then(|n| st.vault.as_ref().and_then(|v| v.load_note(&n.id).ok()))
                .is_some();
            if !active_still_exists {
                st.active_note = None;
            }
            drop(st);
            if let Some(ref f) = *f_refresh_del.borrow() {
                f();
            }
        });

        list.append(&row);

        if is_expanded {
            populate_tree_level(
                Some(&folder.id),
                depth + 1,
                folders,
                notes,
                expanded,
                active_note_id,
                list,
                window,
                state,
                refresh_self,
                stack,
                editor_title_entry,
                editor_buffer,
            );
        }
    }

    let child_notes: Vec<&Note> = notes
        .iter()
        .filter(|n| n.folder_id.as_deref() == parent_id)
        .collect();

    for note in child_notes {
        let row = adw::ActionRow::builder()
            .title(&note.title)
            .activatable(true)
            .build();

        if active_note_id == Some(note.id.as_str()) {
            row.add_css_class("accent");
        }

        let prefix_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .build();

        prefix_box.append(&make_tree_guides(depth));

        let note_icon = gtk4::Image::builder()
            .icon_name("text-x-generic-symbolic")
            .build();
        prefix_box.append(&note_icon);
        row.add_prefix(&prefix_box);

        let ctx_popover = gtk4::Popover::new();
        ctx_popover.set_parent(&row);
        ctx_popover.set_has_arrow(false);
        ctx_popover.set_halign(gtk4::Align::End);
        ctx_popover.set_position(gtk4::PositionType::Bottom);
        {
            let pop_cleanup = ctx_popover.clone();
            row.connect_destroy(move |_| {
                pop_cleanup.unparent();
            });
        }
        let ctx_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .width_request(210)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(4)
            .margin_end(4)
            .build();

        let (lbl_rename, lbl_delete, sc_rename, sc_delete) = {
            let st = state.borrow();
            (
                st.i18n.t("ctx.rename").to_string(),
                st.i18n.t("ctx.delete").to_string(),
                st.config.shortcuts.rename.clone(),
                st.config.shortcuts.delete.clone(),
            )
        };

        let ctx_rename_btn = make_ctx_item(&lbl_rename, &sc_rename, false);
        let ctx_delete_btn = make_ctx_item(&lbl_delete, &sc_delete, true);

        ctx_box.append(&ctx_rename_btn);
        ctx_box.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .margin_top(2)
                .margin_bottom(2)
                .build(),
        );
        ctx_box.append(&ctx_delete_btn);
        ctx_popover.set_child(Some(&ctx_box));

        let right_click = gtk4::GestureClick::builder().button(3).build();
        let pop_rc = ctx_popover.clone();
        right_click.connect_pressed(move |_, _, _, _| {
            pop_rc.popup();
        });
        row.add_controller(right_click);

        let rename_note_id = note.id.clone();
        let rename_current_title = note.title.clone();
        let state_r = Rc::clone(state);
        let refresh_r = Rc::clone(refresh_self);
        let title_entry_r = editor_title_entry.clone();
        let pop_r = ctx_popover.clone();
        let row_n = row.clone();
        ctx_rename_btn.connect_clicked(move |_| {
            pop_r.popdown();
            let state_c = Rc::clone(&state_r);
            let refresh_c = Rc::clone(&refresh_r);
            let nid = rename_note_id.clone();
            let te_c = title_entry_r.clone();
            start_inline_rename(
                &row_n,
                &rename_current_title,
                move |new_title| {
                    let mut st = state_c.borrow_mut();
                    let mut updated = None;
                    if let Some(ref vault) = st.vault {
                        if let Ok(mut n) = vault.load_note(&nid) {
                            n.title = new_title.clone();
                            n.updated_at = now_unix();
                            let _ = vault.save_note(&n);
                            updated = Some(n);
                        }
                    }
                    if let Some(ref u) = updated {
                        if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(u.id.as_str()) {
                            st.active_note = Some(u.clone());
                            te_c.set_text(&u.title);
                        }
                    }
                    drop(st);
                    if let Some(ref f) = *refresh_c.borrow() {
                        f();
                    }
                },
                {
                    let refresh_cancel = Rc::clone(&refresh_r);
                    move || {
                        if let Some(ref f) = *refresh_cancel.borrow() {
                            f();
                        }
                    }
                },
            );
        });

        let del_note_id = note.id.clone();
        let state_del = Rc::clone(state);
        let refresh_del = Rc::clone(refresh_self);
        let pop_del = ctx_popover.clone();
        ctx_delete_btn.connect_clicked(move |_| {
            pop_del.popdown();
            let mut st = state_del.borrow_mut();
            if let Some(ref vault) = st.vault {
                let _ = vault.trash_note(&del_note_id, now_unix());
            }
            if st.active_note.as_ref().map(|a| a.id.as_str()) == Some(del_note_id.as_str()) {
                st.active_note = None;
            }
            drop(st);
            if let Some(ref f) = *refresh_del.borrow() {
                f();
            }
        });

        let drag_source = gtk4::DragSource::builder()
            .actions(gtk4::gdk::DragAction::MOVE)
            .build();
        let drag_id = note.id.clone();
        drag_source.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(&drag_id.to_value()))
        });
        row.add_controller(drag_source);

        let target_parent = note.folder_id.clone();
        let drop_on_note = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
        let state_n = Rc::clone(state);
        let refresh_n = Rc::clone(refresh_self);
        drop_on_note.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_n.borrow().vault {
                    if let Ok(mut n) = vault.load_note(&note_id) {
                        if n.folder_id != target_parent {
                            n.folder_id = target_parent.clone();
                            n.updated_at = now_unix();
                            let _ = vault.save_note(&n);
                        }
                    }
                }
                if let Some(ref f) = *refresh_n.borrow() {
                    f();
                }
                return true;
            }
            false
        });
        row.add_controller(drop_on_note);

        let open_note = note.clone();
        let state_c = Rc::clone(state);
        let stack_c = stack.clone();
        let title_c = editor_title_entry.clone();
        let buf_c = editor_buffer.clone();
        let refresh_c = Rc::clone(refresh_self);
        row.connect_activated(move |_| {
            title_c.set_text(&open_note.title);
            buf_c.set_text(&note_to_plain_text(&open_note));
            state_c.borrow_mut().active_note = Some(open_note.clone());
            stack_c.set_visible_child_name("editor");
            if let Some(ref f) = *refresh_c.borrow() {
                f();
            }
        });

        state
            .borrow_mut()
            .sidebar_note_rows
            .insert(note.id.clone(), row.clone());

        list.append(&row);
    }
}

/// Builds the main application window with onboarding, home, editor, and settings views.
pub fn build_ui(app: &adw::Application) {
    build_ui_at(app, None);
}

fn build_ui_at(app: &adw::Application, initial_page: Option<&str>) {
    let config_path = AppConfig::default_config_path()
        .unwrap_or_else(|| PathBuf::from(".folium-config.json"));
    let config = AppConfig::load_from(&config_path).unwrap_or_default();
    let i18n = Rc::new(I18n::load(&config.language));
    let initial_vault = config
        .vault_path
        .as_ref()
        .and_then(|p| Vault::open(p).ok());

    let state = Rc::new(RefCell::new(AppState {
        config,
        config_path,
        vault: initial_vault,
        active_note: None,
        current_folder: None,
        expanded_folders: HashSet::new(),
        sidebar_note_rows: HashMap::new(),
        i18n: Rc::clone(&i18n),
    }));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n.t("app.title"))
        .default_width(980)
        .default_height(660)
        .build();

    let stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .build();

    // --- 1. Onboarding View ---
    let onboarding_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .spacing(16)
        .margin_top(32)
        .margin_bottom(32)
        .margin_start(32)
        .margin_end(32)
        .build();

    let ob_title = gtk4::Label::builder()
        .label(i18n.t("onboarding.title"))
        .css_classes(["title-1"])
        .build();
    let ob_desc = gtk4::Label::builder()
        .label(i18n.t("onboarding.desc"))
        .css_classes(["dim-label"])
        .build();

    let ob_default_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.use_default"))
        .css_classes(["suggested-action", "pill"])
        .build();
    let ob_choose_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.choose_folder"))
        .css_classes(["pill"])
        .build();

    onboarding_box.append(&ob_title);
    onboarding_box.append(&ob_desc);
    onboarding_box.append(&ob_default_btn);
    onboarding_box.append(&ob_choose_btn);
    stack.add_named(&onboarding_box, Some("onboarding"));

    // --- 2. Home View (centered vault card hub) ---
    let home_page = adw::ToolbarView::new();
    let home_header = adw::HeaderBar::new();
    home_page.add_top_bar(&home_header);

    let home_card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .css_classes(["card"])
        .spacing(8)
        .height_request(420)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .valign(gtk4::Align::Center)
        .build();

    let card_header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(16)
        .margin_start(16)
        .margin_end(16)
        .build();

    let home_back_folder_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("home.back_root"))
        .css_classes(["flat", "circular"])
        .visible(false)
        .build();

    let vault_name_label = gtk4::Label::builder()
        .label(i18n.t("app.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .build();

    let home_switch_vault_btn = gtk4::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(i18n.t("home.switch_vault"))
        .css_classes(["flat", "circular"])
        .build();

    let spacer = gtk4::Box::builder().hexpand(true).build();

    let home_plus_btn = gtk4::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text(i18n.t("home.new_tooltip"))
        .css_classes(["flat", "circular"])
        .build();

    let home_settings_btn = gtk4::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text(i18n.t("home.settings"))
        .css_classes(["flat", "circular"])
        .build();

    card_header.append(&home_back_folder_btn);
    card_header.append(&vault_name_label);
    card_header.append(&home_switch_vault_btn);
    card_header.append(&spacer);
    card_header.append(&home_plus_btn);
    card_header.append(&home_settings_btn);

    let card_separator = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    let home_notes_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["boxed-list"])
        .margin_top(4)
        .margin_bottom(8)
        .margin_start(16)
        .margin_end(16)
        .build();

    let card_list_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .build();

    let card_inner_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    card_inner_box.append(&home_notes_list);

    let root_empty_zone = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .height_request(72)
        .build();
    card_inner_box.append(&root_empty_zone);

    card_list_scroll.set_child(Some(&card_inner_box));

    home_card.append(&card_header);
    home_card.append(&card_separator);
    home_card.append(&card_list_scroll);

    let home_clamp = adw::Clamp::builder()
        .maximum_size(520)
        .child(&home_card)
        .build();
    let home_scroll = gtk4::ScrolledWindow::builder()
        .child(&home_clamp)
        .vexpand(true)
        .build();

    home_page.set_content(Some(&home_scroll));
    stack.add_named(&home_page, Some("home"));

    // --- 3. Editor View (with collapsible tree sidebar) ---
    let split_view = adw::NavigationSplitView::new();

    let sidebar_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["navigation-sidebar"])
        .build();
    let sidebar_empty_zone = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .height_request(48)
        .build();
    let sidebar_inner_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_inner_box.append(&sidebar_list);
    sidebar_inner_box.append(&sidebar_empty_zone);

    let sidebar_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&sidebar_inner_box)
        .vexpand(true)
        .build();

    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::builder()
        .show_title(false)
        .build();

    let sidebar_vault_name_label = gtk4::Label::builder()
        .label(i18n.t("app.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(4)
        .build();

    let sidebar_switch_vault_btn = gtk4::Button::builder()
        .icon_name("pan-down-symbolic")
        .tooltip_text(i18n.t("home.switch_vault"))
        .css_classes(["flat", "circular"])
        .build();

    sidebar_header.pack_start(&sidebar_vault_name_label);
    sidebar_header.pack_end(&sidebar_switch_vault_btn);
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_actions_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(8)
        .build();

    let create_row_label = gtk4::Label::builder()
        .label(i18n.t("sidebar.create"))
        .css_classes(["heading"])
        .xalign(0.0)
        .hexpand(true)
        .build();

    let sidebar_new_note_btn = gtk4::Button::builder()
        .icon_name("document-new-symbolic")
        .tooltip_text(i18n.t("home.new_note"))
        .css_classes(["flat"])
        .build();

    let sidebar_new_folder_btn = gtk4::Button::builder()
        .icon_name("folder-new-symbolic")
        .tooltip_text(i18n.t("home.new_folder"))
        .css_classes(["flat"])
        .build();

    sidebar_actions_row.append(&create_row_label);
    sidebar_actions_row.append(&sidebar_new_note_btn);
    sidebar_actions_row.append(&sidebar_new_folder_btn);

    let top_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    top_bars_size_group.add_widget(&sidebar_actions_row);

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let settings_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    settings_btn_content.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    settings_btn_content.append(
        &gtk4::Label::builder()
            .label(i18n.t("home.settings"))
            .xalign(0.0)
            .build(),
    );

    let sidebar_settings_btn = gtk4::Button::builder()
        .child(&settings_btn_content)
        .tooltip_text(i18n.t("home.settings"))
        .css_classes(["flat"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .halign(gtk4::Align::Fill)
        .build();
    sidebar_footer.append(&sidebar_settings_btn);

    let sidebar_content_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_content_box.append(&sidebar_actions_row);
    sidebar_content_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_content_box.append(&sidebar_scroll);
    sidebar_content_box.append(&sidebar_footer);

    sidebar_toolbar.set_content(Some(&sidebar_content_box));

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.sidebar_title"))
        .child(&sidebar_toolbar)
        .build();

    // Topbar estilo Google Docs: nome da nota com espaço definido + área reservada para formatação
    let editor_topbar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(16)
        .margin_end(16)
        .build();

    let editor_title_entry = gtk4::Entry::builder()
        .placeholder_text(i18n.t("editor.note_title_placeholder"))
        .width_chars(14)
        .max_width_chars(16)
        .hexpand(false)
        .visible(false)
        .css_classes(["title-4", "flat"])
        .build();

    let topbar_sep = gtk4::Separator::builder()
        .orientation(gtk4::Orientation::Vertical)
        .margin_top(4)
        .margin_bottom(4)
        .visible(false)
        .build();

    // Slot reservado para os futuros controles de texto (negrito, itálico, alinhamento, etc.)
    let editor_toolbar_slot = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .hexpand(true)
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .build();

    let toolbar_placeholder_label = gtk4::Label::builder()
        .label(i18n.t("editor.toolbar_placeholder"))
        .css_classes(["dim-label", "caption"])
        .build();
    editor_toolbar_slot.append(&toolbar_placeholder_label);

    editor_topbar.append(&editor_title_entry);
    editor_topbar.append(&topbar_sep);
    editor_topbar.append(&editor_toolbar_slot);
    editor_topbar.set_margin_top(0);
    editor_topbar.set_margin_bottom(0);
    top_bars_size_group.add_widget(&editor_topbar);

    let topbar_bottom_sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    let editor_buffer = gtk4::TextBuffer::new(None);
    let editor_text_view = gtk4::TextView::builder()
        .buffer(&editor_buffer)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(16)
        .bottom_margin(24)
        .left_margin(24)
        .right_margin(24)
        .vexpand(true)
        .build();

    let editor_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    editor_box.append(&editor_topbar);
    editor_box.append(&topbar_bottom_sep);
    editor_box.append(
        &gtk4::ScrolledWindow::builder()
            .child(&editor_text_view)
            .vexpand(true)
            .build(),
    );

    let editor_toolbar = adw::ToolbarView::new();
    let editor_header = adw::HeaderBar::new();
    let save_btn = gtk4::Button::builder()
        .label(i18n.t("editor.save"))
        .css_classes(["suggested-action"])
        .build();
    editor_header.pack_end(&save_btn);
    editor_toolbar.add_top_bar(&editor_header);
    editor_toolbar.set_content(Some(&editor_box));

    let content_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.title"))
        .child(&editor_toolbar)
        .build();

    split_view.set_sidebar(Some(&sidebar_page));
    split_view.set_content(Some(&content_page));
    stack.add_named(&split_view, Some("editor"));

    // --- 4. Settings View (abas: Geral / Atalhos) ---
    let settings_toolbar = adw::ToolbarView::new();
    let settings_header = adw::HeaderBar::new();
    let settings_back_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("settings.back"))
        .build();
    settings_header.pack_start(&settings_back_btn);

    let settings_view_stack = adw::ViewStack::new();
    let settings_switcher = adw::ViewSwitcher::builder()
        .stack(&settings_view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    settings_header.set_title_widget(Some(&settings_switcher));
    settings_toolbar.add_top_bar(&settings_header);

    let vault_path_label = gtk4::Label::builder()
        .label(i18n.t("settings.not_configured"))
        .css_classes(["dim-label"])
        .xalign(0.0)
        .build();
    let change_vault_btn = gtk4::Button::builder()
        .label(i18n.t("settings.switch_vault"))
        .halign(gtk4::Align::Start)
        .build();

    let general_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    general_box.append(
        &gtk4::Label::builder()
            .label(i18n.t("settings.active_vault"))
            .css_classes(["title-4"])
            .xalign(0.0)
            .build(),
    );
    general_box.append(&vault_path_label);
    general_box.append(&change_vault_btn);
    general_box.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(12)
            .margin_bottom(12)
            .build(),
    );
    general_box.append(
        &gtk4::Label::builder()
            .label(i18n.t("settings.language"))
            .css_classes(["title-4"])
            .xalign(0.0)
            .build(),
    );

    let lang_dropdown = gtk4::DropDown::from_strings(&["English", "Português (Brasil)"]);
    lang_dropdown.set_halign(gtk4::Align::Start);
    lang_dropdown.set_selected(if state.borrow().config.language.starts_with("pt") { 1 } else { 0 });
    general_box.append(&lang_dropdown);

    let general_clamp = adw::Clamp::builder().maximum_size(600).child(&general_box).build();
    settings_view_stack.add_titled_with_icon(
        &general_clamp,
        Some("general"),
        i18n.t("settings.tab_general"),
        "emblem-system-symbolic",
    );

    let (sc_rename_init, sc_delete_init, sc_new_note_init, sc_new_folder_init) = {
        let st = state.borrow();
        (
            st.config.shortcuts.rename.clone(),
            st.config.shortcuts.delete.clone(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
        )
    };

    let shortcuts_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    let make_shortcut_row = |label: &str, value: &str| {
        let entry = gtk4::Entry::builder()
            .text(value)
            .valign(gtk4::Align::Center)
            .width_chars(14)
            .build();
        let row = adw::ActionRow::builder().title(label).build();
        row.add_suffix(&entry);
        (row, entry)
    };

    let shortcuts_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();

    let (row_rename, sc_rename_entry) =
        make_shortcut_row(i18n.t("settings.shortcut_rename"), &sc_rename_init);
    let (row_delete, sc_delete_entry) =
        make_shortcut_row(i18n.t("settings.shortcut_delete"), &sc_delete_init);
    let (row_new_note, sc_new_note_entry) =
        make_shortcut_row(i18n.t("settings.shortcut_new_note"), &sc_new_note_init);
    let (row_new_folder, sc_new_folder_entry) =
        make_shortcut_row(i18n.t("settings.shortcut_new_folder"), &sc_new_folder_init);

    shortcuts_list.append(&row_rename);
    shortcuts_list.append(&row_delete);
    shortcuts_list.append(&row_new_note);
    shortcuts_list.append(&row_new_folder);

    let save_shortcuts_btn = gtk4::Button::builder()
        .label(i18n.t("settings.shortcuts_save"))
        .css_classes(["suggested-action"])
        .halign(gtk4::Align::Start)
        .build();

    let shortcuts_status_label = gtk4::Label::builder()
        .label(i18n.t("settings.shortcuts_saved"))
        .css_classes(["dim-label", "caption"])
        .xalign(0.0)
        .visible(false)
        .build();

    {
        let state_sc = Rc::clone(&state);
        let e_rename = sc_rename_entry.clone();
        let e_delete = sc_delete_entry.clone();
        let e_note = sc_new_note_entry.clone();
        let e_folder = sc_new_folder_entry.clone();
        let status_c = shortcuts_status_label.clone();
        save_shortcuts_btn.connect_clicked(move |_| {
            let mut st = state_sc.borrow_mut();
            let config_path = st.config_path.clone();
            let updated = folium_core::ShortcutsConfig {
                rename: e_rename.text().trim().to_string(),
                delete: e_delete.text().trim().to_string(),
                new_note: e_note.text().trim().to_string(),
                new_folder: e_folder.text().trim().to_string(),
            };
            if st.config.set_shortcuts(updated, &config_path).is_ok() {
                status_c.set_visible(true);
            }
        });
    }

    shortcuts_box.append(&shortcuts_list);
    shortcuts_box.append(&save_shortcuts_btn);
    shortcuts_box.append(&shortcuts_status_label);

    let shortcuts_clamp = adw::Clamp::builder().maximum_size(600).child(&shortcuts_box).build();
    settings_view_stack.add_titled_with_icon(
        &shortcuts_clamp,
        Some("shortcuts"),
        i18n.t("settings.tab_shortcuts"),
        "preferences-desktop-keyboard-shortcuts-symbolic",
    );

    settings_toolbar.set_content(Some(&settings_view_stack));
    stack.add_named(&settings_toolbar, Some("settings"));

    window.set_content(Some(&stack));

    // --- Refresh Helpers ---
    let refresh_lists: RefreshCallback = Rc::new(RefCell::new(None));
    let refresh_lists_impl: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        let refresh_self = Rc::clone(&refresh_lists);
        let home_notes_list = home_notes_list.clone();
        let sidebar_list = sidebar_list.clone();
        let stack = stack.clone();
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let vault_path_label = vault_path_label.clone();
        let vault_name_label = vault_name_label.clone();
        let sidebar_vault_name_label = sidebar_vault_name_label.clone();
        let home_back_folder_btn = home_back_folder_btn.clone();
        let home_switch_vault_btn = home_switch_vault_btn.clone();
        let window = window.clone();

        Rc::new(move || {
            while let Some(child) = home_notes_list.first_child() {
                home_notes_list.remove(&child);
            }
            while let Some(child) = sidebar_list.first_child() {
                sidebar_list.remove(&child);
            }
            state.borrow_mut().sidebar_note_rows.clear();

            let (notes, folders, active_id, current_folder, vault_name, expanded, i18n) = {
                let st = state.borrow();
                let mut v_name = st.i18n.t("app.title").to_string();
                if let Some(ref p) = st.config.vault_path {
                    vault_path_label.set_label(&p.display().to_string());
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        v_name = name.to_string();
                    }
                }
                let notes = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.list_notes().ok())
                    .unwrap_or_default();
                let folders: Vec<Folder> = st
                    .vault
                    .as_ref()
                    .and_then(|v| v.load_folders().ok())
                    .unwrap_or_default();
                let active = st.active_note.as_ref().map(|n| n.id.clone());
                let cur_folder = st.current_folder.clone();
                let expanded = st.expanded_folders.clone();
                (notes, folders, active, cur_folder, v_name, expanded, Rc::clone(&st.i18n))
            };

            if let Some(ref fid) = current_folder {
                let f_name = folders
                    .iter()
                    .find(|f| &f.id == fid)
                    .map(|f| f.name.as_str())
                    .unwrap_or("Folder");
                vault_name_label.set_label(f_name);
                home_back_folder_btn.set_visible(true);
                home_switch_vault_btn.set_visible(false);
            } else {
                vault_name_label.set_label(&vault_name);
                sidebar_vault_name_label.set_label(&vault_name);
                home_back_folder_btn.set_visible(false);
                home_switch_vault_btn.set_visible(true);
            }

            if folders.is_empty() && notes.is_empty() {
                let empty_row = adw::ActionRow::builder()
                    .title(i18n.t("home.empty_title"))
                    .subtitle(i18n.t("home.empty_subtitle"))
                    .build();
                home_notes_list.append(&empty_row);
            } else {
                // Home card tree
                populate_tree_level(
                    None,
                    0,
                    &folders,
                    &notes,
                    &expanded,
                    active_id.as_deref(),
                    &home_notes_list,
                    &window,
                    &state,
                    &refresh_self,
                    &stack,
                    &editor_title_entry,
                    &editor_buffer,
                );

                // Editor sidebar tree (mirrors the exact same folder hierarchy)
                populate_tree_level(
                    None,
                    0,
                    &folders,
                    &notes,
                    &expanded,
                    active_id.as_deref(),
                    &sidebar_list,
                    &window,
                    &state,
                    &refresh_self,
                    &stack,
                    &editor_title_entry,
                    &editor_buffer,
                );
            }
        })
    };
    *refresh_lists.borrow_mut() = Some(Rc::clone(&refresh_lists_impl));

    let open_vault_and_go_home: Rc<dyn Fn(PathBuf)> = {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);

        Rc::new(move |path: PathBuf| {
            let mut st = state.borrow_mut();
            let config_path = st.config_path.clone();
            if st.config.set_vault(path.clone(), &config_path).is_ok() {
                if let Ok(vault) = Vault::open(&path) {
                    st.vault = Some(vault);
                    st.current_folder = None;
                }
            }
            drop(st);
            refresh();
            stack.set_visible_child_name("editor");
        })
    };

    let prompt_folder_dialog: Rc<dyn Fn()> = {
        let window = window.clone();
        let open_vault = Rc::clone(&open_vault_and_go_home);
        let i18n = Rc::clone(&i18n);
        Rc::new(move || {
            let dialog = gtk4::FileDialog::builder()
                .title(i18n.t("dialog.select_vault"))
                .build();
            let open_vault = Rc::clone(&open_vault);
            dialog.select_folder(Some(&window), None::<&gtk4::gio::Cancellable>, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        open_vault(path);
                    }
                }
            });
        })
    };

    // DropTargets on empty zones and card to move notes back to vault root
    for target_widget in [
        root_empty_zone.upcast_ref::<gtk4::Widget>(),
        home_card.upcast_ref::<gtk4::Widget>(),
        sidebar_empty_zone.upcast_ref::<gtk4::Widget>(),
    ] {
        let drop = gtk4::DropTarget::new(
            gtk4::glib::Type::STRING,
            gtk4::gdk::DragAction::MOVE,
        );
        let state_z = Rc::clone(&state);
        let refresh_z = Rc::clone(&refresh_lists_impl);
        drop.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_z.borrow().vault {
                    if let Ok(mut n) = vault.load_note(&note_id) {
                        if n.folder_id.is_some() {
                            n.folder_id = None;
                            n.updated_at = now_unix();
                            let _ = vault.save_note(&n);
                        }
                    }
                }
                refresh_z();
                return true;
            }
            false
        });
        target_widget.add_controller(drop);
    }

    // --- Signals ---
    {
        let state = Rc::clone(&state);
        let app_c = app.clone();
        let window_c = window.clone();
        lang_dropdown.connect_selected_notify(move |dd| {
            let code = if dd.selected() == 1 { "pt-BR" } else { "en" };
            let changed = {
                let mut st = state.borrow_mut();
                if st.config.language != code {
                    let config_path = st.config_path.clone();
                    let _ = st.config.set_language(code, &config_path);
                    true
                } else {
                    false
                }
            };
            if changed {
                let app_reload = app_c.clone();
                let win_old = window_c.clone();
                gtk4::glib::idle_add_local_once(move || {
                    build_ui_at(&app_reload, Some("settings"));
                    win_old.close();
                });
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let refresh = Rc::clone(&refresh_lists_impl);
        home_back_folder_btn.connect_clicked(move |_| {
            state.borrow_mut().current_folder = None;
            refresh();
        });
    }
    {
        let open_vault = Rc::clone(&open_vault_and_go_home);
        ob_default_btn.connect_clicked(move |_| {
            if let Some(path) = AppConfig::default_vault_path() {
                open_vault(path);
            }
        });
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        ob_choose_btn.connect_clicked(move |_| prompt());
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        change_vault_btn.connect_clicked(move |_| prompt());
    }
    {
        let stack = stack.clone();
        home_settings_btn.connect_clicked(move |_| {
            stack.set_visible_child_name("settings");
        });
    }
    {
        let stack = stack.clone();
        home_switch_vault_btn.connect_clicked(move |_| {
            stack.set_visible_child_name("settings");
        });
    }
    {
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        settings_back_btn.connect_clicked(move |_| {
            refresh();
            stack.set_visible_child_name("editor");
        });
    }
    {
        let prompt = Rc::clone(&prompt_folder_dialog);
        sidebar_switch_vault_btn.connect_clicked(move |_| prompt());
    }
    {
        let stack = stack.clone();
        sidebar_settings_btn.connect_clicked(move |_| {
            stack.set_visible_child_name("settings");
        });
    }

    let open_create_modal: Rc<dyn Fn(bool)> = {
        let state = Rc::clone(&state);
        let window = window.clone();
        let stack = stack.clone();
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);

        Rc::new(move |is_note: bool| {
            let dialog_title = if is_note {
                i18n.t("home.new_note")
            } else {
                i18n.t("home.new_folder")
            };
            let prompt_text = if is_note {
                i18n.t("dialog.new_note_prompt")
            } else {
                i18n.t("dialog.new_folder_prompt")
            };
            let default_name = if is_note {
                i18n.t("editor.untitled_note").to_string()
            } else {
                i18n.t("dialog.default_folder_name").to_string()
            };

            let dialog = gtk4::Window::builder()
                .title(dialog_title)
                .transient_for(&window)
                .modal(true)
                .default_width(340)
                .resizable(false)
                .build();

            let vbox = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .spacing(12)
                .margin_top(18)
                .margin_bottom(18)
                .margin_start(18)
                .margin_end(18)
                .build();

            let prompt_label = gtk4::Label::builder()
                .label(prompt_text)
                .xalign(0.0)
                .build();

            let name_entry = gtk4::Entry::builder()
                .text(&default_name)
                .placeholder_text(i18n.t("dialog.item_name_placeholder"))
                .build();
            name_entry.select_region(0, -1);

            let create_btn = gtk4::Button::builder()
                .label(i18n.t("dialog.create"))
                .css_classes(["suggested-action"])
                .build();

            {
                let state_c = Rc::clone(&state);
                let stack_c = stack.clone();
                let title_c = editor_title_entry.clone();
                let buf_c = editor_buffer.clone();
                let refresh_c = Rc::clone(&refresh);
                let dialog_c = dialog.clone();
                let entry_c = name_entry.clone();
                let def_name = default_name;

                create_btn.connect_clicked(move |_| {
                    let raw_name = entry_c.text().trim().to_string();
                    let final_name = if raw_name.is_empty() {
                        def_name.clone()
                    } else {
                        raw_name
                    };

                    if is_note {
                        let mut note = Note::new(&final_name, now_unix());
                        {
                            let mut st = state_c.borrow_mut();
                            note.folder_id = st.current_folder.clone();
                            if let Some(ref vault) = st.vault {
                                let _ = vault.save_note(&note);
                            }
                            st.active_note = Some(note.clone());
                        }
                        title_c.set_text(&note.title);
                        buf_c.set_text("");
                        refresh_c();
                        stack_c.set_visible_child_name("editor");
                    } else {
                        let st = state_c.borrow();
                        if let Some(ref vault) = st.vault {
                            let _ = vault.create_folder(&final_name, st.current_folder.clone(), now_unix());
                        }
                        drop(st);
                        refresh_c();
                    }

                    dialog_c.close();
                });
            }

            let create_btn_enter = create_btn.clone();
            name_entry.connect_activate(move |_| {
                create_btn_enter.emit_clicked();
            });

            {
                let dialog_esc = dialog.clone();
                let key_ctrl = gtk4::EventControllerKey::new();
                key_ctrl.connect_key_pressed(move |_, key, _, _| {
                    if key == gtk4::gdk::Key::Escape {
                        dialog_esc.close();
                        return gtk4::glib::Propagation::Stop;
                    }
                    gtk4::glib::Propagation::Proceed
                });
                dialog.add_controller(key_ctrl);
            }

            vbox.append(&prompt_label);
            vbox.append(&name_entry);
            vbox.append(&create_btn);
            dialog.set_child(Some(&vbox));
            dialog.present();
            name_entry.grab_focus();
        })
    };

    {
        let open = Rc::clone(&open_create_modal);
        home_plus_btn.connect_clicked(move |_| open(true));
    }
    {
        let open = Rc::clone(&open_create_modal);
        sidebar_new_note_btn.connect_clicked(move |_| open(true));
    }
    {
        let open = Rc::clone(&open_create_modal);
        sidebar_new_folder_btn.connect_clicked(move |_| open(false));
    }

    {
        let state = Rc::clone(&state);
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);

        save_btn.connect_clicked(move |_| {
            let title = editor_title_entry.text().to_string();
            let (start, end) = editor_buffer.bounds();
            let body = editor_buffer.text(&start, &end, false).to_string();

            {
                let mut st = state.borrow_mut();
                let mut updated = None;
                if let Some(ref mut note) = st.active_note {
                    note.title = if title.trim().is_empty() {
                        i18n.t("editor.untitled_note").to_string()
                    } else {
                        title
                    };
                    note.blocks = plain_text_to_blocks(&body);
                    note.updated_at = now_unix();
                    updated = Some(note.clone());
                }
                if let (Some(vault), Some(note)) = (st.vault.as_ref(), updated.as_ref()) {
                    let _ = vault.save_note(note);
                }
            }
            refresh();
        });
    }


    // --- Global Keyboard Shortcuts (Esc, F2, Delete, Ctrl+N, Ctrl+Shift+N) ---
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let state_k = Rc::clone(&state);
        let stack_k = stack.clone();
        let open_create_k = Rc::clone(&open_create_modal);
        let refresh_k = Rc::clone(&refresh_lists_impl);
        let window_k = window.clone();
        let title_entry_k = editor_title_entry.clone();
        let buffer_k = editor_buffer.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            // Não intercepta digitação quando o foco está em um Entry ou TextView
            let in_text_input = gtk4::prelude::GtkWindowExt::focus(&window_k)
                .map(|w| w.is::<gtk4::Entry>() || w.is::<gtk4::TextView>())
                .unwrap_or(false);

            // Esc: volta das Configurações para o Editor
            if key == gtk4::gdk::Key::Escape {
                if stack_k.visible_child_name().as_deref() == Some("settings") {
                    refresh_k();
                    stack_k.set_visible_child_name("editor");
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }

            let shortcuts = state_k.borrow().config.shortcuts.clone();

            // Nova nota / Nova pasta funcionam mesmo com foco no editor (pois usam Ctrl)
            if key_matches_shortcut(key, mods, &shortcuts.new_note) {
                open_create_k(true);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.new_folder) {
                open_create_k(false);
                return gtk4::glib::Propagation::Stop;
            }

            // Delete e F2 só agem fora de campos de texto
            if in_text_input {
                return gtk4::glib::Propagation::Proceed;
            }

            if key_matches_shortcut(key, mods, &shortcuts.delete) {
                let active_id = state_k.borrow().active_note.as_ref().map(|n| n.id.clone());
                if let Some(nid) = active_id {
                    let mut st = state_k.borrow_mut();
                    if let Some(ref vault) = st.vault {
                        let _ = vault.trash_note(&nid, now_unix());
                    }
                    st.active_note = None;
                    drop(st);
                    title_entry_k.set_text("");
                    buffer_k.set_text("");
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
            }

            if key_matches_shortcut(key, mods, &shortcuts.rename) {
                let target = {
                    let st = state_k.borrow();
                    st.active_note.as_ref().and_then(|note| {
                        st.sidebar_note_rows
                            .get(&note.id)
                            .map(|row| (note.id.clone(), note.title.clone(), row.clone()))
                    })
                };
                if let Some((nid, current_title, row_n)) = target {
                    let state_r = Rc::clone(&state_k);
                    let refresh_r = Rc::clone(&refresh_k);
                    let te_r = title_entry_k.clone();
                    start_inline_rename(
                        &row_n,
                        &current_title,
                        move |new_title| {
                            let mut st = state_r.borrow_mut();
                            let mut updated = None;
                            if let Some(ref vault) = st.vault {
                                if let Ok(mut n) = vault.load_note(&nid) {
                                    n.title = new_title.clone();
                                    n.updated_at = now_unix();
                                    let _ = vault.save_note(&n);
                                    updated = Some(n);
                                }
                            }
                            if let Some(ref u) = updated {
                                if st.active_note.as_ref().map(|a| a.id.as_str())
                                    == Some(u.id.as_str())
                                {
                                    st.active_note = Some(u.clone());
                                    te_r.set_text(&u.title);
                                }
                            }
                            drop(st);
                            refresh_r();
                        },
                        {
                            let refresh_cancel = Rc::clone(&refresh_k);
                            move || {
                                refresh_cancel();
                            }
                        },
                    );
                    return gtk4::glib::Propagation::Stop;
                }
            }

            gtk4::glib::Propagation::Proceed
        });

        window.add_controller(key_ctrl);
    }

    if state.borrow().vault.is_some() {
        refresh_lists_impl();
        stack.set_visible_child_name(initial_page.unwrap_or("editor"));
    } else {
        stack.set_visible_child_name("onboarding");
    }

    window.present();
}
