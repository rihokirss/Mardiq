//! The frame around the page: top bar, outline, status line, find, messages and dialogs.
use super::*;

fn zoom_controls(ui: &mut Ui, t: &Theme, et: bool) {
    let tr = |a, b| if et { a } else { b };
    let zoom = ui.ctx().zoom_factor();
    ui.allocate_ui_with_layout(
        vec2(116., 30.),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let out = ui
                .add_enabled_ui(zoom > MIN_ZOOM, |ui| {
                    ui::icon_button(
                        ui,
                        t,
                        Icon::Minus,
                        tr("Vähenda  ·  Ctrl+−", "Zoom out  ·  Ctrl+−"),
                        false,
                    )
                })
                .inner;
            let pct = format!("{:.0}%", zoom * 100.);
            let reset = ui
                .add_sized(
                    [48., 26.],
                    Button::new(RichText::new(pct).size(12.).color(t.muted())).frame(false),
                )
                .on_hover_text(tr("Taasta 100%  ·  Ctrl+0", "Reset to 100%  ·  Ctrl+0"));
            let plus = ui
                .add_enabled_ui(zoom < MAX_ZOOM, |ui| {
                    ui::icon_button(
                        ui,
                        t,
                        Icon::Plus,
                        tr("Suurenda  ·  Ctrl++", "Zoom in  ·  Ctrl++"),
                        false,
                    )
                })
                .inner;
            if out.clicked() {
                set_zoom(ui.ctx(), zoom - ZOOM_STEP);
            } else if reset.clicked() {
                set_zoom(ui.ctx(), 1.);
            } else if plus.clicked() {
                set_zoom(ui.ctx(), zoom + ZOOM_STEP);
            }
        },
    );
}

