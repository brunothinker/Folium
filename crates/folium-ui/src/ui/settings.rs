const REPO_URL: &str = "https://github.com/brunothinker/Folium";

fn hide_all_shortcut_reload_buttons(root: &gtk4::Widget) {
    if root.widget_name() == "shortcut-reload-btn" {
        root.set_visible(false);
        root.set_sensitive(false);
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        hide_all_shortcut_reload_buttons(&w);
        child = w.next_sibling();
    }
}

fn set_modal_conflict(win: &adw::Window, msg: Option<&str>) {
    let Some(root) = win.content() else {
        return;
    };
    let container = root
        .clone()
        .downcast::<adw::ToolbarView>()
        .ok()
        .and_then(|tv| tv.content())
        .unwrap_or(root);
    let Ok(vbox) = container.downcast::<gtk4::Box>() else {
        return;
    };
    let mut child = vbox.first_child();
    while let Some(w) = child {
        if w.widget_name() == "shortcut-conflict-label"
            && let Ok(lbl) = w.clone().downcast::<gtk4::Label>()
        {
            if let Some(text) = msg {
                lbl.set_label(text);
                lbl.set_visible(true);
            } else {
                lbl.set_visible(false);
            }
            return;
        }
        child = w.next_sibling();
    }
    if let Some(text) = msg {
        let lbl = gtk4::Label::builder()
            .name("shortcut-conflict-label")
            .label(text)
            .wrap(true)
            .xalign(0.0)
            .css_classes(["caption", "error"])
            .build();
        vbox.append(&lbl);
    }
}

use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{AutoSaveMode, ShortcutsConfig, SidebarSize, ThemeMode};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;
use crate::shortcuts::format_captured_shortcut;
use crate::state::AppState;
use crate::ui::editor::EditorView;

