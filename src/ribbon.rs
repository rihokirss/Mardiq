//! Formatting commands and the toolbar that issues them.
use super::*;

pub(super) struct LinkForm {
    pub text: String,
    pub target: String,
    pub range: Range<usize>,
    pub image: bool,
}
fn dropdown(ui: &mut Ui, t: &Theme, icon: Icon, name: &str, items: impl FnOnce(&mut Ui)) {
    let font = ui::sans(13.5);
    let ink = color(t.ink);
    let text_width = ui
        .painter()
        .layout_no_wrap(name.into(), font.clone(), ink)
        .size()
        .x;
    let button = Button::image_and_text(
        icon.image(t.muted(), 16.),
        RichText::new(name).font(font).color(ink),
    )
    .min_size(vec2(text_width + 56., 30.));
    let r = ui.add(button);
    let menu = Popup::menu(&r).show(|ui| {
        ui.spacing_mut().item_spacing.y = 1.;
        items(ui)
    });
    let c = r.rect.right_center() - vec2(12., 0.);
    let dy = if menu.is_some() { -1. } else { 1. };
    ui.painter().add(Shape::line(
        vec![
            c + vec2(-3., -1.5 * dy),
            c + vec2(0., 1.5 * dy),
            c + vec2(3., -1.5 * dy),
        ],
        Stroke::new(1.3_f32, t.faint()),
    ));
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect,
            7.,
            Stroke::new(1.5_f32, color(t.accent)),
            StrokeKind::Inside,
        );
    }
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
        let pos = self
            .doc
            .text
            .floor_char_boundary(self.reading.caret.min(self.doc.text.len()));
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
        self.formatted(out, at + before.len());
    }
    pub(super) fn ribbon(&mut self, ui: &mut Ui, t: &Theme) {
        let et = self.prefs.et;
        let l = |e, a| if et { e } else { a };
        let ix = self.reading.active.unwrap_or(self.reading.first);
        let row = self.rows.get(ix);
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
                    dropdown(ui, t, Icon::Type, &name, |ui| {
                        ui.set_min_width(218.);
                        ui.spacing_mut().item_spacing.y = 1.;
                        for n in 0..=6 {
                            let text = if n == 0 {
                                l("Tavatekst", "Normal text").into()
                            } else {
                                format!("{} {n}", l("Pealkiri", "Heading"))
                            };
                            let height = if n < 3 { 41. } else { 32. };
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), height),
                                Sense::click(),
                            );
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &text));
                            if n == level || r.hovered() || r.has_focus() {
                                ui.painter().rect_filled(
                                    rect,
                                    6.,
                                    if n == level { t.wash() } else { t.hover() },
                                );
                            }
                            let size = [14., 24., 20., 17.5, 16., 15., 14.][n as usize];
                            ui.painter().text(
                                rect.left_center() + vec2(12., 0.),
                                Align2::LEFT_CENTER,
                                &text,
                                FontId::new(size, ui::face(t.serif, n > 0 && !t.serif, false).0),
                                color(t.ink),
                            );
                            ui.painter().text(
                                rect.right_center() - vec2(10., 0.),
                                Align2::RIGHT_CENTER,
                                format!("Ctrl+Alt+{n}"),
                                ui::sans(11.5),
                                t.faint(),
                            );
                            if r.clicked() {
                                self.set_prefix(&if n == 0 {
                                    String::new()
                                } else {
                                    format!("{} ", "#".repeat(n as usize))
                                });
                                ui.close_kind(UiKind::Menu);
                            }
                        }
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
                    dropdown(ui, t, Icon::List, l("Loend", "List"), |ui| {
                        for (icon, label, prefix) in [
                            (Icon::List, l("Täpploend", "Bulleted list"), "- "),
                            (
                                Icon::ListOrdered,
                                l("Nummerdatud loend", "Numbered list"),
                                "1. ",
                            ),
                            (Icon::ListChecks, l("Ülesandeloend", "Task list"), "- [ ] "),
                            (Icon::Pilcrow, l("Tavaline lõik", "Normal paragraph"), ""),
                        ] {
                            if ui::menu_item(ui, t, Some(icon), label, "", false) {
                                self.set_prefix(prefix);
                                ui.close_kind(UiKind::Menu);
                            }
                        }
                    });
                    if ui::icon_button(ui, t, Icon::Quote, l("Tsitaat", "Block quote"), false)
                        .clicked()
                    {
                        self.set_prefix("> ")
                    }
                    divider(ui, t);
                    dropdown(ui, t, Icon::Plus, l("Lisa", "Insert"), |ui| {
                        if ui::menu_item(
                            ui,
                            t,
                            Some(Icon::Link),
                            l("Link", "Link"),
                            "Ctrl+K",
                            false,
                        ) {
                            self.link_form(false);
                            ui.close_kind(UiKind::Menu);
                        }
                        if ui::menu_item(ui, t, Some(Icon::Image), l("Pilt", "Image"), "", false) {
                            self.link_form(true);
                            ui.close_kind(UiKind::Menu);
                        }
                        if ui::menu_item(
                            ui,
                            t,
                            Some(Icon::Table2),
                            l("Tabel…", "Table…"),
                            "",
                            false,
                        ) {
                            self.table = Some((3, 3));
                            ui.close_kind(UiKind::Menu);
                        }
                        ui::hairline(ui, t);
                        for (icon, name, block) in [
                            (
                                Icon::SquareCode,
                                l("Koodiplokk", "Code block"),
                                "~~~rust\n// …\n~~~",
                            ),
                            (Icon::Sigma, l("Valem", "Equation"), "$$x^2$$"),
                            (
                                Icon::Workflow,
                                l("Mermaid-diagramm", "Mermaid diagram"),
                                "~~~mermaid\nflowchart LR\n  A --> B\n~~~",
                            ),
                            (
                                Icon::MessageSquareText,
                                l("Märkus", "Callout"),
                                "> [!NOTE]\n> …",
                            ),
                            (Icon::Minus, l("Eraldusjoon", "Horizontal rule"), "---"),
                        ] {
                            if ui::menu_item(ui, t, Some(icon), name, "", false) {
                                self.insert_block(block);
                                ui.close_kind(UiKind::Menu);
                            }
                        }
                        if ui::menu_item(
                            ui,
                            t,
                            Some(Icon::Footprints),
                            l("Allmärkus", "Footnote"),
                            "",
                            false,
                        ) {
                            let n = (1..)
                                .find(|n| !self.doc.text.contains(&format!("[^{n}]")))
                                .unwrap();
                            let at = self.target_range(false).end;
                            let mut s = self.doc.text.to_string();
                            s.insert_str(at, &format!("[^{n}]"));
                            let eol = if s.contains("\r\n") { "\r\n" } else { "\n" };
                            s.push_str(&format!("{eol}{eol}[^{n}]: …{eol}"));
                            self.formatted(s, at);
                            ui.close_kind(UiKind::Menu);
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
                    if f.image {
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
                        let at = f.range.start;
                        let mut s = self.doc.text.to_string();
                        s.replace_range(f.range.clone(), &md);
                        self.formatted(s, at);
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
        if let Some((mut cols, mut rows)) = self.table.take() {
            let mut keep = true;
            shell::modal(ctx, t, "table-size", 264., |ui| {
                shell::title(ui, l("Lisa tabel", "Insert table"));
                ui.add_space(2.);
                // Pick the size on a grid, the way a table is drawn on paper.
                let cell = (ui.available_width() / 8.).floor();
                let (grid, r) = ui.allocate_exact_size(vec2(8. * cell, 6. * cell), Sense::click());
                if let Some(p) = r.hover_pos() {
                    cols = (((p.x - grid.left()) / cell) as usize + 1).clamp(1, 8);
                    rows = (((p.y - grid.top()) / cell) as usize).clamp(1, 5);
                }
                for y in 0..6 {
                    for x in 0..8 {
                        let on = x < cols && y <= rows;
                        ui.painter().rect(
                            Rect::from_min_size(
                                grid.min + vec2(x as f32 * cell, y as f32 * cell),
                                Vec2::splat(cell - 4.),
                            ),
                            4.,
                            if !on {
                                Color32::TRANSPARENT
                            } else if y == 0 {
                                mix(t.paper, t.accent, 0.55)
                            } else {
                                t.wash()
                            },
                            Stroke::new(1.0_f32, if on { color(t.accent) } else { t.hairline() }),
                            StrokeKind::Inside,
                        );
                    }
                }
                ui.label(
                    RichText::new(if et {
                        format!("{cols} veergu, päis ja {rows} rida")
                    } else {
                        format!("{cols} columns, a header and {rows} rows")
                    })
                    .color(t.muted()),
                );
                let insert = r.clicked();
                shell::actions(ui, |ui| {
                    if ui::button(ui, t, None, l("Lisa tabel", "Insert table"), Tone::Primary)
                        .clicked()
                        || insert
                    {
                        let header = (1..=cols)
                            .map(|i| format!("{} {i}", l("Veerg", "Column")))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        let mut md = format!("| {header} |\n|{}", " --- |".repeat(cols));
                        for _ in 0..rows {
                            md.push_str(&format!("\n|{}", "   |".repeat(cols)));
                        }
                        self.insert_block(&md);
                        keep = false;
                    }
                    if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.table = Some((cols, rows));
            }
        }
    }
}