pub(super) fn modal<R>(
    ctx: &Context,
    t: &Theme,
    id: &str,
    width: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    Modal::new(Id::new(id))
        .frame(
            ui::popup_frame(t)
                .corner_radius(14)
                .inner_margin(22)
                .shadow(epaint::Shadow {
                    offset: [0, 16],
                    blur: 44,
                    spread: 0,
                    color: Color32::from_black_alpha(if t.dark() { 140 } else { 56 }),
                }),
        )
        .backdrop_color(Color32::from_black_alpha(if t.dark() { 120 } else { 64 }))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            add(ui)
        })
        .inner
}
pub(super) fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(ui::semi(17.)));
}
/// Right-aligned dialog actions. Add them last to first.
pub(super) fn actions(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 30.),
        Layout::right_to_left(Align::Center),
        add,
    );
}
impl App {
    fn narrow(ctx: &Context) -> bool {
        ctx.content_rect().width() < 810.
    }
    pub(super) fn bar(&mut self, root: &mut Ui, ctx: &Context, t: &Theme) {
        if self.focus {
            return;
        }
        let compact = ctx.content_rect().width() < 900.;
        Panel::top("bar")
            .exact_size(46.)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(color(t.paper))
                    .inner_margin(Margin::symmetric(10, 0)),
            )
            .show_inside(root, |ui| {
                let bar = ui.max_rect();
                let half = if compact { 46. } else { 132. };
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let open = if Self::narrow(ctx) {
                        self.compact_outline
                    } else {
                        self.prefs.outline
                    };
                    if ui::icon_button(ui, t, Icon::PanelLeft, self.tr("Sisukord", "Outline"), open)
                        .clicked()
                    {
                        if Self::narrow(ctx) {
                            self.compact_outline = !self.compact_outline;
                        } else {
                            self.prefs.outline = !self.prefs.outline;
                            self.prefs_save();
                        }
                    }
                    if ui::icon_button(
                        ui,
                        t,
                        Icon::FolderOpen,
                        self.tr("Ava fail  ·  Ctrl+O", "Open file  ·  Ctrl+O"),
                        false,
                    )
                    .clicked()
                    {
                        self.request(Pending::Open, ctx)
                    }
                    ui.add_space(8.);
                    let room = bar.center().x - half - ui.cursor().left() - 12.;
                    if room > 40. {
                        let mut job = text::LayoutJob::simple_singleline(
                            self.doc.title.clone(),
                            ui::semi(13.5),
                            color(t.ink),
                        );
                        job.wrap = text::TextWrapping::truncate_at_width(room - 14.);
                        let name = ui.fonts_mut(|f| f.layout_job(job));
                        let (rect, r) =
                            ui.allocate_exact_size(vec2(name.size().x + 14., 30.), Sense::hover());
                        ui.painter().galley(
                            pos2(rect.left(), rect.center().y - name.size().y * 0.5),
                            name.clone(),
                            color(t.ink),
                        );
                        if self.doc.dirty() {
                            ui.painter().circle_filled(
                                pos2(rect.left() + name.size().x + 8., rect.center().y + 1.),
                                3.,
                                color(t.accent),
                            );
                        }
                        if let Origin::File(p) = &self.doc.origin {
                            r.on_hover_text(p.to_string_lossy());
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.menu(ui, ctx, t);
                        if ui::icon_button(
                            ui,
                            t,
                            Icon::Palette,
                            self.tr("Lugemisstiilid", "Reading styles"),
                            self.gallery,
                        )
                        .clicked()
                        {
                            self.gallery = !self.gallery;
                            self.sample = false;
                            self.style_edit = None;
                        }
                        if ui::icon_button(
                            ui,
                            t,
                            Icon::Scan,
                            self.tr("Fookus  ·  F11", "Focus  ·  F11"),
                            false,
                        )
                        .clicked()
                        {
                            self.focus = true;
                        }
                        if ui::icon_button(
                            ui,
                            t,
                            Icon::Search,
                            self.tr("Otsi  ·  Ctrl+F", "Find  ·  Ctrl+F"),
                            self.find,
                        )
                        .clicked()
                        {
                            if self.find {
                                self.close_find()
                            } else {
                                self.find = true;
                                self.focus_find = true;
                            }
                        }
                        if ui::icon_button(
                            ui,
                            t,
                            Icon::BookOpen,
                            self.tr("Lugemisvaade  ·  F4", "Reading view  ·  F4"),
                            self.read_only,
                        )
                        .clicked()
                        {
                            self.set_reading(!self.read_only);
                        }
                        ui.add_space(6.);
                        if self.read_only {
                            let r = ui.add_enabled_ui(self.doc.writable(), |ui| {
                                ui::button(
                                    ui,
                                    t,
                                    Some(Icon::Pencil),
                                    if compact {
                                        ""
                                    } else {
                                        self.tr("Muuda", "Edit")
                                    },
                                    Tone::Soft,
                                )
                            });
                            if r.inner.on_hover_text("F4").clicked() {
                                self.set_reading(false);
                            }
                        } else if ui::button(
                            ui,
                            t,
                            Some(Icon::Save),
                            if compact {
                                ""
                            } else {
                                self.tr("Salvesta", "Save")
                            },
                            if self.doc.dirty() {
                                Tone::Primary
                            } else {
                                Tone::Soft
                            },
                        )
                        .on_hover_text("Ctrl+S")
                        .clicked()
                        {
                            self.save_or_report(false)
                        }
                    });
                });
                let et = self.prefs.et;
                let items = [
                    (Icon::FileText, if et { "Dokument" } else { "Document" }),
                    (Icon::CodeXml, if et { "Lähtekood" } else { "Source" }),
                ];
                let mut middle = ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_center_size(bar.center(), vec2(half * 2., 30.)))
                        .layout(Layout::centered_and_justified(Direction::LeftToRight)),
                );
                if ui::segmented(
                    &mut middle,
                    t,
                    "view",
                    &items,
                    usize::from(self.source),
                    compact,
                )
                .is_some()
                {
                    self.toggle_source();
                }
                if self.scrolled {
                    let edge = ui.max_rect().expand2(vec2(10., 0.));
                    ui.painter().hline(
                        edge.x_range(),
                        edge.bottom() - 0.5,
                        Stroke::new(1.0_f32, t.hairline()),
                    );
                }
            });
    }
    fn menu(&mut self, ui: &mut Ui, ctx: &Context, t: &Theme) {
        let id = Id::new("app-menu");
        let more = ui::icon_button(ui, t, Icon::Ellipsis, self.tr("Menüü", "Menu"), false);
        if more.clicked() {
            Popup::toggle_id(ctx, id);
        }
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        ui::popup(t, id, &more, |ui| {
            ui.set_width(274.);
            ui.set_max_height((ctx.content_rect().height() - 72.).max(100.));
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 72.).max(100.))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    ui::caption(ui, t, l("Fail", "File"));
                    let close = |ui: &mut Ui| Popup::close_id(ui.ctx(), id);
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::FilePlus),
                        l("Uus dokument", "New document"),
                        "Ctrl+N",
                        false,
                    ) {
                        close(ui);
                        self.request(Pending::New, ctx)
                    }
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::FolderOpen),
                        l("Ava fail…", "Open file…"),
                        "Ctrl+O",
                        false,
                    ) {
                        close(ui);
                        self.request(Pending::Open, ctx)
                    }
                    let current = self.doc.key();
                    let recent: Vec<String> = self
                        .prefs
                        .recent
                        .iter()
                        .filter(|p| **p != current)
                        .take(5)
                        .cloned()
                        .collect();
                    if !recent.is_empty() {
                        let expanded = id.with("recent");
                        let open = ui.data(|d| d.get_temp::<bool>(expanded).unwrap_or_default());
                        if ui::menu_item(
                            ui,
                            t,
                            Some(if open {
                                Icon::ChevronUp
                            } else {
                                Icon::ChevronDown
                            }),
                            l("Viimatised failid", "Recent files"),
                            "",
                            false,
                        ) {
                            ui.data_mut(|d| d.insert_temp(expanded, !open));
                        }
                        if open {
                            for path in recent {
                                let name =
                                    path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
                                let top = ui.cursor().min;
                                if ui::menu_item(ui, t, Some(Icon::FileText), &name, "", false) {
                                    close(ui);
                                    self.request(Pending::Path(PathBuf::from(&path)), ctx)
                                }
                                let row =
                                    Rect::from_min_size(top, vec2(ui.min_rect().width(), 30.));
                                if ui.rect_contains_pointer(row) {
                                    Tooltip::always_open(
                                        ctx.clone(),
                                        ui.layer_id(),
                                        Id::new(&path),
                                        PopupAnchor::Pointer,
                                    )
                                    .show(|ui| ui.label(&path));
                                }
                            }
                        }
                    }
                    ui::hairline(ui, t);
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::Save),
                        l("Salvesta", "Save"),
                        "Ctrl+S",
                        false,
                    ) {
                        close(ui);
                        self.save_or_report(false)
                    }
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::Copy),
                        l("Salvesta koopia…", "Save a copy…"),
                        "Ctrl+Shift+S",
                        false,
                    ) {
                        close(ui);
                        self.save_or_report(true)
                    }
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::FileText),
                        l("Ekspordi PDF-iks…", "Export PDF…"),
                        "Ctrl+P",
                        false,
                    ) {
                        close(ui);
                        self.start_pdf();
                    }
                    ui::hairline(ui, t);
                    ui::caption(ui, t, l("Sätted", "Settings"));
                    ui.horizontal(|ui| {
                        ui.add_space(10.);
                        ui.label(l("Keel", "Language"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let items = [(Icon::Type, "Eesti"), (Icon::Type, "English")];
                            ui.add_space(2.);
                            if let Some(i) =
                                language_switch(ui, t, &items.map(|(_, n)| n), usize::from(!et))
                            {
                                self.prefs.et = i == 0;
                                self.prefs_save();
                            }
                        });
                    });
                    #[cfg(windows)]
                    {
                        ui::hairline(ui, t);
                        if ui::menu_item(
                            ui,
                            t,
                            Some(Icon::Settings2),
                            l("Markdowni failiseosed…", "Markdown file associations…"),
                            "",
                            false,
                        ) {
                            close(ui);
                            if let Err(e) = open::that_detached(
                                "ms-settings:defaultapps?registeredAppUser=Mardiq",
                            ) {
                                self.fail(e)
                            }
                        }
                    }
                    ui::hairline(ui, t);
                    ui.horizontal(|ui| {
                        ui.add_space(10.);
                        ui.label(
                            RichText::new(format!("Mardiq {}", update::VERSION))
                                .size(12.)
                                .color(t.faint()),
                        );
                        #[cfg(windows)]
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            use update::CheckStatus;
                            let enabled = !matches!(
                                self.updates.manual_status(),
                                CheckStatus::Disabled | CheckStatus::Checking
                            );
                            if ui
                                .add_enabled_ui(enabled, |ui| {
                                    ui::button(
                                        ui,
                                        t,
                                        None,
                                        l("Kontrolli uuendusi", "Check for updates"),
                                        Tone::Soft,
                                    )
                                })
                                .inner
                                .clicked()
                            {
                                self.updates.check_now();
                            }
                        });
                    });
                    #[cfg(windows)]
                    {
                        use update::CheckStatus;
                        let message = match self.updates.manual_status() {
                            CheckStatus::Idle => None,
                            CheckStatus::Disabled => Some(l(
                                "Uuenduste kontroll on välja lülitatud.",
                                "Update checks are disabled.",
                            )),
                            CheckStatus::Checking => {
                                Some(l("Kontrollin uuendusi…", "Checking for updates…"))
                            }
                            CheckStatus::Current => Some(l(
                                "Kasutad uusimat versiooni.",
                                "You're using the latest version.",
                            )),
                            CheckStatus::Ready => Some(l(
                                "Uuendus paigaldatakse sulgemisel.",
                                "The update will install on close.",
                            )),
                            CheckStatus::Busy => Some(l(
                                "Teine Mardiqi aken juba kontrollib uuendusi.",
                                "Another Mardiq window is checking for updates.",
                            )),
                            CheckStatus::InstallFailed => Some(l(
                                "Uuenduse paigaldamine ebaõnnestus.",
                                "The update could not be installed.",
                            )),
                            CheckStatus::Failed => Some(l(
                                "Uuenduste kontroll ebaõnnestus.",
                                "Could not check for updates.",
                            )),
                        };
                        if let Some(message) = message {
                            ui.horizontal(|ui| {
                                ui.add_space(10.);
                                ui.add(
                                    Label::new(RichText::new(message).size(12.).color(t.muted()))
                                        .wrap(),
                                );
                            });
                        }
                    }
                    ui.add_space(2.);
                });
        });
    }
    pub(super) fn status(&mut self, root: &mut Ui, t: &Theme) {
        if self.focus {
            return;
        }
        Panel::bottom("status")
            .exact_size(30.)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(color(t.paper))
                    .inner_margin(Margin::symmetric(16, 0)),
            )
            .show_inside(root, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let width = ui.available_width();
                    ui.spacing_mut().item_spacing.x = 14.;
                    let small = |s: &str, c: Color32| RichText::new(s).size(12.).color(c);
                    zoom_controls(ui, t, self.prefs.et);
                    if !self.sample {
                        self.page_switch(ui, t);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(80., 22.),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            let et = self.prefs.et;
                            ui.spacing_mut().item_spacing.x = 1.;
                            for (mode, icon, name) in [
                                (
                                    Appearance::Dark,
                                    Icon::Moon,
                                    if et { "Tume" } else { "Dark" },
                                ),
                                (
                                    Appearance::Light,
                                    Icon::Sun,
                                    if et { "Hele" } else { "Light" },
                                ),
                                (
                                    Appearance::System,
                                    Icon::Monitor,
                                    if et {
                                        "Süsteemi järgi"
                                    } else {
                                        "Follow system"
                                    },
                                ),
                            ] {
                                let on = self.prefs.appearance == mode;
                                let (rect, r) =
                                    ui.allocate_exact_size(vec2(26., 22.), Sense::click());
                                r.widget_info(|| {
                                    WidgetInfo::selected(WidgetType::RadioButton, true, on, name)
                                });
                                if on || r.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        6.,
                                        if on { t.wash() } else { t.hover() },
                                    );
                                }
                                icon.paint(
                                    ui,
                                    rect,
                                    if on { color(t.accent) } else { t.muted() },
                                    14.,
                                );
                                if r.on_hover_text(name).clicked() && !on {
                                    self.prefs.appearance = mode;
                                    self.dark = mode.dark(ui.ctx());
                                    self.theme = self.prefs.for_doc(&self.doc.key(), self.dark);
                                    self.style_edit = None;
                                    self.prefs_save();
                                }
                            }
                        },
                    );
                    if width >= 610. {
                        let style =
                            ui.add(Label::new(small(&t.name, t.muted())).sense(Sense::click()));
                        if style
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(self.tr("Lugemisstiilid", "Reading styles"))
                            .clicked()
                        {
                            self.gallery = !self.gallery;
                        }
                    }
                    if width >= 900. {
                        let minutes = self.words.div_ceil(230).max(1);
                        ui.label(small(
                            &format!("{minutes} min {}", self.tr("lugemist", "read")),
                            t.faint(),
                        ));
                        ui.label(small(
                            &format!("{} {}", self.words, self.tr("sõna", "words")),
                            t.faint(),
                        ));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if self.doc.dirty() {
                            let label = ui.add(
                                Label::new(small(
                                    self.tr("    Salvestamata muudatused", "    Unsaved changes"),
                                    color(t.ink),
                                ))
                                .truncate(),
                            );
                            ui.painter().circle_filled(
                                label.rect.left_center() + vec2(4., 1.),
                                3.,
                                color(t.accent),
                            );
                        } else {
                            ui.add(
                                Label::new(small(
                                    match (&self.doc.origin, self.doc.writable(), self.read_only) {
                                        (_, false, _) => self.tr("Kirjutuskaitstud", "Read-only"),
                                        (_, _, true) => self.tr("Lugemisvaade", "Reading view"),
                                        (Origin::New, ..) => {
                                            self.tr("Uus dokument", "New document")
                                        }
                                        _ => self.tr("Salvestatud", "Saved"),
                                    },
                                    t.faint(),
                                ))
                                .truncate(),
                            );
                        }
                        if self.pdf_job.is_some() {
                            ui.spinner();
                            ui.label(small(
                                self.tr("Loon PDF-i…", "Exporting PDF…"),
                                color(t.accent),
                            ));
                        }
                        if let Some(version) = self.updates.ready() {
                            ui.add(
                                Label::new(small(
                                    &if self.prefs.et {
                                        format!("Uuendus {version} paigaldatakse sulgemisel")
                                    } else {
                                        format!("Update {version} installs on close")
                                    },
                                    color(t.accent),
                                ))
                                .truncate(),
                            );
                        }
                    });
                });
            });
    }
    pub(super) fn side(&mut self, root: &mut Ui, ctx: &Context, t: &Theme) {
        let open = !self.focus
            && if Self::narrow(ctx) {
                self.compact_outline
            } else {
                self.prefs.outline
            }
            && (!self.gallery || ctx.content_rect().width() > 1150.);
        let mut target = None;
        Panel::left("outline")
            .resizable(true)
            .default_size(236.)
            .size_range(190.0..=380.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.surface()).inner_margin(Margin {
                left: 8,
                right: 8,
                top: 14,
                bottom: 8,
            }))
            .show_animated_inside(root, open, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(10.);
                    ui::caption(ui, t, self.tr("Sisukord", "Outline"));
                });
                ui.add_space(8.);
                if self.headings.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(10.);
                        ui.label(
                            RichText::new(
                                self.tr("Pealkirjad ilmuvad siia.", "Headings will appear here."),
                            )
                            .size(13.)
                            .color(t.faint()),
                        );
                    });
                    return;
                }
                let top = self.headings.iter().map(|h| h.1).min().unwrap_or(1);
                let at = self
                    .headings
                    .partition_point(|h| h.0 <= self.reading.first)
                    .checked_sub(1)
                    .map(|k| self.headings[k].0);
                ScrollArea::vertical()
                    .id_salt("outline-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        for &(i, level) in &self.headings {
                            let sel = at == Some(i);
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 29.),
                                Sense::click(),
                            );
                            if sel && self.outline_at != at {
                                ui.scroll_to_rect(rect.expand2(vec2(0., 29.)), None);
                            }
                            if r.clicked() {
                                target = Some(self.rows[i].range.start)
                            }
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let b = &self.rows[i];
                            let label = if b.number.is_empty() {
                                b.text.clone()
                            } else {
                                format!("{} {}", b.number, b.text)
                            };
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
                            if sel {
                                ui.painter().rect_filled(rect, 7., t.wash());
                            } else if r.hovered() || r.has_focus() {
                                ui.painter().rect_filled(rect, 7., t.hover());
                            }
                            let depth = level.saturating_sub(top);
                            let x = 10. + f32::from(depth.min(4)) * 13.;
                            let ink = if sel {
                                color(t.accent)
                            } else if depth >= 2 {
                                t.muted()
                            } else {
                                mix(t.paper, t.ink, 0.88)
                            };
                            let mut job = text::LayoutJob::simple_singleline(
                                label,
                                if depth == 0 {
                                    ui::semi(13.)
                                } else {
                                    ui::sans(13.)
                                },
                                ink,
                            );
                            job.wrap = text::TextWrapping::truncate_at_width(rect.width() - x - 8.);
                            let text = ui.fonts_mut(|f| f.layout_job(job));
                            ui.painter().galley(
                                pos2(rect.left() + x, rect.center().y - text.size().y * 0.5),
                                text,
                                ink,
                            );
                        }
                    });
                self.outline_at = at;
            });
        if let Some(at) = target {
            self.go(at, false, Jump::Top);
        }
    }
    pub(super) fn page(&mut self, root: &mut Ui, ctx: &Context, t: &Theme) {
        CentralPanel::default()
            .frame(Frame::new().fill(color(t.paper)))
            .show_inside(root, |ui| {
                let area = ui.max_rect();
                let width = ui.available_width();
                let sheets = self.show_pages();
                let column = (width - 44.)
                    .min(if sheets { 794. } else { t.width })
                    .max(180.);
                let left = ((width - column) * 0.5).floor().max(0.);
                if !self.focus && !self.read_only && !self.sample {
                    ui.add_space(2.);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        ui.add_space((left - 9.).max(10.));
                        self.ribbon(ui, t);
                    });
                    ui.add_space(6.);
                }
                let reading = if self.sample {
                    &self.sample_state
                } else {
                    &self.reading
                };
                if sheets {
                    ui.painter().rect_filled(
                        ui.available_rect_before_wrap(),
                        0.,
                        mix(t.paper, t.ink, if t.dark() { 0.1 } else { 0.065 }),
                    );
                }
                let mut scroll = ScrollArea::vertical()
                    .animated(!reading.selecting(ctx))
                    .id_salt(("document-scroll", self.source, self.sample, sheets))
                    .auto_shrink([false, false]);
                if let Some(y) = self.capture.as_mut().and_then(|c| c.scroll.take()) {
                    scroll = scroll.vertical_scroll_offset(y);
                }
                let tail = (ui.available_height() * 0.38).max(96.);
                let out = scroll.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        ui.add_space(left);
                        ui.vertical(|ui| {
                            ui.set_width(column);
                            ui.add_space(if self.focus {
                                56.
                            } else if sheets {
                                18.
                            } else {
                                30.
                            });
                            self.content(ui, t);
                            ui.add_space(tail);
                        });
                    });
                    let reading = if self.sample {
                        &self.sample_state
                    } else {
                        &self.reading
                    };
                    reading.scroll_selection(ui);
                });
                self.scrolled = out.state.offset.y > 1.;
                self.object_bar(ctx, t, out.inner_rect);
                if self.find {
                    self.find_bar(ctx, t, out.inner_rect);
                }
                if self.focus {
                    let rect =
                        Rect::from_min_size(area.right_top() + vec2(-46., 12.), vec2(32., 30.));
                    let r = ui.interact(rect, Id::new("leave-focus"), Sense::click());
                    let k = ctx.animate_bool_with_time(r.id, r.hovered(), 0.12);
                    ui.painter()
                        .rect_filled(rect, 7., t.hover().gamma_multiply(k));
                    Icon::X.paint(ui, rect, mix(t.paper, t.ink, 0.3 + 0.6 * k), 17.);
                    if r.on_hover_text(self.tr("Välju fookusest  ·  Esc", "Leave focus  ·  Esc"))
                        .clicked()
                    {
                        self.focus = false;
                    }
                }
            });
    }
    fn find_bar(&mut self, ctx: &Context, t: &Theme, area: Rect) {
        Area::new(Id::new("find"))
            .order(Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(area.right_top() + vec2(-18., 8.))
            .show(ctx, |ui| {
                ui::popup_frame(t)
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            let (icon, _) = ui.allocate_exact_size(vec2(28., 30.), Sense::hover());
                            Icon::Search.paint(ui, icon, t.muted(), 16.);
                            let hint = self.tr("Otsi dokumendist", "Find in document");
                            let r = ui.add(
                                TextEdit::singleline(&mut self.query)
                                    .id(Id::new("document-find"))
                                    .frame(Frame::NONE)
                                    .desired_width(190.)
                                    .hint_text(RichText::new(hint).color(t.faint())),
                            );
                            if self.focus_find {
                                r.request_focus();
                                self.focus_find = false;
                            }
                            if r.lost_focus() && ui.input(|s| s.key_pressed(Key::Enter)) {
                                self.step_hit(ui.input(|s| s.modifiers.shift));
                                r.request_focus();
                            }
                            let n = self.reading.hits.len();
                            let count = if self.query.is_empty() {
                                String::new()
                            } else if n == 0 {
                                self.tr("Ei leitud", "No results").into()
                            } else {
                                format!("{} / {n}", self.reading.hit.map_or(0, |i| i + 1))
                            };
                            let (rect, _) = ui.allocate_exact_size(vec2(72., 30.), Sense::hover());
                            ui.painter().text(
                                rect.right_center() - vec2(6., 0.),
                                Align2::RIGHT_CENTER,
                                count,
                                ui::sans(12.),
                                if n == 0 && !self.query.is_empty() {
                                    mix(t.ink, [200, 60, 60], 0.6)
                                } else {
                                    t.muted()
                                },
                            );
                            ui.add_enabled_ui(n > 0, |ui| {
                                if ui::icon_button(
                                    ui,
                                    t,
                                    Icon::ChevronUp,
                                    self.tr("Eelmine  ·  Shift+Enter", "Previous  ·  Shift+Enter"),
                                    false,
                                )
                                .clicked()
                                {
                                    self.step_hit(true)
                                }
                                if ui::icon_button(
                                    ui,
                                    t,
                                    Icon::ChevronDown,
                                    self.tr("Järgmine  ·  Enter", "Next  ·  Enter"),
                                    false,
                                )
                                .clicked()
                                {
                                    self.step_hit(false)
                                }
                            });
                            if ui::icon_button(
                                ui,
                                t,
                                Icon::X,
                                self.tr("Sulge  ·  Esc", "Close  ·  Esc"),
                                false,
                            )
                            .clicked()
                            {
                                self.close_find()
                            }
                        });
                    });
            });
    }
    pub(super) fn toast(&mut self, ctx: &Context, t: &Theme) {
        let Some(toast) = &self.toast else { return };
        let life = if toast.error { 7. } else { 2.4 };
        let age = toast.at.elapsed().as_secs_f32();
        if age >= life {
            self.toast = None;
            return;
        }
        let alpha = (age / 0.14).min(1.).min((life - age) / 0.3);
        ctx.request_repaint_after(Duration::from_millis(if alpha < 1. { 16 } else { 200 }));
        let mut dismiss = false;
        Area::new(Id::new("toast"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, vec2(0., -46. + 8. * (1. - alpha)))
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                let r = Frame::new()
                    .fill(color(t.ink))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(14, 9))
                    .shadow(epaint::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: Color32::from_black_alpha(50),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(460.);
                        ui.horizontal(|ui| {
                            if toast.error {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
                                Icon::TriangleAlert.paint(
                                    ui,
                                    rect,
                                    if t.dark() {
                                        Color32::from_rgb(190, 60, 50)
                                    } else {
                                        Color32::from_rgb(255, 170, 120)
                                    },
                                    16.,
                                );
                            }
                            ui.add(
                                Label::new(
                                    RichText::new(&toast.text)
                                        .font(ui::semi(13.))
                                        .color(color(t.paper)),
                                )
                                .wrap(),
                            );
                        });
                    })
                    .response;
                dismiss = r.interact(Sense::click()).clicked();
            });
        if dismiss {
            self.toast = None;
        }
    }
    pub(super) fn drop_hint(&mut self, ctx: &Context, t: &Theme) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("drop")));
        p.rect_filled(screen, 0., color(t.paper).gamma_multiply(0.86));
        p.rect(
            screen.shrink(18.),
            16.,
            t.wash().gamma_multiply(0.6),
            Stroke::new(2.0_f32, color(t.accent)),
            StrokeKind::Inside,
        );
        p.text(
            screen.center(),
            Align2::CENTER_CENTER,
            self.tr("Lase lahti, et dokument avada", "Drop to open the document"),
            ui::semi(20.),
            color(t.ink),
        );
    }
    pub(super) fn dialogs(&mut self, ctx: &Context, t: &Theme) {
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        if let Some(p) = self.pending.clone() {
            modal(ctx, t, "leave", 400., |ui| {
                title(ui, l("Salvesta muudatused?", "Save your changes?"));
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        self.doc.title,
                        l(
                            "on muudetud. Salvestamata muudatused lähevad kaotsi.",
                            "has been edited. Changes you don't save will be lost."
                        )
                    ))
                    .color(t.muted()),
                );
                actions(ui, |ui| {
                    if ui::button(ui, t, None, l("Salvesta", "Save"), Tone::Primary).clicked() {
                        match self.save(false) {
                            Ok(true) => {
                                self.pending = None;
                                self.perform(p.clone(), ctx)
                            }
                            Ok(false) => {}
                            Err(e) => {
                                self.fail(e);
                                self.pending = None;
                            }
                        }
                    }
                    if ui::button(ui, t, None, l("Ära salvesta", "Don't save"), Tone::Soft)
                        .clicked()
                    {
                        self.pending = None;
                        self.drafts
                            .push(DraftOp::Remove(draft_path(&self.doc.key())));
                        self.draft_due = None;
                        self.perform(p.clone(), ctx);
                    }
                    if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                        self.pending = None;
                    }
                });
            });
            return;
        }
        if let Some(d) = self.recovery.take() {
            let mut keep = true;
            let moved = d.base != *self.doc.saved;
            modal(ctx, t, "recover", 400., |ui| {
                title(ui, l("Taasta mustand?", "Recover draft?"));
                ui.label(
                    RichText::new(if moved {
                        format!(
                            "{} {}",
                            self.doc.title,
                            l(
                                "on vahepeal muutunud. Taastatud tekst avatakse eraldi koopiana.",
                                "has changed since. The recovered text opens as a separate copy."
                            )
                        )
                    } else {
                        format!(
                            "{} {}",
                            l(
                                "Leidsin salvestamata muudatused dokumendile",
                                "Found unsaved changes to"
                            ),
                            self.doc.title
                        )
                    })
                    .color(t.muted()),
                );
                actions(ui, |ui| {
                    if ui::button(ui, t, None, l("Taasta", "Recover"), Tone::Primary).clicked() {
                        if moved {
                            let name = format!("Recovered-{}", self.doc.title);
                            self.load(Document::new(name, String::new()));
                        }
                        self.read_only = false;
                        self.changed(d.text.clone());
                        keep = false;
                    }
                    if ui::button(ui, t, None, l("Jäta kõrvale", "Discard draft"), Tone::Soft)
                        .clicked()
                    {
                        self.drafts.push(DraftOp::Remove(draft_path(&d.key)));
                        keep = false;
                    }
                });
            });
            if keep {
                self.recovery = Some(d)
            }
            return;
        }
        self.insert_dialogs(ctx, t);
        if let Some(mut e) = self.expression.take() {
            let mut keep = true;
            let width = (ctx.content_rect().width() - 72.)
                .clamp(240., if e.diagram.is_some() { 1080. } else { 880. });
            modal(ctx, t, "expression", width, |ui| {
                let b = &e.block;
                if let Some(editor) = &mut e.diagram {
                    let h = (ctx.content_rect().height() - 190.).clamp(175., 640.);
                    editor.show(ui, t, et, &mut e.text, &mut self.media, h);
                } else {
                    title(
                        ui,
                        match &b.kind {
                            Kind::Math(_) => l("Valem", "Equation"),
                            _ => l("Koodiplokk", "Code block"),
                        },
                    );
                    ui.add_space(4.);
                    let preview = match &b.kind {
                        Kind::Math(d) => Some(Media::Formula(e.text.clone(), *d)),
                        _ => None,
                    };
                    let editor = |ui: &mut Ui, text: &mut String| {
                        Frame::new()
                            .fill(color(t.code))
                            .corner_radius(9)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ScrollArea::vertical().max_height(340.).show(ui, |ui| {
                                    ui.add(
                                        TextEdit::multiline(text)
                                            .code_editor()
                                            .frame(Frame::NONE)
                                            .desired_rows(10)
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                            });
                    };
                    if let Some(m) = preview {
                        ui.columns(2, |cols| {
                            editor(&mut cols[0], &mut e.text);
                            cols[1].vertical_centered(|ui| {
                                ui.add_space(12.);
                                self.media.display(ui, m, t, &e.text);
                            });
                        });
                    } else {
                        editor(ui, &mut e.text);
                    }
                }
                actions(ui, |ui| {
                    let ready = e.diagram.as_ref().is_none_or(|editor| editor.ready());
                    if ui
                        .add_enabled_ui(ready, |ui| {
                            ui::button(ui, t, None, l("Rakenda", "Apply"), Tone::Primary)
                        })
                        .inner
                        .clicked()
                    {
                        if e.diagram.is_some() && e.block.range.is_empty() {
                            self.insert_block(&format!("~~~mermaid\n{}\n~~~", e.text.trim_end()));
                        } else if e.text != e.block.text {
                            if matches!(e.block.kind, Kind::Code(_)) && !e.text.ends_with('\n') {
                                e.text.push('\n');
                            }
                            let s = e.block.edit(&self.doc.text, &e.text);
                            self.changed(s);
                            self.reparse();
                        }
                        keep = false;
                    }
                    if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.expression = Some(e);
            } else {
                self.insert_at = None;
            }
        }
    }
}
/// Two-way text switch used inside the menu.
fn language_switch(ui: &mut Ui, t: &Theme, names: &[&str], selected: usize) -> Option<usize> {
    let mut chosen = None;
    // Right-to-left parent: add in reverse so the first name ends up on the left.
    for (i, name) in names.iter().enumerate().rev() {
        let on = i == selected;
        let text = ui
            .painter()
            .layout_no_wrap((*name).into(), ui::sans(13.), Color32::WHITE);
        let (rect, r) = ui.allocate_exact_size(vec2(text.size().x + 20., 26.), Sense::click());
        r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *name));
        if on || r.hovered() {
            ui.painter()
                .rect_filled(rect, 7., if on { t.wash() } else { t.hover() });
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            name,
            if on { ui::semi(13.) } else { ui::sans(13.) },
            if on { color(t.accent) } else { color(t.ink) },
        );
        if r.clicked() && !on {
            chosen = Some(i);
        }
    }
    chosen
}

