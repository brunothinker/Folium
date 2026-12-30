use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::I18n;
use crate::state::AppState;

pub(super) struct EditorChrome {
    pub header: gtk4::WindowHandle,
    pub tabs_bar: gtk4::Box,
    pub save_btn: gtk4::Button,
    pub auto_save_delay_ms: Rc<RefCell<u64>>,
    pub delay_spin: gtk4::SpinButton,
    pub delay_row: adw::ActionRow,
}

pub(super) fn build_chrome(
    window: &adw::ApplicationWindow,
    buffer: &gtk4::TextBuffer,
    state: &Rc<RefCell<AppState>>,
    i18n: &Rc<I18n>,
    is_restoring_history: &Rc<RefCell<bool>>,
) -> EditorChrome {
    // Horizontal scrollable tab strip aligned directly next to the sidebar
    let tabs_bar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();
    let tabs_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::External)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .vexpand(true)
        .valign(gtk4::Align::Fill)
        .margin_start(0)
        .margin_end(16)
        .css_classes(["folium-tabs-scroll"])
        .child(&tabs_bar)
        .build();
    // Map vertical mouse wheel to horizontal scrolling when hovering the tabs area
    let tab_scroll_ctrl =
        gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let hadj = tabs_scroll.hadjustment();
    tab_scroll_ctrl.connect_scroll(move |_, _, dy| {
        let step = dy * 48.0;
        let max_val = (hadj.upper() - hadj.page_size()).max(hadj.lower());
        let next = (hadj.value() + step).clamp(hadj.lower(), max_val);
        hadj.set_value(next);
        gtk4::glib::Propagation::Stop
    });
    tabs_scroll.add_controller(tab_scroll_ctrl);

    // Thin horizontal scrollbar placed strictly BELOW the tabs (never overlapping text)
    // Only visible when open tabs overflow the available width.
    let tabs_hscrollbar = gtk4::Scrollbar::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .adjustment(&tabs_scroll.hadjustment())
        .valign(gtk4::Align::End)
        .visible(false)
        .css_classes(["folium-tabs-hscrollbar"])
        .build();
    let update_scrollbar_vis = {
        let sb = tabs_hscrollbar.clone();
        move |adj: &gtk4::Adjustment| {
            sb.set_visible(adj.upper() > adj.page_size() + 1.0);
        }
    };
    let hadj_vis = tabs_scroll.hadjustment();
    update_scrollbar_vis(&hadj_vis);
    hadj_vis.connect_upper_notify(update_scrollbar_vis.clone());
    hadj_vis.connect_page_size_notify(update_scrollbar_vis);

    let tabs_area = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(0)
        .hexpand(true)
        .valign(gtk4::Align::Fill)
        .build();
    tabs_area.append(&tabs_scroll);
    tabs_area.append(&tabs_hscrollbar);

    let header_inner = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(0)
        .hexpand(true)
        .css_classes(["folium-tabs-header"])
        .build();
    header_inner.append(&tabs_area);
    header_inner.append(
        &gtk4::WindowControls::builder()
            .side(gtk4::PackType::End)
            .valign(gtk4::Align::Center)
            .margin_end(8)
            .build(),
    );

    let header = gtk4::WindowHandle::builder().child(&header_inner).build();
    let save_btn = gtk4::Button::builder()
        .label(i18n.t("editor.save"))
        .css_classes(["suggested-action"])
        .build();

    let init_delay = state.borrow().config.auto_save_delay_ms.clamp(200, 30_000);
    let auto_save_delay_ms = Rc::new(RefCell::new(init_delay));
    let auto_save_source: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));

    // Debounced auto-save is always enabled while typing.
    {
        let delay = Rc::clone(&auto_save_delay_ms);
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        let flag_as = Rc::clone(is_restoring_history);
        buffer.connect_changed(move |_| {
            if *flag_as.borrow() {
                return;
            }
            if let Some(id) = src.borrow_mut().take() {
                id.remove();
            }
            let wait_ms = *delay.borrow();
            let sb2 = sb.clone();
            let src2 = Rc::clone(&src);
            let id = gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(wait_ms),
                move || {
                    src2.borrow_mut().take();
                    sb2.emit_clicked();
                },
            );
            *src.borrow_mut() = Some(id);
        });
    }

    // Flush pending changes unconditionally when closing the window.
    {
        let src = Rc::clone(&auto_save_source);
        let sb = save_btn.clone();
        window.connect_close_request(move |_| {
            if let Some(id) = src.borrow_mut().take() {
                id.remove();
            }
            sb.emit_clicked();
            gtk4::glib::Propagation::Proceed
        });
    }

    let init_secs = (init_delay as f64) / 1000.0;
    let delay_adj = gtk4::Adjustment::new(init_secs, 0.5, 10.0, 0.5, 1.0, 0.0);
    let delay_spin = gtk4::SpinButton::builder()
        .adjustment(&delay_adj)
        .digits(1)
        .numeric(true)
        .valign(gtk4::Align::Center)
        .width_chars(5)
        .build();
    let delay_row = adw::ActionRow::builder()
        .title(i18n.t("settings.autosave_delay_title"))
        .subtitle(i18n.t("settings.autosave_delay_subtitle"))
        .build();
    delay_row.add_suffix(&delay_spin);
    delay_row.set_sensitive(true);

    EditorChrome {
        header,
        tabs_bar,
        save_btn,
        auto_save_delay_ms,
        delay_spin,
        delay_row,
    }
}
