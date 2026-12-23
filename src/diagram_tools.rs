//! A single in-canvas toolbar for the selected shape or connector.
use super::*;

fn separator(ui: &mut Ui, t: &Theme) {
    let (r, _) = ui.allocate_exact_size(vec2(7., 28.), Sense::hover());
    ui.painter().vline(
        r.center().x,
        r.shrink(5.).y_range(),
        Stroke::new(1.0_f32, t.hairline()),
    );
}

fn stroke_width(ui: &mut Ui, t: &Theme, width: &mut f32, et: bool) {
    let name = if et { "Joone paksus" } else { "Line width" };
    let (r, res) = ui.allocate_exact_size(vec2(48., 28.), Sense::click());
    let res = res
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if res.hovered() {
        ui.painter().rect_filled(r, 6., t.hover());
    }
    ui.painter().hline(
        r.left() + 6. ..=r.right() - 19.,
        r.center().y,
        Stroke::new(*width, color(t.ink)),
    );
    Icon::ChevronDown.paint(ui, r.translate(vec2(14., 0.)), t.muted(), 13.);
    Popup::menu(&res)
        .frame(ui::popup_frame(t).inner_margin(5))
        .layout(Layout::top_down(Align::Min))
        .show(|ui| {
            ui.set_width(120.);
            for w in [1., 1.8, 2.5, 3.5, 5., 7.] {
                let (r, res) = ui.allocate_exact_size(vec2(120., 28.), Sense::click());
                if res.hovered() || *width == w {
                    ui.painter()
                        .rect_filled(r, 6., if *width == w { t.wash() } else { t.hover() });
                }
                ui.painter().hline(
                    r.left() + 10. ..=r.left() + 63.,
                    r.center().y,
                    Stroke::new(w, color(t.ink)),
                );
                ui.painter().text(
                    r.right_center() - vec2(8., 0.),
                    Align2::RIGHT_CENTER,
                    format!("{w} px"),
                    ui::sans(12.),
                    t.muted(),
                );
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    *width = w;
                    ui.close();
                }
            }
        });
}

fn edge_options(ui: &mut Ui, t: &Theme, et: bool, e: &mut Edge) {
    let l = |a, b| if et { a } else { b };
    ui.horizontal(|ui| {
        let style = &mut e.style;
        for (ends, icon, hint) in [
            (Ends::Plain, Icon::Minus, l("Nooleotsteta", "No arrowheads")),
            (
                Ends::Forward,
                Icon::ArrowRight,
                l("Üks nooleots", "One arrowhead"),
            ),
            (Ends::Both, Icon::ArrowBoth, l("Mõlemas otsas", "Both ends")),
        ] {
            if ui::icon_button(ui, t, icon, hint, style.ends == ends).clicked() {
                style.ends = ends;
            }
        }
        if ui
            .add_enabled_ui(style.ends == Ends::Forward, |ui| {
                ui::icon_button(
                    ui,
                    t,
                    Icon::Reverse,
                    l("Pööra suund ümber", "Reverse direction"),
                    false,
                )
            })
            .inner
            .clicked()
        {
            std::mem::swap(&mut e.from, &mut e.to);
        }
        separator(ui, t);
        for (route, icon, hint) in [
            (Route::Straight, Icon::Straight, l("Sirge", "Straight")),
            (Route::Curve, Icon::Curve, l("Kõver", "Curved")),
            (Route::Elbow, Icon::Elbow, l("Täisnurkne", "Right angle")),
        ] {
            if ui::icon_button(ui, t, icon, hint, style.route == route).clicked() {
                style.route = route;
            }
        }
        separator(ui, t);
        if ui::icon_button(
            ui,
            t,
            Icon::Dashed,
            l("Katkendjoon", "Dashed line"),
            style.dashed,
        )
        .clicked()
        {
            style.dashed = !style.dashed;
        }
    });
}

impl Editor {
    pub(super) fn item_tools(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        et: bool,
        canvas: Rect,
        anchor: Rect,
        label_id: Id,
    ) {
        let Some(item) = self.selected else { return };
        let Some(g) = self.graph.as_mut() else { return };
        let l = |a, b| if et { a } else { b };
        let is_edge = matches!(item, Item::Edge(_));
        let size = vec2(302., if is_edge { 76. } else { 44. });
        let view = canvas.shrink(6.);
        let y = if anchor.top() - size.y - 10. >= view.top() {
            anchor.top() - size.y - 10.
        } else {
            anchor.bottom() + 10.
        };
        let origin = pos2(anchor.center().x - size.x / 2., y)
            .clamp(view.min, (view.max - size).max(view.min));
        // A child in the modal's layer intercepts clicks without moving the canvas.
        let mut panel = ui.new_child(
            UiBuilder::new()
                .id_salt("diagram-tools")
                .max_rect(Rect::from_min_size(origin, size))
                .sense(Sense::click_and_drag())
                .layout(Layout::top_down(Align::Min)),
        );
        panel.spacing_mut().item_spacing = Vec2::splat(2.);
        let mut remove = false;
        ui::popup_frame(t).inner_margin(6).show(&mut panel, |ui| {
            ui.set_width(size.x - 14.);
            if let Item::Edge(i) = item {
                edge_options(ui, t, et, &mut g.edges[i]);
            }
            ui.horizontal(|ui| {
                let label = match item {
                    Item::Node(i) => {
                        let n = &mut g.nodes[i];
                        for (form, icon, hint) in [
                            (Form::Box, Icon::Square, l("Ristkülik", "Rectangle")),
                            (Form::Round, Icon::Round, l("Ümar kast", "Rounded box")),
                            (Form::Diamond, Icon::Diamond, l("Otsus", "Decision")),
                        ] {
                            if ui::icon_button(ui, t, icon, hint, n.form == form).clicked() {
                                n.form = form;
                            }
                        }
                        separator(ui, t);
                        &mut n.label
                    }
                    Item::Edge(i) => {
                        let e = &mut g.edges[i];
                        stroke_width(ui, t, &mut e.style.width, et);
                        let mut rgb = e.style.ink.unwrap_or(t.accent);
                        if ui
                            .color_edit_button_srgb(&mut rgb)
                            .on_hover_text(l("Joone värv", "Line colour"))
                            .changed()
                        {
                            e.style.ink = Some(rgb);
                        }
                        if ui
                            .add_enabled_ui(e.style.ink.is_some(), |ui| {
                                ui::icon_button(
                                    ui,
                                    t,
                                    Icon::Undo2,
                                    l("Taasta teema värv", "Reset to theme colour"),
                                    false,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            e.style.ink = None;
                        }
                        &mut e.label
                    }
                };
                let input = ui.add(
                    TextEdit::singleline(label)
                        .id(label_id)
                        .hint_text(l("Silt", "Label"))
                        .margin(vec2(7., 5.))
                        .desired_width((ui.available_width() - 52.).max(60.)),
                );
                remove = ui::icon_button(
                    ui,
                    t,
                    Icon::Trash,
                    l("Kustuta valik", "Delete selection"),
                    false,
                )
                .clicked()
                    || (!input.has_focus()
                        && !input.lost_focus()
                        && ui.input_mut(|s| s.consume_key(Modifiers::NONE, Key::Delete)));
            });
        });
        if remove {
            g.remove(item);
            self.selected = None;
            self.connect = None;
            self.linking = false;
        }
    }
}
