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
use crate::state::{AppState, RefreshCallback, flush_active_note, now_unix};
use crate::ui::editor::{build_editor_view, install_editor_css};
use crate::ui::settings::build_settings_view;
use crate::ui::sidebar::{
    apply_nav_split_width, apply_overlay_split_width, handle_note_drop,
    install_empty_area_context_menu, populate_tree_level, start_inline_rename,
};
use crate::ui::trash::{
    build_trash_sort_popover, build_trash_view, refresh_trash_view, wire_trash_actions,
    wire_trash_bulk_actions,
};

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
    crate::buffer_adapter::table::set_language(&config.language);
    crate::buffer_adapter::table::set_editor_delete(&config.shortcuts.editor_delete);
    let i18n = Rc::new(I18n::load(&config.language));
    let initial_vault = AppConfig::default_vault_path().and_then(|p| {
        let _ = std::fs::create_dir_all(&p);
        Vault::open(&p).ok()
    });

    let state = Rc::new(RefCell::new(AppState {
        config,
        config_path,
        vault: initial_vault,
        active_note: None,
        open_notes: Vec::new(),
        tabs_cb: Rc::new(RefCell::new(None)),
        save_cb: Rc::new(RefCell::new(None)),
        current_folder: None,
        selected_folder_id: None,
        hovered_item: None,
        expanded_folders: HashSet::new(),
        sidebar_note_rows: HashMap::new(),
        sidebar_folder_rows: HashMap::new(),
        selected_items: HashSet::new(),
        selection_anchor: None,
        visible_order: Vec::new(),
        clipboard_items: Vec::new(),
        clipboard_is_cut: false,
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
        pointer_in_sidebar: false,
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
        .sidebar_width_unit(adw::LengthUnit::Px)
        .build();
    apply_nav_split_width(&split_view, state.borrow().config.sidebar_width);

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
    sidebar_header.pack_start(&sidebar_vault_name_label);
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
    {
        let motion = gtk4::EventControllerMotion::new();
        let st_enter = Rc::clone(&state);
        motion.connect_enter(move |_, _, _| {
            st_enter.borrow_mut().pointer_in_sidebar = true;
        });
        let st_leave = Rc::clone(&state);
        motion.connect_leave(move |_| {
            st_leave.borrow_mut().pointer_in_sidebar = false;
        });
        sidebar_content_box.add_controller(motion);
    }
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
    let trash_preview_note_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let trash_expanded_folders: Rc<RefCell<HashSet<String>>> =
        Rc::new(RefCell::new(HashSet::new()));
    wire_trash_actions(
        &trash_view,
        &state,
        &refresh_lists,
        &trash_preview_note_id,
        &window,
        &i18n,
    );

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
            apply_nav_split_width(&split_main, width);
            if let Some(ref t_split) = *trash_holder.borrow() {
                apply_nav_split_width(t_split, width);
            }
            if let Some(ref s_split) = *settings_holder.borrow() {
                apply_overlay_split_width(s_split, width);
            }
        })
    };
    *trash_split_holder.borrow_mut() = Some(trash_view.toolbar.clone());

    let settings = build_settings_view(
        &window,
        &state,
        &i18n,
        &editor,
        Rc::clone(&apply_sidebar_size),
        Rc::clone(&apply_sidebar_width),
    );
    stack.add_named(&trash_view.toolbar, Some("trash"));
    *settings_split_holder.borrow_mut() = Some(settings.split_view.clone());
    apply_sidebar_width(state.borrow().config.sidebar_width);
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
                st.visible_order.clear();
            }

            let (notes, folders, active_id, _current_folder, expanded, i18n) = {
                let st = state.borrow();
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
                    expanded,
                    Rc::clone(&st.i18n),
                )
            };

            refresh_trash_view(
                &trash_list,
                &trash_search_entry,
                &tp_stack,
                &tp_title,
                &tp_meta,
                &tp_buffer,
                &tp_nid,
                &t_exp,
                &state,
                &refresh_self,
                &window,
                &i18n,
            );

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

        build_trash_sort_popover(
            &trash_view.sort_btn,
            current_sort,
            &state,
            &refresh_lists,
            &i18n,
        );
    }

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
                    crate::buffer_adapter::table::set_language(code);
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
        let stack = stack.clone();
        let st_flush = Rc::clone(&state);
        sidebar_settings_btn.connect_clicked(move |_| {
            flush_active_note(&st_flush);
            stack.set_visible_child_name("settings");
        });
    }

    install_empty_area_context_menu(&sidebar_scroll, &state, &refresh_lists_impl);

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
                flush_active_note(&state);
                let base_name = i18n.t("editor.untitled_note").to_string();
                let default_name = {
                    let st = state.borrow();
                    if let Some(ref vault) = st.vault {
                        let existing: Vec<String> = vault
                            .list_notes()
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|n| n.folder_id == st.current_folder)
                            .map(|n| n.title)
                            .collect();
                        crate::ui::sidebar::unique_name(
                            &existing,
                            &base_name,
                            false,
                            st.config.language.starts_with("pt"),
                        )
                    } else {
                        base_name
                    }
                };
                let mut note = Note::new(&default_name, now_unix());
                {
                    let mut st = state.borrow_mut();
                    note.folder_id = st.current_folder.clone();
                    if let Some(ref vault) = st.vault {
                        let _ = vault.save_note(&note);
                    }
                    st.active_note = Some(note.clone());
                    if !st.open_notes.iter().any(|(id, _)| id == &note.id) {
                        st.open_notes.push((note.id.clone(), note.title.clone()));
                    }
                }
                editor_title_entry.set_text(&note.title);
                editor_buffer.set_text("");
                stack.set_visible_child_name("editor");
                content_stack.set_visible_child_name("editor");

                refresh();

                let tabs_cb = state.borrow().tabs_cb.clone();

                if let Some(ref f) = *tabs_cb.borrow() {
                    f();
                }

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
                        let existing: Vec<String> = v
                            .load_folders()
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|f| f.parent_id == st.current_folder)
                            .map(|f| f.name)
                            .collect();
                        let unique = crate::ui::sidebar::unique_name(
                            &existing,
                            &default_name,
                            false,
                            st.config.language.starts_with("pt"),
                        );
                        v.create_folder(&unique, st.current_folder.clone(), now_unix())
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
        let tv = &trash_view;
        let tv_stack = tv.preview_stack.clone();
        let tv_list = tv.list.clone();
        let tv_search = tv.search_entry.clone();
        let st_flush = Rc::clone(&state);
        sidebar_trash_btn.connect_clicked(move |_| {
            flush_active_note(&st_flush);
            *tp_nid.borrow_mut() = None;
            tv_stack.set_visible_child_name("empty");
            tv_list.unselect_all();
            tv_search.set_text("");
            rf();
            st_k.set_visible_child_name("trash");
        });
    }
    {
        let st_k = stack.clone();
        let rf = Rc::clone(&refresh_lists_impl);
        let tp_nid = Rc::clone(&trash_preview_note_id);
        let tv = &trash_view;
        let tv_stack = tv.preview_stack.clone();
        let tv_list = tv.list.clone();
        let tv_search = tv.search_entry.clone();
        trash_view.close_btn.connect_clicked(move |_| {
            *tp_nid.borrow_mut() = None;
            tv_stack.set_visible_child_name("empty");
            tv_list.unselect_all();
            tv_search.set_text("");
            rf();
            st_k.set_visible_child_name("editor");
        });
    }
    wire_trash_bulk_actions(&trash_view, &state, &refresh_lists_impl, &window, &i18n);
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

        // Rebuild the HeaderBar open-note tabs whenever notes are opened, switched, renamed, or closed.
        let rebuild_tabs: crate::state::RefreshCallback = Rc::new(RefCell::new(None));
        {
            let tabs_bar = editor.tabs_bar.clone();
            let state_t = Rc::clone(&state);
            let save_btn_t = editor.save_btn.clone();
            let title_entry_t = editor.title_entry.clone();
            let buffer_t = editor.buffer.clone();
            let stack_t = stack.clone();
            let content_stack_t = content_stack.clone();
            let refresh_t = Rc::clone(&refresh_lists_impl);
            let rebuild_ref = Rc::clone(&rebuild_tabs);

            let f: Rc<dyn Fn()> = Rc::new(move || {
                while let Some(child) = tabs_bar.first_child() {
                    tabs_bar.remove(&child);
                }
                let (open_list, active_id) = {
                    let st = state_t.borrow();
                    (
                        st.open_notes.clone(),
                        st.active_note.as_ref().map(|n| n.id.clone()),
                    )
                };
                let tab_count = open_list.len();
                for (idx, (nid, ntitle)) in open_list.into_iter().enumerate() {
                    let is_active = active_id.as_deref() == Some(nid.as_str());
                    let tab_box = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Horizontal)
                        .spacing(0)
                        .css_classes(if is_active {
                            vec!["folium-tab", "folium-tab-active"]
                        } else {
                            vec!["folium-tab"]
                        })
                        .build();

                    let label = if ntitle.trim().is_empty() {
                        "Untitled".to_string()
                    } else {
                        ntitle
                    };
                    let open_btn = gtk4::Button::builder()
                        .label(&label)
                        .hexpand(true)
                        .halign(gtk4::Align::Fill)
                        .css_classes(["flat", "folium-tab-open"])
                        .build();
                    if let Some(lbl) = open_btn
                        .child()
                        .and_then(|w| w.downcast::<gtk4::Label>().ok())
                    {
                        lbl.set_xalign(0.0);
                    }
                    let close_btn = gtk4::Button::builder()
                        .icon_name("window-close-symbolic")
                        .css_classes(["flat", "folium-tab-close"])
                        .build();

                    {
                        let nid_o = nid.clone();
                        let st_o = Rc::clone(&state_t);
                        let sb_o = save_btn_t.clone();
                        let te_o = title_entry_t.clone();
                        let buf_o = buffer_t.clone();
                        let stk_o = stack_t.clone();
                        let cstk_o = content_stack_t.clone();
                        let ref_o = Rc::clone(&refresh_t);
                        let reb_o = Rc::clone(&rebuild_ref);
                        open_btn.connect_clicked(move |_| {
                            let already_active = {
                                let st = st_o.borrow();
                                st.active_note.as_ref().map(|n| n.id.as_str())
                                    == Some(nid_o.as_str())
                            };
                            if already_active {
                                return;
                            }
                            sb_o.emit_clicked();
                            let loaded = {
                                let st = st_o.borrow();
                                st.vault.as_ref().and_then(|v| v.load_note(&nid_o).ok())
                            };
                            if let Some(note) = loaded {
                                {
                                    let mut st = st_o.borrow_mut();
                                    st.active_note = Some(note.clone());
                                }
                                te_o.set_text(&note.title);
                                crate::buffer_adapter::load_blocks_into_buffer(
                                    &buf_o,
                                    &note.blocks,
                                );
                                stk_o.set_visible_child_name("editor");
                                cstk_o.set_visible_child_name("editor");
                                ref_o();
                                if let Some(ref rf) = *reb_o.borrow() {
                                    rf();
                                }
                            }
                        });
                    }

                    {
                        let nid_c = nid.clone();
                        let st_c = Rc::clone(&state_t);
                        let sb_c = save_btn_t.clone();
                        let te_c = title_entry_t.clone();
                        let buf_c = buffer_t.clone();
                        let cstk_c = content_stack_t.clone();
                        let ref_c = Rc::clone(&refresh_t);
                        let reb_c = Rc::clone(&rebuild_ref);
                        close_btn.connect_clicked(move |_| {
                            let was_active = {
                                let st = st_c.borrow();
                                st.active_note.as_ref().map(|n| n.id.as_str())
                                    == Some(nid_c.as_str())
                            };
                            if was_active {
                                sb_c.emit_clicked();
                            }
                            let next_id = {
                                let mut st = st_c.borrow_mut();
                                st.open_notes.retain(|(id, _)| id != &nid_c);
                                if was_active {
                                    st.active_note = None;
                                    st.open_notes.last().map(|(id, _)| id.clone())
                                } else {
                                    None
                                }
                            };
                            if was_active {
                                if let Some(next) = next_id {
                                    let loaded = {
                                        let st = st_c.borrow();
                                        st.vault.as_ref().and_then(|v| v.load_note(&next).ok())
                                    };
                                    if let Some(note) = loaded {
                                        st_c.borrow_mut().active_note = Some(note.clone());
                                        te_c.set_text(&note.title);
                                        crate::buffer_adapter::load_blocks_into_buffer(
                                            &buf_c,
                                            &note.blocks,
                                        );
                                    }
                                } else {
                                    te_c.set_text("");
                                    buf_c.set_text("");
                                    cstk_c.set_visible_child_name("welcome");
                                }
                                ref_c();
                            }
                            if let Some(ref rf) = *reb_c.borrow() {
                                rf();
                            }
                        });
                    }

                    tab_box.append(&open_btn);
                    tab_box.append(&close_btn);
                    tabs_bar.append(&tab_box);
                    if idx + 1 < tab_count {
                        let sep = gtk4::Separator::builder()
                            .orientation(gtk4::Orientation::Vertical)
                            .css_classes(["folium-tab-sep"])
                            .build();
                        tabs_bar.append(&sep);
                    }
                }
            });
            let cb = state.borrow().tabs_cb.clone();

            *cb.borrow_mut() = Some(Rc::clone(&f));

            *rebuild_tabs.borrow_mut() = Some(f);
        }

        // Inline rename parity for editor.title_entry:
        // Enter commits and returns focus to the editor; Esc and focus-leave cancel.
        {
            let title_committed = Rc::new(RefCell::new(false));
            let title_entered = Rc::new(RefCell::new(false));
            let focus_editor_view = {
                let toolbar = editor.toolbar.clone();
                move || {
                    fn find_text_view(w: &gtk4::Widget) -> Option<gtk4::TextView> {
                        if let Ok(tv) = w.clone().downcast::<gtk4::TextView>() {
                            return Some(tv);
                        }
                        let mut child = w.first_child();
                        while let Some(c) = child {
                            if let Some(found) = find_text_view(&c) {
                                return Some(found);
                            }
                            child = c.next_sibling();
                        }
                        None
                    }
                    if let Some(tv) = find_text_view(toolbar.upcast_ref::<gtk4::Widget>()) {
                        tv.grab_focus();
                    }
                }
            };

            {
                let state_a = Rc::clone(&state);
                let refresh_a = Rc::clone(&refresh);
                let focus_a = focus_editor_view.clone();
                let committed_a = Rc::clone(&title_committed);
                editor_title_entry.connect_activate(move |entry| {
                    *committed_a.borrow_mut() = true;
                    let new_title = entry.text().trim().to_string();
                    let mut st = state_a.borrow_mut();
                    if let Some(mut note) = st.active_note.clone() {
                        if !new_title.is_empty() {
                            note.title = new_title.clone();
                            note.updated_at = now_unix();
                            if let Some(ref vault) = st.vault {
                                let _ = vault.save_note(&note);
                            }
                            if let Some(slot) =
                                st.open_notes.iter_mut().find(|(id, _)| id == &note.id)
                            {
                                slot.1 = new_title.clone();
                            }
                            st.active_note = Some(note);
                            entry.set_text(&new_title);
                        } else {
                            entry.set_text(&note.title);
                        }
                    }
                    let tabs_cb = st.tabs_cb.borrow().clone();
                    drop(st);
                    if let Some(cb) = tabs_cb {
                        cb();
                    }
                    refresh_a();
                    focus_a();
                });
            }

            {
                let key_ctrl = gtk4::EventControllerKey::new();
                let state_esc = Rc::clone(&state);
                let focus_esc = focus_editor_view.clone();
                let entry_esc = editor_title_entry.clone();
                let committed_esc = Rc::clone(&title_committed);
                key_ctrl.connect_key_pressed(move |_, key, _, _| {
                    if key == gtk4::gdk::Key::Escape {
                        *committed_esc.borrow_mut() = true;
                        if let Some(note) = state_esc.borrow().active_note.as_ref() {
                            entry_esc.set_text(&note.title);
                        }
                        focus_esc();
                        return gtk4::glib::Propagation::Stop;
                    }
                    gtk4::glib::Propagation::Proceed
                });
                editor_title_entry.add_controller(key_ctrl);
            }

            {
                let focus_ctrl = gtk4::EventControllerFocus::new();
                {
                    let entered = Rc::clone(&title_entered);
                    let committed = Rc::clone(&title_committed);
                    focus_ctrl.connect_enter(move |_| {
                        *entered.borrow_mut() = true;
                        *committed.borrow_mut() = false;
                    });
                }
                {
                    let entered = Rc::clone(&title_entered);
                    let committed = Rc::clone(&title_committed);
                    let state_l = Rc::clone(&state);
                    let entry_l = editor_title_entry.clone();
                    focus_ctrl.connect_leave(move |_| {
                        if *entered.borrow()
                            && !*committed.borrow()
                            && let Some(note) = state_l.borrow().active_note.as_ref()
                        {
                            entry_l.set_text(&note.title);
                        }
                        *entered.borrow_mut() = false;
                    });
                }
                editor_title_entry.add_controller(focus_ctrl);
            }
        }

        // Writes the open note only when it differs from the copy on disk.
        let save_active: Rc<dyn Fn()> = {
            let state = Rc::clone(&state);
            Rc::new(move || {
                if buffer_adapter::is_loading_buffer() {
                    return;
                }
                let title = editor_title_entry.text().to_string();
                let mut st = state.borrow_mut();
                let AppState {
                    vault, active_note, ..
                } = &mut *st;
                let (Some(vault), Some(note)) = (vault.as_ref(), active_note.as_mut()) else {
                    return;
                };
                let title = if title.trim().is_empty() {
                    i18n.t("editor.untitled_note").to_string()
                } else {
                    title
                };
                let blocks = match buffer_adapter::try_save_buffer_to_blocks(&editor_buffer) {
                    Ok(blocks) => blocks,
                    Err(line) => {
                        eprintln!(
                            "Aborting save for note {}: unresolved block:table anchor at line {line}",
                            note.id
                        );
                        return;
                    }
                };
                match vault.update_note_content(&note.id, title, blocks, now_unix()) {
                    Ok(updated) => *note = updated,
                    Err(err) => eprintln!("Failed to save note: {err}"),
                }
            })
        };
        *state.borrow().save_cb.borrow_mut() = Some(Rc::clone(&save_active));

        editor.save_btn.connect_clicked(move |_| {
            save_active();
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
        let content_stack_k = content_stack.clone();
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

            let pointer_in_sidebar = state_k.borrow().pointer_in_sidebar;
            if (!in_text_input || pointer_in_sidebar)
                && mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
            {
                let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
                if (key == gtk4::gdk::Key::z || key == gtk4::gdk::Key::Z)
                    && !shift
                    && crate::ui::sidebar::undo_sidebar_action(&state_k)
                {
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
                if (key == gtk4::gdk::Key::y
                    || key == gtk4::gdk::Key::Y
                    || ((key == gtk4::gdk::Key::z || key == gtk4::gdk::Key::Z) && shift))
                    && crate::ui::sidebar::redo_sidebar_action(&state_k)
                {
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
                }
            }

            let focused_is_inline_rename = {
                let mut cur = gtk4::prelude::GtkWindowExt::focus(&window_k);
                let mut found = false;
                while let Some(w) = cur {
                    if w.has_css_class("folium-inline-rename") {
                        found = true;
                        break;
                    }
                    cur = w.parent();
                }
                found
            };
            if (!in_text_input || pointer_in_sidebar)
                && !focused_is_inline_rename
                && mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
            {
                let select_hover_or_selection = || {
                    let mut st = state_k.borrow_mut();
                    let hovered_key = st.hovered_item.as_ref().map(|(is_note, id)| {
                        if *is_note {
                            format!("note:{id}")
                        } else {
                            format!("folder:{id}")
                        }
                    });
                    if let Some(hk) = hovered_key
                        && !st.selected_items.contains(&hk)
                    {
                        st.selected_items.clear();
                        st.selected_items.insert(hk);
                    }
                };
                if key == gtk4::gdk::Key::x || key == gtk4::gdk::Key::X {
                    select_hover_or_selection();
                    crate::ui::sidebar::cut_selected_items(&state_k);
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::c || key == gtk4::gdk::Key::C {
                    select_hover_or_selection();
                    crate::ui::sidebar::copy_selected_items(&state_k);
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::v || key == gtk4::gdk::Key::V {
                    let (items, is_cut, target) = {
                        let st = state_k.borrow();
                        let target = match st.hovered_item.as_ref() {
                            Some((false, fid)) => Some(fid.clone()),
                            Some((true, nid)) => st
                                .vault
                                .as_ref()
                                .and_then(|v| v.load_note(nid).ok())
                                .and_then(|n| n.folder_id),
                            None => st
                                .selected_folder_id
                                .clone()
                                .or_else(|| st.current_folder.clone()),
                        };
                        (st.clipboard_items.clone(), st.clipboard_is_cut, target)
                    };
                    let ok = if is_cut {
                        let moved = crate::ui::sidebar::move_items_into(&state_k, &items, target);
                        if moved {
                            let mut st = state_k.borrow_mut();
                            st.clipboard_items.clear();
                            st.clipboard_is_cut = false;
                        }
                        moved
                    } else {
                        crate::ui::sidebar::paste_items_into(&state_k, &items, target)
                    };
                    if ok {
                        refresh_k();
                    }
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gtk4::gdk::Key::d || key == gtk4::gdk::Key::D {
                    select_hover_or_selection();
                    if crate::ui::sidebar::duplicate_selected_items(&state_k) {
                        refresh_k();
                    }
                    return gtk4::glib::Propagation::Stop;
                }
            }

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
                let next =
                    buffer_adapter::table::toggle_tag_on_targets(&buffer_k, "bold", fmt.bold);
                fmt.bold = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.italic) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next =
                    buffer_adapter::table::toggle_tag_on_targets(&buffer_k, "italic", fmt.italic);
                fmt.italic = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.underline) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::table::toggle_tag_on_targets(
                    &buffer_k,
                    "underline",
                    fmt.underline,
                );
                fmt.underline = next;
                drop(fmt);
                *fmt_ov_k.borrow_mut() = true;
                sync_fmt_k();
                return gtk4::glib::Propagation::Stop;
            }
            if key_matches_shortcut(key, mods, &shortcuts.strikethrough) {
                let mut fmt = active_fmt_k.borrow_mut();
                let next = buffer_adapter::table::toggle_tag_on_targets(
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

            let focused_widget = gtk4::prelude::GtkWindowExt::focus(&window_k);
            let focused_is_entry = focused_widget
                .as_ref()
                .map(|w| w.is::<gtk4::Entry>())
                .unwrap_or(false);
            let has_hovered = state_k.borrow().hovered_item.is_some();
            let is_rename_key = key_matches_shortcut(key, mods, &shortcuts.rename);
            let is_properties_key = mods.contains(gtk4::gdk::ModifierType::ALT_MASK)
                && !mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter);
            if is_properties_key {
                enum PropTarget {
                    Folder(folium_core::Folder, Vec<folium_core::Folder>),
                    Note(folium_core::Note, Vec<folium_core::Folder>),
                }
                let target = {
                    let st = state_k.borrow();
                    let folder_id = match st.hovered_item.as_ref() {
                        Some((false, id)) => Some(id.clone()),
                        Some((true, _)) => None,
                        None => st
                            .selected_items
                            .iter()
                            .find_map(|raw| raw.strip_prefix("folder:").map(str::to_string)),
                    };
                    if let (Some(fid), Some(vault)) = (folder_id, st.vault.as_ref()) {
                        let folders = vault.load_folders().unwrap_or_default();
                        folders
                            .iter()
                            .find(|f| f.id == fid)
                            .cloned()
                            .map(|f| PropTarget::Folder(f, folders))
                    } else {
                        let note_id = match st.hovered_item.as_ref() {
                            Some((true, id)) => Some(id.clone()),
                            _ => st
                                .selected_items
                                .iter()
                                .find_map(|raw| raw.strip_prefix("note:").map(str::to_string))
                                .or_else(|| st.active_note.as_ref().map(|n| n.id.clone())),
                        };
                        if let (Some(id), Some(vault)) = (note_id, st.vault.as_ref()) {
                            let note = vault.load_note(&id).ok();
                            let folders = vault.load_folders().unwrap_or_default();
                            note.map(|n| PropTarget::Note(n, folders))
                        } else {
                            None
                        }
                    }
                };
                match target {
                    Some(PropTarget::Folder(folder, folders)) => {
                        crate::ui::sidebar::show_folder_info_dialog(
                            &window_k, &folder, &folders, &state_k,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    Some(PropTarget::Note(note, folders)) => {
                        crate::ui::sidebar::show_note_info_dialog(
                            &window_k, &note, &folders, &state_k,
                        );
                        return gtk4::glib::Propagation::Stop;
                    }
                    None => {}
                }
            }

            if focused_is_inline_rename {
                if is_rename_key {
                    return gtk4::glib::Propagation::Stop;
                }
                return gtk4::glib::Propagation::Proceed;
            }
            if focused_is_entry && is_rename_key && has_hovered {
                // Do not clear window focus here; start_inline_rename will grab focus on idle.
            } else if focused_is_entry || (in_text_input && !has_hovered) {
                return gtk4::glib::Propagation::Proceed;
            }

            if key_matches_shortcut(key, mods, &shortcuts.delete) {
                let (hovered, selected) = {
                    let st = state_k.borrow();
                    (st.hovered_item.clone(), st.selected_items.clone())
                };
                let targets: Vec<(bool, String)> = if selected.len() > 1
                    || hovered
                        .as_ref()
                        .map(|(is_note, id)| {
                            let key = if *is_note {
                                format!("note:{id}")
                            } else {
                                format!("folder:{id}")
                            };
                            selected.contains(&key)
                        })
                        .unwrap_or(false)
                {
                    selected
                        .into_iter()
                        .map(|raw| {
                            if let Some(fid) = raw.strip_prefix("folder:") {
                                (false, fid.to_string())
                            } else {
                                (true, raw.strip_prefix("note:").unwrap_or(&raw).to_string())
                            }
                        })
                        .collect()
                } else if let Some(h) = hovered {
                    vec![h]
                } else {
                    Vec::new()
                };

                if !targets.is_empty() {
                    flush_active_note(&state_k);
                    let mut trashed_note_ids = Vec::new();
                    let mut trashed_folder_ids = Vec::new();
                    let mut cleared_active = false;
                    let mut next_open_note: Option<Note> = None;

                    {
                        let mut st = state_k.borrow_mut();
                        let now = now_unix();
                        for (is_note, id) in targets {
                            if is_note {
                                if let Some(ref vault) = st.vault
                                    && vault.trash_note(&id, now).is_ok()
                                {
                                    trashed_note_ids.push(id.clone());
                                }
                                st.open_notes.retain(|(oid, _)| oid != &id);
                                if st.active_note.as_ref().map(|n| n.id.as_str())
                                    == Some(id.as_str())
                                {
                                    cleared_active = true;
                                }
                            } else {
                                if let Some(ref vault) = st.vault
                                    && vault.delete_folder(&id, now).is_ok()
                                {
                                    trashed_folder_ids.push(id.clone());
                                }
                                if st.current_folder.as_deref() == Some(id.as_str()) {
                                    st.current_folder = None;
                                }
                                if st.selected_folder_id.as_deref() == Some(id.as_str()) {
                                    st.selected_folder_id = None;
                                }
                                st.expanded_folders.remove(&id);
                            }
                        }

                        if !trashed_note_ids.is_empty() || !trashed_folder_ids.is_empty() {
                            st.undo_stack.push(crate::state::SidebarAction::TrashBatch {
                                note_ids: trashed_note_ids,
                                folder_ids: trashed_folder_ids,
                            });
                            st.redo_stack.clear();
                        }

                        if cleared_active {
                            st.active_note = None;
                            if let Some((next_id, _)) = st.open_notes.last().cloned()
                                && let Some(ref vault) = st.vault
                                && let Ok(n) = vault.load_note(&next_id)
                            {
                                st.active_note = Some(n.clone());
                                next_open_note = Some(n);
                            }
                        } else if let Some(ref active) = st.active_note.clone()
                            && let Some(ref vault) = st.vault
                            && vault.load_note(&active.id).is_err()
                        {
                            st.open_notes.retain(|(oid, _)| oid != &active.id);
                            st.active_note = None;
                            cleared_active = true;
                        }
                    }

                    if let Some(n) = next_open_note {
                        title_entry_k.set_text(&n.title);
                        crate::buffer_adapter::load_blocks_into_buffer(&buffer_k, &n.blocks);
                    } else if cleared_active {
                        title_entry_k.set_text("");
                        buffer_k.set_text("");
                        content_stack_k.set_visible_child_name("welcome");
                    }

                    let tabs_cb = state_k.borrow().tabs_cb.clone();
                    if let Some(ref f) = *tabs_cb.borrow() {
                        f();
                    }
                    refresh_k();
                    return gtk4::glib::Propagation::Stop;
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
                        let refresh_c = Rc::clone(&refresh_k);
                        let te_r = title_entry_k.clone();
                        gtk4::glib::idle_add_local_once(move || {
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
                                    let tabs_cb = st.tabs_cb.borrow().clone();
                                    if let Some(ref u) = updated {
                                        if let Some(slot) =
                                            st.open_notes.iter_mut().find(|(id, _)| id == &u.id)
                                        {
                                            slot.1 = u.title.clone();
                                        }
                                        if st.active_note.as_ref().map(|a| a.id.as_str())
                                            == Some(u.id.as_str())
                                        {
                                            st.active_note = Some(u.clone());
                                            te_r.set_text(&u.title);
                                        }
                                    }
                                    drop(st);
                                    if let Some(cb) = tabs_cb {
                                        cb();
                                    }
                                    refresh_r();
                                },
                                {
                                    let refresh_cancel = Rc::clone(&refresh_c);
                                    move || {
                                        refresh_cancel();
                                    }
                                },
                            );
                        });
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

    {
        let state_close = Rc::clone(&state);
        window.connect_close_request(move |_| {
            flush_active_note(&state_close);
            gtk4::glib::Propagation::Proceed
        });
    }

    window.maximize();
    window.present();
    gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
}
