use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::i18n::I18n;

type RebuildFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Builds the bottom-bar in-note find widget (`Ctrl+F`) operating on the active note's TextBuffer.
pub fn build_find_bar(
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    search_match_tag: &gtk4::TextTag,
    search_current_tag: &gtk4::TextTag,
    is_restoring_history: &Rc<RefCell<bool>>,
    clear_find_on_click: &RebuildFn,
    i18n: &I18n,
) -> (gtk4::Box, gtk4::SearchEntry) {
    let find_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();

    let find_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("editor.find_placeholder"))
        .width_chars(22)
        .valign(gtk4::Align::Center)
        .build();

    let find_count_label = gtk4::Label::builder()
        .label("")
        .width_chars(5)
        .css_classes(["caption", "dim-label", "numeric"])
        .valign(gtk4::Align::Center)
        .build();

    let find_prev_btn = gtk4::Button::builder()
        .icon_name("go-up-symbolic")
        .tooltip_text(i18n.t("editor.find_prev"))
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .valign(gtk4::Align::Center)
        .build();

    let find_next_btn = gtk4::Button::builder()
        .icon_name("go-down-symbolic")
        .tooltip_text(i18n.t("editor.find_next"))
        .css_classes(["flat", "circular"])
        .sensitive(false)
        .valign(gtk4::Align::Center)
        .build();

    find_box.append(&find_entry);
    find_box.append(&find_count_label);
    find_box.append(&find_prev_btn);
    find_box.append(&find_next_btn);

    {
        let entry_c = find_entry.clone();
        *clear_find_on_click.borrow_mut() = Some(Rc::new(move || {
            if !entry_c.text().is_empty() {
                entry_c.set_text("");
            }
        }));
    }

    let find_matches: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let find_index: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));

    let highlight_match: Rc<dyn Fn(usize, bool)> = {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let cnt_lbl = find_count_label.clone();
        let cur_tag = search_current_tag.clone();
        let flag = Rc::clone(is_restoring_history);
        Rc::new(move |idx: usize, select_text: bool| {
            *flag.borrow_mut() = true;
            buf.remove_tag(&cur_tag, &buf.start_iter(), &buf.end_iter());
            let list = matches.borrow();
            if list.is_empty() {
                *flag.borrow_mut() = false;
                cnt_lbl.set_label("");
                return;
            }
            let wrapped = idx % list.len();
            *idx_rc.borrow_mut() = wrapped;
            let (s_off, e_off) = list[wrapped];
            let s = buf.iter_at_offset(s_off);
            let e = buf.iter_at_offset(e_off);
            buf.apply_tag(&cur_tag, &s, &e);
            if select_text {
                buf.select_range(&s, &e);
            }
            *flag.borrow_mut() = false;
            let mut mark_iter = s;
            tv.scroll_to_iter(&mut mark_iter, 0.15, false, 0.0, 0.0);
            cnt_lbl.set_label(&format!("{}/{}", wrapped + 1, list.len()));
        })
    };

    let run_find: Rc<dyn Fn(bool)> = {
        let entry = find_entry.clone();
        let buf = buffer.clone();
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let cnt_lbl = find_count_label.clone();
        let prev_btn = find_prev_btn.clone();
        let next_btn = find_next_btn.clone();
        let hl = Rc::clone(&highlight_match);
        let match_tag = search_match_tag.clone();
        let cur_tag = search_current_tag.clone();
        let flag = Rc::clone(is_restoring_history);
        Rc::new(move |jump_to_first: bool| {
            let query = entry.text().to_string().to_lowercase();
            let mut found = Vec::new();

            *flag.borrow_mut() = true;
            buf.remove_tag(&match_tag, &buf.start_iter(), &buf.end_iter());
            buf.remove_tag(&cur_tag, &buf.start_iter(), &buf.end_iter());
            if !query.is_empty() {
                let mut cur = buf.start_iter();
                while let Some((s, e)) =
                    cur.forward_search(&query, gtk4::TextSearchFlags::CASE_INSENSITIVE, None)
                {
                    buf.apply_tag(&match_tag, &s, &e);
                    found.push((s.offset(), e.offset()));
                    cur = e;
                }
            }
            *flag.borrow_mut() = false;

            let count = found.len();
            *matches.borrow_mut() = found;
            let has_matches = count > 0;
            prev_btn.set_sensitive(has_matches);
            next_btn.set_sensitive(has_matches);

            if query.is_empty() {
                cnt_lbl.set_label("");
            } else if count == 0 {
                cnt_lbl.set_label("0/0");
            } else if jump_to_first {
                *idx_rc.borrow_mut() = 0;
                hl(0, true);
            } else {
                let cur_i = (*idx_rc.borrow()).min(count - 1);
                hl(cur_i, false);
            }
        })
    };

    {
        let rf = Rc::clone(&run_find);
        find_entry.connect_search_changed(move |_| rf(true));
    }
    {
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        find_next_btn.connect_clicked(move |_| {
            let len = matches.borrow().len();
            if len > 0 {
                let next = (*idx_rc.borrow() + 1) % len;
                hl(next, true);
            }
        });
    }
    {
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        find_prev_btn.connect_clicked(move |_| {
            let len = matches.borrow().len();
            if len > 0 {
                let prev = (*idx_rc.borrow() + len - 1) % len;
                hl(prev, true);
            }
        });
    }
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let hl = Rc::clone(&highlight_match);
        let matches = Rc::clone(&find_matches);
        let idx_rc = Rc::clone(&find_index);
        let entry_c = find_entry.clone();
        let tv_c = text_view.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            if key == gtk4::gdk::Key::Escape {
                entry_c.set_text("");
                tv_c.grab_focus();
                return gtk4::glib::Propagation::Stop;
            }
            if matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter) {
                let len = matches.borrow().len();
                if len > 0 {
                    let target = if shift {
                        (*idx_rc.borrow() + len - 1) % len
                    } else {
                        (*idx_rc.borrow() + 1) % len
                    };
                    hl(target, true);
                }
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        find_entry.add_controller(key_ctrl);
    }
    (find_box, find_entry)
}
