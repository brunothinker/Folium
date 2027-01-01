use std::cell::Cell;
use std::rc::Rc;

use folium_core::Note;
use gtk4::prelude::*;

/// Callback invoked when the user clicks to open a note from a search card.
/// Parameters: `(note_id, match_index)`.
pub type OnOpenMatch = Rc<dyn Fn(String, Option<usize>)>;

/// Single-column wide card view showing vault search results with real note formatting.
pub struct SearchResultsView {
    pub root: gtk4::Box,
    list_box: gtk4::Box,
    outer_scroll: gtk4::ScrolledWindow,
    header_label: gtk4::Label,
    empty_page: libadwaita::StatusPage,
}

impl SearchResultsView {
    pub fn new() -> Self {
        let root = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(0)
            .hexpand(true)
            .vexpand(true)
            .build();

        let header_label = gtk4::Label::builder()
            .halign(gtk4::Align::Start)
            .valign(gtk4::Align::Center)
            .use_markup(true)
            .build();

        let header_bar = libadwaita::HeaderBar::builder()
            .show_start_title_buttons(false)
            .show_end_title_buttons(true)
            .show_title(false)
            .css_classes(["flat"])
            .build();
        header_label.set_margin_start(12);
        header_bar.pack_start(&header_label);

        let empty_page = libadwaita::StatusPage::builder()
            .icon_name("edit-find-symbolic")
            .title("Nenhum resultado encontrado")
            .description("Tente buscar por outra palavra ou verifique a ortografia.")
            .vexpand(true)
            .hexpand(true)
            .visible(false)
            .build();

        let list_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(16)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(20)
            .margin_end(20)
            .hexpand(true)
            .valign(gtk4::Align::Start)
            .build();

        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .vexpand(true)
            .hexpand(true)
            .child(&list_box)
            .build();

        root.append(&header_bar);
        root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        root.append(&scroll);
        root.append(&empty_page);

        Self {
            root,
            list_box,
            outer_scroll: scroll,
            header_label,
            empty_page,
        }
    }

    pub fn update(
        &self,
        query: &str,
        notes: &[Note],
        i18n: &crate::i18n::I18n,
        on_open: &OnOpenMatch,
    ) {
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        let q_lower = query.trim().to_lowercase();
        let mut matched: Vec<(&Note, usize)> = Vec::new();
        for note in notes {
            let body = folium_core::search::extract_note_text(note).to_lowercase();
            let count = if q_lower.is_empty() {
                0
            } else {
                body.matches(&q_lower).count()
            };
            if count > 0 {
                matched.push((note, count));
            }
        }

        let title_txt = i18n.t("search.title");
        if matched.is_empty() {
            let q_esc = gtk4::glib::markup_escape_text(query);
            let empty_prefix = i18n.t("search.empty_header_prefix");
            self.header_label.set_markup(&format!(
                "<span size=\"large\" weight=\"bold\">{title_txt}</span>  <span alpha=\"65%\">{empty_prefix}</span> <span background=\"#6d28d9\" foreground=\"#ffffff\"><b> \"{q_esc}\" </b></span>"
            ));
            self.empty_page.set_title(i18n.t("search.empty_title"));
            let desc = i18n.t("search.empty_description").replace("{query}", query);
            self.empty_page.set_description(Some(&desc));
            self.outer_scroll.set_visible(false);
            self.empty_page.set_visible(true);
            return;
        }

        self.empty_page.set_visible(false);
        self.outer_scroll.set_visible(true);
        let total_hits: usize = matched.iter().map(|(_, c)| *c).sum();
        let nota_word = if matched.len() == 1 {
            i18n.t("search.note_singular")
        } else {
            i18n.t("search.note_plural")
        };
        let hit_word = if total_hits == 1 {
            i18n.t("search.hit_singular")
        } else {
            i18n.t("search.hit_plural")
        };
        let for_word = i18n.t("search.for");
        let q_esc = gtk4::glib::markup_escape_text(query);
        self.header_label.set_markup(&format!(
            "<span size=\"large\" weight=\"bold\">{title_txt}</span>  <span alpha=\"65%\">{} {nota_word} · {total_hits} {hit_word} {for_word}</span> <span background=\"#6d28d9\" foreground=\"#ffffff\"><b> \"{q_esc}\" </b></span>",
            matched.len()
        ));

        for (note, _approx_count) in matched {
            let card = build_result_card(note, query, i18n, on_open, &self.outer_scroll);
            self.list_box.append(&card);
        }
    }
}

