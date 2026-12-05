//! Interface vocabulary: fonts, the derived widget style and the handful of controls the chrome uses.
use crate::{
    icons::Icon,
    theme::{Theme, color, mix},
};
use eframe::egui::{epaint::Shadow, *};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static SANS_ITALIC: AtomicBool = AtomicBool::new(false);
static SERIF_ITALIC: AtomicBool = AtomicBool::new(false);

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
/// Reading face for a weight and slant. The flag asks for a synthetic slant when no true italic is installed.
pub fn face(serif: bool, bold: bool, italic: bool) -> (FontFamily, bool) {
    let real = italic
        && if serif {
            SERIF_ITALIC.load(Ordering::Relaxed)
        } else {
            SANS_ITALIC.load(Ordering::Relaxed)
        };
    let name = match (serif, bold, real) {
        (false, false, false) => return (FontFamily::Proportional, italic),
        (false, true, false) => "bold",
        (false, false, true) => "italic",
        (false, true, true) => "bold-italic",
        (true, false, false) => "serif",
        (true, true, false) => "serif-bold",
        (true, false, true) => "serif-italic",
        (true, true, true) => "serif-bold-italic",
    };
    (FontFamily::Name(name.into()), italic && !real)
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let win = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Fonts");
    let linux = PathBuf::from("/usr/share/fonts/truetype/dejavu");
    let load = |defs: &mut FontDefinitions, name: &str, file: &str, other: &str| {
        let bytes = fs::read(win.join(file)).or_else(|_| {
            if other.is_empty() {
                Err(std::io::ErrorKind::NotFound.into())
            } else {
                fs::read(linux.join(other))
            }
        });
        bytes
            .map(|b| {
                defs.font_data
                    .insert(name.into(), FontData::from_owned(b).into());
            })
            .is_ok()
    };
    if load(&mut defs, "segoe", "segoeui.ttf", "") {
        defs.families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "segoe".into());
    }
    if load(&mut defs, "consolas", "consola.ttf", "") {
        defs.families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "consolas".into());
    }
    let base = defs.families[&FontFamily::Proportional].clone();
    let mut loaded = std::collections::HashSet::new();
    // (family, file, Linux stand-in, family to borrow when the file is missing)
    for (name, file, other, upright) in [
        ("bold", "seguisb.ttf", "DejaVuSans-Bold.ttf", ""),
        ("italic", "segoeuii.ttf", "", ""),
        ("bold-italic", "seguisbi.ttf", "", "bold"),
        ("serif", "georgia.ttf", "DejaVuSerif.ttf", ""),
        (
            "serif-bold",
            "georgiab.ttf",
            "DejaVuSerif-Bold.ttf",
            "serif",
        ),
        ("serif-italic", "georgiai.ttf", "", "serif"),
        ("serif-bold-italic", "georgiaz.ttf", "", "serif-bold"),
    ] {
        let mut chain = base.clone();
        if load(&mut defs, name, file, other) {
            chain.insert(0, name.into());
            loaded.insert(name);
        } else if loaded.contains(upright) {
            chain.insert(0, upright.into());
        }
        defs.families.insert(FontFamily::Name(name.into()), chain);
    }
    SANS_ITALIC.store(loaded.contains("italic"), Ordering::Relaxed);
    SERIF_ITALIC.store(loaded.contains("serif-italic"), Ordering::Relaxed);
    ctx.set_fonts(defs);
}

/// Derive every menu, dialog and control colour from the reading style.
pub fn apply(ctx: &Context, t: &Theme) {
    let dark = t.dark();
    let mut style = (*ctx.style()).clone();
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let ink = color(t.ink);
    let accent = color(t.accent);
    v.panel_fill = color(t.paper);
    v.window_fill = t.raised();
    v.override_text_color = Some(ink);
    v.extreme_bg_color = mix(t.paper, t.ink, 0.055);
    v.faint_bg_color = color(t.code);
    v.code_bg_color = color(t.code);
    v.hyperlink_color = accent;
    v.selection.bg_fill = mix(t.paper, t.accent, if dark { 0.34 } else { 0.22 });
    v.selection.stroke = Stroke::new(1.5_f32, accent);
    v.text_cursor.stroke = Stroke::new(2.0_f32, accent);
    v.window_corner_radius = 14.into();
    v.menu_corner_radius = 11.into();
    v.window_stroke = Stroke::new(1.0_f32, mix(t.paper, t.ink, if dark { 0.16 } else { 0.1 }));
    v.window_shadow = Shadow {
        offset: [0, 14],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 130 } else { 44 }),
    };
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 22,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 30 }),
    };
    v.button_frame = true;
    v.slider_trailing_fill = true;
    v.handle_shape = style::HandleShape::Circle;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.hairline());
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, ink);
    for (w, weak, strong) in [
        (&mut v.widgets.inactive, 0.06, 0.13),
        (&mut v.widgets.hovered, 0.1, 0.2),
        (&mut v.widgets.active, 0.15, 0.26),
        (&mut v.widgets.open, 0.1, 0.2),
    ] {
        w.weak_bg_fill = mix(t.paper, t.ink, weak);
        w.bg_fill = mix(t.paper, t.ink, strong);
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.5_f32, ink);
        w.corner_radius = 7.into();
        w.expansion = 0.;
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.hairline());
    style.visuals = v;
    let s = &mut style.spacing;
    s.item_spacing = vec2(8., 6.);
    s.button_padding = vec2(11., 5.);
    s.interact_size = vec2(32., 30.);
    s.menu_margin = Margin::same(6);
    s.window_margin = Margin::same(20);
    s.slider_width = 148.;
    s.slider_rail_height = 4.;
    s.icon_width = 17.;
    s.scroll = style::ScrollStyle {
        bar_width: 8.,
        bar_inner_margin: 3.,
        bar_outer_margin: 2.,
        ..style::ScrollStyle::floating()
    };
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.45;
    style.text_styles = [
        (TextStyle::Small, sans(11.5)),
        (TextStyle::Body, sans(13.5)),
        (TextStyle::Button, sans(13.5)),
        (TextStyle::Heading, semi(18.)),
        (TextStyle::Monospace, FontId::monospace(13.)),
    ]
    .into();
    // Both slots, so an OS theme flip never swaps in stock egui styling behind a fixed appearance.
    ctx.set_style_of(eframe::egui::Theme::Dark, style.clone());
    ctx.set_style_of(eframe::egui::Theme::Light, style);
}

