use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Folder, Note, SortOrder};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::{AppState, RefreshCallback, now_unix};

pub struct TrashView {
    pub toolbar: adw::NavigationSplitView,
    pub search_entry: gtk4::SearchEntry,
    pub sort_btn: gtk4::MenuButton,
    pub list: gtk4::ListBox,
    pub restore_all_btn: gtk4::Button,
    pub empty_btn: gtk4::Button,
    pub close_btn: gtk4::Button,
    pub settings_btn: gtk4::Button,
    pub preview_stack: gtk4::Stack,
    pub preview_title: gtk4::Label,
    pub preview_meta: gtk4::Label,
    pub preview_buffer: gtk4::TextBuffer,
    pub preview_restore_btn: gtk4::Button,
    pub preview_delete_btn: gtk4::Button,
}

/// Shows a modal confirmation dialog and invokes `on_confirm` if accepted.
#[allow(clippy::too_many_arguments)]
fn present_confirm_dialog<F>(
    window: &adw::ApplicationWindow,
    i18n: &I18n,
    heading_key: &str,
    body_key: &str,
    action_id: &'static str,
    action_label_key: &str,
    appearance: adw::ResponseAppearance,
    on_confirm: F,
) where
    F: Fn() + 'static,
{
    let dlg = adw::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .heading(i18n.t(heading_key))
        .body(i18n.t(body_key))
        .build();
    dlg.add_response("cancel", i18n.t("trash.cancel"));
    dlg.add_response(action_id, i18n.t(action_label_key));
    dlg.set_response_appearance(action_id, appearance);
    dlg.set_default_response(Some("cancel"));
    dlg.set_close_response("cancel");

    dlg.connect_response(None, move |_, resp| {
        if resp == action_id {
            on_confirm();
        }
    });
    dlg.present();
}

