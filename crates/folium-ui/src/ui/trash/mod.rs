mod list;

pub use list::refresh_trash_view;

use std::cell::RefCell;
use std::rc::Rc;

use folium_core::SortOrder;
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
    pub preview_stack: gtk4::Stack,
    pub preview_title: gtk4::Label,
    pub preview_meta: gtk4::Label,
    pub preview_buffer: gtk4::TextBuffer,
    pub preview_restore_btn: gtk4::Button,
    pub preview_delete_btn: gtk4::Button,
}

/// Shows a modal confirmation dialog and invokes `on_confirm` if accepted.
#[allow(clippy::too_many_arguments)]
pub(super) fn present_confirm_dialog<F>(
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
    close_btn_box.append(&gtk4::Label::new(Some(i18n.t("common.close"))));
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
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(8)
        .css_classes(["sidebar-actions"])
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

    let sidebar_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_box.append(&search_row);
    sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_box.append(&sidebar_actions);
    sidebar_box.append(&list_scroll);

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
        .vexpand(true)
        .hexpand(true)
        .build();

    crate::ui::sidebar::apply_nav_split_width(
        &split_view,
        folium_core::config::DEFAULT_SIDEBAR_WIDTH,
    );

    TrashView {
        toolbar: split_view,
        search_entry,
        sort_btn,
        list,
        restore_all_btn,
        empty_btn,
        close_btn,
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
