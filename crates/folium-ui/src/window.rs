use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use folium_core::{AppConfig, Block, Folder, Note, Span, TextAlign, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;

/// Shared mutable UI state holding config, active vault, tree state, and current note.
struct AppState {
    config: AppConfig,
    config_path: PathBuf,
    vault: Option<Vault>,
    active_note: Option<Note>,
    current_folder: Option<String>,
    expanded_folders: HashSet<String>,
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
    refresh_self: &Rc<RefCell<Option<Rc<dyn Fn()>>>>,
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

        let rename_btn = gtk4::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text(state.borrow().i18n.t("note.rename_tooltip"))
            .css_classes(["flat", "circular"])
            .valign(gtk4::Align::Center)
            .build();

        let rename_note_id = note.id.clone();
        let rename_current_title = note.title.clone();
        let window_r = window.clone();
        let state_r = Rc::clone(state);
        let refresh_r = Rc::clone(refresh_self);
        let title_entry_r = editor_title_entry.clone();
        rename_btn.connect_clicked(move |_| {
            let i18n = Rc::clone(&state_r.borrow().i18n);
            let dialog = gtk4::Window::builder()
                .title(i18n.t("dialog.rename_note_title"))
                .transient_for(&window_r)
                .modal(true)
                .default_width(320)
                .build();

            let vbox = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .spacing(12)
                .margin_top(16)
                .margin_bottom(16)
                .margin_start(16)
                .margin_end(16)
                .build();

            let entry = gtk4::Entry::builder()
                .text(&rename_current_title)
                .build();
            let confirm_btn = gtk4::Button::builder()
                .label(i18n.t("dialog.rename_save"))
                .css_classes(["suggested-action"])
                .build();

            let state_c = Rc::clone(&state_r);
            let refresh_c = Rc::clone(&refresh_r);
            let dialog_c = dialog.clone();
            let entry_c = entry.clone();
            let nid = rename_note_id.clone();
            let te_c = title_entry_r.clone();
            confirm_btn.connect_clicked(move |_| {
                let new_title = entry_c.text().trim().to_string();
                if !new_title.is_empty() {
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
                }
                dialog_c.close();
            });

            let confirm_btn_enter = confirm_btn.clone();
            entry.connect_activate(move |_| {
                confirm_btn_enter.emit_clicked();
            });

            vbox.append(&entry);
            vbox.append(&confirm_btn);
            dialog.set_child(Some(&vbox));
            dialog.present();
        });
        row.add_suffix(&rename_btn);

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
    let sidebar_header = adw::HeaderBar::new();
    let sidebar_home_btn = gtk4::Button::builder()
        .icon_name("go-home-symbolic")
        .tooltip_text(i18n.t("editor.home"))
        .build();
    let sidebar_new_btn = gtk4::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text(i18n.t("editor.new_note"))
        .build();
    sidebar_header.pack_start(&sidebar_home_btn);
    sidebar_header.pack_end(&sidebar_new_btn);
    sidebar_toolbar.add_top_bar(&sidebar_header);
    sidebar_toolbar.set_content(Some(&sidebar_scroll));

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
        .build();

    let toolbar_placeholder_label = gtk4::Label::builder()
        .label(i18n.t("editor.toolbar_placeholder"))
        .css_classes(["dim-label", "caption"])
        .build();
    editor_toolbar_slot.append(&toolbar_placeholder_label);

    editor_topbar.append(&editor_title_entry);
    editor_topbar.append(&topbar_sep);
    editor_topbar.append(&editor_toolbar_slot);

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

    // --- 4. Settings View ---
    let settings_toolbar = adw::ToolbarView::new();
    let settings_header = adw::HeaderBar::new();
    let settings_back_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("settings.back"))
        .build();
    settings_header.pack_start(&settings_back_btn);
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

    let settings_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    settings_box.append(
        &gtk4::Label::builder()
            .label(i18n.t("settings.active_vault"))
            .css_classes(["title-4"])
            .xalign(0.0)
            .build(),
    );
    settings_box.append(&vault_path_label);
    settings_box.append(&change_vault_btn);

    settings_box.append(&gtk4::Separator::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .margin_top(12)
        .margin_bottom(12)
        .build());

    settings_box.append(
        &gtk4::Label::builder()
            .label(i18n.t("settings.language"))
            .css_classes(["title-4"])
            .xalign(0.0)
            .build(),
    );

    let lang_dropdown = gtk4::DropDown::from_strings(&["English", "Português (Brasil)"]);
    lang_dropdown.set_halign(gtk4::Align::Start);
    let current_lang_idx = if state.borrow().config.language.starts_with("pt") { 1 } else { 0 };
    lang_dropdown.set_selected(current_lang_idx);
    settings_box.append(&lang_dropdown);

    let lang_hint_label = gtk4::Label::builder()
        .label(i18n.t("settings.language_restart_hint"))
        .css_classes(["dim-label", "caption"])
        .xalign(0.0)
        .visible(false)
        .build();
    settings_box.append(&lang_hint_label);

    let settings_clamp = adw::Clamp::builder()
        .maximum_size(600)
        .child(&settings_box)
        .build();
    settings_toolbar.set_content(Some(&settings_clamp));
    stack.add_named(&settings_toolbar, Some("settings"));

    window.set_content(Some(&stack));

    // --- Refresh Helpers ---
    let refresh_lists: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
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
            stack.set_visible_child_name("home");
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
            stack.set_visible_child_name("home");
        });
    }
    {
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        sidebar_home_btn.connect_clicked(move |_| {
            refresh();
            stack.set_visible_child_name("home");
        });
    }

    let open_create_modal: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        let window = window.clone();
        let stack = stack.clone();
        let editor_title_entry = editor_title_entry.clone();
        let editor_buffer = editor_buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);

        Rc::new(move || {
            let dialog = gtk4::Window::builder()
                .title(i18n.t("dialog.create_item_title"))
                .transient_for(&window)
                .modal(true)
                .default_width(360)
                .resizable(false)
                .build();

            let vbox = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .spacing(16)
                .margin_top(20)
                .margin_bottom(20)
                .margin_start(20)
                .margin_end(20)
                .build();

            // Dois cards lado a lado: Nota (File) e Pasta (Directory)
            let cards_row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(12)
                .homogeneous(true)
                .build();

            let make_card_content = |icon_name: &str, label_text: &str| {
                let b = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .spacing(6)
                    .halign(gtk4::Align::Center)
                    .valign(gtk4::Align::Center)
                    .margin_top(12)
                    .margin_bottom(12)
                    .margin_start(12)
                    .margin_end(12)
                    .build();
                b.append(&gtk4::Image::builder().icon_name(icon_name).pixel_size(24).build());
                b.append(&gtk4::Label::new(Some(label_text)));
                b
            };

            let note_card_btn = gtk4::ToggleButton::builder()
                .active(true)
                .css_classes(["card", "suggested-action"])
                .child(&make_card_content("text-x-generic-symbolic", i18n.t("dialog.type_note")))
                .build();

            let folder_card_btn = gtk4::ToggleButton::builder()
                .group(&note_card_btn)
                .css_classes(["card"])
                .child(&make_card_content("folder-symbolic", i18n.t("dialog.type_folder")))
                .build();

            cards_row.append(&note_card_btn);
            cards_row.append(&folder_card_btn);

            let default_note = i18n.t("editor.untitled_note").to_string();
            let default_folder = i18n.t("dialog.default_folder_name").to_string();

            let name_entry = gtk4::Entry::builder()
                .text(&default_note)
                .placeholder_text(i18n.t("dialog.item_name_placeholder"))
                .build();
            name_entry.select_region(0, -1);

            let create_btn = gtk4::Button::builder()
                .label(i18n.t("dialog.create"))
                .css_classes(["suggested-action"])
                .build();

            // Destaca o card selecionado e troca o nome default se o usuário não alterou
            {
                let note_btn_c = note_card_btn.clone();
                let folder_btn_c = folder_card_btn.clone();
                let entry_c = name_entry.clone();
                let def_n = default_note.clone();
                let def_f = default_folder.clone();
                note_card_btn.connect_toggled(move |btn| {
                    if btn.is_active() {
                        note_btn_c.add_css_class("suggested-action");
                        folder_btn_c.remove_css_class("suggested-action");
                        if entry_c.text().as_str() == def_f || entry_c.text().trim().is_empty() {
                            entry_c.set_text(&def_n);
                            entry_c.select_region(0, -1);
                        }
                    }
                });
            }
            {
                let note_btn_c = note_card_btn.clone();
                let folder_btn_c = folder_card_btn.clone();
                let entry_c = name_entry.clone();
                let def_n = default_note.clone();
                let def_f = default_folder.clone();
                folder_card_btn.connect_toggled(move |btn| {
                    if btn.is_active() {
                        folder_btn_c.add_css_class("suggested-action");
                        note_btn_c.remove_css_class("suggested-action");
                        if entry_c.text().as_str() == def_n || entry_c.text().trim().is_empty() {
                            entry_c.set_text(&def_f);
                            entry_c.select_region(0, -1);
                        }
                    }
                });
            }

            // Ação de criar (botão ou Enter)
            {
                let state_c = Rc::clone(&state);
                let stack_c = stack.clone();
                let title_c = editor_title_entry.clone();
                let buf_c = editor_buffer.clone();
                let refresh_c = Rc::clone(&refresh);
                let dialog_c = dialog.clone();
                let entry_c = name_entry.clone();
                let is_note_btn = note_card_btn.clone();
                let def_n = default_note;
                let def_f = default_folder;

                create_btn.connect_clicked(move |_| {
                    let is_note = is_note_btn.is_active();
                    let raw_name = entry_c.text().trim().to_string();
                    let final_name = if raw_name.is_empty() {
                        if is_note { def_n.clone() } else { def_f.clone() }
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

            vbox.append(&cards_row);
            vbox.append(&name_entry);
            vbox.append(&create_btn);
            dialog.set_child(Some(&vbox));
            dialog.present();
            name_entry.grab_focus();
        })
    };

    {
        let open = Rc::clone(&open_create_modal);
        home_plus_btn.connect_clicked(move |_| open());
    }
    {
        let open = Rc::clone(&open_create_modal);
        sidebar_new_btn.connect_clicked(move |_| open());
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

    if state.borrow().vault.is_some() {
        refresh_lists_impl();
        stack.set_visible_child_name(initial_page.unwrap_or("home"));
    } else {
        stack.set_visible_child_name("onboarding");
    }

    window.present();
}