pub fn build_trash_view(i18n: &I18n) -> TrashView {
    // Sidebar (left page) — same structure, background, and full-height border as the main sidebar
    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::builder()
        .show_title(false)
        .show_end_title_buttons(false)
        .build();

    let header_title = gtk4::Label::builder()
        .label(i18n.t("trash.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
        .build();
    sidebar_header.pack_start(&header_title);
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_actions = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_top(4)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();

    let close_btn_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();
    close_btn_box.append(
        &gtk4::Image::builder()
            .icon_name("pan-start-symbolic")
            .pixel_size(14)
            .build(),
    );
    close_btn_box.append(&gtk4::Label::new(Some(i18n.t("trash.close"))));
    let close_btn = gtk4::Button::builder()
        .child(&close_btn_box)
        .valign(gtk4::Align::Center)
        .build();
    sidebar_header.pack_end(&close_btn);

    let restore_all_btn = gtk4::Button::builder()
        .label(i18n.t("trash.restore_all_btn"))
        .hexpand(true)
        .build();

    let empty_btn = gtk4::Button::builder()
        .label(i18n.t("trash.empty_btn"))
        .hexpand(true)
        .css_classes(["destructive-action"])
        .build();

    sidebar_actions.set_homogeneous(true);
    sidebar_actions.append(&restore_all_btn);
    sidebar_actions.append(&empty_btn);

    let search_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_start(12)
        .margin_end(12)
        .margin_top(2)
        .margin_bottom(8)
        .build();

    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("trash.search_placeholder"))
        .hexpand(true)
        .build();

    let sort_btn = gtk4::MenuButton::builder()
        .icon_name("view-sort-descending-symbolic")
        .tooltip_text(i18n.t("sidebar.sort"))
        .css_classes(["flat"])
        .build();

    search_row.append(&search_entry);
    search_row.append(&sort_btn);

    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::Single)
        .valign(gtk4::Align::Start)
        .css_classes(["navigation-sidebar", "trash-list"])
        .margin_top(4)
        .margin_bottom(12)
        .margin_start(6)
        .margin_end(6)
        .build();

    let list_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&list)
        .vexpand(true)
        .hexpand(false)
        .build();

    let settings_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .build();
    settings_btn_content.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    settings_btn_content.append(&gtk4::Label::new(Some(i18n.t("settings.title"))));
    let settings_btn = gtk4::Button::builder()
        .child(&settings_btn_content)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .css_classes(["flat"])
        .margin_start(8)
        .margin_end(8)
        .margin_top(6)
        .margin_bottom(6)
        .build();

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .build();
    sidebar_footer.append(&settings_btn);

    let sidebar_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_box.append(&search_row);
    sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_box.append(&sidebar_actions);
    sidebar_box.append(&list_scroll);
    sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_box.append(&sidebar_footer);

    sidebar_toolbar.set_content(Some(&sidebar_box));

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("trash.title"))
        .child(&sidebar_toolbar)
        .build();

    // Content (right page) — read-only preview with its own HeaderBar
    let content_toolbar = adw::ToolbarView::new();
    let content_header = adw::HeaderBar::builder()
        .show_title(false)
        .show_start_title_buttons(false)
        .build();
    content_toolbar.add_top_bar(&content_header);

    let preview_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .hexpand(true)
        .vexpand(true)
        .build();

    let empty_preview = adw::StatusPage::builder()
        .icon_name("user-trash-symbolic")
        .title(i18n.t("trash.preview_empty_title"))
        .description(i18n.t("trash.preview_empty_desc"))
        .build();
    preview_stack.add_named(&empty_preview, Some("empty"));

    let preview_title = gtk4::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .css_classes(["title-3"])
        .build();

    let preview_meta = gtk4::Label::builder()
        .xalign(0.0)
        .css_classes(["caption", "dim-label"])
        .build();

    let title_col = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .build();
    title_col.append(&preview_title);
    title_col.append(&preview_meta);

    let preview_restore_btn = gtk4::Button::builder()
        .label(i18n.t("trash.restore"))
        .css_classes(["suggested-action"])
        .valign(gtk4::Align::Center)
        .build();

    let preview_delete_btn = gtk4::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(i18n.t("trash.delete_perm"))
        .css_classes(["flat", "destructive-action", "circular"])
        .valign(gtk4::Align::Center)
        .build();

    let preview_header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(16)
        .margin_bottom(12)
        .margin_start(24)
        .margin_end(20)
        .build();
    preview_header.append(&title_col);
    preview_header.append(&preview_restore_btn);
    preview_header.append(&preview_delete_btn);

    let preview_buffer = gtk4::TextBuffer::new(None);
    buffer_adapter::init_tag_table(&preview_buffer.tag_table());
    let preview_text_view = gtk4::TextView::builder()
        .buffer(&preview_buffer)
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(84)
        .bottom_margin(84)
        .left_margin(84)
        .right_margin(84)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["folium-page-view"])
        .build();

    let preview_card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Center)
        .width_request(1191)
        .css_classes(["folium-page"])
        .margin_top(28)
        .margin_bottom(32)
        .margin_start(32)
        .margin_end(32)
        .vexpand(true)
        .hexpand(true)
        .build();
    preview_card.append(&preview_header);
    preview_card.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    preview_card.append(&preview_text_view);

    let preview_scroll = gtk4::ScrolledWindow::builder()
        .child(&preview_card)
        .vexpand(true)
        .hexpand(true)
        .overlay_scrolling(false)
        .vscrollbar_policy(gtk4::PolicyType::Always)
        .build();

    preview_stack.add_named(&preview_scroll, Some("preview"));
    preview_stack.set_visible_child_name("empty");

    content_toolbar.set_content(Some(&preview_stack));

    let content_page = adw::NavigationPage::builder()
        .title(i18n.t("trash.title"))
        .child(&content_toolbar)
        .build();

    let split_view = adw::NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .min_sidebar_width(360.0)
        .max_sidebar_width(360.0)
        .vexpand(true)
        .hexpand(true)
        .build();

    TrashView {
        toolbar: split_view,
        search_entry,
        sort_btn,
        list,
        restore_all_btn,
        empty_btn,
        close_btn,
        settings_btn,
        preview_stack,
        preview_title,
        preview_meta,
        preview_buffer,
        preview_restore_btn,
        preview_delete_btn,
    }
}