impl Default for SearchResultsView {
    fn default() -> Self {
        Self::new()
    }
}

fn find_and_highlight_matches(
    buffer: &gtk4::TextBuffer,
    query: &str,
    hit_tag: &gtk4::TextTag,
) -> Vec<(gtk4::TextMark, gtk4::TextMark)> {
    let mut marks = Vec::new();
    let q = query.trim();
    if q.is_empty() {
        return marks;
    }
    let mut search_iter = buffer.start_iter();
    while let Some((start, end)) =
        search_iter.forward_search(q, gtk4::TextSearchFlags::CASE_INSENSITIVE, None)
    {
        buffer.apply_tag(hit_tag, &start, &end);
        let m_start = buffer.create_mark(None, &start, true);
        let m_end = buffer.create_mark(None, &end, false);
        marks.push((m_start, m_end));
        search_iter = end;
    }
    marks
}

fn build_result_card(
    note: &Note,
    query: &str,
    i18n: &crate::i18n::I18n,
    on_open: &OnOpenMatch,
    outer_scroll: &gtk4::ScrolledWindow,
) -> gtk4::Box {
    let outer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(0)
        .css_classes(["card"])
        .hexpand(true)
        .build();

    // Preview buffer with real formatting tags from buffer_adapter
    let tag_table = gtk4::TextTagTable::new();
    crate::buffer_adapter::init_tag_table(&tag_table);
    let hit_tag = gtk4::TextTag::builder()
        .name("folium-search-hit")
        .background("#6d28d9")
        .foreground("#ffffff")
        .build();
    let active_hit_tag = gtk4::TextTag::builder()
        .name("folium-search-hit-active")
        .background("#a855f7")
        .foreground("#ffffff")
        .build();
    tag_table.add(&hit_tag);
    tag_table.add(&active_hit_tag);

    let preview_buf = gtk4::TextBuffer::new(Some(&tag_table));
    crate::buffer_adapter::load_blocks_into_buffer(&preview_buf, &note.blocks);
    let marks = Rc::new(find_and_highlight_matches(&preview_buf, query, &hit_tag));
    let total = marks.len();
    let current_idx = Rc::new(Cell::new(0usize));

    let preview_scale: f64 = 1.45;
    let base_page_width: f64 = 960.0;
    let scaled_margin = (56.0 * preview_scale).round() as i32;
    let scaled_width = (base_page_width * preview_scale).round() as i32;
    crate::buffer_adapter::scale_font_tags(&preview_buf, preview_scale);
    crate::buffer_adapter::scale_list_tags(&preview_buf, scaled_margin, preview_scale);
    let preview_tv = gtk4::TextView::builder()
        .buffer(&preview_buf)
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .left_margin(scaled_margin)
        .right_margin(scaled_margin)
        .top_margin(24)
        .bottom_margin(24)
        .css_classes(["folium-page-view"])
        .width_request(scaled_width)
        .halign(gtk4::Align::Center)
        .build();

    // Header bar
    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(10)
        .margin_end(10)
        .build();

    let title_btn = gtk4::Button::builder()
        .label(&note.title)
        .halign(gtk4::Align::Start)
        .hexpand(true)
        .css_classes(["flat", "heading"])
        .build();
    if let Some(child) = title_btn
        .child()
        .and_then(|w| w.downcast::<gtk4::Label>().ok())
    {
        child.set_xalign(0.0);
        child.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    }
    {
        let nid = note.id.clone();
        let cb = Rc::clone(on_open);
        let idx = Rc::clone(&current_idx);
        title_btn.connect_clicked(move |_| cb(nid.clone(), Some(idx.get())));
    }
    header.append(&title_btn);

    let counter_lbl = gtk4::Label::builder()
        .label(format!("1 / {total}"))
        .css_classes(["dim-label", "caption"])
        .margin_end(4)
        .build();
    header.append(&counter_lbl);

    let prev_btn = gtk4::Button::builder()
        .icon_name("go-up-symbolic")
        .tooltip_text(i18n.t("search.prev_match"))
        .css_classes(["flat", "circular"])
        .sensitive(total > 1)
        .build();
    let next_btn = gtk4::Button::builder()
        .icon_name("go-down-symbolic")
        .tooltip_text(i18n.t("search.next_match"))
        .css_classes(["flat", "circular"])
        .sensitive(total > 1)
        .build();
    header.append(&prev_btn);
    header.append(&next_btn);

    let open_btn = gtk4::Button::builder()
        .label(i18n.t("search.open"))
        .css_classes(["flat"])
        .build();
    {
        let nid = note.id.clone();
        let cb = Rc::clone(on_open);
        let idx = Rc::clone(&current_idx);
        open_btn.connect_clicked(move |_| cb(nid.clone(), Some(idx.get())));
    }
    header.append(&open_btn);

    let viewport = gtk4::Viewport::builder()
        .scroll_to_focus(false)
        .child(&preview_tv)
        .build();
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::External)
        .min_content_height(400)
        .max_content_height(400)
        .propagate_natural_height(false)
        .hexpand(true)
        .child(&viewport)
        .build();
    scroll.set_kinetic_scrolling(false);
    let outer_adj = outer_scroll.vadjustment();
    let block_scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    block_scroll.set_propagation_phase(gtk4::PropagationPhase::Capture);
    block_scroll.connect_scroll(move |_, _, dy| {
        let step = dy * 48.0;
        let next = (outer_adj.value() + step).clamp(
            outer_adj.lower(),
            (outer_adj.upper() - outer_adj.page_size()).max(0.0),
        );
        outer_adj.set_value(next);
        gtk4::glib::Propagation::Stop
    });
    scroll.add_controller(block_scroll);

    let jump_to = {
        let buf = preview_buf.clone();
        let tv = preview_tv.clone();
        let card_scroll = scroll.clone();
        let mks = Rc::clone(&marks);
        let lbl = counter_lbl.clone();
        let tag_active = active_hit_tag.clone();
        let cur = Rc::clone(&current_idx);
        Rc::new(move |target: usize| {
            if mks.is_empty() {
                return;
            }
            let idx = target % mks.len();
            cur.set(idx);
            let s_all = buf.start_iter();
            let e_all = buf.end_iter();
            buf.remove_tag(&tag_active, &s_all, &e_all);
            let (ref m_start, ref m_end) = mks[idx];
            let it_s = buf.iter_at_mark(m_start);
            let it_e = buf.iter_at_mark(m_end);
            buf.apply_tag(&tag_active, &it_s, &it_e);

            // Como o TextView está dentro de um Viewport, rolamos o adjustment do ScrolledWindow diretamente
            let loc = tv.iter_location(&it_s);
            let (_wx, wy) =
                tv.buffer_to_window_coords(gtk4::TextWindowType::Widget, loc.x(), loc.y());
            let adj = card_scroll.vadjustment();
            let page = adj.page_size();
            let target_y = ((wy + tv.top_margin()) as f64 - page * 0.45)
                .clamp(adj.lower(), (adj.upper() - page).max(0.0));
            adj.set_value(target_y);

            lbl.set_label(&format!("{} / {}", idx + 1, mks.len()));
        })
    };

    if total > 0 {
        let j = Rc::clone(&jump_to);
        gtk4::glib::idle_add_local_once(move || j(0));
    }

    {
        let j = Rc::clone(&jump_to);
        let cur = Rc::clone(&current_idx);
        prev_btn.connect_clicked(move |_| {
            if total > 0 {
                let next = if cur.get() == 0 {
                    total - 1
                } else {
                    cur.get() - 1
                };
                j(next);
            }
        });
    }
    {
        let j = Rc::clone(&jump_to);
        let cur = Rc::clone(&current_idx);
        next_btn.connect_clicked(move |_| {
            if total > 0 {
                j((cur.get() + 1) % total);
            }
        });
    }

    outer.append(&header);
    outer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    outer.append(&scroll);
    outer
}
