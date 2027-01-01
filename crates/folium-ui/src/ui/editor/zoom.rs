use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;

/// Base display scale so a 12pt A4 page fills the editor comfortably at 100% zoom.
pub const A4_VIEW_SCALE: f64 = 1.5;

/// Converts a UI zoom percentage (50.0..=250.0) into the effective render scale.
pub fn render_scale_for_zoom(zoom_pct: f64) -> f64 {
    (zoom_pct / 100.0) * A4_VIEW_SCALE
}

pub struct ZoomControls {
    pub page_frame: gtk4::Box,
    pub overlay: gtk4::Overlay,
    pub zoom_pct: Rc<RefCell<f64>>,
    pub zoom_box: gtk4::Box,
    pub zoom_in_btn: gtk4::Button,
    pub zoom_out_btn: gtk4::Button,
    pub zoom_reset_btn: gtk4::Button,
}

/// Builds the zoom controls box (`-`, reset, `+`) and applies zoom CSS scaling to the editor.
pub fn build_zoom_controls(
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    i18n: &I18n,
    initial_zoom_pct: f64,
    on_zoom_changed: Rc<dyn Fn(u32)>,
) -> ZoomControls {
    let initial = initial_zoom_pct.clamp(50.0, 250.0).round();
    let zoom_pct = Rc::new(RefCell::new(initial));
    let is_initializing = Rc::new(std::cell::Cell::new(true));
    let zoom_css = gtk4::CssProvider::new();
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &zoom_css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );
    }

    let zoom_reset_btn = gtk4::Button::builder()
        .label("150%")
        .tooltip_text(i18n.t("editor.zoom_reset"))
        .css_classes(["flat", "caption", "numeric"])
        .build();

    let zoom_adj = gtk4::Adjustment::new(150.0, 50.0, 250.0, 10.0, 25.0, 0.0);
    let zoom_scale = gtk4::Scale::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .adjustment(&zoom_adj)
        .draw_value(false)
        .width_request(110)
        .valign(gtk4::Align::Center)
        .build();

    let page_frame = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Center)
        .hexpand(true)
        .vexpand(true)
        .width_request(794)
        .margin_top(36)
        .margin_bottom(32)
        .margin_start(32)
        .margin_end(32)
        .css_classes(["folium-page"])
        .build();
    let overlay = gtk4::Overlay::builder()
        .hexpand(true)
        .vexpand(true)
        .child(text_view)
        .build();
    page_frame.append(&overlay);

    let apply_zoom: Rc<dyn Fn(f64)> = {
        let zp = Rc::clone(&zoom_pct);
        let zcss = zoom_css.clone();
        let zbtn = zoom_reset_btn.clone();
        let zscale = zoom_scale.clone();
        let pf = page_frame.clone();
        let tv = text_view.clone();
        let zbuf = buffer.clone();
        let init_flag = Rc::clone(&is_initializing);
        let on_chg = Rc::clone(&on_zoom_changed);
        Rc::new(move |val: f64| {
            let clamped = val.clamp(50.0, 250.0).round();
            let changed = (*zp.borrow() - clamped).abs() > 0.5;
            *zp.borrow_mut() = clamped;
            let render_scale = render_scale_for_zoom(clamped);

            let scaled_width = (794.0 * render_scale).round() as i32;
            pf.set_width_request(scaled_width);

            let scaled_margin = (96.0 * render_scale).round() as i32;
            tv.set_top_margin(scaled_margin);
            tv.set_bottom_margin(scaled_margin);
            tv.set_left_margin(scaled_margin);
            tv.set_right_margin(scaled_margin);

            const CONTENT_FONT_SCALE: f64 = 66.0 / 74.0;
            let font_scale = render_scale * CONTENT_FONT_SCALE;
            let pt = 12.0 * font_scale;
            zcss.load_from_data(&format!(".folium-page-view {{ font-size: {pt:.2}pt; }}"));
            buffer_adapter::scale_font_tags(&zbuf, font_scale);
            buffer_adapter::scale_list_tags(&zbuf, scaled_margin, render_scale);
            tv.set_tabs(&buffer_adapter::build_list_tab_array(render_scale));
            let inner_width = (scaled_width - 2 * scaled_margin).max(1);
            buffer_adapter::sync_divider_widgets(&tv, inner_width);

            zbtn.set_label(&format!("{}%", clamped as i32));
            if (zscale.value() - clamped).abs() > 0.5 {
                zscale.set_value(clamped);
            }
            if !init_flag.get() && changed {
                on_chg(clamped as u32);
            }
        })
    };

    {
        let tv_sync = text_view.clone();
        let pf_sync = page_frame.clone();
        let sync_pending = std::rc::Rc::new(std::cell::Cell::new(false));
        buffer.connect_changed(move |_| {
            if sync_pending.replace(true) {
                return;
            }
            let tv_i = tv_sync.clone();
            let pf_i = pf_sync.clone();
            let pending_i = std::rc::Rc::clone(&sync_pending);
            gtk4::glib::idle_add_local_once(move || {
                pending_i.set(false);
                let w = pf_i.width_request();
                let inner = (w - tv_i.left_margin() - tv_i.right_margin()).max(1);
                buffer_adapter::sync_divider_widgets(&tv_i, inner);
            });
        });
    }

    let zoom_out_btn = gtk4::Button::builder()
        .icon_name("zoom-out-symbolic")
        .tooltip_text(i18n.t("editor.zoom_out"))
        .css_classes(["flat", "circular"])
        .build();
    let zoom_in_btn = gtk4::Button::builder()
        .icon_name("zoom-in-symbolic")
        .tooltip_text(i18n.t("editor.zoom_in"))
        .css_classes(["flat", "circular"])
        .build();

    {
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        zoom_out_btn.connect_clicked(move |_| {
            let cur = *zp.borrow();
            az(cur - 10.0);
        });
    }
    {
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        zoom_in_btn.connect_clicked(move |_| {
            let cur = *zp.borrow();
            az(cur + 10.0);
        });
    }
    apply_zoom(initial);
    is_initializing.set(false);

    {
        let az = Rc::clone(&apply_zoom);
        zoom_reset_btn.connect_clicked(move |_| az(100.0));
    }
    {
        let az = Rc::clone(&apply_zoom);
        zoom_scale.connect_value_changed(move |s| az(s.value()));
    }
    {
        let scroll_ctrl =
            gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        let az = Rc::clone(&apply_zoom);
        let zp = Rc::clone(&zoom_pct);
        scroll_ctrl.connect_scroll(move |ctrl, _, dy| {
            let state = ctrl.current_event_state();
            if state.contains(gtk4::gdk::ModifierType::CONTROL_MASK) {
                let delta = if dy < 0.0 { 10.0 } else { -10.0 };
                let cur = *zp.borrow();
                az(cur + delta);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        text_view.add_controller(scroll_ctrl);
    }

    let zoom_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(2)
        .valign(gtk4::Align::Center)
        .build();
    zoom_box.append(&zoom_out_btn);
    zoom_box.append(&zoom_scale);
    zoom_box.append(&zoom_in_btn);
    zoom_box.append(&zoom_reset_btn);

    ZoomControls {
        page_frame,
        overlay,
        zoom_pct,
        zoom_box,
        zoom_in_btn,
        zoom_out_btn,
        zoom_reset_btn,
    }
}
