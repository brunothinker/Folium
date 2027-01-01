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
    header.append(&lang_label);
    header.append(&copy_btn);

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
                    let (wrapper, code_buf) =
                        build_code_widget(Rc::clone(&lang_rc), &code, (inner_width - 16).max(240));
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
                        live.wrapper.set_width_request((inner_width - 16).max(240));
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