/// Wires search, settings navigation, and preview restore/delete handlers for the trash view.
pub fn wire_trash_actions(
    trash_view: &TrashView,
    stack: &gtk4::Stack,
    state: &Rc<RefCell<AppState>>,
    refresh_lists: &RefreshCallback,
    preview_note_id: &Rc<RefCell<Option<String>>>,
    window: &adw::ApplicationWindow,
    i18n: &Rc<I18n>,
) {
    {
        let rf_c = Rc::clone(refresh_lists);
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
    {
        let nid_ref = Rc::clone(preview_note_id);
        let st_c = Rc::clone(state);
        let rf_c = Rc::clone(refresh_lists);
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
        let nid_ref = Rc::clone(preview_note_id);
        let st_c = Rc::clone(state);
        let rf_c = Rc::clone(refresh_lists);
        let win_c = window.clone();
        let i18n_c = Rc::clone(i18n);
        trash_view.preview_delete_btn.connect_clicked(move |_| {
            let Some(nid) = nid_ref.borrow().clone() else {
                return;
            };
            let nid_ref = Rc::clone(&nid_ref);
            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            present_confirm_dialog(
                &win_c,
                &i18n_c,
                "trash.confirm_delete_note_heading",
                "trash.confirm_delete_note_body",
                "delete",
                "trash.confirm_delete_action",
                adw::ResponseAppearance::Destructive,
                move || {
                    if let Some(ref vault) = st_c.borrow().vault {
                        let _ = vault.delete_trashed_note(&nid);
                    }
                    *nid_ref.borrow_mut() = None;
                    if let Some(ref f) = *rf_c.borrow() {
                        f();
                    }
                },
            );
        });
    }
}

/// Wires the bulk "Restore All" and "Empty Trash" toolbar actions.
pub fn wire_trash_bulk_actions(
    trash_view: &TrashView,
    state: &Rc<RefCell<AppState>>,
    refresh_lists_impl: &Rc<dyn Fn()>,
    window: &adw::ApplicationWindow,
    i18n: &Rc<I18n>,
) {
    {
        let st_c = Rc::clone(state);
        let rf_c = Rc::clone(refresh_lists_impl);
        let win_c = window.clone();
        let i18n_c = Rc::clone(i18n);
        trash_view.restore_all_btn.connect_clicked(move |_| {
            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            present_confirm_dialog(
                &win_c,
                &i18n_c,
                "trash.confirm_restore_all_heading",
                "trash.confirm_restore_all_body",
                "restore",
                "trash.confirm_restore_all_action",
                adw::ResponseAppearance::Suggested,
                move || {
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
                },
            );
        });
    }
    {
        let st_c = Rc::clone(state);
        let rf_c = Rc::clone(refresh_lists_impl);
        let win_c = window.clone();
        let i18n_c = Rc::clone(i18n);
        trash_view.empty_btn.connect_clicked(move |_| {
            let st_c = Rc::clone(&st_c);
            let rf_c = Rc::clone(&rf_c);
            present_confirm_dialog(
                &win_c,
                &i18n_c,
                "trash.confirm_empty_heading",
                "trash.confirm_empty_body",
                "empty",
                "trash.confirm_empty_action",
                adw::ResponseAppearance::Destructive,
                move || {
                    if let Some(ref vault) = st_c.borrow().vault {
                        if let Ok(items) = vault.list_trashed_notes() {
                            for n in items {
                                let _ = vault.delete_trashed_note(&n.id);
                            }
                        }
                        let _ = vault.clear_trashed_folders();
                    }
                    rf_c();
                },
            );
        });
    }
}

/// Builds and attaches the sort-order popover to the trash sort button.
pub fn build_trash_sort_popover(
    sort_btn: &gtk4::MenuButton,
    current_sort: SortOrder,
    state: &Rc<RefCell<AppState>>,
    refresh_lists: &RefreshCallback,
    i18n: &I18n,
) {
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
        let st_s = Rc::clone(state);
        let rf_s = Rc::clone(refresh_lists);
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
    sort_btn.set_popover(Some(&trash_sort_popover));
}

fn make_trash_guides(depth: i32) -> gtk4::Box {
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

/// Rebuilds the trash list widget from the vault's trashed folders and notes.
#[allow(clippy::too_many_arguments)]
pub fn refresh_trash_view(
    trash_list: &gtk4::ListBox,
    trash_search_entry: &gtk4::SearchEntry,
    tp_stack: &gtk4::Stack,
    tp_title: &gtk4::Label,
    tp_meta: &gtk4::Label,
    tp_buffer: &gtk4::TextBuffer,
    tp_nid: &Rc<RefCell<Option<String>>>,
    t_exp: &Rc<RefCell<HashSet<String>>>,
    state: &Rc<RefCell<AppState>>,
    refresh_self: &RefreshCallback,
    window: &adw::ApplicationWindow,
    i18n: &Rc<I18n>,
) {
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
            let st_c = Rc::clone(state);
            let rf_c = Rc::clone(refresh_self);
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
            let st_c = Rc::clone(state);
            let rf_c = Rc::clone(refresh_self);
            let win_c = window.clone();
            let i18n_c = Rc::clone(i18n);
            del_perm_btn.connect_clicked(move |_| {
                let nid = nid.clone();
                let st_c = Rc::clone(&st_c);
                let rf_c = Rc::clone(&rf_c);
                present_confirm_dialog(
                    &win_c,
                    &i18n_c,
                    "trash.confirm_delete_note_heading",
                    "trash.confirm_delete_note_body",
                    "delete",
                    "trash.confirm_delete_action",
                    adw::ResponseAppearance::Destructive,
                    move || {
                        if let Some(ref vault) = st_c.borrow().vault {
                            let _ = vault.delete_trashed_note(&nid);
                        }
                        if let Some(ref f) = *rf_c.borrow() {
                            f();
                        }
                    },
                );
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
            let tp_nid = Rc::clone(tp_nid);
            let i18n_p = Rc::clone(i18n);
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
        return;
    }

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
    let trashed_folder_ids: Vec<&str> = trashed_folders.iter().map(|f| f.id.as_str()).collect();

    #[allow(clippy::too_many_arguments)]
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
        refresh_self: &RefreshCallback,
        window: &adw::ApplicationWindow,
        i18n: &Rc<I18n>,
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
            if trashed_notes
                .iter()
                .any(|n| n.folder_id.as_deref() == Some(fid) && n.title.to_lowercase().contains(q))
            {
                return true;
            }
            trashed_folders
                .iter()
                .filter(|f| f.parent_id.as_deref() == Some(fid))
                .any(|sub| subtree_matches(&sub.id, trashed_folders, trashed_notes, q))
        }

        for folder in children {
            if !subtree_matches(&folder.id, trashed_folders, trashed_notes, trash_query) {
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
                    let fid = fid.clone();
                    let st_c = Rc::clone(&st_c);
                    let rf_c = Rc::clone(&rf_c);
                    present_confirm_dialog(
                        &win_c,
                        &i18n_c,
                        "trash.confirm_delete_folder_heading",
                        "trash.confirm_delete_folder_body",
                        "delete",
                        "trash.confirm_delete_action",
                        adw::ResponseAppearance::Destructive,
                        move || {
                            if let Some(ref vault) = st_c.borrow().vault {
                                let _ = vault.delete_trashed_folder(&fid);
                            }
                            if let Some(ref f) = *rf_c.borrow() {
                                f();
                            }
                        },
                    );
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
                    make_trash_note_row,
                );

                for note in trashed_notes
                    .iter()
                    .filter(|n| n.folder_id.as_deref() == Some(folder.id.as_str()))
                {
                    if !trash_query.is_empty() && !note.title.to_lowercase().contains(trash_query) {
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
        trash_list,
        t_exp,
        state,
        refresh_self,
        window,
        i18n,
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