pub struct SettingsView {
    pub toolbar: adw::ToolbarView,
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
            let w = width.clamp(240, 480) as f64;
            if let Some(ref s_split) = *split_holder.borrow() {
                s_split.set_min_sidebar_width(w);
                s_split.set_max_sidebar_width(w);
                s_split.set_sidebar_width_fraction(0.0);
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
                    let w = default_width as f64;
                    if let Some(ref s_split) = *split_holder.borrow() {
                        s_split.set_min_sidebar_width(w);
                        s_split.set_max_sidebar_width(w);
                        s_split.set_sidebar_width_fraction(0.0);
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

    let sc_init = {
        let st = state.borrow();
        st.config.shortcuts.clone()
    };

    let shortcuts_page = adw::PreferencesPage::new();
    let intro_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.tab_shortcuts"))
        .description(i18n.t("settings.shortcuts_desc"))
        .build();
    shortcuts_page.add(&intro_group);

    let vault_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.shortcuts_group_vault"))
        .build();
    let edit_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.shortcuts_group_edit"))
        .build();
    let format_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.shortcuts_group_format"))
        .build();
    let view_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.shortcuts_group_view"))
        .build();

    let sc_rename_val = Rc::new(RefCell::new(sc_init.rename));
    let sc_delete_val = Rc::new(RefCell::new(sc_init.delete));
    let sc_save_val = Rc::new(RefCell::new(sc_init.save_note));
    let sc_new_note_val = Rc::new(RefCell::new(sc_init.new_note));
    let sc_new_folder_val = Rc::new(RefCell::new(sc_init.new_folder));
    let sc_zoom_in_val = Rc::new(RefCell::new(sc_init.zoom_in));
    let sc_zoom_out_val = Rc::new(RefCell::new(sc_init.zoom_out));
    let sc_zoom_reset_val = Rc::new(RefCell::new(sc_init.zoom_reset));
    let sc_find_val = Rc::new(RefCell::new(sc_init.find_in_note));
    let sc_bold_val = Rc::new(RefCell::new(sc_init.bold));
    let sc_italic_val = Rc::new(RefCell::new(sc_init.italic));
    let sc_underline_val = Rc::new(RefCell::new(sc_init.underline));
    let sc_strike_val = Rc::new(RefCell::new(sc_init.strikethrough));
    let sc_undo_val = Rc::new(RefCell::new(sc_init.undo));
    let sc_redo_val = Rc::new(RefCell::new(sc_init.redo));

    let all_shortcuts: Vec<(&'static str, String, Rc<RefCell<String>>)> = vec![
        (
            "rename",
            i18n.t("settings.shortcut_rename").to_string(),
            Rc::clone(&sc_rename_val),
        ),
        (
            "delete",
            i18n.t("settings.shortcut_delete").to_string(),
            Rc::clone(&sc_delete_val),
        ),
        (
            "save_note",
            i18n.t("settings.shortcut_save").to_string(),
            Rc::clone(&sc_save_val),
        ),
        (
            "new_note",
            i18n.t("settings.shortcut_new_note").to_string(),
            Rc::clone(&sc_new_note_val),
        ),
        (
            "new_folder",
            i18n.t("settings.shortcut_new_folder").to_string(),
            Rc::clone(&sc_new_folder_val),
        ),
        (
            "zoom_in",
            i18n.t("settings.shortcut_zoom_in").to_string(),
            Rc::clone(&sc_zoom_in_val),
        ),
        (
            "zoom_out",
            i18n.t("settings.shortcut_zoom_out").to_string(),
            Rc::clone(&sc_zoom_out_val),
        ),
        (
            "zoom_reset",
            i18n.t("settings.shortcut_zoom_reset").to_string(),
            Rc::clone(&sc_zoom_reset_val),
        ),
        (
            "find_in_note",
            i18n.t("settings.shortcut_find_in_note").to_string(),
            Rc::clone(&sc_find_val),
        ),
        (
            "bold",
            i18n.t("settings.shortcut_bold").to_string(),
            Rc::clone(&sc_bold_val),
        ),
        (
            "italic",
            i18n.t("settings.shortcut_italic").to_string(),
            Rc::clone(&sc_italic_val),
        ),
        (
            "underline",
            i18n.t("settings.shortcut_underline").to_string(),
            Rc::clone(&sc_underline_val),
        ),
        (
            "strikethrough",
            i18n.t("settings.shortcut_strikethrough").to_string(),
            Rc::clone(&sc_strike_val),
        ),
        (
            "undo",
            i18n.t("settings.shortcut_undo").to_string(),
            Rc::clone(&sc_undo_val),
        ),
        (
            "redo",
            i18n.t("settings.shortcut_redo").to_string(),
            Rc::clone(&sc_redo_val),
        ),
    ];

    let save_shortcuts_now: Rc<dyn Fn()> = Rc::new({
        let state_sc = Rc::clone(state);
        let v_rename = Rc::clone(&sc_rename_val);
        let v_delete = Rc::clone(&sc_delete_val);
        let v_save = Rc::clone(&sc_save_val);
        let v_note = Rc::clone(&sc_new_note_val);
        let v_folder = Rc::clone(&sc_new_folder_val);
        let v_zoom_in = Rc::clone(&sc_zoom_in_val);
        let v_zoom_out = Rc::clone(&sc_zoom_out_val);
        let v_zoom_reset = Rc::clone(&sc_zoom_reset_val);
        let v_find = Rc::clone(&sc_find_val);
        let v_bold = Rc::clone(&sc_bold_val);
        let v_italic = Rc::clone(&sc_italic_val);
        let v_underline = Rc::clone(&sc_underline_val);
        let v_strike = Rc::clone(&sc_strike_val);
        let v_undo = Rc::clone(&sc_undo_val);
        let v_redo = Rc::clone(&sc_redo_val);
        move || {
            let mut st = state_sc.borrow_mut();
            let config_path = st.config_path.clone();
            let updated = ShortcutsConfig {
                rename: v_rename.borrow().clone(),
                delete: v_delete.borrow().clone(),
                save_note: v_save.borrow().clone(),
                new_note: v_note.borrow().clone(),
                new_folder: v_folder.borrow().clone(),
                zoom_in: v_zoom_in.borrow().clone(),
                zoom_out: v_zoom_out.borrow().clone(),
                zoom_reset: v_zoom_reset.borrow().clone(),
                find_in_note: v_find.borrow().clone(),
                bold: v_bold.borrow().clone(),
                italic: v_italic.borrow().clone(),
                underline: v_underline.borrow().clone(),
                strikethrough: v_strike.borrow().clone(),
                undo: v_undo.borrow().clone(),
                redo: v_redo.borrow().clone(),
            };
            let _ = st.config.set_shortcuts(updated, &config_path);
        }
    });

    let add_shortcut_label = i18n.t("settings.shortcut_add").to_string();
    let display_sc = |s: &str| -> String {
        if s.trim().is_empty() {
            add_shortcut_label.clone()
        } else {
            s.to_string()
        }
    };

    let modal_title_prefix = i18n.t("settings.shortcut_modal_title").to_string();
    let modal_desc = i18n.t("settings.shortcut_modal_desc").to_string();
    let waiting_keys_label = i18n.t("settings.shortcut_waiting").to_string();
    let modal_hint = i18n.t("settings.shortcut_hint").to_string();
    let cancel_label = i18n.t("settings.cancel").to_string();
    let confirm_label = i18n.t("settings.confirm").to_string();
    let conflict_tpl = i18n.t("settings.shortcut_conflict").to_string();

    let open_shortcut_modal = {
        let parent_win = window.clone();
        Rc::new(
            move |action_label: String,
                  value_rc: Rc<RefCell<String>>,
                  btn_ref: gtk4::Button,
                  save_fn: Rc<dyn Fn()>| {
                let dlg = adw::Window::builder()
                    .title(format!("{modal_title_prefix} - {action_label}"))
                    .transient_for(&parent_win)
                    .modal(true)
                    .default_width(420)
                    .resizable(false)
                    .build();

                let dlg_toolbar = adw::ToolbarView::new();
                let dlg_header = adw::HeaderBar::builder()
                    .show_start_title_buttons(false)
                    .show_end_title_buttons(false)
                    .build();
                let cancel_btn = gtk4::Button::builder().label(&cancel_label).build();
                let confirm_btn = gtk4::Button::builder()
                    .label(&confirm_label)
                    .css_classes(["suggested-action"])
                    .sensitive(false)
                    .build();
                dlg_header.pack_start(&cancel_btn);
                dlg_header.pack_end(&confirm_btn);
                dlg_toolbar.add_top_bar(&dlg_header);

                let content = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .spacing(16)
                    .margin_top(20)
                    .margin_bottom(24)
                    .margin_start(24)
                    .margin_end(24)
                    .build();

                let desc = gtk4::Label::builder()
                    .label(&modal_desc)
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["dim-label"])
                    .build();

                let current = value_rc.borrow().clone();
                let preview_label = gtk4::Label::builder()
                    .label(if current.trim().is_empty() {
                        waiting_keys_label.as_str()
                    } else {
                        &current
                    })
                    .css_classes(["title-2"])
                    .halign(gtk4::Align::Center)
                    .valign(gtk4::Align::Center)
                    .margin_top(18)
                    .margin_bottom(18)
                    .margin_start(16)
                    .margin_end(16)
                    .build();

                let preview_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .css_classes(["card"])
                    .halign(gtk4::Align::Fill)
                    .build();
                preview_box.append(&preview_label);

                let hint = gtk4::Label::builder()
                    .label(&modal_hint)
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["caption", "dim-label"])
                    .build();

                content.append(&desc);
                content.append(&preview_box);
                let conflict_label = gtk4::Label::builder()
                    .wrap(true)
                    .xalign(0.0)
                    .css_classes(["caption", "error"])
                    .visible(false)
                    .build();
                content.append(&conflict_label);
                content.append(&hint);
                dlg_toolbar.set_content(Some(&content));
                dlg.set_content(Some(&dlg_toolbar));

                let captured: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

                let key_ctrl = gtk4::EventControllerKey::new();
                key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
                {
                    let d = dlg.clone();
                    let cap = Rc::clone(&captured);
                    let lbl = preview_label.clone();
                    let all_shortcuts = all_shortcuts.clone();
                    let ok_btn = confirm_btn.clone();
                    let conflict_tpl = conflict_tpl.clone();
                    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
                        if key == gtk4::gdk::Key::Escape {
                            d.close();
                            return gtk4::glib::Propagation::Stop;
                        }
                        if let Some(formatted) = format_captured_shortcut(key, mods) {
                            let entries_owned: Vec<(&str, String)> = all_shortcuts
                                .iter()
                                .map(|(id, _, rc)| (*id, rc.borrow().clone()))
                                .collect();
                            let entries_ref: Vec<(&str, &str)> = entries_owned
                                .iter()
                                .map(|(id, expr)| (*id, expr.as_str()))
                                .collect();
                            let current_id = all_shortcuts
                                .iter()
                                .find(|(_, label, _)| label == &action_label)
                                .map(|(id, _, _)| *id)
                                .unwrap_or("");
                            let conflict_name = crate::shortcuts::find_shortcut_conflict(
                                &entries_ref,
                                current_id,
                                &formatted,
                            )
                            .and_then(|cid| {
                                all_shortcuts
                                    .iter()
                                    .find(|(id, _, _)| *id == cid)
                                    .map(|(_, label, _)| label.clone())
                            });
                            lbl.set_label(&formatted);
                            if let Some(other_fn) = conflict_name {
                                *cap.borrow_mut() = None;
                                ok_btn.set_sensitive(false);
                                set_modal_conflict(
                                    &d,
                                    Some(
                                        &conflict_tpl
                                            .replace("{shortcut}", &formatted)
                                            .replace("{action}", &other_fn),
                                    ),
                                );
                            } else {
                                *cap.borrow_mut() = Some(formatted);
                                ok_btn.set_sensitive(true);
                                conflict_label.set_visible(false);
                                set_modal_conflict(&d, None);
                            }
                        }
                        gtk4::glib::Propagation::Stop
                    });
                }
                dlg.add_controller(key_ctrl);

                {
                    let d = dlg.clone();
                    cancel_btn.connect_clicked(move |_| d.close());
                }
                {
                    let d = dlg.clone();
                    let cap = Rc::clone(&captured);
                    let val = Rc::clone(&value_rc);
                    let b = btn_ref.clone();
                    let save = Rc::clone(&save_fn);
                    confirm_btn.connect_clicked(move |_| {
                        if let Some(new_sc) = cap.borrow().clone() {
                            *val.borrow_mut() = new_sc.clone();
                            if new_sc.is_empty() {
                                b.remove_css_class("suggested-action");
                            } else {
                                b.add_css_class("suggested-action");
                            }
                            b.set_label(&new_sc);
                            save();
                        }
                        d.close();
                    });
                }

                dlg.present();
            },
        )
    };

    let set_tooltip = i18n.t("settings.shortcut_set_tooltip");
    let remove_tooltip = i18n.t("settings.shortcut_remove_tooltip");
    let add_shortcut_for_clear = add_shortcut_label.clone();

    let make_shortcut_row = |label: &str, value_rc: Rc<RefCell<String>>| {
        let initial = display_sc(&value_rc.borrow());
        let btn = gtk4::Button::builder()
            .label(&initial)
            .valign(gtk4::Align::Center)
            .tooltip_text(set_tooltip)
            .build();

        let clear_btn = gtk4::Button::builder()
            .icon_name("user-trash-symbolic")
            .valign(gtk4::Align::Center)
            .tooltip_text(remove_tooltip)
            .css_classes(["flat", "circular", "destructive-action"])
            .build();

        let row = adw::ActionRow::builder()
            .title(label)
            .activatable_widget(&btn)
            .build();

        {
            let opener = Rc::clone(&open_shortcut_modal);
            let lbl_owned = label.to_string();
            let val = Rc::clone(&value_rc);
            let b_ref = btn.clone();
            let save_fn = Rc::clone(&save_shortcuts_now);
            btn.connect_clicked(move |_| {
                opener(
                    lbl_owned.clone(),
                    Rc::clone(&val),
                    b_ref.clone(),
                    Rc::clone(&save_fn),
                );
            });
        }

        {
            let val = Rc::clone(&value_rc);
            let b_ref = btn.clone();
            let save_fn = Rc::clone(&save_shortcuts_now);
            let clear_label = add_shortcut_for_clear.clone();
            clear_btn.connect_clicked(move |_| {
                *val.borrow_mut() = String::new();
                b_ref.remove_css_class("suggested-action");
                b_ref.set_label(&clear_label);
                save_fn();
            });
        }

        row.add_suffix(&btn);
        row.add_suffix(&clear_btn);
        (row, btn)
    };

    let (row_rename, btn_rename) = make_shortcut_row(
        i18n.t("settings.shortcut_rename"),
        Rc::clone(&sc_rename_val),
    );
    let (row_delete, btn_delete) = make_shortcut_row(
        i18n.t("settings.shortcut_delete"),
        Rc::clone(&sc_delete_val),
    );
    let (row_save, btn_save) =
        make_shortcut_row(i18n.t("settings.shortcut_save"), Rc::clone(&sc_save_val));
    let (row_new_note, btn_new_note) = make_shortcut_row(
        i18n.t("settings.shortcut_new_note"),
        Rc::clone(&sc_new_note_val),
    );
    let (row_new_folder, btn_new_folder) = make_shortcut_row(
        i18n.t("settings.shortcut_new_folder"),
        Rc::clone(&sc_new_folder_val),
    );
    let (row_zoom_in, btn_zoom_in) = make_shortcut_row(
        i18n.t("settings.shortcut_zoom_in"),
        Rc::clone(&sc_zoom_in_val),
    );
    let (row_zoom_out, btn_zoom_out) = make_shortcut_row(
        i18n.t("settings.shortcut_zoom_out"),
        Rc::clone(&sc_zoom_out_val),
    );
    let (row_zoom_reset, btn_zoom_reset) = make_shortcut_row(
        i18n.t("settings.shortcut_zoom_reset"),
        Rc::clone(&sc_zoom_reset_val),
    );
    let (row_find, btn_find) = make_shortcut_row(
        i18n.t("settings.shortcut_find_in_note"),
        Rc::clone(&sc_find_val),
    );
    let (row_bold, btn_bold) =
        make_shortcut_row(i18n.t("settings.shortcut_bold"), Rc::clone(&sc_bold_val));
    let (row_italic, btn_italic) = make_shortcut_row(
        i18n.t("settings.shortcut_italic"),
        Rc::clone(&sc_italic_val),
    );
    let (row_underline, btn_underline) = make_shortcut_row(
        i18n.t("settings.shortcut_underline"),
        Rc::clone(&sc_underline_val),
    );
    let (row_strike, btn_strike) = make_shortcut_row(
        i18n.t("settings.shortcut_strikethrough"),
        Rc::clone(&sc_strike_val),
    );
    let (row_undo, btn_undo) =
        make_shortcut_row(i18n.t("settings.shortcut_undo"), Rc::clone(&sc_undo_val));
    let (row_redo, btn_redo) =
        make_shortcut_row(i18n.t("settings.shortcut_redo"), Rc::clone(&sc_redo_val));

    vault_group.add(&row_rename);
    vault_group.add(&row_delete);
    vault_group.add(&row_save);
    vault_group.add(&row_new_note);
    vault_group.add(&row_new_folder);

    edit_group.add(&row_find);
    edit_group.add(&row_undo);
    edit_group.add(&row_redo);

    format_group.add(&row_bold);
    format_group.add(&row_italic);
    format_group.add(&row_underline);
    format_group.add(&row_strike);

    view_group.add(&row_zoom_in);
    view_group.add(&row_zoom_out);
    view_group.add(&row_zoom_reset);

    fn attach_row_reload(
        row: &adw::ActionRow,
        val: &Rc<RefCell<String>>,
        btn: &gtk4::Button,
        default_shortcut: &str,
        tooltip_label: &str,
        add_label: &str,
        save_fn: &Rc<dyn Fn()>,
    ) -> Rc<dyn Fn()> {
        let reload_btn = gtk4::Button::builder()
            .icon_name("view-refresh-symbolic")
            .valign(gtk4::Align::Center)
            .tooltip_text(tooltip_label)
            .css_name("flat")
            .build();

        let sync_ui: Rc<dyn Fn()> = {
            let val = Rc::clone(val);
            let btn = btn.clone();
            let reload_btn = reload_btn.clone();
            let default_s = default_shortcut.to_string();
            let add_label = add_label.to_string();
            Rc::new(move || {
                let cur = val.borrow().clone();
                let is_custom = cur != default_s;
                btn.set_label(if cur.is_empty() { &add_label } else { &cur });
                reload_btn.set_widget_name("shortcut-reload-btn");
                reload_btn.set_visible(is_custom);
                reload_btn.set_sensitive(is_custom);
            })
        };

        sync_ui();

        let val_c = Rc::clone(val);
        let save_c = Rc::clone(save_fn);
        let default_s = default_shortcut.to_string();
        let sync_c = Rc::clone(&sync_ui);
        reload_btn.connect_clicked(move |_| {
            *val_c.borrow_mut() = default_s.clone();
            save_c();
            sync_c();
        });

        // Re-sync immediately whenever the shortcut button label changes (e.g. after clicking delete/trash)
        let default_on_label = default_shortcut.to_string();
        let reload_on_label = reload_btn.clone();
        btn.connect_label_notify(move |b| {
            let lbl = b.label().unwrap_or_default();
            let is_custom = lbl.as_str() != default_on_label;
            reload_on_label.set_visible(is_custom);
            reload_on_label.set_sensitive(is_custom);
        });
        // Re-sync whenever the shortcut button is clicked (covers record/clear flows after dialog/key capture)
        let sync_after_btn = Rc::clone(&sync_ui);
        btn.connect_clicked(move |_| {
            let sync_idle = Rc::clone(&sync_after_btn);
            gtk4::glib::idle_add_local_once(move || {
                sync_idle();
            });
        });

        row.add_suffix(&reload_btn);
        sync_ui
    }

    let def_shortcuts = folium_core::config::ShortcutsConfig::default();
    let reload_tip = i18n.t("settings.shortcut_reset_one");
    let _reload_syncs: Vec<Rc<dyn Fn()>> = vec![
        attach_row_reload(
            &row_rename,
            &sc_rename_val,
            &btn_rename,
            &def_shortcuts.rename,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_delete,
            &sc_delete_val,
            &btn_delete,
            &def_shortcuts.delete,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_save,
            &sc_save_val,
            &btn_save,
            &def_shortcuts.save_note,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_new_note,
            &sc_new_note_val,
            &btn_new_note,
            &def_shortcuts.new_note,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_new_folder,
            &sc_new_folder_val,
            &btn_new_folder,
            &def_shortcuts.new_folder,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_find,
            &sc_find_val,
            &btn_find,
            &def_shortcuts.find_in_note,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_bold,
            &sc_bold_val,
            &btn_bold,
            &def_shortcuts.bold,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_italic,
            &sc_italic_val,
            &btn_italic,
            &def_shortcuts.italic,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_underline,
            &sc_underline_val,
            &btn_underline,
            &def_shortcuts.underline,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_strike,
            &sc_strike_val,
            &btn_strike,
            &def_shortcuts.strikethrough,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_undo,
            &sc_undo_val,
            &btn_undo,
            &def_shortcuts.undo,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_redo,
            &sc_redo_val,
            &btn_redo,
            &def_shortcuts.redo,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_zoom_in,
            &sc_zoom_in_val,
            &btn_zoom_in,
            &def_shortcuts.zoom_in,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_zoom_out,
            &sc_zoom_out_val,
            &btn_zoom_out,
            &def_shortcuts.zoom_out,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
        attach_row_reload(
            &row_zoom_reset,
            &sc_zoom_reset_val,
            &btn_zoom_reset,
            &def_shortcuts.zoom_reset,
            reload_tip,
            i18n.t("settings.shortcut_add"),
            &save_shortcuts_now,
        ),
    ];

    shortcuts_page.add(&vault_group);
    shortcuts_page.add(&edit_group);
    shortcuts_page.add(&format_group);
    shortcuts_page.add(&view_group);

    let reset_group = adw::PreferencesGroup::new();
    let reset_btn = gtk4::Button::builder()
        .label(i18n.t("settings.reset_defaults"))
        .valign(gtk4::Align::Center)
        .css_classes(["destructive-action"])
        .build();
    let reset_row = adw::ActionRow::builder()
        .title(i18n.t("settings.reset_shortcuts_title"))
        .subtitle(i18n.t("settings.reset_shortcuts_desc"))
        .build();
    reset_row.add_suffix(&reset_btn);
    reset_group.add(&reset_row);
    shortcuts_page.add(&reset_group);

    let reset_heading = i18n.t("settings.reset_confirm_heading").to_string();
    let reset_body = i18n.t("settings.reset_confirm_body").to_string();
    let reset_cancel = i18n.t("settings.cancel").to_string();
    let reset_action = i18n.t("settings.reset_action").to_string();

    {
        let parent_win = window.clone();
        let save_fn = Rc::clone(&save_shortcuts_now);
        let v_rename = Rc::clone(&sc_rename_val);
        let v_delete = Rc::clone(&sc_delete_val);
        let v_save = Rc::clone(&sc_save_val);
        let v_note = Rc::clone(&sc_new_note_val);
        let v_folder = Rc::clone(&sc_new_folder_val);
        let v_zoom_in = Rc::clone(&sc_zoom_in_val);
        let v_zoom_out = Rc::clone(&sc_zoom_out_val);
        let v_zoom_reset = Rc::clone(&sc_zoom_reset_val);
        let v_find = Rc::clone(&sc_find_val);
        let v_bold = Rc::clone(&sc_bold_val);
        let v_italic = Rc::clone(&sc_italic_val);
        let v_underline = Rc::clone(&sc_underline_val);
        let v_strike = Rc::clone(&sc_strike_val);
        let v_undo = Rc::clone(&sc_undo_val);
        let v_redo = Rc::clone(&sc_redo_val);
        let br = btn_rename.clone();
        let bd = btn_delete.clone();
        let bs = btn_save.clone();
        let bn = btn_new_note.clone();
        let bf = btn_new_folder.clone();
        let bzi = btn_zoom_in.clone();
        let bzo = btn_zoom_out.clone();
        let bzr = btn_zoom_reset.clone();
        let bfi = btn_find.clone();
        let bbo = btn_bold.clone();
        let bit = btn_italic.clone();
        let bul = btn_underline.clone();
        let bst = btn_strike.clone();
        let bun = btn_undo.clone();
        let bre = btn_redo.clone();

        let page_ref = shortcuts_page.clone();
        reset_btn.connect_clicked(move |_| {
            let dlg = adw::MessageDialog::builder()
                .transient_for(&parent_win)
                .modal(true)
                .heading(&reset_heading)
                .body(&reset_body)
                .build();
            dlg.add_response("cancel", &reset_cancel);
            dlg.add_response("reset", &reset_action);
            dlg.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            dlg.set_default_response(Some("cancel"));
            dlg.set_close_response("cancel");

            let save_fn = Rc::clone(&save_fn);
            let v_rename = Rc::clone(&v_rename);
            let v_delete = Rc::clone(&v_delete);
            let v_save = Rc::clone(&v_save);
            let v_note = Rc::clone(&v_note);
            let v_folder = Rc::clone(&v_folder);
            let v_zoom_in = Rc::clone(&v_zoom_in);
            let v_zoom_out = Rc::clone(&v_zoom_out);
            let v_zoom_reset = Rc::clone(&v_zoom_reset);
            let v_find = Rc::clone(&v_find);
            let v_bold = Rc::clone(&v_bold);
            let v_italic = Rc::clone(&v_italic);
            let v_underline = Rc::clone(&v_underline);
            let v_strike = Rc::clone(&v_strike);
            let v_undo = Rc::clone(&v_undo);
            let v_redo = Rc::clone(&v_redo);
            let br = br.clone();
            let bd = bd.clone();
            let bs = bs.clone();
            let bn = bn.clone();
            let bf = bf.clone();
            let bzi = bzi.clone();
            let bzo = bzo.clone();
            let bzr = bzr.clone();
            let bfi = bfi.clone();
            let bbo = bbo.clone();
            let bit = bit.clone();
            let bul = bul.clone();
            let bst = bst.clone();
            let bun = bun.clone();
            let bre = bre.clone();

            let page_ref_inner = page_ref.clone();
            dlg.connect_response(None, move |_, resp| {
                if resp == "reset" {
                    let def = ShortcutsConfig::default();
                    for (val, btn, new_label) in [
                        (&v_rename, &br, &def.rename),
                        (&v_delete, &bd, &def.delete),
                        (&v_save, &bs, &def.save_note),
                        (&v_note, &bn, &def.new_note),
                        (&v_folder, &bf, &def.new_folder),
                        (&v_find, &bfi, &def.find_in_note),
                        (&v_bold, &bbo, &def.bold),
                        (&v_italic, &bit, &def.italic),
                        (&v_underline, &bul, &def.underline),
                        (&v_strike, &bst, &def.strikethrough),
                        (&v_undo, &bun, &def.undo),
                        (&v_redo, &bre, &def.redo),
                        (&v_zoom_in, &bzi, &def.zoom_in),
                        (&v_zoom_out, &bzo, &def.zoom_out),
                        (&v_zoom_reset, &bzr, &def.zoom_reset),
                    ] {
                        *val.borrow_mut() = new_label.clone();
                        btn.remove_css_class("suggested-action");
                        btn.set_label(new_label);
                        hide_all_shortcut_reload_buttons(page_ref_inner.upcast_ref());
                    }
                    save_fn();
                }
            });
            dlg.present();
        });
    }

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
        toolbar,
        back_btn,
        change_vault_btn,
        vault_path_label,
        lang_dropdown,
    }
}