fn pdf_label(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(RichText::new(text).font(ui::semi(14.)).color(color(t.ink)));
}

fn logo_picker(
    ui: &mut Ui,
    t: &Theme,
    et: bool,
    logo: &mut String,
    dir: Option<&std::path::Path>,
    media: &mut MediaCache,
) -> Result<()> {
    use crate::logos::{EXTENSIONS, Library, PREFIX};
    let l = |a: &'static str, b: &'static str| if et { a } else { b };
    let library = Library::default();
    let choose = || {
        let picker = rfd::FileDialog::new().add_filter(l("Pildid", "Images"), EXTENSIONS);
        if let Some(dir) = dir {
            picker.set_directory(dir)
        } else {
            picker
        }
    };
    let saved = logo.strip_prefix(PREFIX).map(str::to_owned);
    let mut import = None;
    let mut remove = None;
    let mut change = None;
    let mut browse = false;
    let mut error = None;
    let compact = ui.available_width() < 440.;
    ui.horizontal(|ui| {
        pdf_label(ui, t, "Logo");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = ui::button(
                ui,
                t,
                Some(Icon::Image),
                l("Minu logod", "My logos"),
                Tone::Soft,
            );
            Popup::menu(&button)
                .id(Id::new("pdf-logos"))
                .align(RectAlign::BOTTOM_END)
                .frame(ui::popup_frame(t).inner_margin(7))
                .gap(5.)
                .layout(Layout::top_down(Align::Min))
                .show(|ui| {
                    ui.set_width(290.);
                    ui.spacing_mut().item_spacing = vec2(4., 2.);
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::Plus),
                        l("Lisa logo failist…", "Add logo from file…"),
                        "",
                        false,
                    ) {
                        import = choose().pick_file();
                    }
                    if let Some(dir) = dir
                        && saved.is_none()
                        && !logo.is_empty()
                        && ui::menu_item(
                            ui,
                            t,
                            Some(Icon::Save),
                            l("Salvesta praegune logo", "Save current logo"),
                            "",
                            false,
                        )
                    {
                        let decoded = reader::decode(logo);
                        if !decoded.contains(':')
                            && !decoded.starts_with(['/', '\\'])
                            && let Ok(path) = dir.join(decoded).canonicalize()
                            && path.starts_with(dir)
                        {
                            import = Some(path);
                        } else {
                            error = Some(anyhow::anyhow!(l(
                                "Logo puudub dokumendi kaustast.",
                                "Logo not found in the document folder."
                            )));
                        }
                    }
                    ui::hairline(ui, t);
                    match library.names() {
                        Ok(names) if names.is_empty() => {
                            ui::caption(ui, t, l("Salvestatud logosid pole", "No saved logos"));
                        }
                        Ok(names) => {
                            ScrollArea::vertical().max_height(190.).show(ui, |ui| {
                                for name in names {
                                    ui.horizontal(|ui| {
                                        let (rect, _) =
                                            ui.allocate_exact_size(vec2(54., 32.), Sense::hover());
                                        ui.painter().rect_filled(rect, 4., Color32::WHITE);
                                        if let Ok(path) = library.path(&name)
                                            && let Some(Ok((id, size))) =
                                                media.texture(ui, Media::File(path), t)
                                        {
                                            let scale = (46. / size.x).min(26. / size.y);
                                            ui.painter().image(
                                                id,
                                                Rect::from_center_size(rect.center(), size * scale),
                                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                                Color32::WHITE,
                                            );
                                        }
                                        let on = saved.as_ref() == Some(&name);
                                        if ui
                                            .add_sized(
                                                [185., 32.],
                                                Button::selectable(on, &name).truncate(),
                                            )
                                            .on_hover_text(&name)
                                            .clicked()
                                        {
                                            change = Some(format!("{PREFIX}{name}"));
                                        }
                                        if ui::icon_button(
                                            ui,
                                            t,
                                            Icon::Trash,
                                            l("Eemalda salvestatud logo", "Remove saved logo"),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            remove = Some(name);
                                        }
                                    });
                                }
                            });
                        }
                        Err(e) => {
                            ui.label(e.to_string());
                        }
                    }
                    ui::hairline(ui, t);
                    if ui::menu_item(
                        ui,
                        t,
                        Some(Icon::X),
                        l("Ilma logota", "No logo"),
                        "",
                        logo.is_empty(),
                    ) {
                        change = Some(String::new());
                    }
                });
            if dir.is_some() {
                let tip = l(
                    "Vali fail dokumendi kaustast",
                    "Choose a file in the document folder",
                );
                browse = ui::button(
                    ui,
                    t,
                    Some(Icon::FolderOpen),
                    if compact {
                        ""
                    } else {
                        l("Vali fail…", "Browse…")
                    },
                    Tone::Soft,
                )
                .on_hover_text(tip)
                .clicked();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(name) = &saved {
                    ui.add(Label::new(RichText::new(name).font(ui::semi(14.))).truncate())
                        .on_hover_text(l("Salvestatud selles arvutis", "Saved on this computer"));
                } else {
                    ui.add(
                        TextEdit::singleline(logo)
                            .margin(Margin::symmetric(10, 7))
                            .font(ui::sans(14.))
                            .desired_width(f32::INFINITY)
                            .hint_text(l(
                                "Pildifail dokumendi kaustas",
                                "Image in the document folder",
                            )),
                    );
                }
            });
        });
    });
    if let Some(e) = error {
        return Err(e);
    }
    if let Some(path) = import {
        *logo = format!("{PREFIX}{}", library.import(&path)?);
    } else if let Some(name) = remove {
        let question = if et {
            format!(
                "Kas eemaldada „{name}“ salvestatud logode hulgast? Seda kasutavates dokumentides tuleb siis valida uus logo. Algne pildifail jääb alles."
            )
        } else {
            format!(
                "Remove “{name}” from saved logos? Documents using it will need a new logo. The original image will be kept."
            )
        };
        if rfd::MessageDialog::new()
            .set_title(l("Eemalda logo", "Remove logo"))
            .set_description(question)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
        {
            fs::remove_file(library.path(&name)?)?;
            media.clear();
            if saved.as_ref() == Some(&name) {
                logo.clear();
            }
        }
    } else if let Some(value) = change {
        *logo = value;
    } else if browse
        && let Some(dir) = dir
        && let Some(file) = choose().pick_file()
    {
        let path = file.canonicalize()?;
        if let Ok(relative) = path.strip_prefix(dir) {
            *logo = relative
                .to_string_lossy()
                .replace('\\', "/")
                .replace('%', "%25");
        } else {
            let question = l(
                "Fail on väljaspool dokumendi kausta. Kas salvestada koopia Mardiqi logode hulka?",
                "This file is outside the document folder. Save a copy in My logos?",
            );
            if rfd::MessageDialog::new()
                .set_title(l("Minu logod", "My logos"))
                .set_description(question)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
            {
                *logo = format!("{PREFIX}{}", library.import(&path)?);
            }
        }
    }
    Ok(())
}

