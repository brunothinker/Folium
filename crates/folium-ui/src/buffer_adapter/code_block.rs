use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use folium_core::Block;
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextChildAnchor, TextView};

pub const CODE_TAG: &str = "block:code_widget";

thread_local! {
    static PENDING_CODES: RefCell<HashMap<usize, Block>> = RefCell::new(HashMap::new());
    static LIVE_CODES: RefCell<HashMap<usize, LiveCode>> = RefCell::new(HashMap::new());
    static CODE_ON_CHANGE: RefCell<Option<Rc<dyn Fn()>>> = RefCell::new(None);
    static CODE_PLACEHOLDER: RefCell<String> = RefCell::new("code / filename".to_string());
    static CODE_COPY_TOOLTIP: RefCell<String> = RefCell::new("Copy code".to_string());
}

#[derive(Clone)]
struct LiveCode {
    language: Rc<RefCell<Option<String>>>,
    buffer: TextBuffer,
    wrapper: gtk4::Box,
}

fn anchor_key(anchor: &TextChildAnchor) -> usize {
    anchor.as_ptr() as usize
}

pub fn set_on_change(cb: Rc<dyn Fn()>) {
    CODE_ON_CHANGE.with(|c| *c.borrow_mut() = Some(cb));
}

pub fn set_labels(placeholder: &str, copy_tooltip: &str) {
    CODE_PLACEHOLDER.with(|p| *p.borrow_mut() = placeholder.to_string());
    CODE_COPY_TOOLTIP.with(|t| *t.borrow_mut() = copy_tooltip.to_string());
}

pub fn is_code_anchor(iter: &gtk4::TextIter, buffer: &TextBuffer) -> bool {
    buffer
        .tag_table()
        .lookup(CODE_TAG)
        .is_some_and(|tag| iter.has_tag(&tag))
}

fn notify_changed() {
    CODE_ON_CHANGE.with(|c| {
        if let Some(cb) = c.borrow().as_ref() {
            cb();
        }
    });
}

pub fn ensure_tag(buffer: &TextBuffer) {
    let table = buffer.tag_table();
    if table.lookup(CODE_TAG).is_none() {
        let tag = gtk4::TextTag::builder()
            .name(CODE_TAG)
            .editable(false)
            .build();
        table.add(&tag);
    }
}

pub fn register_code_block(anchor: &TextChildAnchor, block: Block) {
    PENDING_CODES.with(|p| {
        p.borrow_mut().insert(anchor_key(anchor), block);
    });
}

pub fn save_code_at_anchor(anchor: &TextChildAnchor) -> Option<Block> {
    let key = anchor_key(anchor);
    LIVE_CODES
        .with(|m| {
            m.borrow().get(&key).map(|live| {
                let text = live
                    .buffer
                    .text(&live.buffer.start_iter(), &live.buffer.end_iter(), false)
                    .to_string();
                Block::Code {
                    language: live.language.borrow().clone(),
                    code: text,
                }
            })
        })
        .or_else(|| PENDING_CODES.with(|p| p.borrow().get(&key).cloned()))
}

pub fn insert_code_block(buffer: &TextBuffer, language: Option<String>, code: &str) {
    ensure_tag(buffer);
    let table = buffer.tag_table();
    buffer.begin_user_action();
    if let Some((mut s, mut e)) = buffer.selection_bounds() {
        buffer.delete(&mut s, &mut e);
    }
    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    if iter.line_offset() > 0 {
        buffer.insert(&mut iter, "\n");
    }
    let start_off = iter.offset();
    let anchor = buffer.create_child_anchor(&mut iter);
    if let Some(tag) = table.lookup(CODE_TAG) {
        let start = buffer.iter_at_offset(start_off);
        buffer.apply_tag(&tag, &start, &iter);
    }
    register_code_block(
        &anchor,
        Block::Code {
            language,
            code: code.to_string(),
        },
    );
    buffer.insert(&mut iter, "\n");
    buffer.end_user_action();
}

