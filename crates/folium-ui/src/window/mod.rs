mod create;
mod onboarding;
mod refresh;
mod shortcuts;
mod sidebar_shell;
mod tabs;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use folium_core::{AppConfig, SortOrder, ThemeMode, Vault};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;
use crate::state::{AppState, RefreshCallback, flush_active_note};
use crate::ui::editor::{build_editor_view, install_editor_css};
use crate::ui::settings::build_settings_view;
use crate::ui::sidebar::{
    apply_nav_split_width, apply_overlay_split_width, handle_note_drop,
    install_empty_area_context_menu,
};
use crate::ui::trash::{
    build_trash_sort_popover, build_trash_view, wire_trash_actions, wire_trash_bulk_actions,
};

use create::make_open_create_modal;
use onboarding::build_onboarding;
use refresh::make_refresh_lists;
use shortcuts::install_global_shortcuts;
use sidebar_shell::build_sidebar_shell;
use tabs::wire_tabs_title_and_save;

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

    build_onboarding(&stack, &i18n);

    let sidebar = build_sidebar_shell(&window, &state, &i18n);
    let split_view = sidebar.split_view;
    let sidebar_list = sidebar.sidebar_list;
    let sidebar_empty_zone = sidebar.sidebar_empty_zone;
    let sidebar_scroll = sidebar.sidebar_scroll;
    let sidebar_search_entry = sidebar.sidebar_search_entry;
    let sidebar_new_note_btn = sidebar.sidebar_new_note_btn;
    let sidebar_new_folder_btn = sidebar.sidebar_new_folder_btn;
    let sort_popover = sidebar.sort_popover;
    let sidebar_trash_btn = sidebar.sidebar_trash_btn;
    let sidebar_settings_btn = sidebar.sidebar_settings_btn;
    let footer_row = sidebar.footer_row;
    let rail_footer_row = sidebar.rail_footer_row;
    let top_bars_size_group = sidebar.top_bars_size_group;
    let sidebar_page = sidebar.sidebar_page;
    let apply_sidebar_size = sidebar.apply_sidebar_size;
    let toggle_sidebar = sidebar.toggle_sidebar;

    // Content views.
    install_editor_css();
    let editor = build_editor_view(&window, &state, &i18n, &top_bars_size_group);
    editor.sync_shortcut_tooltips(&i18n, &state.borrow().config.shortcuts);
    let bottom_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    bottom_bars_size_group.add_widget(&footer_row);
    bottom_bars_size_group.add_widget(&rail_footer_row);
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
    let search_view = Rc::new(crate::ui::search::SearchResultsView::new());
    content_stack.add_named(&welcome_toolbar, Some("welcome"));
    content_stack.add_named(&editor.toolbar, Some("editor"));
    content_stack.add_named(&search_view.root, Some("search"));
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

    let refresh_lists_impl = make_refresh_lists(
        &state,
        &refresh_lists,
        &sidebar_list,
        &sidebar_search_entry,
        &trash_view.list,
        &trash_view.search_entry,
        &trash_view.preview_stack,
        &trash_view.preview_title,
        &trash_view.preview_meta,
        &trash_view.preview_buffer,
        &trash_preview_note_id,
        &trash_expanded_folders,
        &content_stack,
        &stack,
        &editor.title_entry,
        &editor.buffer,
        &window,
    );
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

    let open_create_modal = make_open_create_modal(
        &state,
        &stack,
        &content_stack,
        &editor.title_entry,
        &editor.buffer,
        &refresh_lists_impl,
        &i18n,
    );
    {
        let refresh = Rc::clone(&refresh_lists_impl);
        let sv = Rc::clone(&search_view);
        let cstk = content_stack.clone();
        let st_s = Rc::clone(&state);
        let stk_s = stack.clone();
        let entry_s = sidebar_search_entry.clone();
        let te_s = editor.title_entry.clone();
        let buf_s = editor.buffer.clone();
        {
            let entry_esc = sidebar_search_entry.clone();
            let cstk_esc = content_stack.clone();
            let key_ctrl = gtk4::EventControllerKey::new();
            key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
            key_ctrl.connect_key_pressed(move |_, key, _, _| {
                if key == gtk4::gdk::Key::Escape
                    && (!entry_esc.text().is_empty()
                        || cstk_esc.visible_child_name().as_deref() == Some("search"))
                {
                    entry_esc.set_text("");
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            window.add_controller(key_ctrl);
        }

        sidebar_search_entry.connect_search_changed(move |entry| {
            refresh();
            let query = entry.text().trim().to_string();
            if query.is_empty() {
                let has_active = st_s.borrow().active_note.is_some();
                cstk.set_visible_child_name(if has_active { "editor" } else { "welcome" });
                return;
            }

            let notes = {
                let st = st_s.borrow();
                let Some(vault) = st.vault.as_ref() else {
                    return;
                };
                match vault.list_notes() {
                    Ok(list) => list,
                    Err(err) => {
                        eprintln!("Failed to list notes for search: {err}");
                        return;
                    }
                }
            };

            let on_open: crate::ui::search::OnOpenMatch = {
                let st_o = Rc::clone(&st_s);
                let cstk_o = cstk.clone();
                let stk_o = stk_s.clone();
                let entry_o = entry_s.clone();
                let rf_o = Rc::clone(&refresh);
                let te_o = te_s.clone();
                let buf_o = buf_s.clone();
                let q_o = query.clone();
                Rc::new(move |note_id, match_idx| {
                    let loaded = {
                        let st = st_o.borrow();
                        st.vault.as_ref().and_then(|v| v.load_note(&note_id).ok())
                    };
                    if let Some(note) = loaded {
                        let tabs_cb = {
                            let mut st = st_o.borrow_mut();
                            if !st.open_notes.iter().any(|(id, _)| id == &note.id) {
                                st.open_notes.push((note.id.clone(), note.title.clone()));
                            }
                            st.active_note = Some(note.clone());
                            st.tabs_cb.borrow().clone()
                        };
                        te_o.set_text(&note.title);
                        crate::buffer_adapter::load_blocks_into_buffer(&buf_o, &note.blocks);
                        if let Some(cb) = tabs_cb {
                            cb();
                        }
                        entry_o.set_text("");
                        stk_o.set_visible_child_name("editor");
                        cstk_o.set_visible_child_name("editor");
                        rf_o();
                        if let Some(target_idx) = match_idx {
                            let mut it = buf_o.start_iter();
                            let mut cur = 0usize;
                            while let Some((s, e)) = it.forward_search(
                                &q_o,
                                gtk4::TextSearchFlags::CASE_INSENSITIVE,
                                None,
                            ) {
                                if cur == target_idx {
                                    buf_o.select_range(&s, &e);
                                    break;
                                }
                                cur += 1;
                                it = e;
                            }
                        }
                    }
                })
            };

            {
                let st = st_s.borrow();
                sv.update(&query, &notes, &st.i18n, &on_open);
            }
            cstk.set_visible_child_name("search");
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
    wire_tabs_title_and_save(
        &state,
        &editor,
        &stack,
        &content_stack,
        &refresh_lists_impl,
        &i18n,
        &window,
    );

    install_global_shortcuts(
        &window,
        &state,
        &stack,
        &open_create_modal,
        &refresh_lists_impl,
        &editor,
        &content_stack,
        &toggle_sidebar,
    );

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
            if let Some(cfg_path) = AppConfig::default_config_path() {
                let _ = state_close.borrow().config.save_to(&cfg_path);
            }
            gtk4::glib::Propagation::Proceed
        });
    }

    window.maximize();
    window.present();
    gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
}
