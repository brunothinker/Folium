use std::cell::RefCell;
use std::rc::Rc;

use folium_core::models::Note;
use gtk4::prelude::*;

use crate::i18n::I18n;
use crate::state::AppState;

pub type CardsSwitchCallback = Rc<RefCell<Option<Rc<dyn Fn(String)>>>>;

#[derive(Clone)]
pub struct ActiveCardStats {
    note_id: String,
    words_lbl: gtk4::Label,
    chars_lbl: gtk4::Label,
}

pub type ActiveCardStatsSlot = Rc<RefCell<Option<ActiveCardStats>>>;

pub struct NoteCardsRail {
    pub active_stats: ActiveCardStatsSlot,
    pub root: gtk4::Box,
    pub header: gtk4::Box,
    pub list_box: gtk4::Box,
    pub footer: gtk4::Box,
}

pub fn build_note_cards_rail(
    state: &Rc<RefCell<AppState>>,
    i18n: &I18n,
    on_switch: Rc<dyn Fn(String)>,
) -> NoteCardsRail {
    let list_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(8)
        .margin_top(14)
        .margin_bottom(14)
        .margin_start(6)
        .margin_end(6)
        .build();

    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .width_request(208)
        .hexpand(false)
        .vexpand(true)
        .css_classes(["folium-note-cards-rail"])
        .child(&list_box)
        .build();

    let header_label = gtk4::Label::builder()
        .label(i18n.t("cards.active_notes"))
        .xalign(0.0)
        .valign(gtk4::Align::Center)
        .hexpand(true)
        .css_classes(["folium-note-cards-header"])
        .build();

    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .valign(gtk4::Align::Fill)
        .build();
    header.append(&header_label);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);

    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .width_request(208)
        .hexpand(false)
        .vexpand(true)
        .visible(false)
        .build();
    let footer_sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    let footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .margin_start(8)
        .margin_end(8)
        .margin_top(6)
        .margin_bottom(6)
        .build();

    let inner = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .width_request(208)
        .hexpand(false)
        .vexpand(true)
        .build();
    inner.append(&header);
    inner.append(&sep);
    inner.append(&scroll);
    inner.append(&footer_sep);
    inner.append(&footer);
    root.set_orientation(gtk4::Orientation::Horizontal);
    root.set_width_request(-1);
    root.append(&inner);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));

    // Mouse wheel moves the card highlight immediately and debounces the actual note load.
    let scroll_ctrl = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let st_s = Rc::clone(state);
    let list_s = list_box.clone();
    let pending_idx: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));
    let debounce_src: Rc<RefCell<Option<gtk4::glib::SourceId>>> = Rc::new(RefCell::new(None));
    scroll_ctrl.connect_scroll(move |_, _, dy| {
        if dy.abs() < 0.01 {
            return gtk4::glib::Propagation::Proceed;
        }
        let (next_idx, target_id) = {
            let st = st_s.borrow();
            if st.open_notes.len() < 2 {
                return gtk4::glib::Propagation::Proceed;
            }
            let cur_idx = pending_idx.get().unwrap_or_else(|| {
                let active_id = st.active_note.as_ref().map(|n| n.id.as_str());
                active_id
                    .and_then(|aid| st.open_notes.iter().position(|(id, _)| id == aid))
                    .unwrap_or(0)
            });
            let next_idx = if dy > 0.0 {
                (cur_idx + 1).min(st.open_notes.len() - 1)
            } else {
                cur_idx.saturating_sub(1)
            };
            if next_idx == cur_idx {
                return gtk4::glib::Propagation::Stop;
            }
            (
                next_idx,
                st.open_notes.get(next_idx).map(|(id, _)| id.clone()),
            )
        };

        let Some(target_id) = target_id else {
            return gtk4::glib::Propagation::Proceed;
        };

        pending_idx.set(Some(next_idx));

        // Update visual highlight immediately without reloading the note.
        let mut i = 0usize;
        let mut child = list_s.first_child();
        while let Some(w) = child {
            let next = w.next_sibling();
            if i == next_idx {
                w.add_css_class("folium-note-card-active");
            } else {
                w.remove_css_class("folium-note-card-active");
            }
            i += 1;
            child = next;
        }

        // Reset debounce timer so the note only loads after scrolling stops.
        if let Some(prev) = debounce_src.borrow_mut().take() {
            prev.remove();
        }
        let p_idx = Rc::clone(&pending_idx);
        let d_src = Rc::clone(&debounce_src);
        let on_sw = Rc::clone(&on_switch);
        let src_id =
            gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(550), move || {
                d_src.borrow_mut().take();
                p_idx.set(None);
                on_sw(target_id);
            });
        *debounce_src.borrow_mut() = Some(src_id);

        gtk4::glib::Propagation::Stop
    });
    scroll.add_controller(scroll_ctrl);

    NoteCardsRail {
        active_stats: std::rc::Rc::new(std::cell::RefCell::new(None)),
        root,
        header,
        list_box,
        footer,
    }
}