fn build_code_widget(
    language: Rc<RefCell<Option<String>>>,
    initial_code: &str,
    width: i32,
    on_delete: Rc<dyn Fn()>,
) -> (gtk4::Box, TextBuffer) {
    let wrapper = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(0)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    wrapper.set_width_request(width.max(240));
    wrapper.add_css_class("folium-code-block");

    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(6)
        .margin_bottom(4)
        .margin_start(12)
        .margin_end(8)
        .build();
    let initial_lang = language
        .borrow()
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "code".to_string());
    let lang_label = gtk4::Entry::builder()
        .text(&initial_lang)
        .placeholder_text(CODE_PLACEHOLDER.with(|p| p.borrow().clone()))
        .has_frame(false)
        .hexpand(true)
        .css_classes(["folium-code-lang", "dim-label", "caption"])
        .build();
    {
        let lang_rc = Rc::clone(&language);
        lang_label.connect_changed(move |entry| {
            let txt = entry.text().trim().to_string();
            *lang_rc.borrow_mut() = if txt.is_empty() { None } else { Some(txt) };
            notify_changed();
        });
    }
    let copy_btn = gtk4::Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text(CODE_COPY_TOOLTIP.with(|t| t.borrow().clone()))
        .css_classes(["flat", "circular"])
        .build();
    let menu_btn = gtk4::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .css_classes(["flat", "circular"])
        .build();
    let menu_model = gtk4::gio::Menu::new();
    let clip_sec = gtk4::gio::Menu::new();
    let copy_item = gtk4::gio::MenuItem::new(
        Some(&crate::buffer_adapter::table::tr("table.copy")),
        Some("code.copy"),
    );
    copy_item.set_attribute_value("accel", Some(&"<Control>c".to_variant()));
    clip_sec.append_item(&copy_item);
    let cut_item = gtk4::gio::MenuItem::new(
        Some(&crate::buffer_adapter::table::tr("table.cut")),
        Some("code.cut"),
    );
    cut_item.set_attribute_value("accel", Some(&"<Control>x".to_variant()));
    clip_sec.append_item(&cut_item);
    menu_model.append_section(None, &clip_sec);

    let del_sec = gtk4::gio::Menu::new();
    let del_item = gtk4::gio::MenuItem::new(
        Some(&crate::buffer_adapter::table::tr("ctx.delete")),
        Some("code.delete"),
    );
    del_item.set_attribute_value("accel", Some(&"Delete".to_variant()));
    del_sec.append_item(&del_item);
    menu_model.append_section(None, &del_sec);
    let menu_pop = gtk4::PopoverMenu::from_model(Some(&menu_model));
    menu_pop.set_has_arrow(false);
    menu_pop.add_css_class("folium-menu");
    menu_btn.set_popover(Some(&menu_pop));

    header.append(&lang_label);
    header.append(&copy_btn);
    header.append(&menu_btn);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    let code_buf = TextBuffer::new(None);
    code_buf.set_enable_undo(false);
    code_buf.set_text(initial_code);

    let code_view = TextView::builder()
        .buffer(&code_buf)
        .editable(true)
        .can_focus(true)
        .focusable(true)
        .cursor_visible(true)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(8)
        .bottom_margin(10)
        .left_margin(12)
        .right_margin(12)
        .build();
    code_view.add_css_class("folium-code-view");

    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let cv_click = code_view.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk4::EventSequenceState::Claimed);
        let cv_f = cv_click.clone();
        gtk4::glib::idle_add_local_once(move || {
            cv_f.grab_focus();
        });
    });
    code_view.add_controller(click);

    {
        let buf_c = code_buf.clone();
        let btn_c = copy_btn.clone();
        copy_btn.connect_clicked(move |_| {
            let text = buf_c
                .text(&buf_c.start_iter(), &buf_c.end_iter(), false)
                .to_string();
            btn_c.clipboard().set_text(&text);
        });
    }
    {
        let actions = gtk4::gio::SimpleActionGroup::new();
        let act_copy = gtk4::gio::SimpleAction::new("copy", None);
        let buf_cp = code_buf.clone();
        let lang_cp = Rc::clone(&language);
        let btn_cp = menu_btn.clone();
        act_copy.connect_activate(move |_, _| {
            let text = buf_cp
                .text(&buf_cp.start_iter(), &buf_cp.end_iter(), false)
                .to_string();
            let block = Block::Code {
                language: lang_cp.borrow().clone(),
                code: text.clone(),
            };
            super::clipboard::set_shared_rich_clipboard(text.clone(), vec![block]);
            btn_cp.clipboard().set_text(&text);
        });
        actions.add_action(&act_copy);

        let act_cut = gtk4::gio::SimpleAction::new("cut", None);
        let buf_cut = code_buf.clone();
        let lang_cut = Rc::clone(&language);
        let btn_cut = menu_btn.clone();
        let on_del_cut = Rc::clone(&on_delete);
        act_cut.connect_activate(move |_, _| {
            let text = buf_cut
                .text(&buf_cut.start_iter(), &buf_cut.end_iter(), false)
                .to_string();
            let block = Block::Code {
                language: lang_cut.borrow().clone(),
                code: text.clone(),
            };
            super::clipboard::set_shared_rich_clipboard(text.clone(), vec![block]);
            btn_cut.clipboard().set_text(&text);
            on_del_cut();
        });
        actions.add_action(&act_cut);

        let act_del = gtk4::gio::SimpleAction::new("delete", None);
        let on_del = Rc::clone(&on_delete);
        act_del.connect_activate(move |_, _| {
            on_del();
        });
        actions.add_action(&act_del);
        wrapper.insert_action_group("code", Some(&actions));
    }

    code_buf.connect_changed(|_| {
        notify_changed();
    });

    wrapper.append(&header);
    wrapper.append(&sep);
    wrapper.append(&code_view);

    (wrapper, code_buf)
}