fn focus_ring(ui: &Ui, r: &Response, t: &Theme, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect,
            radius,
            Stroke::new(1.5_f32, color(t.accent)),
            StrokeKind::Inside,
        );
    }
}
fn heat(ui: &Ui, r: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(
        r.id.with("heat"),
        ui.is_enabled() && (r.hovered() || r.has_focus()),
        0.09,
    )
}
/// Square tool. `on` marks a state that is currently applied.
pub fn icon_button(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(32., 30.), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let k = heat(ui, &r);
        let fill = if on {
            t.wash()
        } else if r.is_pointer_button_down_on() {
            t.pressed()
        } else {
            t.hover().gamma_multiply(k)
        };
        ui.painter().rect_filled(rect, 7., fill);
        let ink = if !ui.is_enabled() {
            mix(t.paper, t.ink, 0.28)
        } else if on {
            color(t.accent)
        } else {
            mix(t.paper, t.ink, 0.74 + 0.26 * k)
        };
        icon.paint(ui, rect, ink, 17.);
        focus_ring(ui, &r, t, 7.);
    }
    r.on_hover_text(label)
}
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// The one action the surface is waiting for.
    Primary,
    Soft,
    Ghost,
}
pub fn button(ui: &mut Ui, t: &Theme, icon: Option<Icon>, label: &str, tone: Tone) -> Response {
    let enabled = ui.is_enabled();
    // A primary action that cannot run yet reads as a plain, quiet button.
    let tone = if enabled || tone != Tone::Primary {
        tone
    } else {
        Tone::Soft
    };
    let ink = match tone {
        _ if !enabled => t.faint(),
        Tone::Primary => t.on_accent(),
        _ => color(t.ink),
    };
    let text = ui.painter().layout_no_wrap(label.into(), semi(13.), ink);
    let lead = if icon.is_some() { 22. } else { 0. };
    let width = if label.is_empty() {
        34.
    } else {
        text.size().x + lead + 26.
    };
    let (rect, r) = ui.allocate_exact_size(vec2(width, 30.), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let k = heat(ui, &r);
        let down = r.is_pointer_button_down_on();
        let fill = match tone {
            Tone::Primary => {
                color(t.accent).lerp_to_gamma(color(t.ink), if down { 0.2 } else { 0.1 * k })
            }
            Tone::Soft => mix(
                t.paper,
                t.ink,
                0.065 + 0.05 * k + if down { 0.04 } else { 0. },
            ),
            Tone::Ghost => {
                if down {
                    t.pressed()
                } else {
                    t.hover().gamma_multiply(k)
                }
            }
        };
        ui.painter().rect_filled(rect, 8., fill);
        let mut x = rect.left() + 13.;
        if label.is_empty() {
            x = rect.center().x - 8.;
        }
        if let Some(icon) = icon {
            icon.paint(
                ui,
                Rect::from_center_size(pos2(x + 8., rect.center().y), Vec2::splat(16.)),
                ink,
                16.,
            );
            x += lead;
        }
        ui.painter()
            .galley(pos2(x, rect.center().y - text.size().y * 0.5), text, ink);
        if r.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(2.),
                10.,
                Stroke::new(1.5_f32, color(t.accent)),
                StrokeKind::Inside,
            );
        }
    }
    r
}
/// Recessed track with a raised thumb. Returns the segment that was chosen.
pub fn segmented(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    items: &[(Icon, &str)],
    selected: usize,
    compact: bool,
) -> Option<usize> {
    let font = semi(12.5);
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, name)| {
            if compact {
                36.
            } else {
                ui.painter()
                    .layout_no_wrap((*name).into(), font.clone(), Color32::WHITE)
                    .size()
                    .x
                    + 44.
            }
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.;
    let (track, _) = ui.allocate_exact_size(vec2(total, 30.), Sense::hover());
    let mut chosen = None;
    let dark = t.dark();
    ui.painter().rect_filled(
        track,
        9.,
        mix(t.paper, t.ink, if dark { 0.09 } else { 0.06 }),
    );
    let mut lefts = vec![track.left() + 2.];
    for w in &widths {
        lefts.push(lefts.last().unwrap() + w);
    }
    let id = Id::new(id);
    let x = ui
        .ctx()
        .animate_value_with_time(id.with("x"), lefts[selected], 0.14);
    let w = ui
        .ctx()
        .animate_value_with_time(id.with("w"), widths[selected], 0.14);
    let thumb = Rect::from_min_size(pos2(x, track.top() + 2.), vec2(w, 26.));
    if !dark {
        ui.painter().rect_filled(
            thumb.translate(vec2(0., 1.)).expand(0.5),
            7.5,
            Color32::from_black_alpha(22),
        );
    }
    ui.painter().rect_filled(
        thumb,
        7.,
        if dark {
            mix(t.paper, t.ink, 0.22)
        } else {
            color(t.paper)
        },
    );
    for (i, (icon, name)) in items.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(lefts[i], track.top() + 2.), vec2(widths[i], 26.));
        let r = ui.interact(rect, id.with(i), Sense::click());
        let on = i == selected;
        r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), on, *name));
        let ink = if on || r.hovered() {
            color(t.ink)
        } else {
            t.muted()
        };
        if compact {
            icon.paint(ui, rect, ink, 16.);
        } else {
            icon.paint(
                ui,
                Rect::from_center_size(rect.left_center() + vec2(19., 0.), Vec2::splat(15.)),
                ink,
                15.,
            );
            ui.painter().text(
                rect.left_center() + vec2(32., 0.),
                Align2::LEFT_CENTER,
                name,
                font.clone(),
                ink,
            );
        }
        focus_ring(ui, &r, t, 7.);
        if r.clicked() && !on {
            chosen = Some(i);
        }
        if compact {
            r.on_hover_text(*name);
        }
    }
    chosen
}
/// One line in a menu: icon, name, shortcut hint. `on` adds a check mark.
pub fn menu_item(
    ui: &mut Ui,
    t: &Theme,
    icon: Option<Icon>,
    name: &str,
    hint: &str,
    on: bool,
) -> bool {
    let (rect, r) =
        ui.allocate_exact_size(vec2(ui.available_width().max(224.), 30.), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    if !ui.is_rect_visible(rect) {
        return r.clicked();
    }
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 6., t.hover());
    }
    let ink = if ui.is_enabled() {
        color(t.ink)
    } else {
        t.faint()
    };
    let mut x = rect.left() + 10.;
    if let Some(icon) = icon {
        icon.paint(
            ui,
            Rect::from_center_size(pos2(x + 8., rect.center().y), Vec2::splat(16.)),
            if ui.is_enabled() {
                t.muted()
            } else {
                t.faint()
            },
            16.,
        );
        x += 26.;
    }
    let space = rect.right() - x - if hint.is_empty() && !on { 10. } else { 64. };
    let mut job = text::LayoutJob::simple_singleline(name.into(), sans(13.5), ink);
    job.wrap = text::TextWrapping::truncate_at_width(space.max(40.));
    let text = ui.fonts(|f| f.layout_job(job));
    ui.painter()
        .galley(pos2(x, rect.center().y - text.size().y * 0.5), text, ink);
    if on {
        Icon::Check.paint(
            ui,
            Rect::from_center_size(rect.right_center() - vec2(17., 0.), Vec2::splat(15.)),
            color(t.accent),
            15.,
        );
    } else if !hint.is_empty() {
        ui.painter().text(
            rect.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            hint,
            sans(11.5),
            t.faint(),
        );
    }
    r.clicked()
}
/// Quiet caption that names a group of controls.
pub fn caption(ui: &mut Ui, t: &Theme, text: &str) {
    ui.add(Label::new(RichText::new(text).font(semi(12.)).color(t.muted())).selectable(false));
}
pub fn hairline(ui: &mut Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, t.hairline()),
    );
}
pub fn popup_frame(t: &Theme) -> Frame {
    Frame::new()
        .fill(t.raised())
        .stroke(Stroke::new(
            1.0_f32,
            mix(t.paper, t.ink, if t.dark() { 0.16 } else { 0.1 }),
        ))
        .corner_radius(11)
        .shadow(Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(if t.dark() { 110 } else { 30 }),
        })
}
/// Menu that hangs from the right edge of the control that opened it.
pub fn popup(ui: &Ui, t: &Theme, id: Id, anchor: &Response, add: impl FnOnce(&mut Ui)) {
    if !ui.memory(|m| m.is_popup_open(id)) {
        return;
    }
    let shown = Area::new(id)
        .kind(UiKind::Popup)
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(anchor.rect.right_bottom() + vec2(0., 6.))
        .show(ui.ctx(), |ui| {
            popup_frame(t).inner_margin(6).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), add);
            });
        });
    if shown.response.clicked_elsewhere() && !anchor.clicked() {
        ui.memory_mut(|m| m.close_popup());
    }
}
