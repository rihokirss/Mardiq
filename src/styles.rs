//! Reading styles: the gallery and the editor for custom styles.
use super::*;

impl App {
    fn close_gallery(&mut self) {
        self.gallery = false;
        self.style_edit = None;
        self.sample = false;
    }
    fn choose(&mut self, item: Theme) {
        self.prefs.per_file.insert(
            Preferences::file_key(&self.doc.key(), item.dark()),
            item.name.clone(),
        );
        self.theme = item;
        self.match_appearance();
    }
    pub(super) fn gallery(&mut self, root: &mut Ui, t: &Theme) {
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        Panel::right("styles")
            .default_size(272.)
            .size_range(248.0..=340.)
            .resizable(true)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.surface()).inner_margin(Margin {
                left: 14,
                right: 12,
                top: 12,
                bottom: 10,
            }))
            .show_animated_inside(root, self.gallery && !self.focus, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.style_edit.is_some() {
                            l("Kohanda stiili", "Customize style")
                        } else {
                            l("Lugemisstiilid", "Reading styles")
                        })
                        .font(ui::semi(15.)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::icon_button(ui, t, Icon::X, l("Sulge", "Close"), false).clicked() {
                            self.close_gallery();
                        }
                    });
                });
                ui.add_space(8.);
                ScrollArea::vertical()
                    .id_salt("styles-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(style) = self.style_edit.take() {
                            self.style_editor(ui, t, style);
                        } else {
                            self.style_list(ui, t);
                        }
                    });
            });
    }
    fn style_list(&mut self, ui: &mut Ui, t: &Theme) {
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        for item in self.prefs.themes() {
            let selected = item.name == self.theme.name;
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::click());
            r.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, selected, &item.name)
            });
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                p.rect(
                    rect,
                    11.,
                    color(item.paper),
                    if selected {
                        Stroke::new(2.0_f32, color(t.accent))
                    } else {
                        Stroke::new(
                            1.0_f32,
                            mix(t.paper, t.ink, if r.hovered() { 0.3 } else { 0.13 }),
                        )
                    },
                    StrokeKind::Inside,
                );
                p.text(
                    rect.left_center() + vec2(16., 0.),
                    Align2::LEFT_CENTER,
                    "Aa",
                    FontId::new(27., item.family()),
                    color(item.ink),
                );
                p.text(
                    rect.left_center() + vec2(68., -8.),
                    Align2::LEFT_CENTER,
                    &item.name,
                    ui::semi(13.5),
                    color(item.ink),
                );
                // A line of body text, a link and a code chip in the style's own colours.
                let y = rect.center().y + 11.;
                let x = rect.left() + 68.;
                p.rect_filled(
                    Rect::from_min_size(pos2(x, y - 2.5), vec2(54., 5.)),
                    2.5,
                    mix(item.paper, item.ink, 0.42),
                );
                p.rect_filled(
                    Rect::from_min_size(pos2(x + 60., y - 2.5), vec2(30., 5.)),
                    2.5,
                    color(item.accent),
                );
                p.rect(
                    Rect::from_min_size(pos2(x + 96., y - 5.), vec2(24., 10.)),
                    3.,
                    color(item.code),
                    Stroke::new(1.0_f32, color(item.line)),
                    StrokeKind::Inside,
                );
                if selected {
                    let dot = Rect::from_center_size(
                        rect.right_center() - vec2(22., 0.),
                        Vec2::splat(20.),
                    );
                    p.circle_filled(dot.center(), 10., color(item.accent));
                    Icon::Check.paint(ui, dot, item.on_accent(), 13.);
                }
            }
            if r.clicked() && !selected {
                self.choose(item);
                self.prefs_save();
            }
            ui.add_space(2.);
        }
        ui.add_space(6.);
        ui.spacing_mut().item_spacing.y = 1.;
        let is_default = if self.theme.dark() {
            self.prefs.dark_default == self.theme.name
        } else {
            self.prefs.default == self.theme.name
        };
        if ui::menu_item(
            ui,
            t,
            Some(if self.theme.dark() {
                Icon::Moon
            } else {
                Icon::Sun
            }),
            if self.theme.dark() {
                l("Kasuta kõigis tumedates", "Use for all dark documents")
            } else {
                l("Kasuta kõigis heledates", "Use for all light documents")
            },
            "",
            is_default,
        ) && !is_default
        {
            if self.theme.dark() {
                self.prefs.dark_default = self.theme.name.clone();
            } else {
                self.prefs.default = self.theme.name.clone();
            }
            self.prefs_save();
            self.say(l("Vaikestiil määratud", "Default style set"));
        }
        if ui::menu_item(
            ui,
            t,
            Some(Icon::FileText),
            l("Näita näidisdokumenti", "Show the style specimen"),
            "",
            self.sample,
        ) {
            self.sample = !self.sample;
        }
        ui::hairline(ui, t);
        if ui::menu_item(
            ui,
            t,
            Some(Icon::Settings2),
            l("Loo koopia ja kohanda…", "Duplicate and customize…"),
            "",
            false,
        ) {
            let mut s = self.theme.clone();
            s.name = self
                .prefs
                .unique(&format!("{} {}", s.name, l("koopia", "copy")));
            self.style_origin = None;
            self.style_edit = Some(s);
        }
        if self.prefs.custom.iter().any(|c| c.name == self.theme.name) {
            if ui::menu_item(
                ui,
                t,
                Some(Icon::Pencil),
                l("Muuda stiili…", "Edit style…"),
                "",
                false,
            ) {
                self.style_origin = Some(self.theme.name.clone());
                self.style_edit = Some(self.theme.clone());
            }
            if ui::menu_item(
                ui,
                t,
                Some(Icon::Trash),
                l("Kustuta stiil", "Delete style"),
                "",
                false,
            ) {
                let n = self.theme.name.clone();
                self.prefs.custom.retain(|c| c.name != n);
                self.prefs.per_file.retain(|_, v| *v != n);
                if self.prefs.default == n {
                    self.prefs.default = "Stuudio".into();
                }
                if self.prefs.dark_default == n {
                    self.prefs.dark_default = "Öö".into();
                }
                self.theme = self.prefs.for_doc(&self.doc.key(), self.dark);
                self.prefs_save();
            }
        }
        ui::hairline(ui, t);
        if ui::menu_item(
            ui,
            t,
            None,
            l("Impordi stiil…", "Import a style…"),
            "",
            false,
        ) && let Some(p) = rfd::FileDialog::new()
            .add_filter("Mardiq", &["json"])
            .pick_file()
        {
            let r = (|| -> Result<()> {
                let mut s: Theme = serde_json::from_slice(&fs::read(p)?)?;
                s.validate()?;
                if !self.prefs.themes().contains(&s) {
                    s.name = self.prefs.unique(&s.name);
                    self.prefs.custom.push(s.clone());
                }
                self.choose(s);
                self.prefs.save()?;
                Ok(())
            })();
            if let Err(e) = r {
                self.fail(e)
            }
        }
        if ui::menu_item(
            ui,
            t,
            None,
            l("Ekspordi stiil…", "Export this style…"),
            "",
            false,
        ) && let Some(p) = rfd::FileDialog::new()
            .set_file_name(format!("{}.mardiq-theme.json", self.theme.name))
            .save_file()
            && let Err(e) = serde_json::to_vec_pretty(&self.theme)
                .map_err(anyhow::Error::from)
                .and_then(|b| atomic_write(&p, &b))
        {
            self.fail(e)
        }
    }
    fn style_editor(&mut self, ui: &mut Ui, t: &Theme, mut style: Theme) {
        let et = self.prefs.et;
        let l = |a: &'static str, b: &'static str| if et { a } else { b };
        ui.spacing_mut().item_spacing.y = 5.;
        ui::caption(ui, t, l("Nimi", "Name"));
        ui.add(
            TextEdit::singleline(&mut style.name)
                .desired_width(f32::INFINITY)
                .margin(vec2(9., 6.)),
        );
        ui.add_space(8.);
        ui::caption(ui, t, l("Kiri", "Typeface"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let half = ((ui.available_width() - 4.) * 0.5).floor();
            for (serif, name) in [
                (false, l("Seriifideta", "Sans")),
                (true, l("Seriifidega", "Serif")),
            ] {
                let on = style.serif == serif;
                let (rect, r) = ui.allocate_exact_size(vec2(half, 34.), Sense::click());
                r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, name));
                ui.painter().rect(
                    rect,
                    8.,
                    if on { t.wash() } else { Color32::TRANSPARENT },
                    Stroke::new(1.0_f32, if on { color(t.accent) } else { t.hairline() }),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::new(14., ui::face(serif, false, false).0),
                    color(t.ink),
                );
                if r.clicked() {
                    style.serif = serif;
                }
            }
        });
        ui.add_space(8.);
        ui.spacing_mut().slider_width = (ui.available_width() - 62.).max(80.);
        for (n, r, label, decimals) in [
            (
                &mut style.size,
                12.0..=32.,
                l("Kirjasuurus", "Text size"),
                0,
            ),
            (
                &mut style.leading,
                1.0..=2.2,
                l("Reavahe", "Line height"),
                2,
            ),
            (
                &mut style.width,
                380.0..=1100.,
                l("Veeru laius", "Column width"),
                0,
            ),
            (
                &mut style.heading_scale,
                0.7..=1.6,
                l("Pealkirjade suurus", "Heading size"),
                2,
            ),
            (
                &mut style.spacing,
                2.0..=32.,
                l("Lõiguvahe", "Paragraph spacing"),
                0,
            ),
        ] {
            ui::caption(ui, t, label);
            ui.add(Slider::new(n, r).fixed_decimals(decimals));
            ui.add_space(3.);
        }
        ui.add_space(6.);
        ui::caption(ui, t, l("Värvid", "Colours"));
        for (rgb, label) in [
            (&mut style.paper, l("Paber", "Page")),
            (&mut style.ink, l("Tekst", "Text")),
            (&mut style.accent, l("Lingid ja rõhud", "Links and accents")),
            (
                &mut style.code,
                l("Kood ja tabelipäised", "Code and table headers"),
            ),
            (&mut style.quote, l("Tsitaadid", "Quotations")),
            (&mut style.line, l("Jooned", "Rules and borders")),
        ] {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(rgb);
                ui.label(label);
            });
        }
        ui.add_space(6.);
        ui.checkbox(
            &mut self.sample,
            l("Näita näidisdokumenti", "Show the style specimen"),
        );
        ui.add_space(10.);
        let mut done = false;
        ui.horizontal(|ui| {
            if ui::button(
                ui,
                t,
                None,
                l("Salvesta stiil", "Save style"),
                Tone::Primary,
            )
            .clicked()
            {
                let result =
                    (|| -> Result<()> {
                        style.name = style.name.trim().to_owned();
                        style.validate()?;
                        ensure!(
                            self.prefs.themes().iter().all(|c| c.name != style.name
                                || Some(&c.name) == self.style_origin.as_ref()),
                            l(
                                "Selle nimega stiil on juba olemas",
                                "A style with this name already exists"
                            )
                        );
                        if let Some(old) = self.style_origin.take() {
                            self.prefs.custom.retain(|c| c.name != old);
                            if self.prefs.default == old {
                                self.prefs.default = style.name.clone();
                            }
                            if self.prefs.dark_default == old {
                                self.prefs.dark_default = style.name.clone();
                            }
                            for n in self.prefs.per_file.values_mut() {
                                if *n == old {
                                    *n = style.name.clone();
                                }
                            }
                        }
                        self.prefs.custom.push(style.clone());
                        self.choose(style.clone());
                        self.prefs.save()?;
                        Ok(())
                    })();
                match result {
                    Ok(()) => done = true,
                    Err(e) => self.fail(e),
                }
            }
            if ui::button(ui, t, None, l("Tühista", "Cancel"), Tone::Ghost).clicked() {
                done = true;
            }
        });
        if done {
            self.sample = false;
        } else {
            self.style_edit = Some(style);
        }
    }
}