pub fn sync_code_widgets(text_view: &TextView, inner_width: i32) {
    let buffer = text_view.buffer();
    ensure_tag(&buffer);
    let Some(tag) = buffer.tag_table().lookup(CODE_TAG) else {
        return;
    };

    let mut active_keys = std::collections::HashSet::new();
    let mut iter = buffer.start_iter();
    let end = buffer.end_iter();
    while iter.offset() < end.offset() {
        if iter.has_tag(&tag)
            && let Some(anchor) = iter.child_anchor()
        {
            let key = anchor_key(&anchor);
            active_keys.insert(key);
            let exists = LIVE_CODES.with(|m| m.borrow().contains_key(&key));
            if !exists {
                let block = PENDING_CODES.with(|p| p.borrow_mut().remove(&key));
                if let Some(Block::Code { language, code }) = block {
                    let lang_rc = Rc::new(RefCell::new(language));
                    let tv_del = text_view.clone();
                    let on_delete: Rc<dyn Fn()> = Rc::new(move || {
                        let tv_idle = tv_del.clone();
                        gtk4::glib::idle_add_local_once(move || {
                            let buf = tv_idle.buffer();
                            let Some(tag) = buf.tag_table().lookup(CODE_TAG) else {
                                return;
                            };
                            let mut it = buf.start_iter();
                            let end_buf = buf.end_iter();
                            while it.offset() < end_buf.offset() {
                                if it.has_tag(&tag)
                                    && let Some(anc) = it.child_anchor()
                                    && anchor_key(&anc) == key
                                {
                                    let mut del_start = it;
                                    let mut del_end = it;
                                    del_end.forward_char();
                                    if del_end.ends_line()
                                        && del_end.offset() < buf.end_iter().offset()
                                    {
                                        del_end.forward_char();
                                    } else if del_start.starts_line() && del_start.offset() > 0 {
                                        del_start.backward_char();
                                    }
                                    // Move focus out of the nested TextView BEFORE unparenting/deleting
                                    // the anchor; otherwise GTK4 segfaults in gtk_text_buffer_get_selection_bounds
                                    // during gtk_widget_unmap -> gtk_widget_unrealize.
                                    tv_idle.grab_focus();
                                    if let Some(live) =
                                        LIVE_CODES.with(|m| m.borrow_mut().remove(&key))
                                    {
                                        live.wrapper.set_visible(false);
                                    }
                                    buf.delete(&mut del_start, &mut del_end);
                                    break;
                                }
                                if !it.forward_char() {
                                    break;
                                }
                            }
                            let tv_f = tv_idle.clone();
                            gtk4::glib::idle_add_local_once(move || {
                                tv_f.grab_focus();
                            });
                        });
                    });
                    let (wrapper, code_buf) = build_code_widget(
                        Rc::clone(&lang_rc),
                        &code,
                        inner_width.max(240),
                        on_delete,
                    );
                    text_view.add_child_at_anchor(&wrapper, &anchor);
                    LIVE_CODES.with(|m| {
                        m.borrow_mut().insert(
                            key,
                            LiveCode {
                                language: lang_rc,
                                buffer: code_buf,
                                wrapper,
                            },
                        );
                    });
                }
            } else {
                LIVE_CODES.with(|m| {
                    if let Some(live) = m.borrow().get(&key) {
                        live.wrapper.set_width_request(inner_width.max(240));
                    }
                });
            }
        }
        if !iter.forward_char() {
            break;
        }
    }
    LIVE_CODES.with(|m| m.borrow_mut().retain(|k, _| active_keys.contains(k)));
    PENDING_CODES.with(|p| p.borrow_mut().retain(|k, _| active_keys.contains(k)));
}

/// Safely deletes any code block anchors inside the current selection of `text_view`.
/// Focus is moved out before unparenting to avoid GTK4 segfaults in `gtk_text_buffer_get_selection_bounds`.
pub fn delete_code_blocks_in_selection(text_view: &TextView) -> bool {
    let buffer = text_view.buffer();
    let Some((sel_start, sel_end)) = buffer.selection_bounds() else {
        return false;
    };
    let Some(tag) = buffer.tag_table().lookup(CODE_TAG) else {
        return false;
    };
    let mut keys = Vec::new();
    let mut it = sel_start;
    while it.offset() < sel_end.offset() {
        if it.has_tag(&tag)
            && let Some(anc) = it.child_anchor()
        {
            keys.push(anchor_key(&anc));
        }
        if !it.forward_char() {
            break;
        }
    }
    if keys.is_empty() {
        return false;
    }
    let start_off = sel_start.offset();
    let end_off = sel_end.offset();
    let tv_idle = text_view.clone();
    gtk4::glib::idle_add_local_once(move || {
        let buf = tv_idle.buffer();
        // Move focus out and hide nested code views before deleting the range,
        // avoiding GTK4 segfaults in gtk_text_buffer_get_selection_bounds.
        tv_idle.grab_focus();
        for key in keys {
            if let Some(live) = LIVE_CODES.with(|m| m.borrow_mut().remove(&key)) {
                live.wrapper.set_visible(false);
            }
        }
        let mut s = buf.iter_at_offset(start_off);
        let mut e = buf.iter_at_offset(end_off);
        buf.delete(&mut s, &mut e);
        let tv_f = tv_idle.clone();
        gtk4::glib::idle_add_local_once(move || {
            tv_f.grab_focus();
        });
    });
    true
}