pub fn note_stats(note: &Note) -> (usize, usize) {
    let text: String = note
        .blocks
        .iter()
        .map(|b| match b {
            folium_core::Block::Paragraph { spans, .. }
            | folium_core::Block::Heading { spans, .. }
            | folium_core::Block::Quote { spans, .. } => {
                spans.iter().map(|s| s.text.as_str()).collect::<String>()
            }
            folium_core::Block::Table { rows, .. } => rows
                .iter()
                .flat_map(|r| r.iter())
                .map(|c| c.spans.iter().map(|s| s.text.as_str()).collect::<String>())
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let words = text.split_whitespace().count();
    let chars = text.chars().count();
    (words, chars)
}

pub fn format_relative_time(ts: i64, now: i64, i18n: &I18n) -> String {
    let diff = (now - ts).max(0);
    if diff < 60 {
        i18n.t("cards.just_now").to_string()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86400)
    }
}

pub struct CardProps<'a> {
    pub note_id: &'a str,
    pub active_stats: &'a ActiveCardStatsSlot,
    pub title: &'a str,
    pub words: usize,
    pub chars: usize,
    pub rel_time: &'a str,
    pub is_active: bool,
    pub i18n: &'a I18n,
}

pub fn build_card_widget_with_slot(
    props: CardProps<'_>,
    on_open: impl Fn() + 'static,
    on_close: impl Fn() + 'static,
) -> gtk4::Box {
    let CardProps {
        note_id,
        active_stats,
        title,
        words,
        chars,
        rel_time,
        is_active,
        i18n,
    } = props;
    let classes = if is_active {
        vec!["folium-note-card", "folium-note-card-active"]
    } else {
        vec!["folium-note-card"]
    };
    let card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .css_classes(classes)
        .build();

    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .build();

    let title_lbl = gtk4::Label::builder()
        .label(title)
        .xalign(0.0)
        .yalign(0.0)
        .hexpand(true)
        .wrap(true)
        .wrap_mode(gtk4::pango::WrapMode::WordChar)
        .css_classes(["folium-note-card-title"])
        .build();

    let close_btn = gtk4::Button::builder()
        .icon_name("window-close-symbolic")
        .css_classes(["flat", "folium-tab-close"])
        .valign(gtk4::Align::Start)
        .build();
    close_btn.connect_clicked(move |_| on_close());

    header.append(&title_lbl);
    header.append(&close_btn);

    let words_key = gtk4::Label::builder()
        .label(format!("{}:", i18n.t("cards.words")))
        .halign(gtk4::Align::Start)
        .xalign(0.0)
        .css_classes(["folium-note-card-meta"])
        .build();
    let words_val = gtk4::Label::builder()
        .label(words.to_string())
        .halign(gtk4::Align::Start)
        .xalign(0.0)
        .css_classes(["folium-note-card-meta"])
        .build();
    let chars_key = gtk4::Label::builder()
        .label(format!("{}:", i18n.t("cards.chars")))
        .halign(gtk4::Align::Start)
        .xalign(0.0)
        .css_classes(["folium-note-card-meta"])
        .build();
    let chars_val = gtk4::Label::builder()
        .label(chars.to_string())
        .halign(gtk4::Align::Start)
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["folium-note-card-meta"])
        .build();
    let time_lbl = gtk4::Label::builder()
        .label(rel_time)
        .halign(gtk4::Align::End)
        .xalign(1.0)
        .css_classes(["folium-note-card-meta"])
        .build();
    let meta_lbl = gtk4::Grid::builder()
        .column_spacing(6)
        .row_spacing(2)
        .hexpand(true)
        .css_classes(["folium-note-card-meta-box"])
        .build();
    meta_lbl.attach(&words_key, 0, 0, 1, 1);
    meta_lbl.attach(&words_val, 1, 0, 1, 1);
    meta_lbl.attach(&chars_key, 0, 1, 1, 1);
    meta_lbl.attach(&chars_val, 1, 1, 1, 1);
    meta_lbl.attach(&time_lbl, 2, 1, 1, 1);
    if is_active {
        *active_stats.borrow_mut() = Some(ActiveCardStats {
            note_id: note_id.to_string(),
            words_lbl: words_val.clone(),
            chars_lbl: chars_val.clone(),
        });
    }

    let sep = gtk4::Separator::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .css_classes(["folium-note-card-sep"])
        .build();

    card.append(&header);
    card.append(&sep);
    card.append(&meta_lbl);

    let click = gtk4::GestureClick::new();
    click.connect_released(move |_, _, _, _| on_open());
    card.add_controller(click);

    card
}

impl NoteCardsRail {
    pub fn set_active_stats_in_slot(
        slot: &ActiveCardStatsSlot,
        note_id: &str,
        words: usize,
        chars: usize,
    ) {
        if let Some(ref active) = *slot.borrow()
            && active.note_id == note_id
        {
            active.words_lbl.set_text(&words.to_string());
            active.chars_lbl.set_text(&chars.to_string());
        }
    }
}