fn pdf_fields(
    ui: &mut Ui,
    t: &Theme,
    et: bool,
    themes: &[Theme],
    settings: &mut pdf::Settings,
    dir: Option<&std::path::Path>,
    media: &mut MediaCache,
) -> Option<anyhow::Error> {
    let l = |a: &'static str, b: &'static str| if et { a } else { b };
    let section = |ui: &mut Ui, text: &str| {
        ui.add_space(14.);
        ui.label(RichText::new(text).font(ui::semi(16.)).color(color(t.ink)));
    };
    let field = |ui: &mut Ui, value: &mut String, rows: usize, align: Align| {
        ui.add(
            TextEdit::multiline(value)
                .desired_rows(rows)
                .horizontal_align(align)
                .margin(Margin::symmetric(10, 7))
                .font(ui::sans(14.))
                .desired_width(f32::INFINITY),
        );
    };
    let column_gap = if ui.available_width() >= 620. {
        14.
    } else {
        8.
    };
    ui.spacing_mut().item_spacing = vec2(column_gap, 6.);
    ui.spacing_mut().interact_size.y = 30.;
    ui.spacing_mut().button_padding = vec2(10., 5.);
    let stacked = ui.available_width() < 545.;
    let options = |ui: &mut Ui, i: usize, settings: &mut pdf::Settings| match i {
        0 => {
            pdf_label(ui, t, l("Stiil", "Style"));
            let old = settings.style.clone();
            ComboBox::from_id_salt("pdf-theme")
                .width(ui.available_width())
                .selected_text(&settings.style)
                .show_ui(ui, |ui| {
                    for theme in themes {
                        ui.selectable_value(&mut settings.style, theme.name.clone(), &theme.name);
                    }
                });
            if old != settings.style {
                settings.report = pdf::Settings::report_style(&settings.style);
            }
        }
        1 => {
            pdf_label(ui, t, l("Kujundus", "Layout"));
            let standard = l("Tavaline", "Standard");
            let report = l("Seletuskiri", "Report");
            let layout = ComboBox::from_id_salt("pdf-layout")
                .width(ui.available_width())
                .selected_text(if settings.report { report } else { standard })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut settings.report, false, standard);
                    ui.selectable_value(&mut settings.report, true, report);
                });
            layout.response.on_hover_text(l(
                "Seletuskirjas on ühevärvilised suurtähtedega pealkirjad ja rööpjoondatud tekst.",
                "Report uses single-colour uppercase headings and justified paragraphs.",
            ));
        }
        _ => {
            if !stacked {
                pdf_label(ui, t, l("Esimene leht", "First page"));
            }
            ui.checkbox(&mut settings.cover, l("Tiitelleht", "Cover page"))
                .on_hover_text(l(
                    "Kujunda esimese leheküljepiirini jääv sisu tiitellehena.",
                    "Style content before the first page break as a cover.",
                ));
        }
    };
    if stacked {
        for i in 0..3 {
            options(ui, i, settings);
        }
    } else {
        ui.columns(3, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                options(col, i, settings);
            }
        });
    }
    section(ui, l("Päis", "Header"));
    let header_labels = if settings.report {
        [
            l("Töö andmed", "Job details"),
            l("Projekti andmed", "Project details"),
        ]
    } else {
        [l("Vasakul", "Left"), l("Paremal", "Right")]
    };
    let footer_labels = [
        l("Vasakul", "Left"),
        l("Keskel", "Centre"),
        l("Paremal", "Right"),
    ];
    use pdf::FieldAlign::{self, Center, Left, Right};
    let fields = |ui: &mut Ui,
                  values: &mut [String],
                  sides: &mut [Option<FieldAlign>],
                  defaults: &[FieldAlign],
                  labels: &[&str],
                  rows| {
        let edit = |col: &mut Ui, i: usize, value: &mut String, side: &mut Option<FieldAlign>| {
            let choices = [Left, Center, Right];
            let current = side.unwrap_or(defaults[i]);
            let selected = choices.iter().position(|&a| a == current).unwrap();
            col.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                pdf_label(ui, t, labels[i]);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let items = [
                        (Icon::AlignLeft, l("Joonda vasakule", "Align left")),
                        (Icon::AlignCenter, l("Joonda keskele", "Centre")),
                        (Icon::AlignRight, l("Joonda paremale", "Align right")),
                    ];
                    let id = if rows == 3 {
                        ["header-left", "header-right"][i]
                    } else {
                        ["footer-left", "footer-center", "footer-right"][i]
                    };
                    if let Some(n) = ui::segmented(ui, t, id, &items, selected, true) {
                        *side = (choices[n] != defaults[i]).then_some(choices[n]);
                    }
                });
            });
            let align = match side.unwrap_or(defaults[i]) {
                Left => Align::Min,
                Center => Align::Center,
                Right => Align::Max,
            };
            field(col, value, rows, align);
        };
        if stacked {
            for (i, (value, side)) in values.iter_mut().zip(sides).enumerate() {
                edit(ui, i, value, side);
            }
        } else {
            ui.columns(values.len(), |cols| {
                for (i, (value, side)) in values.iter_mut().zip(sides).enumerate() {
                    edit(&mut cols[i], i, value, side);
                }
            });
        }
    };
    fields(
        ui,
        &mut settings.header,
        &mut settings.header_align,
        &[Left, if settings.report { Left } else { Right }],
        &header_labels,
        3,
    );
    ui.add_space(4.);
    let logo_error = logo_picker(ui, t, et, &mut settings.logo, dir, media).err();
    section(ui, l("Jalus", "Footer"));
    fields(
        ui,
        &mut settings.footer,
        &mut settings.footer_align,
        &[Left, Center, Right],
        &footer_labels,
        2,
    );
    ui.label(
        RichText::new(l(
            "{page}  lehekülje number      ·      {pages}  lehekülgede arv",
            "{page}  page number      ·      {pages}  total pages",
        ))
        .font(ui::sans(12.))
        .color(t.muted()),
    );

    logo_error
}

