use crate::buffer_adapter;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use folium_core::{AppConfig, Folder, Note, SidebarSize, SortOrder, ThemeMode, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;
use crate::shortcuts::key_matches_shortcut;
use crate::state::{AppState, RefreshCallback, now_unix};
use crate::ui::editor::{build_editor_view, install_editor_css};
use crate::ui::settings::build_settings_view;
use crate::ui::sidebar::{handle_note_drop, populate_tree_level, start_inline_rename};
use crate::ui::trash::build_trash_view;

/// Builds the main application window with onboarding, editor, trash, and settings views.
pub fn build_ui(app: &adw::Application) {
    build_ui_at(app, None);
}

fn build_ui_at(app: &adw::Application, initial_page: Option<&str>) {
    let config_path =
        AppConfig::default_config_path().unwrap_or_else(|| PathBuf::from(".folium-config.json"));
    let config = AppConfig::load_from(&config_path).unwrap_or_default();
    let adw_scheme = match config.theme {
        ThemeMode::System => adw::ColorScheme::Default,
        ThemeMode::Light => adw::ColorScheme::ForceLight,
        ThemeMode::Dark => adw::ColorScheme::ForceDark,
    };
    adw::StyleManager::default().set_color_scheme(adw_scheme);
    let i18n = Rc::new(I18n::load(&config.language));
    let initial_vault = config.vault_path.as_ref().and_then(|p| Vault::open(p).ok());

    let state = Rc::new(RefCell::new(AppState {
        config,
        config_path,
        vault: initial_vault,
        active_note: None,
        current_folder: None,
        selected_folder_id: None,
        hovered_item: None,
        expanded_folders: HashSet::new(),
        sidebar_note_rows: HashMap::new(),
        sidebar_folder_rows: HashMap::new(),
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

    // Onboarding view.
    let onboarding_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .spacing(16)
        .margin_top(32)
        .margin_bottom(48)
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

    // Collapsible sidebar.
    let split_view = adw::NavigationSplitView::builder()
        .min_sidebar_width(280.0)
        .max_sidebar_width(420.0)
        .sidebar_width_fraction(0.24)
        .build();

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
    let sidebar_header = adw::HeaderBar::builder().show_title(false).build();
    let sidebar_vault_name_label = gtk4::Label::builder()
        .label(i18n.t("app.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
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
        .css_classes(["sidebar-actions"])
        .build();
    let sidebar_search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("sidebar.search_placeholder"))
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
    let sort_popover = gtk4::Popover::new();
    let sidebar_sort_btn = gtk4::MenuButton::builder()
        .icon_name("view-sort-descending-symbolic")
        .tooltip_text(i18n.t("sidebar.sort"))
        .css_classes(["flat"])
        .popover(&sort_popover)
        .build();

    sidebar_actions_row.append(&sidebar_search_entry);
    sidebar_actions_row.append(&sidebar_sort_btn);
    sidebar_actions_row.append(&sidebar_new_note_btn);
    sidebar_actions_row.append(&sidebar_new_folder_btn);

    let top_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    top_bars_size_group.add_widget(&sidebar_actions_row);

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let trash_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    trash_btn_content.append(&gtk4::Image::from_icon_name("user-trash-symbolic"));
    trash_btn_content.append(
        &gtk4::Label::builder()
            .label(i18n.t("sidebar.trash"))
            .xalign(0.0)
            .build(),
    );
    let sidebar_trash_btn = gtk4::Button::builder()
        .child(&trash_btn_content)
        .tooltip_text(i18n.t("sidebar.trash"))
        .css_classes(["flat", "sidebar-trash-btn"])
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .build();

    let sidebar_settings_btn_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .build();
    sidebar_settings_btn_box.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    sidebar_settings_btn_box.append(&gtk4::Label::new(Some(i18n.t("settings.title"))));
    let sidebar_settings_btn = gtk4::Button::builder()
        .child(&sidebar_settings_btn_box)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .tooltip_text(i18n.t("settings.title"))
        .css_classes(["flat", "sidebar-settings-btn"])
        .build();

    let footer_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .build();

    footer_row.append(&sidebar_settings_btn);
    sidebar_footer.append(&footer_row);

    let sidebar_content_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_content_box.append(&sidebar_actions_row);
    sidebar_content_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_trash_btn.set_margin_start(8);
    sidebar_trash_btn.set_margin_end(8);
    sidebar_trash_btn.set_margin_top(6);
    sidebar_trash_btn.set_margin_bottom(2);
    sidebar_trash_btn.set_halign(gtk4::Align::Fill);
    sidebar_trash_btn.set_hexpand(true);
    sidebar_content_box.append(&sidebar_trash_btn);
    sidebar_content_box.append(&sidebar_scroll);
    sidebar_content_box.add_css_class("folium-sidebar");
    sidebar_content_box.append(&sidebar_footer);
    sidebar_toolbar.set_content(Some(&sidebar_content_box));

    let apply_sidebar_size: Rc<dyn Fn(SidebarSize)> = {
        let target = window.clone();
        Rc::new(move |size: SidebarSize| {
            target.remove_css_class("sidebar-compact");
            target.remove_css_class("sidebar-medium");
            target.remove_css_class("sidebar-large");
            let cls = match size {
                SidebarSize::Compact => "sidebar-compact",
                SidebarSize::Medium => "sidebar-medium",
                SidebarSize::Large => "sidebar-large",
            };
            target.add_css_class(cls);
        })
    };
    apply_sidebar_size(state.borrow().config.sidebar_size);

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.sidebar_title"))
        .child(&sidebar_toolbar)
        .build();

    // Content views.
    install_editor_css();
    let editor = build_editor_view(&window, &state, &i18n, &top_bars_size_group);
    editor.sync_shortcut_tooltips(&i18n, &state.borrow().config.shortcuts);
    let bottom_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    bottom_bars_size_group.add_widget(&footer_row);
    bottom_bars_size_group.add_widget(&editor.status_bar);
    let trash_view = build_trash_view(&i18n);
    let refresh_lists: RefreshCallback = Rc::new(RefCell::new(None));
    {
        let rf_c = Rc::clone(&refresh_lists);
        trash_view.search_entry.connect_search_changed(move |_| {
            if let Some(ref f) = *rf_c.borrow() {
                f();
            }
        });
    }
    {
        let st_k = stack.clone();
        trash_view.settings_btn.connect_clicked(move |_| {
            st_k.set_visible_child_name("settings");
        });
    }
    let trash_preview_note_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let trash_expanded_folders: Rc<RefCell<HashSet<String>>> =
        Rc::new(RefCell::new(HashSet::new()));

    {
        let nid_ref = Rc::clone(&trash_preview_note_id);
        let st_c = Rc::clone(&state);
        let rf_c = Rc::clone(&refresh_lists);
        trash_view.preview_restore_btn.connect_clicked(move |_| {
            if let Some(nid) = nid_ref.borrow_mut().take() {
                if let Some(ref vault) = st_c.borrow().vault {
                    let _ = vault.restore_note(&nid, now_unix());
                }
                if let Some(ref f) = *rf_c.borrow() {
                    f();
                }
            }
        });
    }
    {
        let nid_ref = Rc::clone(&trash_preview_note_id);
        let st_c = Rc::clone(&state);
        let rf_c = Rc::clone(&refresh_lists);
        let win_c = window.clone();
        let i18n_c = Rc::clone(&i18n);
        trash_view.preview_delete_btn.connect_clicked(move |_| {
            let Some(nid) = nid_ref.borrow().clone() else {
                return;
            };
            let dlg = adw::MessageDialog::builder()
                .transient_for(&win_c)
                .modal(true)
                .heading(i18n_c.t("trash.confirm_delete_note_heading"))
                .body(i18n_c.t("trash.confirm_delete_note_body"))
                .build();
            dlg.add_response("cancel", i18n_c.t("trash.cancel"));
            dlg.add_response("delete", i18n_c.t("trash.confirm_delete_action"));
            dlg.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            dlg.set_default_response(Some("cancel"));
            dlg.set_close_response("cancel");

            let nid_ref = Rc::clone(&nid_ref);
            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            dlg.connect_response(None, move |_, resp| {
                if resp == "delete" {
                    if let Some(ref vault) = st_c.borrow().vault {
                        let _ = vault.delete_trashed_note(&nid);
                    }
                    *nid_ref.borrow_mut() = None;
                    if let Some(ref f) = *rf_c.borrow() {
                        f();
                    }
                }
            });
            dlg.present();
        });
    }

    let welcome_toolbar = adw::ToolbarView::new();
    let welcome_header = adw::HeaderBar::builder().show_title(false).build();
    welcome_toolbar.add_top_bar(&welcome_header);
    let welcome_page = adw::StatusPage::builder()
        .icon_name("document-edit-symbolic")
        .title(i18n.t("welcome.title"))
        .description(i18n.t("welcome.desc"))
        .build();
    welcome_toolbar.set_content(Some(&welcome_page));

    let content_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .build();
    content_stack.add_named(&welcome_toolbar, Some("welcome"));
    content_stack.add_named(&editor.toolbar, Some("editor"));
    content_stack.set_visible_child_name("welcome");

    let content_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.title"))
        .child(&content_stack)
        .build();

    split_view.set_sidebar(Some(&sidebar_page));
    split_view.set_content(Some(&content_page));
    stack.add_named(&split_view, Some("editor"));

    let settings_split_holder: Rc<RefCell<Option<adw::OverlaySplitView>>> =
        Rc::new(RefCell::new(None));
    let trash_split_holder: Rc<RefCell<Option<adw::NavigationSplitView>>> =
        Rc::new(RefCell::new(None));
    let apply_sidebar_width: Rc<dyn Fn(i32)> = {
        let split_main = split_view.clone();
        let settings_holder = Rc::clone(&settings_split_holder);
        let trash_holder = Rc::clone(&trash_split_holder);
        Rc::new(move |width: i32| {
            let w = width.clamp(240, 480) as f64;
            split_main.set_min_sidebar_width(w);
            split_main.set_max_sidebar_width(w);
            split_main.set_sidebar_width_fraction(0.0);
            if let Some(ref t_split) = *trash_holder.borrow() {
                t_split.set_min_sidebar_width(w);
                t_split.set_max_sidebar_width(w);
            }
            if let Some(ref s_split) = *settings_holder.borrow() {
                s_split.set_min_sidebar_width(w);
                s_split.set_max_sidebar_width(w);
                s_split.set_sidebar_width_fraction(0.0);
            }
        })
    };
    apply_sidebar_width(state.borrow().config.sidebar_width);

    let settings = build_settings_view(
        &window,
        &state,
        &i18n,
        &editor,
        Rc::clone(&apply_sidebar_size),
        Rc::clone(&apply_sidebar_width),
    );
    stack.add_named(&trash_view.toolbar, Some("trash"));
    stack.add_named(&settings.toolbar, Some("settings"));
    window.set_content(Some(&stack));

    // Refresh sidebar tree and trash view.
    let refresh_lists_impl: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        let refresh_self = Rc::clone(&refresh_lists);
        let sidebar_list = sidebar_list.clone();
        let sidebar_search_entry = sidebar_search_entry.clone();
        let trash_list = trash_view.list.clone();
        let trash_search_entry = trash_view.search_entry.clone();
        let tp_stack = trash_view.preview_stack.clone();
        let tp_title = trash_view.preview_title.clone();
        let tp_meta = trash_view.preview_meta.clone();
        let tp_buffer = trash_view.preview_buffer.clone();
        let tp_nid = Rc::clone(&trash_preview_note_id);
        let t_exp = Rc::clone(&trash_expanded_folders);
        let content_stack = content_stack.clone();
        let stack = stack.clone();
        let editor_title_entry = editor.title_entry.clone();
        let editor_buffer = editor.buffer.clone();
        let vault_path_label = settings.vault_path_label.clone();
        let sidebar_vault_name_label = sidebar_vault_name_label.clone();
        let window = window.clone();

        Rc::new(move || {
            while let Some(child) = sidebar_list.first_child() {
                sidebar_list.remove(&child);
            }
            while let Some(child) = trash_list.first_child() {
                trash_list.remove(&child);
            }
            {
                let mut st = state.borrow_mut();
                st.sidebar_note_rows.clear();
                st.sidebar_folder_rows.clear();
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
                let mut notes = st
                    .vault
                    .as_ref()
                    .and_then(|v| match v.list_notes() {
                        Ok(list) => Some(list),
                        Err(err) => {
                            eprintln!("Failed to list vault notes: {err}");
                            None
                        }
                    })
                    .unwrap_or_default();
                match st.config.sort_order {
                    SortOrder::UpdatedDesc => {
                        notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at))
                    }
                    SortOrder::AccessedDesc => notes.sort_by(|a, b| {
                        b.last_accessed_at
                            .unwrap_or(b.updated_at)
                            .cmp(&a.last_accessed_at.unwrap_or(a.updated_at))
                    }),
                    SortOrder::CreatedDesc => {
                        notes.sort_by_key(|a| std::cmp::Reverse(a.created_at))
                    }
                    SortOrder::NameAsc => notes.sort_by_key(|a| a.title.to_lowercase()),
                    SortOrder::NameDesc => {
                        notes.sort_by_key(|a| std::cmp::Reverse(a.title.to_lowercase()))
                    }
                }
                let mut folders: Vec<Folder> = st
                    .vault
                    .as_ref()
                    .and_then(|v| match v.load_folders() {
                        Ok(list) => Some(list),
                        Err(err) => {
                            eprintln!("Failed to load vault folders: {err}");
                            None
                        }
                    })
                    .unwrap_or_default();
                match st.config.sort_order {
                    SortOrder::NameAsc => {
                        folders.sort_by_key(|f| f.name.to_lowercase());
                    }
                    SortOrder::NameDesc => {
                        folders.sort_by_key(|f| std::cmp::Reverse(f.name.to_lowercase()));
                    }
                    SortOrder::UpdatedDesc | SortOrder::AccessedDesc | SortOrder::CreatedDesc => {
                        folders.sort_by_key(|f| std::cmp::Reverse(f.created_at));
                    }
                }
                let active = st.active_note.as_ref().map(|n| n.id.clone());
                let cur_folder = st.current_folder.clone();
                let expanded = st.expanded_folders.clone();
                (
                    notes,
                    folders,
                    active,
                    cur_folder,
                    v_name,
                    expanded,
                    Rc::clone(&st.i18n),
                )
            };

            if current_folder.is_none() {
                sidebar_vault_name_label.set_label(&vault_name);
            }

            let (mut trashed_folders, mut trashed_notes) = {
                let st = state.borrow();
                let tf = st
                    .vault
                    .as_ref()
                    .and_then(|v| match v.list_trashed_folders() {
                        Ok(list) => Some(list),
                        Err(err) => {
                            eprintln!("Failed to list trashed folders: {err}");
                            None
                        }
                    })
                    .unwrap_or_default();
                let tn = st
                    .vault
                    .as_ref()
                    .and_then(|v| match v.list_trashed_notes() {
                        Ok(list) => Some(list),
                        Err(err) => {
                            eprintln!("Failed to list trashed notes: {err}");
                            None
                        }
                    })
                    .unwrap_or_default();
                (tf, tn)
            };

            let make_trash_guides = |depth: i32| -> gtk4::Box {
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
            };

            let make_trash_note_row = |note: &Note, depth: i32| -> adw::ActionRow {
                let row = adw::ActionRow::builder()
                    .title(&note.title)
                    .activatable(true)
                    .focusable(false)
                    .build();

                let prefix_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(6)
                    .build();
                prefix_box.append(&make_trash_guides(depth));
                prefix_box.append(&gtk4::Image::from_icon_name("text-x-generic-symbolic"));
                row.add_prefix(&prefix_box);

                let actions_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(6)
                    .valign(gtk4::Align::Center)
                    .build();

                let restore_btn = gtk4::Button::builder()
                    .label(i18n.t("trash.restore"))
                    .css_classes(["flat"])
                    .build();
                let del_perm_btn = gtk4::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(i18n.t("trash.delete_perm"))
                    .css_classes(["flat", "destructive-action"])
                    .build();

                {
                    let nid = note.id.clone();
                    let st_c = Rc::clone(&state);
                    let rf_c = Rc::clone(&refresh_self);
                    restore_btn.connect_clicked(move |_| {
                        if let Some(ref vault) = st_c.borrow().vault {
                            let _ = vault.restore_note(&nid, now_unix());
                        }
                        if let Some(ref f) = *rf_c.borrow() {
                            f();
                        }
                    });
                }
                {
                    let nid = note.id.clone();
                    let st_c = Rc::clone(&state);
                    let rf_c = Rc::clone(&refresh_self);
                    let win_c = window.clone();
                    let i18n_c = Rc::clone(&i18n);
                    del_perm_btn.connect_clicked(move |_| {
                        let dlg = adw::MessageDialog::builder()
                            .transient_for(&win_c)
                            .modal(true)
                            .heading(i18n_c.t("trash.confirm_delete_note_heading"))
                            .body(i18n_c.t("trash.confirm_delete_note_body"))
                            .build();
                        dlg.add_response("cancel", i18n_c.t("trash.cancel"));
                        dlg.add_response("delete", i18n_c.t("trash.confirm_delete_action"));
                        dlg.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
                        dlg.set_default_response(Some("cancel"));
                        dlg.set_close_response("cancel");

                        let nid = nid.clone();
                        let st_c = Rc::clone(&st_c);
                        let rf_c = Rc::clone(&rf_c);
                        dlg.connect_response(None, move |_, resp| {
                            if resp == "delete" {
                                if let Some(ref vault) = st_c.borrow().vault {
                                    let _ = vault.delete_trashed_note(&nid);
                                }
                                if let Some(ref f) = *rf_c.borrow() {
                                    f();
                                }
                            }
                        });
                        dlg.present();
                    });
                }

                actions_box.append(&restore_btn);
                actions_box.append(&del_perm_btn);
                row.add_suffix(&actions_box);

                {
                    let note_preview = note.clone();
                    let tp_stack = tp_stack.clone();
                    let tp_title = tp_title.clone();
                    let tp_meta = tp_meta.clone();
                    let tp_buffer = tp_buffer.clone();
                    let tp_nid = Rc::clone(&tp_nid);
                    let i18n_p = Rc::clone(&i18n);
                    row.connect_activated(move |_| {
                        *tp_nid.borrow_mut() = Some(note_preview.id.clone());
                        tp_title.set_label(&note_preview.title);
                        let del_ts = note_preview.deleted_at.unwrap_or(note_preview.updated_at);
                        let date_str = gtk4::glib::DateTime::from_unix_local(del_ts)
                            .and_then(|dt| dt.format("%d/%m/%Y %H:%M"))
                            .map(|s| s.to_string())
                            .unwrap_or_else(|_| del_ts.to_string());
                        tp_meta.set_label(&format!(
                            "{}: {} • {}",
                            i18n_p.t("trash.preview_deleted_at"),
                            date_str,
                            i18n_p.t("trash.preview_readonly")
                        ));
                        buffer_adapter::load_blocks_into_buffer(&tp_buffer, &note_preview.blocks);
                        tp_stack.set_visible_child_name("preview");
                    });
                }
                row
            };

            if trashed_folders.is_empty() && trashed_notes.is_empty() {
                *tp_nid.borrow_mut() = None;
                tp_stack.set_visible_child_name("empty");
                trash_list.append(
                    &adw::ActionRow::builder()
                        .title(i18n.t("trash.empty_title"))
                        .subtitle(i18n.t("trash.empty_subtitle"))
                        .build(),
                );
            } else {
                let trash_sort_order = state.borrow().config.sort_order;
                match trash_sort_order {
                    SortOrder::UpdatedDesc => {
                        trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
                    }
                    SortOrder::AccessedDesc => {
                        trashed_notes.sort_by(|a, b| {
                            b.last_accessed_at
                                .unwrap_or(b.updated_at)
                                .cmp(&a.last_accessed_at.unwrap_or(a.updated_at))
                        });
                    }
                    SortOrder::CreatedDesc => {
                        trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.created_at));
                    }
                    SortOrder::NameAsc => {
                        trashed_notes.sort_by_key(|a| a.title.to_lowercase());
                    }
                    SortOrder::NameDesc => {
                        trashed_notes.sort_by_key(|a| std::cmp::Reverse(a.title.to_lowercase()));
                    }
                }
                match trash_sort_order {
                    SortOrder::NameAsc => {
                        trashed_folders.sort_by_key(|f| f.name.to_lowercase());
                    }
                    SortOrder::NameDesc => {
                        trashed_folders.sort_by_key(|f| std::cmp::Reverse(f.name.to_lowercase()));
                    }
                    SortOrder::UpdatedDesc | SortOrder::AccessedDesc | SortOrder::CreatedDesc => {
                        trashed_folders.sort_by_key(|f| std::cmp::Reverse(f.created_at));
                    }
                }
                let trashed_folder_ids: Vec<&str> =
                    trashed_folders.iter().map(|f| f.id.as_str()).collect();

                #[allow(clippy::too_many_arguments, clippy::type_complexity)]
                fn append_trashed_folder_tree(
                    parent_id: Option<&str>,
                    depth: i32,
                    trashed_folders: &[Folder],
                    trashed_notes: &[Note],
                    trashed_folder_ids: &[&str],
                    trash_query: &str,
                    trash_list: &gtk4::ListBox,
                    t_exp: &Rc<RefCell<HashSet<String>>>,
                    state: &Rc<RefCell<AppState>>,
                    refresh_self: &Rc<RefCell<Option<Rc<dyn Fn()>>>>,
                    window: &adw::ApplicationWindow,
                    i18n: &Rc<I18n>,
                    make_trash_guides: &dyn Fn(i32) -> gtk4::Box,
                    make_trash_note_row: &dyn Fn(&Note, i32) -> adw::ActionRow,
                ) {
                    let children: Vec<&Folder> = trashed_folders
                        .iter()
                        .filter(|f| match parent_id {
                            None => match f.parent_id.as_deref() {
                                None => true,
                                Some(pid) => !trashed_folder_ids.contains(&pid),
                            },
                            Some(pid) => f.parent_id.as_deref() == Some(pid),
                        })
                        .collect();

                    fn subtree_matches(
                        fid: &str,
                        trashed_folders: &[Folder],
                        trashed_notes: &[Note],
                        q: &str,
                    ) -> bool {
                        if q.is_empty() {
                            return true;
                        }
                        if let Some(f) = trashed_folders.iter().find(|f| f.id == fid)
                            && f.name.to_lowercase().contains(q)
                        {
                            return true;
                        }
                        if trashed_notes.iter().any(|n| {
                            n.folder_id.as_deref() == Some(fid)
                                && n.title.to_lowercase().contains(q)
                        }) {
                            return true;
                        }
                        trashed_folders
                            .iter()
                            .filter(|f| f.parent_id.as_deref() == Some(fid))
                            .any(|sub| subtree_matches(&sub.id, trashed_folders, trashed_notes, q))
                    }

                    for folder in children {
                        if !subtree_matches(&folder.id, trashed_folders, trashed_notes, trash_query)
                        {
                            continue;
                        }

                        let is_expanded = t_exp.borrow().contains(&folder.id);
                        let row = adw::ActionRow::builder()
                            .title(&folder.name)
                            .activatable(true)
                            .focusable(false)
                            .build();

                        let prefix_box = gtk4::Box::builder()
                            .orientation(gtk4::Orientation::Horizontal)
                            .spacing(6)
                            .build();
                        prefix_box.append(&make_trash_guides(depth));
                        prefix_box.append(&gtk4::Image::from_icon_name(if is_expanded {
                            "pan-down-symbolic"
                        } else {
                            "pan-end-symbolic"
                        }));
                        prefix_box.append(&gtk4::Image::from_icon_name(if is_expanded {
                            "folder-open-symbolic"
                        } else {
                            "folder-symbolic"
                        }));
                        row.add_prefix(&prefix_box);

                        {
                            let fid_toggle = folder.id.clone();
                            let t_exp_c = Rc::clone(t_exp);
                            let rf_c = Rc::clone(refresh_self);
                            row.connect_activated(move |_| {
                                {
                                    let mut set = t_exp_c.borrow_mut();
                                    if set.contains(&fid_toggle) {
                                        set.remove(&fid_toggle);
                                    } else {
                                        set.insert(fid_toggle.clone());
                                    }
                                }
                                if let Some(ref f) = *rf_c.borrow() {
                                    f();
                                }
                            });
                        }

                        let actions_box = gtk4::Box::builder()
                            .orientation(gtk4::Orientation::Horizontal)
                            .spacing(6)
                            .valign(gtk4::Align::Center)
                            .build();

                        let restore_f_btn = gtk4::Button::builder()
                            .label(i18n.t("trash.restore"))
                            .css_classes(["flat"])
                            .build();
                        let del_f_btn = gtk4::Button::builder()
                            .icon_name("user-trash-symbolic")
                            .tooltip_text(i18n.t("trash.delete_perm"))
                            .css_classes(["flat", "destructive-action"])
                            .build();

                        {
                            let fid = folder.id.clone();
                            let st_c = Rc::clone(state);
                            let rf_c = Rc::clone(refresh_self);
                            restore_f_btn.connect_clicked(move |_| {
                                if let Some(ref vault) = st_c.borrow().vault {
                                    let _ = vault.restore_folder(&fid, now_unix());
                                }
                                if let Some(ref f) = *rf_c.borrow() {
                                    f();
                                }
                            });
                        }
                        {
                            let fid = folder.id.clone();
                            let st_c = Rc::clone(state);
                            let rf_c = Rc::clone(refresh_self);
                            let win_c = window.clone();
                            let i18n_c = Rc::clone(i18n);
                            del_f_btn.connect_clicked(move |_| {
                                let dlg = adw::MessageDialog::builder()
                                    .transient_for(&win_c)
                                    .modal(true)
                                    .heading(i18n_c.t("trash.confirm_delete_folder_heading"))
                                    .body(i18n_c.t("trash.confirm_delete_folder_body"))
                                    .build();
                                dlg.add_response("cancel", i18n_c.t("trash.cancel"));
                                dlg.add_response("delete", i18n_c.t("trash.confirm_delete_action"));
                                dlg.set_response_appearance(
                                    "delete",
                                    adw::ResponseAppearance::Destructive,
                                );
                                dlg.set_default_response(Some("cancel"));
                                dlg.set_close_response("cancel");

                                let fid = fid.clone();
                                let st_c = Rc::clone(&st_c);
                                let rf_c = Rc::clone(&rf_c);
                                dlg.connect_response(None, move |_, resp| {
                                    if resp == "delete" {
                                        if let Some(ref vault) = st_c.borrow().vault {
                                            let _ = vault.delete_trashed_folder(&fid);
                                        }
                                        if let Some(ref f) = *rf_c.borrow() {
                                            f();
                                        }
                                    }
                                });
                                dlg.present();
                            });
                        }

                        actions_box.append(&restore_f_btn);
                        actions_box.append(&del_f_btn);
                        row.add_suffix(&actions_box);

                        trash_list.append(&row);

                        if is_expanded {
                            append_trashed_folder_tree(
                                Some(&folder.id),
                                depth + 1,
                                trashed_folders,
                                trashed_notes,
                                trashed_folder_ids,
                                trash_query,
                                trash_list,
                                t_exp,
                                state,
                                refresh_self,
                                window,
                                i18n,
                                make_trash_guides,
                                make_trash_note_row,
                            );

                            for note in trashed_notes
                                .iter()
                                .filter(|n| n.folder_id.as_deref() == Some(folder.id.as_str()))
                            {
                                if !trash_query.is_empty()
                                    && !note.title.to_lowercase().contains(trash_query)
                                {
                                    continue;
                                }
                                trash_list.append(&make_trash_note_row(note, depth + 1));
                            }
                        }
                    }
                }

                let trash_query = trash_search_entry.text().to_string().to_lowercase();
                append_trashed_folder_tree(
                    None,
                    0,
                    &trashed_folders,
                    &trashed_notes,
                    &trashed_folder_ids,
                    &trash_query,
                    &trash_list,
                    &t_exp,
                    &state,
                    &refresh_self,
                    &window,
                    &i18n,
                    &make_trash_guides,
                    &make_trash_note_row,
                );

                for note in trashed_notes.iter().filter(|n| {
                    n.folder_id
                        .as_deref()
                        .map(|fid| !trashed_folder_ids.contains(&fid))
                        .unwrap_or(true)
                }) {
                    trash_list.append(&make_trash_note_row(note, 0));
                }
            }

            if !folders.is_empty() || !notes.is_empty() {
                let query = sidebar_search_entry.text().trim().to_lowercase();
                if query.is_empty() {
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
                        &content_stack,
                        &editor_title_entry,
                        &editor_buffer,
                    );
                } else {
                    let filtered_notes: Vec<Note> = notes
                        .iter()
                        .filter(|n| n.title.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    populate_tree_level(
                        None,
                        0,
                        &[],
                        &filtered_notes,
                        &expanded,
                        active_id.as_deref(),
                        &sidebar_list,
                        &window,
                        &state,
                        &refresh_self,
                        &stack,
                        &content_stack,
                        &editor_title_entry,
                        &editor_buffer,
                    );
                }
            }
        })
    };
    *refresh_lists.borrow_mut() = Some(Rc::clone(&refresh_lists_impl));

    // Sort popover options.
    {
        let sort_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(4)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();
        sort_box.append(
            &gtk4::Label::builder()
                .label(i18n.t("sort.heading"))
                .xalign(0.0)
                .css_classes(["heading"])
                .margin_bottom(4)
                .build(),
        );

        let current_sort = state.borrow().config.sort_order;
        let mut group_head: Option<gtk4::CheckButton> = None;
        for (order, key) in [
            (SortOrder::UpdatedDesc, "sort.updated_desc"),
            (SortOrder::AccessedDesc, "sort.accessed_desc"),
            (SortOrder::CreatedDesc, "sort.created_desc"),
            (SortOrder::NameAsc, "sort.name_asc"),
            (SortOrder::NameDesc, "sort.name_desc"),
        ] {
            let chk = gtk4::CheckButton::with_label(i18n.t(key));
            if let Some(ref head) = group_head {
                chk.set_group(Some(head));
            } else {
                group_head = Some(chk.clone());
            }
            if order == current_sort {
                chk.set_active(true);
            }
            let st_s = Rc::clone(&state);
            let rf_s = Rc::clone(&refresh_lists_impl);
            let pop_s = sort_popover.clone();
            chk.connect_toggled(move |b| {
                if !b.is_active() {
                    return;
                }
                {
                    let mut st = st_s.borrow_mut();
                    let cfg_path = st.config_path.clone();
                    let _ = st.config.set_sort_order(order, &cfg_path);
                }
                rf_s();
                let p = pop_s.clone();
                gtk4::glib::idle_add_local_once(move || p.popdown());
            });
            sort_box.append(&chk);
        }
        sort_popover.set_child(Some(&sort_box));

        let trash_sort_popover = gtk4::Popover::new();
        let trash_sort_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        trash_sort_box.append(
            &gtk4::Label::builder()
                .label(i18n.t("sort.heading"))
                .xalign(0.0)
                .css_classes(["heading"])
                .margin_bottom(4)
                .build(),
        );
        let mut trash_group_head: Option<gtk4::CheckButton> = None;
        for (order, key) in [
            (SortOrder::UpdatedDesc, "sort.updated_desc"),
            (SortOrder::AccessedDesc, "sort.accessed_desc"),
            (SortOrder::CreatedDesc, "sort.created_desc"),
            (SortOrder::NameAsc, "sort.name_asc"),
            (SortOrder::NameDesc, "sort.name_desc"),
        ] {
            let chk = gtk4::CheckButton::builder()
                .label(i18n.t(key))
                .active(order == current_sort)
                .build();
            if let Some(ref head) = trash_group_head {
                chk.set_group(Some(head));
            } else {
                trash_group_head = Some(chk.clone());
            }
            let st_s = Rc::clone(&state);
            let rf_s = Rc::clone(&refresh_lists);
            let pop_s = trash_sort_popover.clone();
            chk.connect_toggled(move |b| {
                if !b.is_active() {
                    return;
                }
                {
                    let mut st = st_s.borrow_mut();
                    let cfg_path = st.config_path.clone();
                    let _ = st.config.set_sort_order(order, &cfg_path);
                }
                if let Some(ref f) = *rf_s.borrow() {
                    f();
                }
                let p = pop_s.clone();
                gtk4::glib::idle_add_local_once(move || p.popdown());
            });
            trash_sort_box.append(&chk);
        }
        trash_sort_popover.set_child(Some(&trash_sort_box));
        trash_view.sort_btn.set_popover(Some(&trash_sort_popover));
    }

    let open_vault_and_go_home: Rc<dyn Fn(PathBuf)> = {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);

        Rc::new(move |path: PathBuf| {
            let mut st = state.borrow_mut();
            let config_path = st.config_path.clone();
            if st.config.set_vault(path.clone(), &config_path).is_ok()
                && let Ok(vault) = Vault::open(&path)
            {
                st.vault = Some(vault);
                st.current_folder = None;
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
                if let Ok(file) = res
                    && let Some(path) = file.path()
                {
                    open_vault(path);
                }
            });
        })
    };

    {
        let drop = gtk4::DropTarget::new(gtk4::glib::Type::STRING, gtk4::gdk::DragAction::MOVE);
        let state_z = Rc::clone(&state);
        let refresh_z = Rc::clone(&refresh_lists_impl);
        drop.connect_drop(move |_, value, _, _| {
            if let Ok(note_id) = value.get::<String>() {
                if let Some(ref vault) = state_z.borrow().vault {
                    handle_note_drop(vault, &note_id, None);
                }
                refresh_z();
                return true;
            }
            false
        });
        sidebar_empty_zone.add_controller(drop);
    }

    {
        let state = Rc::clone(&state);
        let app_c = app.clone();
        let window_c = window.clone();
        settings.lang_dropdown.connect_selected_notify(move |dd| {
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
        settings.change_vault_btn.connect_clicked(move |_| prompt());
    }
    {
        let stack = stack.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let state_back = Rc::clone(&state);
        let i18n_back = Rc::clone(&i18n);
        let find_entry_back = editor.find_entry.clone();
        let format_btns_back = editor.format_btns.clone();
        settings.back_btn.connect_clicked(move |_| {
            refresh();
            stack.set_visible_child_name("editor");
            {
                let sc = state_back.borrow().config.shortcuts.clone();
                let base_find = i18n_back.t("editor.find_placeholder");
                let find_label = base_find.trim_end_matches(['.', '…']).trim();
                let find_tip = if sc.find_in_note.trim().is_empty() {
                    find_label.to_string()
                } else {
                    format!("{find_label} ({})", sc.find_in_note.trim())
                };
                find_entry_back.set_tooltip_text(Some(&find_tip));
                for (tag, btn) in &format_btns_back {
                    let (key, shortcut) = match *tag {
                        "bold" => ("toolbar.bold", sc.bold.as_str()),
                        "italic" => ("toolbar.italic", sc.italic.as_str()),
                        "underline" => ("toolbar.underline", sc.underline.as_str()),
                        "strikethrough" => ("toolbar.strikethrough", sc.strikethrough.as_str()),
                        _ => continue,
                    };
                    let label = i18n_back.t(key);
                    let tip = if shortcut.trim().is_empty() {
                        label.to_string()
                    } else {
                        format!("{label} ({})", shortcut.trim())
                    };
                    btn.set_tooltip_text(Some(&tip));
                }
            }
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
        let stack = stack.clone();
        let content_stack = content_stack.clone();
        let editor_title_entry = editor.title_entry.clone();
        let editor_buffer = editor.buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);

        Rc::new(move |is_note: bool| {
            if is_note {
                let default_name = i18n.t("editor.untitled_note").to_string();
                let mut note = Note::new(&default_name, now_unix());
                {
                    let mut st = state.borrow_mut();
                    note.folder_id = st.current_folder.clone();
                    if let Some(ref vault) = st.vault {
                        let _ = vault.save_note(&note);
                    }
                    st.active_note = Some(note.clone());
                }
                editor_title_entry.set_text(&note.title);
                editor_buffer.set_text("");
                stack.set_visible_child_name("editor");
                content_stack.set_visible_child_name("editor");
                refresh();

                let row_opt = state.borrow().sidebar_note_rows.get(&note.id).cloned();
                if let Some(row_n) = row_opt {
                    let nid = note.id.clone();
                    let state_r = Rc::clone(&state);
                    let refresh_r = Rc::clone(&refresh);
                    let te_r = editor_title_entry.clone();
                    start_inline_rename(
                        &row_n,
                        &default_name,
                        "text-x-generic-symbolic",
                        move |new_title| {
                            let mut st = state_r.borrow_mut();
                            let mut updated = None;
                            if let Some(ref vault) = st.vault
                                && let Ok(mut n) = vault.load_note(&nid)
                            {
                                n.title = new_title.clone();
                                n.updated_at = now_unix();
                                let _ = vault.save_note(&n);
                                updated = Some(n);
                            }
                            if let Some(ref u) = updated
                                && st.active_note.as_ref().map(|a| a.id.as_str())
                                    == Some(u.id.as_str())
                            {
                                st.active_note = Some(u.clone());
                                te_r.set_text(&u.title);
                            }
                            drop(st);
                            refresh_r();
                        },
                        {
                            let refresh_cancel = Rc::clone(&refresh);
                            move || {
                                refresh_cancel();
                            }
                        },
                    );
                }
            } else {
                let default_name = i18n.t("dialog.default_folder_name").to_string();
                let created_folder = {
                    let st = state.borrow();
                    st.vault.as_ref().and_then(|v| {
                        v.create_folder(&default_name, st.current_folder.clone(), now_unix())
                            .ok()
                    })
                };
                refresh();

                if let Some(folder) = created_folder {
                    let row_opt = state.borrow().sidebar_folder_rows.get(&folder.id).cloned();
                    if let Some(row_f) = row_opt {
                        let fid = folder.id.clone();
                        let state_r = Rc::clone(&state);
                        let refresh_r = Rc::clone(&refresh);
                        start_inline_rename(
                            &row_f,
                            &default_name,
                            "folder-symbolic",
                            move |new_name| {
                                if let Some(ref vault) = state_r.borrow().vault {
                                    let _ = vault.rename_folder(&fid, &new_name);
                                }
                                refresh_r();
                            },
                            {
                                let refresh_cancel = Rc::clone(&refresh);
                                move || {
                                    refresh_cancel();
                                }
                            },
                        );
                    }
                }
            }
        })
    };

    {
        let refresh = Rc::clone(&refresh_lists_impl);
        sidebar_search_entry.connect_search_changed(move |_| {
            refresh();
        });
    }
    {
        let st_k = stack.clone();
        let rf = Rc::clone(&refresh_lists_impl);
        let tp_nid = Rc::clone(&trash_preview_note_id);
        let tp_stack = trash_view.preview_stack.clone();
        let t_list = trash_view.list.clone();
        let t_search = trash_view.search_entry.clone();
        sidebar_trash_btn.connect_clicked(move |_| {
            *tp_nid.borrow_mut() = None;
            tp_stack.set_visible_child_name("empty");
            t_list.unselect_all();
            t_search.set_text("");
            rf();
            st_k.set_visible_child_name("trash");
        });
    }
    {
        let st_k = stack.clone();
        let rf = Rc::clone(&refresh_lists_impl);
        let tp_nid = Rc::clone(&trash_preview_note_id);
        let tp_stack = trash_view.preview_stack.clone();
        let t_list = trash_view.list.clone();
        let t_search = trash_view.search_entry.clone();
        trash_view.close_btn.connect_clicked(move |_| {
            *tp_nid.borrow_mut() = None;
            tp_stack.set_visible_child_name("empty");
            t_list.unselect_all();
            t_search.set_text("");
            rf();
            st_k.set_visible_child_name("editor");
        });
    }
    {
        let st_c = Rc::clone(&state);
        let rf_c = Rc::clone(&refresh_lists_impl);
        let win_c = window.clone();
        let i18n_c = Rc::clone(&i18n);
        trash_view.restore_all_btn.connect_clicked(move |_| {
            let dlg = adw::MessageDialog::builder()
                .transient_for(&win_c)
                .modal(true)
                .heading(i18n_c.t("trash.confirm_restore_all_heading"))
                .body(i18n_c.t("trash.confirm_restore_all_body"))
                .build();
            dlg.add_response("cancel", i18n_c.t("trash.cancel"));
            dlg.add_response("restore", i18n_c.t("trash.confirm_restore_all_action"));
            dlg.set_response_appearance("restore", adw::ResponseAppearance::Suggested);
            dlg.set_default_response(Some("cancel"));
            dlg.set_close_response("cancel");

            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            dlg.connect_response(None, move |_, resp| {
                if resp == "restore" {
                    let now = now_unix();
                    if let Some(ref vault) = st_c.borrow().vault {
                        if let Ok(folders) = vault.list_trashed_folders() {
                            for f in folders {
                                let _ = vault.restore_folder(&f.id, now);
                            }
                        }
                        if let Ok(notes) = vault.list_trashed_notes() {
                            for n in notes {
                                let _ = vault.restore_note(&n.id, now);
                            }
                        }
                    }
                    rf_c();
                }
            });
            dlg.present();
        });
    }
    {
        let st_c = Rc::clone(&state);
        let rf_c = Rc::clone(&refresh_lists_impl);
        let win_c = window.clone();
        let i18n_c = Rc::clone(&i18n);
        trash_view.empty_btn.connect_clicked(move |_| {
            let dlg = adw::MessageDialog::builder()
                .transient_for(&win_c)
                .modal(true)
                .heading(i18n_c.t("trash.confirm_empty_heading"))
                .body(i18n_c.t("trash.confirm_empty_body"))
                .build();
            dlg.add_response("cancel", i18n_c.t("trash.cancel"));
            dlg.add_response("empty", i18n_c.t("trash.confirm_empty_action"));
            dlg.set_response_appearance("empty", adw::ResponseAppearance::Destructive);
            dlg.set_default_response(Some("cancel"));
            dlg.set_close_response("cancel");

            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            dlg.connect_response(None, move |_, resp| {
                if resp == "empty" {
                    if let Some(ref vault) = st_c.borrow().vault {
                        if let Ok(items) = vault.list_trashed_notes() {
                            for n in items {
                                let _ = vault.delete_trashed_note(&n.id);
                            }
                        }
                        let _ = vault.clear_trashed_folders();
                    }
                    rf_c();
                }
            });
            dlg.present();
        });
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
        let editor_title_entry = editor.title_entry.clone();
        let editor_buffer = editor.buffer.clone();
        let refresh = Rc::clone(&refresh_lists_impl);
        let i18n = Rc::clone(&i18n);
        let window_s = window.clone();

        editor.save_btn.connect_clicked(move |_| {
            let title = editor_title_entry.text().to_string();

            {
                let mut st = state.borrow_mut();
                let mut updated = None;
                if let Some(ref mut note) = st.active_note {
                    note.title = if title.trim().is_empty() {
                        i18n.t("editor.untitled_note").to_string()
                    } else {
                        title
                    };
                    note.blocks = buffer_adapter::save_buffer_to_blocks(&editor_buffer);
                    note.updated_at = now_unix();
                    updated = Some(note.clone());
                }
                if let (Some(vault), Some(note)) = (st.vault.as_ref(), updated.as_ref()) {
                    let _ = vault.save_note(note);
                }
            }
            if !gtk4::prelude::GtkWindowExt::focus(&window_s).is_some_and(|w| w.is::<gtk4::Entry>())
            {
                refresh();
            }
        });
    }

    // Global keyboard shortcuts.
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let state_k = Rc::clone(&state);
        let stack_k = stack.clone();
        let open_create_k = Rc::clone(&open_create_modal);
        let refresh_k = Rc::clone(&refresh_lists_impl);
        let window_k = window.clone();
        let title_entry_k = editor.title_entry.clone();
        let buffer_k = editor.buffer.clone();
        let save_btn_k = editor.save_btn.clone();
        let active_fmt_k = Rc::clone(&editor.active_format);
        let fmt_ov_k = Rc::clone(&editor.format_override);
        let sync_fmt_k = Rc::clone(&editor.sync_format_ui);
        let zoom_in_k = editor.zoom_in_btn.clone();
        let zoom_out_k = editor.zoom_out_btn.clone();
        let zoom_reset_k = editor.zoom_reset_btn.clone();
        let find_entry_k = editor.find_entry.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let in_text_input = gtk4::prelude::GtkWindowExt::focus(&window_k)
                .map(|w| w.is::<gtk4::Entry>() || w.is::<gtk4::TextView>())
                .unwrap_or(false);

            if key == gtk4::gdk::Key::Escape {
                if matches!(
                    stack_k.visible_child_name().as_deref(),
                    Some("settings") | Some("trash")
                ) {
                    refresh_k();
                    stack_k.set_visible_child_name("editor");
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }

            let shortcuts = state_k.borrow().config.shortcuts.clone();

            if key_matches_shortcut(key, mods, &shortcuts.save_note) {
                save_btn_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.new_note) {
                open_create_k(true);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.new_folder) {
                open_create_k(false);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.find_in_note) {
                find_entry_k.grab_focus();
                find_entry_k.select_region(0, -1);
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_in) {
                zoom_in_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_out) {
                zoom_out_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.zoom_reset) {
                zoom_reset_k.emit_clicked();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.bold) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::toggle_inline_tag_state(&buffer_k, "bold", fmt.bold);
                fmt.bold = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.italic) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::toggle_inline_tag_state(&buffer_k, "italic", fmt.italic);
                fmt.italic = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.underline) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next =
                    buffer_adapter::toggle_inline_tag_state(&buffer_k, "underline", fmt.underline);
                fmt.underline = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.strikethrough) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::toggle_inline_tag_state(
                    &buffer_k,
                    "strikethrough",
                    fmt.strikethrough,
                );
                fmt.strikethrough = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }

            let focused_is_entry = gtk4::prelude::GtkWindowExt::focus(&window_k)
                .map(|w| w.is::<gtk4::Entry>())
                .unwrap_or(false);
            let has_hovered = state_k.borrow().hovered_item.is_some();
            if focused_is_entry || (in_text_input && !has_hovered) {
                return gtk4::glib::Propagation::Proceed;
            }

            if key_matches_shortcut(key, mods, &shortcuts.delete) {
                let hovered = state_k.borrow().hovered_item.clone();
                match hovered {
                    Some((false, fid)) => {
                        let mut st = state_k.borrow_mut();
                        if let Some(ref vault) = st.vault {
                            let _ = vault.delete_folder(&fid, now_unix());
                        }
                        if st.current_folder.as_deref() == Some(fid.as_str()) {
                            st.current_folder = None;
                        }
                        if st.selected_folder_id.as_deref() == Some(fid.as_str()) {
                            st.selected_folder_id = None;
                        }
                        st.expanded_folders.remove(&fid);
                        let active_still_exists = st
                            .active_note
                            .as_ref()
                            .and_then(|n| st.vault.as_ref().and_then(|v| v.load_note(&n.id).ok()))
                            .is_some();
                        if !active_still_exists {
                            st.active_note = None;
                            drop(st);
                            title_entry_k.set_text("");
                            buffer_k.set_text("");
                        } else {
                            drop(st);
                        }
                        refresh_k();
                        return gtk4::glib::Propagation::Stop;
                    }
                    Some((true, nid)) => {
                        let mut st = state_k.borrow_mut();
                        if st.active_note.as_ref().map(|n| n.id.as_str()) == Some(nid.as_str()) {
                            let blocks = buffer_adapter::save_buffer_to_blocks(&buffer_k);
                            let note_to_save = st.active_note.as_mut().map(|active| {
                                active.blocks = blocks;
                                active.clone()
                            });
                            if let (Some(vault), Some(note)) =
                                (st.vault.as_ref(), note_to_save.as_ref())
                            {
                                let _ = vault.save_note(note);
                            }
                        }
                        if let Some(ref vault) = st.vault {
                            let _ = vault.trash_note(&nid, now_unix());
                        }
                        let cleared_active =
                            st.active_note.as_ref().map(|n| n.id.as_str()) == Some(nid.as_str());
                        if cleared_active {
                            st.active_note = None;
                        }
                        drop(st);
                        if cleared_active {
                            title_entry_k.set_text("");
                            buffer_k.set_text("");
                        }
                        refresh_k();
                        return gtk4::glib::Propagation::Stop;
                    }
                    None => {
                        // Do not delete the active note when not hovering a sidebar item.
                    }
                }
            }

            if key_matches_shortcut(key, mods, &shortcuts.rename) {
                let hovered = state_k.borrow().hovered_item.clone();
                if let Some((true, ref nid)) = hovered {
                    let note_target = {
                        let st = state_k.borrow();
                        st.sidebar_note_rows.get(nid).map(|row| {
                            let title = row.title().to_string();
                            (nid.clone(), title, row.clone())
                        })
                    };
                    if let Some((nid, current_title, row_n)) = note_target {
                        let state_r = Rc::clone(&state_k);
                        let refresh_r = Rc::clone(&refresh_k);
                        let te_r = title_entry_k.clone();
                        start_inline_rename(
                            &row_n,
                            &current_title,
                            "text-x-generic-symbolic",
                            move |new_title| {
                                let mut st = state_r.borrow_mut();
                                let mut updated = None;
                                if let Some(ref vault) = st.vault
                                    && let Ok(mut n) = vault.load_note(&nid)
                                {
                                    n.title = new_title.clone();
                                    n.updated_at = now_unix();
                                    let _ = vault.save_note(&n);
                                    updated = Some(n);
                                }
                                if let Some(ref u) = updated
                                    && st.active_note.as_ref().map(|a| a.id.as_str())
                                        == Some(u.id.as_str())
                                {
                                    st.active_note = Some(u.clone());
                                    te_r.set_text(&u.title);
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

                let folder_target = {
                    let st = state_k.borrow();
                    let fid_opt = match hovered {
                        Some((false, fid)) => Some(fid),
                        _ => None,
                    };
                    fid_opt.and_then(|fid| {
                        let row = st.sidebar_folder_rows.get(&fid)?.clone();
                        let name = row.title().to_string();
                        Some((fid, name, row))
                    })
                };
                if let Some((fid, current_name, row_f)) = folder_target {
                    let state_r = Rc::clone(&state_k);
                    let refresh_r = Rc::clone(&refresh_k);
                    start_inline_rename(
                        &row_f,
                        &current_name,
                        "folder-symbolic",
                        move |new_name| {
                            if let Some(ref vault) = state_r.borrow().vault {
                                let _ = vault.rename_folder(&fid, &new_name);
                            }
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

    window.maximize();
    window.present();
    gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
}
