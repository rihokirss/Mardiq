//! Formatting commands and the toolbar that issues them.
use super::*;

pub(super) struct LinkForm {
    pub text: String,
    pub target: String,
    pub range: Range<usize>,
    pub image: bool,
    pub placement: crate::pictures::Placement,
    pub editing: bool,
}
fn dropdown(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    name: &str,
    width: f32,
    items: impl FnOnce(&mut Ui),
) {
    let id = Id::new(("ribbon", icon as u8));
    let open = Popup::is_id_open(ui.ctx(), id);
    let chevron = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let r = ui.add(
        Button::image_and_text(
            icon.image(t.muted(), 16.),
            RichText::new(name).font(ui::sans(13.5)).color(color(t.ink)),
        )
        .right_text(chevron.image(t.muted(), 14.))
        .gap(7.)
        .min_size(vec2(0., 30.))
        .selected(open),
    );
    Popup::menu(&r)
        .id(id)
        .gap(7.)
        .layout(Layout::top_down(Align::Min))
        .frame(ui::popup_frame(t).inner_margin(9))
        .show(|ui| {
            ui.set_width(width.min((ui.ctx().content_rect().width() - 42.).max(128.)));
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            items(ui)
        });
}

// Keep every choice visible, wrapping into more rows on narrow windows.
fn gallery(
    ui: &mut Ui,
    t: &Theme,
    labels: &[&str],
    min: f32,
    selected: Option<usize>,
    preview: impl Fn(&Ui, Rect, usize, Color32),
) -> Option<usize> {
    let columns = ((ui.available_width() + 4.) / (min + 4.))
        .floor()
        .clamp(1., labels.len() as f32) as usize;
    let width = (ui.available_width() + 4.) / columns as f32 - 4.;
    let mut choice = None;
    for (row, chunk) in labels.chunks(columns).enumerate() {
        ui.horizontal(|ui| {
            for (col, label) in chunk.iter().enumerate() {
                let i = row * columns + col;
                let (rect, r) = ui.allocate_exact_size(vec2(width, 60.), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, *label));
                let on = selected == Some(i);
                let ink = if on { color(t.accent) } else { color(t.ink) };
                if on || r.hovered() || r.has_focus() {
                    ui.painter()
                        .rect_filled(rect, 7., if on { t.wash() } else { t.hover() });
                }
                if on || r.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        7.,
                        Stroke::new(1.0_f32, color(t.accent)),
                        StrokeKind::Inside,
                    );
                }
                preview(
                    ui,
                    Rect::from_center_size(rect.center() - vec2(0., 9.), vec2(width, 30.)),
                    i,
                    ink,
                );
                ui.painter().text(
                    rect.center() + vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    *label,
                    ui::sans(12.),
                    ink,
                );
                if r.clicked() {
                    choice = Some(i);
                    ui.close_kind(UiKind::Menu);
                }
            }
        });
    }
    choice
}
fn divider(ui: &mut Ui, t: &Theme) {
    let (r, _) = ui.allocate_exact_size(vec2(11., 30.), Sense::hover());
    ui.painter().vline(
        r.center().x,
        r.shrink2(vec2(0., 7.)).y_range(),
        Stroke::new(1.0_f32, t.hairline()),
    );
}
impl App {
    pub(super) fn target_range(&self, word: bool) -> Range<usize> {
        if let Some(r) = &self.reading.selection
            && self.doc.text.get(r.clone()).is_some()
        {
            return r.clone();
        }
        // Before the first click the ribbon describes the first visible block.
        // A byte-zero insertion could otherwise precede hidden PDF metadata.
        let pos = if !self.source && self.reading.active.is_none() {
            self.rows
                .get(self.reading.first)
                .map_or(self.doc.text.len(), |row| {
                    row.location(&self.doc.text, 0, false)
                })
        } else {
            self.doc
                .text
                .floor_char_boundary(self.reading.caret.min(self.doc.text.len()))
        };
        if word {
            formatting::word(&self.doc.text, pos)
        } else {
            pos..pos
        }
    }
    fn formatted(&mut self, text: String, at: usize) {
        self.reading.selection = None;
        self.changed(text);
        self.reparse();
        self.go(at, true, Jump::Near);
    }
    pub(super) fn inline_mark(&mut self, mark: &str) {
        let range = self.target_range(true);
        let place = self.tr("tekst", "text");
        let (s, at) = formatting::inline(&self.doc.text, range, mark, mark, place);
        self.formatted(s, at);
    }
    fn set_numbering(&mut self, levels: Option<(u8, u8)>) {
        use crate::numbering;
        let (mut text, mut at) = numbering::set(&self.doc.text, levels, self.reading.caret);
        if levels.is_some() && numbering::levels(&self.doc.text).is_none() {
            let ranges = numbering::manual_prefixes(&text);
            if !ranges.is_empty() {
                let count = ranges.len();
                let message = if self.prefs.et {
                    format!(
                        "Asendan {count} pealkirjas käsitsi kirjutatud numbri automaatsega? See eemaldab vastavad numbrid Markdowni tekstist."
                    )
                } else {
                    format!(
                        "Replace matching numbers in {count} headings with automatic numbering? This removes the matching prefixes from the Markdown text."
                    )
                };
                match rfd::MessageDialog::new()
                    .set_title(self.tr("Pealkirjade nummerdus", "Heading numbering"))
                    .set_description(message)
                    .set_buttons(rfd::MessageButtons::YesNoCancel)
                    .show()
                {
                    rfd::MessageDialogResult::Yes => {
                        for range in ranges.into_iter().rev() {
                            at -= at.saturating_sub(range.start).min(range.len());
                            text.replace_range(range, "");
                        }
                    }
                    rfd::MessageDialogResult::No => {}
                    _ => return,
                }
            }
        }
        self.changed(text);
        self.reparse();
        self.reading.caret = at;
        self.reading.selection = None;
        if self.source {
            self.source_cursor = Some(at);
        }
    }
    pub(super) fn indent_item(&mut self, outdent: bool) {
        if let Some((next, at)) =
            formatting::indent_item(&self.doc.text, self.reading.caret, outdent)
        {
            self.formatted(next, at);
        } else if !outdent {
            self.say(self.tr(
                "Alamloend vajab eelmist loendipunkti",
                "A sublist needs a preceding item",
            ));
        }
    }
    fn insert_checkbox(&mut self) {
        let at = self.target_range(false).start;
        let mut next = self.doc.text.to_string();
        let symbol = if next[at..].starts_with(' ') {
            "☐"
        } else {
            "☐ "
        };
        next.insert_str(at, symbol);
        self.formatted(next, at + symbol.len());
    }
    pub(super) fn set_prefix(&mut self, prefix: &str) {
        let r = self.target_range(false);
        let (s, at) = formatting::lines(&self.doc.text, r, prefix);
        self.formatted(s, at);
    }
    pub(super) fn link_form(&mut self, image: bool) {
        let mut r = self.target_range(true);
        let mut target = String::new();
        let mut text = self.doc.text[r.clone()].to_owned();
        if !image {
            for (event, span) in pulldown_cmark::Parser::new(&self.doc.text).into_offset_iter() {
                if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { dest_url, .. }) =
                    event
                    && span.start <= r.start
                    && r.end <= span.end
                {
                    target = dest_url.to_string();
                    text = markdown::parse(&self.doc.text[span.clone()])
                        .first()
                        .map(|b| b.text.clone())
                        .unwrap_or_default();
                    r = span;
                    break;
                }
            }
        }
        self.menu_link = Some(LinkForm {
            text,
            target,
            range: r,
            image,
            placement: Default::default(),
            editing: false,
        });
    }
    fn insert_block(&mut self, s: &str) {
        let r = self.target_range(false);
        let at = self
            .rows
            .get(self.reading.active.unwrap_or(self.reading.first))
            .map_or(r.end, |b| b.range.end)
            .min(self.doc.text.len());
        let at = self.doc.text[at..]
            .find('\n')
            .filter(|_| at > 0 && !self.doc.text[..at].ends_with('\n'))
            .map_or(at, |n| at + n);
        let eol = if self.doc.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let before = if at == 0
            || self.doc.text[..at].ends_with("\n\n")
            || self.doc.text[..at].ends_with("\r\n\r\n")
        {
            String::new()
        } else if self.doc.text[..at].ends_with('\n') {
            eol.into()
        } else {
            eol.repeat(2)
        };
        let body = s.replace('\n', eol);
        let mut out = self.doc.text.to_string();
        out.insert_str(at, &format!("{before}{body}{eol}{eol}"));
        let skip = if body.starts_with(crate::tables::NO_HEADER) {
            crate::tables::NO_HEADER.len() + eol.len()
        } else {
            0
        };
        let cell = usize::from(body[skip..].starts_with('|'));
        self.formatted(out, at + before.len() + skip + cell);
    }
    pub(super) fn paste_picture(&mut self) -> Result<()> {
        let Some(image) = crate::pictures::clipboard()? else {
            return Ok(());
        };
        if matches!(self.doc.origin, Origin::Host { .. }) {
            self.say(self.tr(
                "Salvesta kõigepealt kohalik koopia",
                "Save a local copy first",
            ));
            return Ok(());
        }
        if matches!(self.doc.origin, Origin::New) && !self.save(false)? {
            return Ok(());
        }
        let Origin::File(path) = &self.doc.origin else {
            return Ok(());
        };
        let relative = crate::pictures::save_png(path, image)?;
        let md = format!("![{}]({relative})", self.tr("Pilt", "Image"));
        let mut range = self.target_range(false);
        let mut standalone = !self.source;
        if !self.source {
            if let Some(b) = self.reading.active.and_then(|i| self.rows.get(i)) {
                match b.kind {
                    Kind::Cell { .. } => standalone = false,
                    Kind::Body if b.quote.is_none() && b.indent == 0 => {}
                    _ => range = b.range.end..b.range.end,
                }
            } else if let Some(b) = self.rows.get(self.reading.first) {
                range = b.range.start..b.range.start;
            } else {
                range = self.doc.text.len()..self.doc.text.len();
            }
        }
        let (s, at) = crate::pictures::insert(&self.doc.text, range, &md, standalone);
        self.formatted(s, at);
        Ok(())
    }
    pub(super) fn object_action(&mut self, ix: usize, action: reader::ObjectAction) {
        use reader::ObjectAction::*;
        let Some(b) = self.rows.get(ix) else {
            return;
        };
        match action {
            Delete => self.delete_object(ix),
            Duplicate => {
                let Some(range) = self.object_range(ix) else {
                    return;
                };
                let nl = if self.doc.text.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let raw = self.doc.text[range.clone()].trim_end_matches(['\r', '\n']);
                let at = range.start + raw.len();
                let mut next = self.doc.text.to_string();
                next.insert_str(at, &format!("{nl}{nl}{raw}"));
                self.formatted(next, at + 2 * nl.len());
            }
            Header => {
                if let Some(table) = crate::tables::Selection::at(&self.rows, ix) {
                    self.change_table(&table, crate::tables::Action::Header);
                }
            }
            Edit => match &b.kind {
                Kind::Cell { .. } => {
                    self.go(b.location(&self.doc.text, 0, false), true, Jump::Near)
                }
                Kind::Image(path) => {
                    let (placement, from) =
                        crate::pictures::Placement::at(&self.doc.text, b.range.start);
                    self.menu_link = Some(LinkForm {
                        text: b.text.clone(),
                        target: path.clone(),
                        image: true,
                        range: from..b.range.end,
                        placement,
                        editing: true,
                    });
                }
                Kind::Code(_) | Kind::Math(_) => {
                    self.expression = Some(Expression {
                        text: b.text.clone(),
                        block: b.clone(),
                    })
                }
                _ => {
                    let end = b.range.start
                        + self.doc.text[b.range.clone()]
                            .trim_end_matches(['\n', '\r'])
                            .len();
                    let range = b.range.start..end;
                    let (s, at) = if b.quote.is_some() {
                        formatting::quote(&self.doc.text, range, true)
                    } else {
                        formatting::lines(&self.doc.text, range, "")
                    };
                    self.formatted(s, at);
                }
            },
        }
    }
    fn object_range(&self, ix: usize) -> Option<Range<usize>> {
        let b = self.rows.get(ix)?;
        Some(match &b.kind {
            Kind::Cell { table, .. } => {
                crate::tables::marker(&self.doc.text, table.start).map_or(table.start, |r| r.start)
                    ..table.end
            }
            Kind::Image(_) => {
                crate::pictures::Placement::at(&self.doc.text, b.range.start).1..b.range.end
            }
            Kind::Rule | Kind::Code(_) | Kind::Math(_) => b.range.clone(),
            _ => return None,
        })
    }
    pub(super) fn delete_object(&mut self, ix: usize) {
        let Some(range) = self.object_range(ix) else {
            return;
        };
        let (next, at) = formatting::remove_object(&self.doc.text, range);
        self.reading.active = None;
        self.reading.edit_id = None;
        self.reading.focus_caret = None;
        self.reading.selection = None;
        self.changed(next);
        self.reparse();
        self.reading.heights.truncate(ix);
        self.go(at, true, Jump::Near);
        self.say(self.tr(
            "Eemaldatud  ·  Ctrl+Z võtab tagasi",
            "Removed  ·  Ctrl+Z to undo",
        ));
    }

    pub(super) fn table_tools(&mut self, ui: &mut Ui, t: &Theme) {
        use crate::tables::{Action::*, Selection};
        if self.source {
            return;
        }
        let Some(ix) = self.reading.active else {
            return;
        };
        let Some(table) = Selection::at(&self.rows, ix) else {
            return;
        };
        let et = self.prefs.et;
        let l = |e, a| if et { e } else { a };
        let mut action = None;
        let mut delete = false;
        Frame::new()
            .fill(t.surface())
            .corner_radius(9)
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2., 3.);
                    ui.spacing_mut().button_padding = vec2(4., 3.);
                    let mut header = table.header;
                    if ui
                        .checkbox(&mut header, l("Päiserida", "Header row"))
                        .changed()
                    {
                        action = Some(Header);
                    }
                    for (title, n, count, first, second, remove, tip) in [
                        (
                            l("Rida", "Row"),
                            table.row,
                            table.rows,
                            (l("Üles", "Above"), RowBefore),
                            (l("Alla", "Below"), RowAfter),
                            RemoveRow,
                            l("Kustuta rida", "Delete row"),
                        ),
                        (
                            l("Veerg", "Column"),
                            table.col,
                            table.cols,
                            (l("Vasakule", "Left"), ColumnBefore),
                            (l("Paremale", "Right"), ColumnAfter),
                            RemoveColumn,
                            l("Kustuta veerg", "Delete column"),
                        ),
                    ] {
                        divider(ui, t);
                        ui::caption(ui, t, &format!("{title} {}", n + 1));
                        for (label, cmd) in [first, second] {
                            if ui
                                .add(
                                    Button::image_and_text(
                                        Icon::Plus.image(t.muted(), 14.),
                                        RichText::new(label).font(ui::semi(12.5)),
                                    )
                                    .gap(3.)
                                    .min_size(vec2(0., 27.)),
                                )
                                .clicked()
                            {
                                action = Some(cmd);
                            }
                        }
                        if ui
                            .add_enabled_ui(count > 1, |ui| {
                                ui::icon_button(ui, t, Icon::Trash, tip, false)
                            })
                            .inner
                            .clicked()
                        {
                            action = Some(remove);
                        }
                    }
                    divider(ui, t);
                    delete = ui::button(
                        ui,
                        t,
                        Some(Icon::Trash),
                        l("Kustuta tabel", "Delete table"),
                        Tone::Ghost,
                    )
                    .clicked();
                });
            });
        if delete {
            self.delete_object(ix);
        } else if let Some(action) = action {
            self.change_table(&table, action);
        }
    }
    fn change_table(&mut self, table: &crate::tables::Selection, action: crate::tables::Action) {
        let l = |e, a| if self.prefs.et { e } else { a };
        if let Some((next, target)) = table.edit(&self.doc.text, action) {
            self.reading.selection = None;
            self.changed(next);
            self.reparse();
            self.reading.heights.truncate(table.first);
            if let Some(cell) = self.rows.get(target) {
                self.go(cell.location(&self.doc.text, 0, false), true, Jump::Near);
            }
        } else {
            self.say(l(
                "Muuda seda tabelit lähtekoodivaates",
                "Edit this table in Source view",
            ));
        }
    }
    pub(super) fn ribbon(&mut self, ui: &mut Ui, t: &Theme) {
        let et = self.prefs.et;
        let l = |e, a| if et { e } else { a };
        let ix = self.reading.active.unwrap_or(self.reading.first);
        let row = self.rows.get(ix);
        let task = row.is_some_and(|b| b.task.is_some());
        let in_table = row.is_some_and(|b| matches!(b.kind, Kind::Cell { .. }));
        let quoted = row.is_some_and(|b| b.quote.is_some());
        let level = row
            .and_then(|b| {
                if let Kind::Heading(n) = b.kind {
                    Some(n)
                } else {
                    None
                }
            })
            .unwrap_or(0);
        let mark = row
            .filter(|_| self.reading.active.is_some() && !self.source)
            .and_then(|b| {
                b.spans
                    .iter()
                    .find(|s| s.src.start <= self.reading.caret && self.reading.caret <= s.src.end)
            })
            .map(|s| s.mark.clone())
            .unwrap_or_default();
        Frame::new()
            .fill(t.surface())
            .stroke(Stroke::new(1.0_f32, mix(t.paper, t.ink, 0.07)))
            .corner_radius(11)
            .inner_margin(Margin::symmetric(5, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().button_padding = vec2(9., 4.);
                    ui.spacing_mut().icon_spacing = 7.;
                    ui.spacing_mut().item_spacing = vec2(1., 3.);
                    let widgets = &mut ui.visuals_mut().widgets;
                    for (state, fill) in [
                        (&mut widgets.inactive, Color32::TRANSPARENT),
                        (&mut widgets.hovered, t.hover()),
                        (&mut widgets.active, t.pressed()),
                        (&mut widgets.open, t.hover()),
                    ] {
                        state.weak_bg_fill = fill;
                        state.bg_stroke = Stroke::NONE;
                    }
                    let name = if level == 0 {
                        l("Tavatekst", "Normal text").into()
                    } else {
                        format!("{} {level}", l("Pealkiri", "Heading"))
                    };
                    dropdown(ui, t, Icon::Type, &name, 612., |ui| {
                        let names: Vec<_> = (0..=6)
                            .map(|n| {
                                if n == 0 {
                                    l("Tavatekst", "Normal text").into()
                                } else {
                                    format!("{} {n}", l("Pealkiri", "Heading"))
                                }
                            })
                            .collect();
                        let labels = names.iter().map(String::as_str).collect::<Vec<_>>();
                        if let Some(n) = gallery(
                            ui,
                            t,
                            &labels,
                            83.,
                            Some(level as usize),
                            |ui, rect, i, ink| {
                                let example = if i == 0 {
                                    "Aa".to_owned()
                                } else {
                                    format!("H{i}")
                                };
                                let size = [17., 24., 22., 20., 18., 16., 14.][i];
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    example,
                                    FontId::new(size, ui::face(t.serif, i > 0, false).0),
                                    ink,
                                );
                            },
                        ) {
                            self.set_prefix(&if n == 0 {
                                String::new()
                            } else {
                                format!("{} ", "#".repeat(n))
                            });
                        }
                        ui::hairline(ui, t);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().button_padding = vec2(8., 4.);
                            ui.label(
                                RichText::new(l("Nummerdus", "Numbering"))
                                    .font(ui::semi(12.))
                                    .color(t.muted()),
                            );
                            let current = crate::numbering::levels(&self.doc.text);
                            for (label, levels) in [
                                (l("Väljas", "Off"), None),
                                ("H1–H6", Some((1, 6))),
                                ("H1–H3", Some((1, 3))),
                                ("H2–H6", Some((2, 6))),
                                ("H2–H5", Some((2, 5))),
                            ] {
                                if ui.selectable_label(current == levels, label).clicked() {
                                    if levels != current {
                                        self.set_numbering(levels);
                                    }
                                    ui.close_kind(UiKind::Menu);
                                }
                            }
                        });
                    });
                    divider(ui, t);
                    for (icon, tip, syntax, on) in [
                        (
                            Icon::Bold,
                            l("Paks kiri  ·  Ctrl+B", "Bold  ·  Ctrl+B"),
                            "**",
                            mark.bold,
                        ),
                        (
                            Icon::Italic,
                            l("Kaldkiri  ·  Ctrl+I", "Italic  ·  Ctrl+I"),
                            "*",
                            mark.italic,
                        ),
                        (
                            Icon::Strikethrough,
                            l("Läbikriipsutus", "Strikethrough"),
                            "~~",
                            mark.strike,
                        ),
                        (
                            Icon::Code,
                            l("Reasisene kood", "Inline code"),
                            "\x60",
                            mark.code,
                        ),
                    ] {
                        if ui::icon_button(ui, t, icon, tip, on).clicked() {
                            self.inline_mark(syntax)
                        }
                    }
                    if ui::icon_button(
                        ui,
                        t,
                        Icon::Link,
                        l("Link  ·  Ctrl+K", "Link  ·  Ctrl+K"),
                        mark.link.is_some(),
                    )
                    .clicked()
                    {
                        self.link_form(false)
                    }
                    divider(ui, t);
                    dropdown(ui, t, Icon::List, l("Loend", "List"), 520., |ui| {
                        let labels = [
                            l("Täpploend", "Bulleted list"),
                            l("Nummerdatud", "Numbered list"),
                            l("Ülesandeloend", "Task list"),
                            l("Tavaline lõik", "Normal paragraph"),
                        ];
                        let icons = [
                            Icon::List,
                            Icon::ListOrdered,
                            Icon::ListChecks,
                            Icon::Pilcrow,
                        ];
                        let selected = self.rows.get(ix).map(|row| {
                            if row.task.is_some() {
                                2
                            } else if row.indent == 0 {
                                3
                            } else if row.prefix.ends_with('.') {
                                1
                            } else {
                                0
                            }
                        });
                        if let Some(i) = gallery(ui, t, &labels, 122., selected, |ui, r, i, c| {
                            icons[i].paint(ui, r, c, 21.)
                        }) {
                            self.set_prefix(["- ", "1. ", "- [ ] ", ""][i]);
                        }
                        if self.rows.get(ix).is_some_and(|b| b.indent > 0) {
                            ui::hairline(ui, t);
                            ui.horizontal_wrapped(|ui| {
                                for (out, label) in [
                                    (false, l("Suurenda taanet  ·  Tab", "Indent  ·  Tab")),
                                    (
                                        true,
                                        l("Vähenda taanet  ·  Shift+Tab", "Outdent  ·  Shift+Tab"),
                                    ),
                                ] {
                                    if ui::button(ui, t, None, label, Tone::Ghost).clicked() {
                                        self.indent_item(out);
                                        ui.close_kind(UiKind::Menu);
                                    }
                                }
                            });
                        }
                    });
                    if in_table {
                        if ui::icon_button(
                            ui,
                            t,
                            Icon::Square,
                            l("Lisa märkeruut", "Insert checkbox"),
                            false,
                        )
                        .clicked()
                        {
                            self.insert_checkbox();
                        }
                    } else if ui::icon_button(
                        ui,
                        t,
                        Icon::ListChecks,
                        l("Ülesandeloend", "Task list"),
                        task,
                    )
                    .clicked()
                    {
                        self.set_prefix(if task { "" } else { "- [ ] " });
                    }
                    let quote_label = if quoted {
                        l("Eemalda tsitaat", "Remove block quote")
                    } else {
                        l("Tsitaat", "Block quote")
                    };
                    if ui::icon_button(ui, t, Icon::Quote, quote_label, quoted).clicked() {
                        let mut range = self.target_range(false);
                        if !self.source
                            && range.is_empty()
                            && let Some(b) = self.rows.get(ix)
                            && matches!(b.kind, Kind::Body | Kind::Heading(_))
                        {
                            range = b.range.clone();
                            range.end = range.start
                                + self.doc.text[range.clone()]
                                    .trim_end_matches(['\r', '\n'])
                                    .len();
                        }
                        let (s, at) = formatting::quote(&self.doc.text, range, quoted);
                        self.formatted(s, at);
                    }
                    divider(ui, t);
                    dropdown(ui, t, Icon::Plus, l("Lisa", "Insert"), 528., |ui| {
                        let labels = [
                            l("Link", "Link"),
                            l("Pilt", "Image"),
                            l("Tabel", "Table"),
                            l("Koodiplokk", "Code block"),
                            l("Valem", "Equation"),
                            l("Diagramm", "Diagram"),
                            l("Märkus", "Callout"),
                            l("Eraldusjoon", "Divider"),
                            l("Allmärkus", "Footnote"),
                            l("Märkeruut", "Checkbox"),
                        ];
                        let icons = [
                            Icon::Link,
                            Icon::Image,
                            Icon::Table2,
                            Icon::SquareCode,
                            Icon::Sigma,
                            Icon::Workflow,
                            Icon::MessageSquareText,
                            Icon::Minus,
                            Icon::Footprints,
                            Icon::Square,
                        ];
                        match gallery(ui, t, &labels, 98., None, |ui, r, i, c| {
                            icons[i].paint(ui, r, c, 21.)
                        }) {
                            Some(0) => self.link_form(false),
                            Some(1) => self.link_form(true),
                            Some(2) => self.table = Some((3, 4, true)),
                            Some(3) => self.insert_block("~~~rust\n// …\n~~~"),
                            Some(4) => self.insert_block("$$x^2$$"),
                            Some(5) => {
                                self.insert_block("~~~mermaid\nflowchart LR\n  A --> B\n~~~")
                            }
                            Some(6) => self.insert_block("> [!NOTE]\n> …"),
                            Some(7) => self.insert_block("---"),
                            Some(8) => {
                                let n = (1..)
                                    .find(|n| !self.doc.text.contains(&format!("[^{n}]")))
                                    .unwrap();
                                let at = self.target_range(false).end;
                                let mut s = self.doc.text.to_string();
                                s.insert_str(at, &format!("[^{n}]"));
                                let eol = if s.contains("\r\n") { "\r\n" } else { "\n" };
                                s.push_str(&format!("{eol}{eol}[^{n}]: …{eol}"));
                                self.formatted(s, at);
                            }
                            Some(9) => self.insert_checkbox(),
                            _ => {}
                        }
                    });
                    divider(ui, t);
                    for (redo, icon, label) in [
                        (
                            false,
                            Icon::Undo2,
                            l("Võta tagasi  ·  Ctrl+Z", "Undo  ·  Ctrl+Z"),
                        ),
                        (
                            true,
                            Icon::Redo2,
                            l("Tee uuesti  ·  Ctrl+Y", "Redo  ·  Ctrl+Y"),
                        ),
                    ] {
                        let clicked = ui
                            .add_enabled_ui(self.doc.has_history(redo), |ui| {
                                ui::icon_button(ui, t, icon, label, false).clicked()
                            })
                            .inner;
                        if clicked {
                            self.doc.history(redo);
                            self.after_history();
                        }
                    }
                });
            });
    }
    pub(super) fn after_history(&mut self) {
        self.reading.selection = None;
        self.reading.caret = self
            .doc
            .text
            .floor_char_boundary(self.reading.caret.min(self.doc.text.len()));
        self.draft_due = Some(Instant::now());
        self.reparse();
    }
    pub(super) fn insert_dialogs(&mut self, ctx: &Context, t: &Theme) {
        let et = self.prefs.et;
        let l = |e: &'static str, a: &'static str| if et { e } else { a };
        let field = |ui: &mut Ui, text: &mut String, hint: &str| {
            ui.add(
                TextEdit::singleline(text)
                    .desired_width(f32::INFINITY)
                    .margin(vec2(10., 7.))
                    .hint_text(RichText::new(hint).color(t.faint())),
            )
        };
        if let Some(mut f) = self.menu_link.take() {
            let mut keep = true;
            let fresh = ctx.data_mut(|d| {
                let id = Id::new("link-opened");
                let seen: Option<usize> = d.get_temp(id);
                d.insert_temp(id, f.range.start);
                seen != Some(f.range.start)
            });
            shell::modal(ctx, t, "link", 380., |ui| {
                shell::title(
                    ui,
                    if f.image && f.editing {
                        l("Pildi sätted", "Image settings")
                    } else if f.image {
                        l("Lisa pilt", "Insert image")
                    } else if f.target.is_empty() {
                        l("Lisa link", "Insert link")
                    } else {
                        l("Muuda linki", "Edit link")
                    },
                );
                ui.add_space(2.);
                ui::caption(
                    ui,
                    t,
                    if f.image {
                        l("Pildi kirjeldus", "Description")
                    } else {
                        l("Tekst", "Text")
                    },
                );
                let text = field(ui, &mut f.text, "");
                ui.add_space(2.);
                ui::caption(
                    ui,
                    t,
                    if f.image {
                        l("Fail või aadress", "File or address")
                    } else {
                        l("Aadress", "Address")
                    },
                );
                let target = field(
                    ui,
                    &mut f.target,
                    if f.image {
                        "pildid/joonis.png"
                    } else {
                        "https://"
                    },
                );
                let in_table = !f.editing
                    && self
                        .reading
                        .active
                        .and_then(|i| self.rows.get(i))
                        .is_some_and(|b| matches!(b.kind, Kind::Cell { .. }));
                if f.image && !in_table {
                    use pdf::FieldAlign::{Center, Left, Right};
                    let sides = [Left, Center, Right];
                    let p = &mut f.placement;
                    ui.horizontal(|ui| {
                        ui::caption(ui, t, l("Joondus", "Alignment"));
                        if let Some(i) = ui::segmented(
                            ui,
                            t,
                            "picture-align",
                            &[
                                (Icon::AlignLeft, l("Vasakul", "Left")),
                                (Icon::AlignCenter, l("Keskel", "Centre")),
                                (Icon::AlignRight, l("Paremal", "Right")),
                            ],
                            sides.iter().position(|&s| s == p.side).unwrap(),
                            true,
                        ) {
                            p.side = sides[i];
                            if p.side == Center {
                                p.wrap = false;
                            }
                        }
                        if ui
                            .checkbox(&mut p.wrap, l("Tekst ümber pildi", "Wrap text"))
                            .changed()
                            && p.wrap
                        {
                            if p.side == Center {
                                p.side = Left;
                            }
                            if p.width == 0 || p.width > 75 {
                                p.width = 40;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui::caption(ui, t, l("Laius", "Width"));
                        let mut auto = p.width == 0;
                        if ui
                            .add_enabled(!p.wrap, Checkbox::new(&mut auto, l("Automaatne", "Auto")))
                            .changed()
                        {
                            p.width = if auto { 0 } else { 60 };
                        }
                        if !auto {
                            ui.add(
                                Slider::new(&mut p.width, 10..=if p.wrap { 75 } else { 100 })
                                    .suffix("%"),
                            );
                        }
                    });
                }
                if fresh {
                    if f.text.is_empty() { text } else { target }.request_focus();
                }
                let ready = !f.target.trim().is_empty();
                let enter = ready && ui.input(|s| s.key_pressed(Key::Enter));
                shell::actions(ui, |ui| {
                    let apply = ui
                        .add_enabled_ui(ready, |ui| {
                            ui::button(ui, t, None, l("Rakenda", "Apply"), Tone::Primary)
                        })
                        .inner;
                    if apply.clicked() || enter {
                        let title = if f.text.trim().is_empty() {
                            &f.target
                        } else {
                            &f.text
                        };
                        let url = f.target.trim().replace('<', "%3C").replace('>', "%3E");
                        let label = title
                            .replace('\\', "\\\\")
                            .replace('[', "\\[")
                            .replace(']', "\\]");
                        let md = format!("{}[{label}](<{url}>)", if f.image { "!" } else { "" });
                        if f.image && !in_table {
                            let nl = if self.doc.text.contains("\r\n") {
                                "\r\n"
                            } else {
                                "\n"
                            };
                            let marker = f.placement.marker(nl);
                            if f.editing {
                                let mut s = self.doc.text.to_string();
                                s.replace_range(f.range.clone(), &(marker.clone() + &md));
                                self.formatted(s, f.range.start + marker.len());
                            } else {
                                let (s, at) = crate::pictures::insert(
                                    &self.doc.text,
                                    f.range.clone(),
                                    &(marker + &md),
                                    true,
                                );
                                self.formatted(s, at);
                            }
                        } else {
                            let mut s = self.doc.text.to_string();
                            s.replace_range(f.range.clone(), &md);
                            self.formatted(s, f.range.start);
                        }
                        keep = false;
                    }
                    if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                        keep = false;
                    }
                    if f.image
                        && !matches!(self.doc.origin, Origin::Host { .. })
                        && ui::button(
                            ui,
                            t,
                            Some(Icon::FolderOpen),
                            l("Vali fail…", "Choose file…"),
                            Tone::Soft,
                        )
                        .clicked()
                        && let Some(p) = rfd::FileDialog::new()
                            .add_filter("Image", &["png", "jpg", "jpeg", "svg", "gif", "webp"])
                            .pick_file()
                    {
                        let root = match &self.doc.origin {
                            Origin::File(p) => p.parent(),
                            _ => None,
                        };
                        f.target = root
                            .and_then(|r| p.strip_prefix(r).ok())
                            .unwrap_or(&p)
                            .to_string_lossy()
                            .replace('\\', "/");
                    }
                });
            });
            if keep {
                self.menu_link = Some(f);
            } else {
                ctx.data_mut(|d| d.remove::<usize>(Id::new("link-opened")));
            }
        }
        if let Some((mut cols, mut rows, mut header)) = self.table.take() {
            let mut keep = true;
            shell::modal(ctx, t, "table-size", 264., |ui| {
                shell::title(ui, l("Lisa tabel", "Insert table"));
                ui.add_space(2.);
                // Pick the size on a grid, the way a table is drawn on paper.
                let cell = (ui.available_width() / 8.).floor();
                let (grid, r) = ui.allocate_exact_size(vec2(8. * cell, 6. * cell), Sense::click());
                if let Some(p) = r.hover_pos() {
                    cols = (((p.x - grid.left()) / cell) as usize + 1).clamp(1, 8);
                    rows = (((p.y - grid.top()) / cell) as usize + 1).clamp(1, 6);
                }
                for y in 0..6 {
                    for x in 0..8 {
                        let on = x < cols && y < rows;
                        ui.painter().rect(
                            Rect::from_min_size(
                                grid.min + vec2(x as f32 * cell, y as f32 * cell),
                                Vec2::splat(cell - 4.),
                            ),
                            4.,
                            if !on {
                                Color32::TRANSPARENT
                            } else if header && y == 0 {
                                mix(t.paper, t.accent, 0.55)
                            } else {
                                t.wash()
                            },
                            Stroke::new(1.0_f32, if on { color(t.accent) } else { t.hairline() }),
                            StrokeKind::Inside,
                        );
                    }
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut header, l("Päiserida", "Header row"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui::caption(ui, t, &format!("{cols} × {rows}"));
                    });
                });
                let insert = r.clicked();
                shell::actions(ui, |ui| {
                    if ui::button(ui, t, None, l("Lisa tabel", "Insert table"), Tone::Primary)
                        .clicked()
                        || insert
                    {
                        let md = crate::tables::create(cols, rows, header, l("Veerg", "Column"));
                        self.insert_block(&md);
                        keep = false;
                    }
                    if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.table = Some((cols, rows, header));
            }
        }
    }
}