impl App {
    pub(super) fn start_pdf(&mut self) {
        if self.pdf_job.is_some() {
            self.say(self.tr("PDF-i loomine on pooleli", "PDF export in progress"));
            return;
        }
        match pdf::Settings::new(&self.doc.text, self.look()) {
            Ok(mut settings) => {
                if !self.prefs.themes().iter().any(|t| t.name == settings.style) {
                    settings.style = self.look().name.clone();
                }
                self.pdf_dialog = Some(settings);
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    pub(super) fn pdf_ui(&mut self, ctx: &Context, t: &Theme) {
        if let Some(job) = &self.pdf_job {
            match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(Ok(())) => self.say(self.tr("PDF salvestatud", "PDF saved")),
                Ok(Err(e)) => self.fail(format!("{e:#}")),
                Err(_) => self.fail(self.tr("PDF-i loomine ebaõnnestus", "PDF export failed")),
            }
            self.pdf_job = None;
        }
        let Some(mut settings) = self.pdf_dialog.take() else {
            return;
        };
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        let mut export = false;
        let mut cancel = false;
        let themes = self.prefs.themes();
        let width = (ctx.content_rect().width() - 72.).clamp(265., 730.);
        let dir = match &self.doc.origin {
            Origin::File(path) => path.parent(),
            _ => None,
        };
        let mut logo_error = None;
        modal(ctx, t, "export-pdf", width, |ui| {
            ui.style_mut()
                .text_styles
                .insert(TextStyle::Button, ui::sans(14.));
            ui.horizontal(|ui| {
                ui.heading(l("Ekspordi PDF-iks", "Export PDF"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("A4   ·   210 × 297 mm")
                            .font(ui::sans(12.))
                            .color(t.muted()),
                    );
                });
            });
            ui::hairline(ui, t);
            let remember = !self.read_only && pdf::Settings::can_remember(&self.doc.text);
            let remember_label = l("Salvesta sätted dokumenti", "Save settings in document");
            ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height((ctx.content_rect().height() - 190.).max(112.))
                .show(ui, |ui| {
                    logo_error =
                        pdf_fields(ui, t, et, &themes, &mut settings, dir, &mut self.media);
                    if width < 545. && remember {
                        ui.checkbox(&mut settings.remember, remember_label);
                    }
                });
            ui::hairline(ui, t);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                export = ui::button(
                    ui,
                    t,
                    Some(Icon::Save),
                    l("Salvesta PDF…", "Save PDF…"),
                    Tone::Primary,
                )
                .clicked();
                cancel = ui::button(ui, t, None, l("Loobu", "Cancel"), Tone::Ghost).clicked();
                if width >= 545. && remember {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.checkbox(&mut settings.remember, remember_label)
                    });
                }
            });
        });
        if let Some(error) = logo_error {
            self.fail(error);
        }
        if cancel {
            return;
        }
        if export {
            let name = PathBuf::from(&self.doc.title).with_extension("pdf");
            let mut dialog = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name(name.to_string_lossy());
            if let Origin::File(p) = &self.doc.origin
                && let Some(dir) = p.parent()
            {
                dialog = dialog.set_directory(dir);
            }
            if let Some(path) = dialog.save_file() {
                let theme = themes
                    .into_iter()
                    .find(|t| t.name == settings.style)
                    .unwrap_or_else(|| t.clone());
                if settings.remember {
                    let updated = settings.with_metadata(&self.doc.text);
                    if updated != *self.doc.text {
                        self.changed(updated);
                        self.reparse();
                        self.reading.heights.clear();
                    }
                }
                let job = pdf::Export::new(&self.doc, settings);
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                self.pdf_job = Some(rx);
                std::thread::spawn(move || {
                    let result = job.write(&theme, &path);
                    let _ = tx.send(result);
                    ctx.request_repaint();
                });
                return;
            }
        }
        self.pdf_dialog = Some(settings);
    }
}
