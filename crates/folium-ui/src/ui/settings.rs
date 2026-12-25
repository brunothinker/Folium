use std::cell::RefCell;
use std::rc::Rc;

use folium_core::{AutoSaveMode, ShortcutsConfig, ThemeMode};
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
) -> SettingsView {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let back_btn = gtk4::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(i18n.t("settings.back"))
        .build();
    header.pack_start(&back_btn);

    let view_stack = adw::ViewStack::new();
    let switcher = adw::ViewSwitcher::builder()
        .stack(&view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    header.set_title_widget(Some(&switcher));
    toolbar.add_top_bar(&header);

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
    general_page.add(&appearance_group);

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

    let (
        sc_save_init,
        sc_rename_init,
        sc_delete_init,
        sc_new_note_init,
        sc_new_folder_init,
        sc_zoom_in_init,
        sc_zoom_out_init,
    ) = {
        let st = state.borrow();
        (
            st.config.shortcuts.save_note.clone(),
            st.config.shortcuts.rename.clone(),
            st.config.shortcuts.delete.clone(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
            st.config.shortcuts.zoom_in.clone(),
            st.config.shortcuts.zoom_out.clone(),
        )
    };

    let shortcuts_page = adw::PreferencesPage::new();
    let shortcuts_group = adw::PreferencesGroup::builder()
        .title(i18n.t("settings.tab_shortcuts"))
        .description(i18n.t("settings.shortcuts_desc"))
        .build();

    let sc_rename_val = Rc::new(RefCell::new(sc_rename_init));
    let sc_delete_val = Rc::new(RefCell::new(sc_delete_init));
    let sc_save_val = Rc::new(RefCell::new(sc_save_init));
    let sc_new_note_val = Rc::new(RefCell::new(sc_new_note_init));
    let sc_new_folder_val = Rc::new(RefCell::new(sc_new_folder_init));
    let sc_zoom_in_val = Rc::new(RefCell::new(sc_zoom_in_init));
    let sc_zoom_out_val = Rc::new(RefCell::new(sc_zoom_out_init));

    let save_shortcuts_now: Rc<dyn Fn()> = Rc::new({
        let state_sc = Rc::clone(state);
        let v_rename = Rc::clone(&sc_rename_val);
        let v_delete = Rc::clone(&sc_delete_val);
        let v_save = Rc::clone(&sc_save_val);
        let v_note = Rc::clone(&sc_new_note_val);
        let v_folder = Rc::clone(&sc_new_folder_val);
        let v_zoom_in = Rc::clone(&sc_zoom_in_val);
        let v_zoom_out = Rc::clone(&sc_zoom_out_val);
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
                    let ok_btn = confirm_btn.clone();
                    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
                        if key == gtk4::gdk::Key::Escape {
                            d.close();
                            return gtk4::glib::Propagation::Stop;
                        }
                        if let Some(formatted) = format_captured_shortcut(key, mods) {
                            *cap.borrow_mut() = Some(formatted.clone());
                            lbl.set_label(&formatted);
                            ok_btn.set_sensitive(true);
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

    shortcuts_group.add(&row_rename);
    shortcuts_group.add(&row_delete);
    shortcuts_group.add(&row_save);
    shortcuts_group.add(&row_new_note);
    shortcuts_group.add(&row_new_folder);
    shortcuts_group.add(&row_zoom_in);
    shortcuts_group.add(&row_zoom_out);
    shortcuts_page.add(&shortcuts_group);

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
        let br = btn_rename.clone();
        let bd = btn_delete.clone();
        let bs = btn_save.clone();
        let bn = btn_new_note.clone();
        let bf = btn_new_folder.clone();
        let bzi = btn_zoom_in.clone();
        let bzo = btn_zoom_out.clone();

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
            let br = br.clone();
            let bd = bd.clone();
            let bs = bs.clone();
            let bn = bn.clone();
            let bf = bf.clone();
            let bzi = bzi.clone();
            let bzo = bzo.clone();

            dlg.connect_response(None, move |_, resp| {
                if resp == "reset" {
                    let def = ShortcutsConfig::default();
                    for (val, btn, new_label) in [
                        (&v_rename, &br, &def.rename),
                        (&v_delete, &bd, &def.delete),
                        (&v_save, &bs, &def.save_note),
                        (&v_note, &bn, &def.new_note),
                        (&v_folder, &bf, &def.new_folder),
                        (&v_zoom_in, &bzi, &def.zoom_in),
                        (&v_zoom_out, &bzo, &def.zoom_out),
                    ] {
                        *val.borrow_mut() = new_label.clone();
                        btn.remove_css_class("suggested-action");
                        btn.set_label(new_label);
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

    toolbar.set_content(Some(&view_stack));

    SettingsView {
        toolbar,
        back_btn,
        change_vault_btn,
        vault_path_label,
        lang_dropdown,
    }
}
