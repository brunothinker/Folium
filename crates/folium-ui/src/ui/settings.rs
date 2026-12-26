use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{AutoSaveMode, SidebarSize, ThemeMode};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;
use crate::state::AppState;
use crate::ui::editor::EditorView;
use crate::ui::sidebar::apply_overlay_split_width;

const REPO_URL: &str = "https://github.com/brunothinker/Folium";

pub struct SettingsView {
    pub toolbar: adw::ToolbarView,
    pub split_view: adw::OverlaySplitView,
    pub back_btn: gtk4::Button,
    pub change_vault_btn: gtk4::Button,
    pub vault_path_label: gtk4::Label,
    pub lang_dropdown: gtk4::DropDown,
}

pub fn build_settings_view(
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    i18n: &I18n,
    editor: &EditorView,
    on_sidebar_size_changed: Rc<dyn Fn(SidebarSize)>,
    on_sidebar_width_changed: Rc<dyn Fn(i32)>,
) -> SettingsView {
    let toolbar = adw::ToolbarView::new();
    let back_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("settings.back"))
        .build();

    let view_stack = adw::ViewStack::new();

    let general_page = adw::PreferencesPage::new();

    let vault_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.active_vault"))
        .build();
    let vault_row = adw::ActionRow::builder()
        .title(i18n.t("settings.active_vault"))
        .subtitle(i18n.t("settings.not_configured"))
        .build();
    let vault_path_label = gtk4::Label::builder().visible(false).build();
    {
        let vr = vault_row.clone();
        vault_path_label.connect_label_notify(move |lbl| {
            vr.set_subtitle(&lbl.label());
        });
    }
    let change_vault_btn = gtk4::Button::builder()
        .label(i18n.t("settings.switch_vault"))
        .valign(gtk4::Align::Center)
        .build();
    vault_row.add_suffix(&change_vault_btn);
    vault_group.add(&vault_row);
    general_page.add(&vault_group);

    let lang_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.language"))
        .build();
    let lang_row = adw::ActionRow::builder()
        .title(i18n.t("settings.language"))
        .build();
    let lang_dropdown = gtk4::DropDown::from_strings(&["English", "Português (Brasil)"]);
    lang_dropdown.set_valign(gtk4::Align::Center);
    lang_dropdown.set_selected(if state.borrow().config.language.starts_with("pt") {
        1
    } else {
        0
    });
    lang_row.add_suffix(&lang_dropdown);
    lang_group.add(&lang_row);
    general_page.add(&lang_group);

    let autosave_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.autosave_title"))
        .description(i18n.t("settings.autosave_desc"))
        .build();

    let make_autosave_row = |title: &str, subtitle: &str, chk: &gtk4::CheckButton| {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(subtitle)
            .activatable_widget(chk)
            .build();
        row.add_prefix(chk);
        row
    };

    autosave_group.add(&make_autosave_row(
        i18n.t("settings.autosave_off"),
        i18n.t("settings.autosave_off_desc"),
        &editor.cfg_chk_off,
    ));
    autosave_group.add(&make_autosave_row(
        i18n.t("settings.autosave_on_close"),
        i18n.t("settings.autosave_on_close_desc"),
        &editor.cfg_chk_on_close,
    ));
    autosave_group.add(&make_autosave_row(
        i18n.t("settings.autosave_on_type"),
        i18n.t("settings.autosave_on_type_desc"),
        &editor.cfg_chk_on_type,
    ));
    autosave_group.add(&editor.delay_row);
    general_page.add(&autosave_group);

    let syncing_cfg = Rc::new(RefCell::new(false));
    let bind_cfg_autosave =
        |chk: &gtk4::CheckButton, pop_chk: &gtk4::CheckButton, mode: AutoSaveMode| {
            let asm = Rc::clone(&editor.auto_save_mode);
            let st = Rc::clone(state);
            let m = pop_chk.clone();
            let sync = Rc::clone(&syncing_cfg);
            chk.connect_toggled(move |b| {
                if !b.is_active() || *sync.borrow() {
                    return;
                }
                *sync.borrow_mut() = true;
                *asm.borrow_mut() = mode;
                if !m.is_active() {
                    m.set_active(true);
                }
                {
                    let mut s = st.borrow_mut();
                    let cfg_path = s.config_path.clone();
                    if let Err(err) = s.config.set_auto_save(mode, &cfg_path) {
                        eprintln!("Failed to save auto-save setting: {err}");
                    }
                }
                *sync.borrow_mut() = false;
            });
        };
    bind_cfg_autosave(&editor.cfg_chk_off, &editor.pop_chk_off, AutoSaveMode::Off);
    bind_cfg_autosave(
        &editor.cfg_chk_on_close,
        &editor.pop_chk_on_close,
        AutoSaveMode::OnClose,
    );
    bind_cfg_autosave(
        &editor.cfg_chk_on_type,
        &editor.pop_chk_on_type,
        AutoSaveMode::OnType,
    );

    {
        let d_row = editor.delay_row.clone();
        editor.cfg_chk_on_type.connect_toggled(move |b| {
            d_row.set_sensitive(b.is_active());
        });
    }
    {
        let delay_mem = Rc::clone(&editor.auto_save_delay_ms);
        let st = Rc::clone(state);
        editor.delay_spin.connect_value_changed(move |spin| {
            let ms = (spin.value() * 1000.0).round() as u64;
            *delay_mem.borrow_mut() = ms;
            let mut s = st.borrow_mut();
            let cfg_path = s.config_path.clone();
            let _ = s.config.set_auto_save_delay_ms(ms, &cfg_path);
        });
    }

    let appearance_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.appearance_title"))
        .build();
    let theme_row = adw::ActionRow::builder()
        .title(i18n.t("settings.theme_title"))
        .subtitle(i18n.t("settings.theme_subtitle"))
        .build();
    let theme_dropdown = gtk4::DropDown::from_strings(&[
        i18n.t("settings.theme_system"),
        i18n.t("settings.theme_light"),
        i18n.t("settings.theme_dark"),
    ]);
    theme_dropdown.set_valign(gtk4::Align::Center);
    let init_theme_idx = match state.borrow().config.theme {
        ThemeMode::System => 0,
        ThemeMode::Light => 1,
        ThemeMode::Dark => 2,
    };
    theme_dropdown.set_selected(init_theme_idx);
    {
        let st = Rc::clone(state);
        theme_dropdown.connect_selected_notify(move |dd| {
            let mode = match dd.selected() {
                1 => ThemeMode::Light,
                2 => ThemeMode::Dark,
                _ => ThemeMode::System,
            };
            let adw_scheme = match mode {
                ThemeMode::System => adw::ColorScheme::Default,
                ThemeMode::Light => adw::ColorScheme::ForceLight,
                ThemeMode::Dark => adw::ColorScheme::ForceDark,
            };
            adw::StyleManager::default().set_color_scheme(adw_scheme);
            let mut s = st.borrow_mut();
            let cfg_path = s.config_path.clone();
            let _ = s.config.set_theme(mode, &cfg_path);
        });
    }
    theme_row.add_suffix(&theme_dropdown);
    appearance_group.add(&theme_row);

    let appearance_page = adw::PreferencesPage::new();
    appearance_page.add(&appearance_group);

    let sidebar_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.sidebar_size_group"))
        .build();
    let sidebar_size_row = adw::ActionRow::builder()
        .title(i18n.t("settings.sidebar_size_title"))
        .subtitle(i18n.t("settings.sidebar_size_subtitle"))
        .build();
    let sidebar_size_dropdown = gtk4::DropDown::from_strings(&[
        i18n.t("settings.sidebar_size_compact"),
        i18n.t("settings.sidebar_size_medium"),
        i18n.t("settings.sidebar_size_large"),
    ]);
    sidebar_size_dropdown.set_valign(gtk4::Align::Center);
    let init_size_idx = match state.borrow().config.sidebar_size {
        SidebarSize::Compact => 0,
        SidebarSize::Medium => 1,
        SidebarSize::Large => 2,
    };
    sidebar_size_dropdown.set_selected(init_size_idx);
    {
        let st = Rc::clone(state);
        let apply_cb = Rc::clone(&on_sidebar_size_changed);
        sidebar_size_dropdown.connect_selected_notify(move |dd| {
            let size = match dd.selected() {
                0 => SidebarSize::Compact,
                2 => SidebarSize::Large,
                _ => SidebarSize::Medium,
            };
            apply_cb(size);
            let mut s = st.borrow_mut();
            let cfg_path = s.config_path.clone();
            let _ = s.config.set_sidebar_size(size, &cfg_path);
        });
    }
    sidebar_size_row.add_suffix(&sidebar_size_dropdown);
    sidebar_group.add(&sidebar_size_row);

    let width_adj = gtk4::Adjustment::builder()
        .lower(240.0)
        .upper(480.0)
        .step_increment(10.0)
        .page_increment(20.0)
        .value(state.borrow().config.sidebar_width as f64)
        .build();
    let sidebar_width_row = adw::SpinRow::builder()
        .title(i18n.t("settings.sidebar_width_title"))
        .subtitle(i18n.t("settings.sidebar_width_subtitle"))
        .adjustment(&width_adj)
        .digits(0)
        .build();
    let settings_split_holder: Rc<RefCell<Option<adw::OverlaySplitView>>> =
        Rc::new(RefCell::new(None));
    let apply_width_btn = gtk4::Button::builder()
        .label(i18n.t("settings.sidebar_width_apply"))
        .valign(gtk4::Align::Center)
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();
    sidebar_width_row.add_suffix(&apply_width_btn);

    {
        let state_ref = Rc::clone(state);
        let apply_btn_ref = apply_width_btn.clone();
        sidebar_width_row.connect_value_notify(move |row| {
            let current_cfg = state_ref.borrow().config.sidebar_width;
            let pending = row.value().round() as i32;
            apply_btn_ref.set_sensitive(pending != current_cfg);
        });
    }
    {
        let state_ref = Rc::clone(state);
        let apply_w_cb = Rc::clone(&on_sidebar_width_changed);
        let split_holder = Rc::clone(&settings_split_holder);
        let row_ref = sidebar_width_row.clone();
        apply_width_btn.connect_clicked(move |btn| {
            let width = row_ref.value().round() as i32;
            if let Some(ref s_split) = *split_holder.borrow() {
                apply_overlay_split_width(s_split, width);
            }
            apply_w_cb(width);
            let mut s = state_ref.borrow_mut();
            let cfg_path = s.config_path.clone();
            let _ = s.config.set_sidebar_width(width, &cfg_path);
            btn.set_sensitive(false);
        });
    }
    sidebar_group.add(&sidebar_width_row);

    let restore_sidebar_row = adw::ActionRow::builder()
        .title(i18n.t("settings.sidebar_restore_default"))
        .subtitle(i18n.t("settings.sidebar_restore_default_subtitle"))
        .build();
    let restore_sidebar_btn = gtk4::Button::builder()
        .label(i18n.t("settings.sidebar_restore_default"))
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    {
        let state_ref = Rc::clone(state);
        let size_dd_ref = sidebar_size_dropdown.clone();
        let width_row_ref = sidebar_width_row.clone();
        let apply_btn_ref = apply_width_btn.clone();
        let apply_size_cb = Rc::clone(&on_sidebar_size_changed);
        let apply_w_cb = Rc::clone(&on_sidebar_width_changed);
        let split_holder = Rc::clone(&settings_split_holder);

        let window_ref = window.clone();
        let confirm_title = i18n.t("settings.sidebar_restore_confirm_title").to_string();
        let confirm_body = i18n.t("settings.sidebar_restore_confirm_body").to_string();
        let cancel_label = i18n.t("settings.sidebar_restore_cancel").to_string();
        let restore_label = i18n.t("settings.sidebar_restore_default").to_string();
        restore_sidebar_btn.connect_clicked(move |_| {
            let dialog = adw::MessageDialog::builder()
                .transient_for(&window_ref)
                .modal(true)
                .heading(&confirm_title)
                .body(&confirm_body)
                .build();
            dialog.add_response("cancel", &cancel_label);
            dialog.add_response("restore", &restore_label);
            dialog.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");

            let state_ref = Rc::clone(&state_ref);
            let size_dd_ref = size_dd_ref.clone();
            let width_row_ref = width_row_ref.clone();
            let apply_btn_ref = apply_btn_ref.clone();
            let apply_size_cb = Rc::clone(&apply_size_cb);
            let apply_w_cb = Rc::clone(&apply_w_cb);
            let split_holder = Rc::clone(&split_holder);

            dialog.connect_response(None, move |_, response| {
                if response == "restore" {
                    let default_size = SidebarSize::Medium;
                    let default_width: i32 = 360;

                    size_dd_ref.set_selected(1); // Medium
                    width_row_ref.set_value(default_width as f64);

                    apply_size_cb(default_size);
                    if let Some(ref s_split) = *split_holder.borrow() {
                        apply_overlay_split_width(s_split, default_width);
                    }
                    apply_w_cb(default_width);

                    let mut s = state_ref.borrow_mut();
                    let cfg_path = s.config_path.clone();
                    let _ = s.config.set_sidebar_size(default_size, &cfg_path);
                    let _ = s.config.set_sidebar_width(default_width, &cfg_path);

                    apply_btn_ref.set_sensitive(false);
                }
            });
            dialog.present();
        });
    }
    restore_sidebar_row.add_suffix(&restore_sidebar_btn);
    sidebar_group.add(&restore_sidebar_row);
    appearance_page.add(&sidebar_group);

    let about_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.about_title"))
        .build();
    let version_row = adw::ActionRow::builder()
        .title(i18n.t("settings.about_version"))
        .subtitle(env!("CARGO_PKG_VERSION"))
        .build();
    let license_row = adw::ActionRow::builder()
        .title(i18n.t("settings.about_license"))
        .subtitle("GPL-3.0")
        .build();
    let storage_row = adw::ActionRow::builder()
        .title(i18n.t("settings.about_storage"))
        .build();
    about_group.add(&version_row);
    about_group.add(&license_row);
    about_group.add(&storage_row);

    general_page.add(&about_group);

    view_stack.add_titled_with_icon(
        &general_page,
        Some("general"),
        i18n.t("settings.tab_general"),
        "emblem-system-symbolic",
    );
    view_stack.add_titled_with_icon(
        &appearance_page,
        Some("appearance"),
        i18n.t("settings.tab_appearance"),
        "preferences-desktop-theme-symbolic",
    );

    let shortcuts_page = crate::ui::settings_shortcuts::build_shortcuts_page(window, state, i18n);

    view_stack.add_titled_with_icon(
        &shortcuts_page,
        Some("shortcuts"),
        i18n.t("settings.tab_shortcuts"),
        "preferences-desktop-keyboard-shortcuts-symbolic",
    );

    let settings_sidebar_toolbar = adw::ToolbarView::builder()
        .top_bar_style(adw::ToolbarStyle::Flat)
        .build();
    let settings_sidebar_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .css_classes(["folium-sidebar"])
        .build();

    // Header matching window.rs exactly (ToolbarView + show_title(false) + title-3)
    let sidebar_header = adw::HeaderBar::builder().show_title(false).build();
    let sidebar_title = gtk4::Label::builder()
        .label(i18n.t("settings.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
        .build();
    sidebar_header.pack_start(&sidebar_title);
    let close_content = adw::ButtonContent::builder()
        .icon_name("go-previous-symbolic")
        .label(i18n.t("settings.close"))
        .build();
    back_btn.set_child(Some(&close_content));
    back_btn.set_tooltip_text(Some(i18n.t("settings.close")));
    back_btn.remove_css_class("flat");
    back_btn.remove_css_class("circular");
    back_btn.add_css_class("raised");
    back_btn.add_css_class("opaque");
    sidebar_header.pack_end(&back_btn);
    settings_sidebar_toolbar.add_top_bar(&sidebar_header);

    // Search row matching window.rs (uses `sidebar-actions` CSS class so density applies)
    let settings_actions_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .height_request(34)
        .css_classes(["sidebar-actions"])
        .build();
    let settings_search = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("settings.search_placeholder"))
        .hexpand(true)
        .build();
    settings_actions_row.append(&settings_search);
    settings_sidebar_box.append(&settings_actions_row);
    settings_sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let settings_nav_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::Single)
        .css_classes(["navigation-sidebar"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .vexpand(true)
        .build();

    // Symbolic icons so they match the monochrome look of the main sidebar
    let nav_items = [
        (
            "general",
            i18n.t("settings.tab_general"),
            "emblem-system-symbolic",
        ),
        (
            "appearance",
            i18n.t("settings.tab_appearance"),
            "applications-graphics-symbolic",
        ),
        (
            "shortcuts",
            i18n.t("settings.tab_shortcuts"),
            "input-keyboard-symbolic",
        ),
    ];

    let nav_rows: Rc<RefCell<Vec<(gtk4::ListBoxRow, String)>>> = Rc::new(RefCell::new(Vec::new()));
    for (page_name, label, icon_name) in nav_items {
        let row_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(6)
            .margin_end(6)
            .build();
        let icon = gtk4::Image::from_icon_name(icon_name);
        let lbl = gtk4::Label::new(Some(label));
        lbl.set_xalign(0.0);
        row_box.append(&icon);
        row_box.append(&lbl);

        let row = gtk4::ListBoxRow::builder().child(&row_box).build();
        row.set_widget_name(page_name);
        settings_nav_list.append(&row);
        nav_rows.borrow_mut().push((row, label.to_lowercase()));
    }

    if let Some(first_row) = settings_nav_list.row_at_index(0) {
        settings_nav_list.select_row(Some(&first_row));
    }

    {
        let stack_ref = view_stack.clone();
        settings_nav_list.connect_row_selected(move |_, row| {
            if let Some(r) = row {
                let name = r.widget_name();
                if !name.is_empty() {
                    stack_ref.set_visible_child_name(&name);
                }
            }
        });
    }

    // Filter sidebar categories as the user types
    {
        let rows_ref = Rc::clone(&nav_rows);
        settings_search.connect_search_changed(move |entry| {
            let query = entry.text().trim().to_lowercase();
            for (row, label_lower) in rows_ref.borrow().iter() {
                let visible = query.is_empty() || label_lower.contains(&query);
                row.set_visible(visible);
            }
        });
    }

    settings_sidebar_box.append(&settings_nav_list);

    // Footer matching window.rs sidebar_footer spacing and margins
    let settings_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    settings_footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let github_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    github_btn_content.append(&gtk4::Image::from_icon_name("web-browser-symbolic"));
    github_btn_content.append(
        &gtk4::Label::builder()
            .label(i18n.t("settings.github_repo"))
            .xalign(0.0)
            .build(),
    );

    let github_btn = gtk4::Button::builder()
        .child(&github_btn_content)
        .tooltip_text(REPO_URL)
        .css_classes(["flat", "sidebar-settings-btn"])
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .height_request(34)
        .build();
    {
        let win_ref = window.clone();
        github_btn.connect_clicked(move |_| {
            let launcher = gtk4::UriLauncher::new(REPO_URL);
            launcher.launch(Some(&win_ref), gtk4::gio::Cancellable::NONE, |_| {});
        });
    }
    let footer_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    footer_row.append(&github_btn);
    settings_footer.append(&footer_row);
    settings_sidebar_box.append(&settings_footer);
    settings_sidebar_toolbar.set_content(Some(&settings_sidebar_box));

    // Right pane: HeaderBar with window controls + ViewStack content
    let right_toolbar = adw::ToolbarView::new();
    let right_header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(true)
        .build();
    right_header.set_title_widget(Some(&gtk4::Label::new(Some(""))));
    right_toolbar.add_top_bar(&right_header);
    view_stack.set_hexpand(true);
    view_stack.set_vexpand(true);
    right_toolbar.set_content(Some(&view_stack));

    // Same split view rules as main window & Trash
    let init_w = state.borrow().config.sidebar_width as f64;
    let settings_split = adw::OverlaySplitView::builder()
        .min_sidebar_width(init_w)
        .max_sidebar_width(init_w)
        .sidebar_width_fraction(0.0)
        .sidebar(&settings_sidebar_toolbar)
        .content(&right_toolbar)
        .show_sidebar(true)
        .hexpand(true)
        .vexpand(true)
        .build();

    *settings_split_holder.borrow_mut() = Some(settings_split.clone());
    toolbar.set_content(Some(&settings_split));

    SettingsView {
        split_view: settings_split,
        toolbar,
        back_btn,
        change_vault_btn,
        vault_path_label,
        lang_dropdown,
    }
}
