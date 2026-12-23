#[path = "interaction.rs"]
mod interaction;
#[path = "selection.rs"]
mod selection;
use crate::{
    document::{Document, Origin},
    icons::Icon,
    markdown::{Alignment, Block, Kind, Mark, Quote},
    media::{Media, MediaCache},
    syntax::Highlighter,
    theme::{Theme, color, mix},
    ui,
};
use eframe::egui::{
    style::ScrollAnimation,
    text::{CCursor, CCursorRange, LayoutJob},
    text_selection::LabelSelectionState,
    *,
};
pub use interaction::{Insert, Tools, boundary, extent, solid};
use std::{f32::consts::PI, ops::Range, sync::Arc};

// Two 26-point targets, separated from the table and the scroll bar.
const ROW_TOOLS_WIDTH: f32 = 6. + 26. * 2. + 12.;

/// Heading sizes relative to body text.
const SCALE: [f32; 6] = [2.1, 1.5, 1.25, 1.1, 1., 0.92];

pub fn byte_at(s: &str, ch: usize) -> usize {
    s.char_indices().nth(ch).map_or(s.len(), |(i, _)| i)
}
/// Distance from the top of a row to the baseline of `font`.
fn ascent(ctx: &Context, font: FontId) -> f32 {
    let size = font.size;
    ctx.fonts_mut(|f| f.layout_no_wrap("x".into(), font, Color32::WHITE))
        .rows
        .first()
        .and_then(|r| r.glyphs.first())
        .map_or(size * 0.8, |g| g.pos.y)
}
fn job(ctx: &Context, b: &Block, t: &Theme, text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let head = if let Kind::Heading(n) = b.kind {
        Some(n.clamp(1, 6) as usize)
    } else {
        None
    };
    let size = match (head, &b.kind) {
        (Some(n), _) => t.size * SCALE[n - 1] * t.heading_scale,
        (_, Kind::Cell { .. }) => t.size * 0.95,
        _ => t.size,
    };
    let line = match head {
        Some(n) if n <= 2 => size * 1.2,
        Some(_) => size * 1.3,
        None => size * t.leading,
    };
    let tracking = match head {
        Some(1) => -0.02,
        Some(2) => -0.015,
        Some(3) => -0.01,
        _ => 0.,
    } * size;
    // Serif display sizes read best at regular weight; small serif headings need the weight to stand out.
    let strong = match head {
        Some(n) => !t.serif || n >= 4,
        None => matches!(b.kind, Kind::Cell { header: true, .. }),
    };
    // TextEdit clips to the allocated row. Segoe UI in particular needs
    // more descent than the compact heading leading allows for g, j and y.
    let face = FontId::new(size, ui::face(t.serif, strong, false).0);
    let line = line.max(ctx.fonts_mut(|f| f.row_height(&face)));
    let ink = color(t.ink);
    // Rows hang glyphs from their top, so the smaller code face would ride high. A shorter, centred
    // line box drops it onto the text baseline and keeps its background snug.
    let code_line = b.spans.iter().any(|s| s.mark.code).then(|| {
        let body = ascent(ctx, face);
        let mono = ascent(ctx, FontId::new(size * 0.87, FontFamily::Monospace));
        (line - 2. * (body - mono)).clamp(size * 0.9, line)
    });
    let base = |m: &Mark| {
        let (family, slant) = if m.code {
            (FontFamily::Monospace, m.italic)
        } else {
            ui::face(t.serif, m.bold || strong, m.italic)
        };
        let c = if m.link.is_some() || m.note {
            color(t.accent)
        } else if m.strike {
            t.muted()
        } else {
            ink
        };
        let scale = if m.code {
            0.87
        } else if m.note {
            0.72
        } else {
            1.
        };
        TextFormat {
            font_id: FontId::new(size * scale, family),
            extra_letter_spacing: tracking,
            color: c,
            background: if m.code {
                color(t.code)
            } else {
                Color32::TRANSPARENT
            },
            italics: slant,
            line_height: Some(code_line.filter(|_| m.code).unwrap_or(line)),
            // Zero-width strokes only mark the run. `decorate` draws the lines from the baseline,
            // because the built-in ones follow the line box and drift away under generous leading.
            underline: if m.link.is_some() {
                Stroke::new(0.0_f32, mix(t.paper, t.accent, 0.5))
            } else {
                Stroke::NONE
            },
            strikethrough: if m.strike {
                Stroke::new(0.0_f32, c)
            } else {
                Stroke::NONE
            },
            valign: if m.code {
                Align::Center
            } else if m.note {
                Align::TOP
            } else {
                Align::BOTTOM
            },
            ..Default::default()
        }
    };
    job.first_row_min_height = line;
    if text == b.text && !b.spans.is_empty() {
        for s in &b.spans {
            job.append(&text[s.shown.clone()], 0., base(&s.mark))
        }
    } else {
        job.append(text, 0., base(&Mark::default()))
    }
    job
}
#[derive(Clone, Copy)]
struct Wrap {
    left: bool,
    size: Vec2,
}

// Keep the text in a single galley so caret hit-testing and selection
// continue across the change of line width below the picture.
fn layout_paragraph(ui: &Ui, mut job: LayoutJob, width: f32, wrap: Option<Wrap>) -> Arc<Galley> {
    job.wrap.max_width = width;
    let Some(wrap) = wrap else {
        return ui.fonts_mut(|f| f.layout_job(job));
    };
    job.wrap.max_width = (width - wrap.size.x).max(1.);
    let mut gal = ui.fonts_mut(|f| f.layout_job(job));
    let g = Arc::make_mut(&mut gal);
    let count = g.rows.partition_point(|r| r.pos.y < wrap.size.y);
    if wrap.left {
        for r in &mut g.rows[..count] {
            r.pos.x += wrap.size.x;
        }
    }
    if count < g.rows.len() {
        let chars = g.rows[..count]
            .iter()
            .map(|r| r.char_count_including_newline())
            .sum();
        let mut tail = (*g.job).clone();
        let start = byte_at(&tail.text, chars);
        tail.text.drain(..start);
        for section in &mut tail.sections {
            section.byte_range = section.byte_range.start.saturating_sub(start)
                ..section.byte_range.end.saturating_sub(start);
        }
        tail.wrap.max_width = width;
        let rest = ui.fonts_mut(|f| f.layout_job(tail));
        let dy = g.rows[count].pos.y;
        g.rows.truncate(count);
        g.rows.extend(rest.rows.iter().cloned().map(|mut r| {
            r.pos.y += dy;
            r
        }));
    }
    g.rect.max = pos2(width, g.rows.last().map_or(0., |r| r.rect().bottom()));
    g.mesh_bounds = Rect::NOTHING;
    g.num_vertices = 0;
    g.num_indices = 0;
    for r in &g.rows {
        g.mesh_bounds |= r.visuals.mesh_bounds.translate(r.pos.to_vec2());
        g.num_vertices += r.visuals.mesh.vertices.len();
        g.num_indices += r.visuals.mesh.indices.len();
    }
    gal
}

fn decorate(painter: &Painter, gal: &Galley, origin: Pos2) {
    let marked = |s: Stroke| s.width == 0. && s.color != Color32::TRANSPARENT;
    let sections = &gal.job.sections;
    if !sections
        .iter()
        .any(|s| marked(s.format.underline) || marked(s.format.strikethrough))
    {
        return;
    }
    let draw = |run: Option<(usize, f32, f32, f32)>| {
        let Some((section, from, to, baseline)) = run else {
            return;
        };
        let f = &sections[section].format;
        let size = f.font_id.size;
        for (stroke, dy) in [
            (f.underline, (size * 0.15).max(2.)),
            (f.strikethrough, -size * 0.27),
        ] {
            if marked(stroke) {
                painter.hline(
                    origin.x + from..=origin.x + to,
                    (origin.y + baseline + dy).round() + 0.5,
                    Stroke::new((size / 15.).clamp(1., 2.), stroke.color),
                );
            }
        }
    };
    let mut byte_offset = 0;
    let mut section = 0;
    for row in &gal.rows {
        let mut run: Option<(usize, f32, f32, f32)> = None;
        for g in &row.glyphs {
            while section + 1 < sections.len() && byte_offset >= sections[section].byte_range.end {
                section += 1;
            }
            let pos = row.pos + g.pos.to_vec2();
            let end = pos.x + g.advance_width;
            match &mut run {
                Some((current, _, to, _)) if *current == section => *to = end,
                _ => {
                    draw(run.take());
                    let f = &sections[section].format;
                    if marked(f.underline) || marked(f.strikethrough) {
                        run = Some((section, pos.x, end, pos.y));
                    }
                }
            }
            byte_offset += g.chr.len_utf8();
        }
        draw(run);
        byte_offset += usize::from(row.ends_with_newline);
    }
}
/// Split sections so that every find hit inside the block gets a background.
fn mark_hits(
    j: &mut LayoutJob,
    b: &Block,
    hits: &[Range<usize>],
    current: Option<usize>,
    t: &Theme,
) {
    let (Some(a), Some(z)) = (b.spans.first(), b.spans.last()) else {
        return;
    };
    let from = hits.partition_point(|h| h.end <= a.src.start);
    if from == hits.len() || hits[from].start >= z.src.end || j.sections.len() != b.spans.len() {
        return;
    }
    let mut out = Vec::with_capacity(j.sections.len() + 4);
    for (s, section) in b.spans.iter().zip(&j.sections) {
        let mut at = s.shown.start;
        let mut push = |r: Range<usize>, fill: Option<Color32>| {
            if r.is_empty() {
                return;
            }
            let mut part = section.clone();
            part.byte_range = r;
            if let Some(fill) = fill {
                part.format.background = fill;
            }
            out.push(part);
        };
        let exact = s.src.len() == s.shown.len();
        let mut k = hits.partition_point(|h| h.end <= s.src.start);
        while !s.mark.math && s.mark.image.is_none() && k < hits.len() && hits[k].start < s.src.end
        {
            let (lo, hi) = if exact {
                (
                    s.shown.start + hits[k].start.max(s.src.start) - s.src.start,
                    s.shown.start + hits[k].end.min(s.src.end) - s.src.start,
                )
            } else {
                (s.shown.start, s.shown.end)
            };
            if b.text.is_char_boundary(lo) && b.text.is_char_boundary(hi) && lo >= at {
                push(at..lo, None);
                push(
                    lo..hi,
                    Some(if current == Some(k) {
                        mix(t.paper, t.accent, 0.55)
                    } else {
                        mix(t.paper, t.accent, 0.22)
                    }),
                );
                at = hi;
            }
            k += 1;
        }
        push(at..s.shown.end, None);
        if s.shown.is_empty() {
            out.push(section.clone());
        }
    }
    j.sections = out;
}
// A document row includes extra leading. Fit the caret to the adjacent
// font's ascent and descent instead of filling the space between lines.
fn caret_rect(galley: &Galley, cursor: CCursor) -> Rect {
    let pos = galley.layout_from_cursor(cursor);
    let mut rect = galley.pos_from_layout_cursor(&pos);
    if let Some(row) = galley.rows.get(pos.row)
        && let Some(glyph) = row.glyphs.get(pos.column.saturating_sub(1))
    {
        rect.min.y = row.pos.y + glyph.pos.y - glyph.font_ascent;
        rect.max.y = rect.min.y + glyph.font_height;
    }
    rect
}

pub fn document_edit(ui: &mut Ui, edit: TextEdit<'_>) -> text_edit::TextEditOutput {
    let style = ui.visuals().text_cursor.clone();
    ui.visuals_mut().text_cursor.stroke = Stroke::NONE;
    ui.visuals_mut().text_cursor.blink = false;
    let out = edit.show(ui);
    ui.visuals_mut().text_cursor = style;
    if out.response.has_focus()
        && ui.input(|i| i.focused)
        && let Some(range) = out.cursor_range
    {
        let now = ui.input(|i| i.time);
        let id = out.response.id.with("caret-blink");
        let reset = out.response.changed() || out.response.gained_focus();
        let elapsed = ui.data_mut(|data| {
            let last = data.get_temp_mut_or_insert_with(id, || (range.primary, now));
            if last.0 != range.primary || reset {
                *last = (range.primary, now);
            }
            now - last.1
        });
        let origin = out.galley_pos.to_vec2() - vec2(out.galley.rect.left(), 0.);
        let rect = caret_rect(&out.galley, range.primary).translate(origin);
        text_selection::visuals::paint_text_cursor(
            ui,
            &ui.painter_at(out.text_clip_rect.expand(1.)),
            rect,
            elapsed,
        );
    }
    out
}

pub fn cursor(ctx: &Context, id: Id, from: usize, to: usize) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(from),
        CCursor::new(to),
    )));
    TextEdit::store_state(ctx, id, state);
    ctx.memory_mut(|m| m.request_focus(id));
}
#[derive(Clone, Copy, PartialEq)]
pub enum Jump {
    /// Scroll only as far as needed, for typing and formatting.
    Near,
    /// Section navigation.
    Top,
    /// Find results.
    Center,
}
#[derive(Clone, Copy)]
pub enum ObjectAction {
    Edit,
    Delete,
    Duplicate,
    Table(crate::tables::Action),
    Insert(usize, Insert),
    Navigate(usize),
    Copy(bool),
    Clear,
    Cut,
    Paste,
    Align(crate::pdf::FieldAlign),
    Wrap,
    Prefix(&'static str),
    Indent(bool),
    QuoteType(&'static str),
    SelectTable,
    ToggleToc,
}
#[derive(Default)]
pub struct Reading {
    pub tools: Tools,
    pub active: Option<usize>,
    pub selection: Option<Range<usize>>,
    pub caret: usize,
    pub edit_id: Option<Id>,
    pub object_action: Option<(usize, ObjectAction)>,
    pub cell_spaces: Option<(usize, usize)>,
    blocks: selection::DocumentSelection,
    selection_drag: Option<Id>,
    selected_rows: Range<usize>,
    pub first_line: bool,
    pub last_line: bool,
    pub at_start: bool,
    /// Every find hit as a source range, in order.
    pub hits: Arc<Vec<Range<usize>>>,
    pub hit: Option<usize>,
    pub jump: Option<(usize, Jump, u8)>,
    pub first: usize,
    pub focus_caret: Option<(usize, usize)>,
    pub focus_visible: bool,
    pub heights: Vec<f32>,
}
impl Reading {
    pub fn set_cursor(&mut self, b: &Block, source: &str, cursor: CCursorRange) {
        let [a, z] = cursor.sorted_cursors();
        let start = b.location(source, byte_at(&b.text, a.index), false);
        self.caret = start;
        self.selection = (!cursor.is_empty())
            .then(|| start..b.location(source, byte_at(&b.text, z.index), true));
    }
    pub fn switch_mode(&mut self, reading: bool) {
        self.clear_blocks();
        self.tools.reset();
        self.active = None;
        self.selection = None;
        self.jump = None;
        self.focus_caret = None;
        self.focus_visible = !reading;
    }

    // Focus a line in the existing viewport. The old caret can be pages away,
    // and even the first visible paragraph can start well above the viewport.
    pub fn focus_in_view(&mut self, ui: &Ui, out: &text_edit::TextEditOutput) {
        if !self.focus_visible {
            return;
        }
        let visible = ui.clip_rect().intersect(out.response.rect);
        if visible.height() < 8. || visible.width() <= 0. {
            return;
        }
        let p = pos2(
            out.galley_pos.x,
            visible.top() + (visible.height() * 0.5).min(20.),
        );
        let at = out.galley.cursor_from_pos(p - out.galley_pos).index;
        cursor(ui.ctx(), out.response.id, at, at);
        self.focus_visible = false;
        ui.request_repaint();
    }

    pub fn track_selection(&mut self, response: &Response) {
        if response.is_pointer_button_down_on() {
            self.selection_drag = Some(response.id);
        }
    }

    pub fn selecting(&self, ctx: &Context) -> bool {
        (self.dragging_blocks()
            || self.tools.drag.is_some() && self.tools.cells.is_some()
            || self
                .selection_drag
                .is_some_and(|id| ctx.is_being_dragged(id)))
            && ctx.input(|i| i.pointer.primary_down())
    }

    pub fn scroll_selection(&self, ui: &Ui) {
        if !self.selecting(ui.ctx()) {
            return;
        }
        let Some(pointer) = ui.ctx().pointer_interact_pos() else {
            return;
        };
        // ScrollArea ignores wheel input during a widget drag. Replace the
        // text widget's automatic caret reveal too, so it can't fight the wheel.
        let clip = ui.clip_rect();
        ui.scroll_to_rect_animation(clip, None, ScrollAnimation::none());
        let delta = ui.input(|input| {
            let wheel = input.smooth_scroll_delta().y;
            if wheel != 0. {
                return wheel;
            }
            let edge = 24_f32.min(clip.height() * 0.5);
            let above = (clip.top() + edge - pointer.y).max(0.);
            let below = (pointer.y - clip.bottom() + edge).max(0.);
            (above - below).clamp(-64., 64.) * 16. * input.stable_dt.min(0.05)
        });
        let content = ui.min_rect();
        if delta > 0. && content.top() < clip.top()
            || delta < 0. && content.bottom() > clip.bottom()
        {
            ui.scroll_with_delta_animation(vec2(0., delta), ScrollAnimation::none());
        }
    }

    pub fn go(&mut self, row: usize, how: Jump) {
        // Unmeasured rows above the target shift it; repeat until the layout settles.
        self.jump = Some((row, how, if how == Jump::Near { 1 } else { 3 }));
    }
    pub fn current_hit(&self) -> Option<&Range<usize>> {
        self.hit.and_then(|i| self.hits.get(i))
    }
}
fn callout(q: Quote, t: &Theme, et: bool) -> (Icon, &'static str, Color32) {
    let (icon, name, light, night) = match q {
        Quote::Tip => (
            Icon::Lightbulb,
            if et { "Vihje" } else { "Tip" },
            [22, 122, 84],
            [104, 211, 160],
        ),
        Quote::Important => (
            Icon::MessageSquareWarning,
            if et { "Oluline" } else { "Important" },
            [124, 77, 214],
            [186, 156, 255],
        ),
        Quote::Warning => (
            Icon::TriangleAlert,
            if et { "Hoiatus" } else { "Warning" },
            [166, 104, 0],
            [236, 182, 84],
        ),
        Quote::Caution => (
            Icon::OctagonAlert,
            if et { "Ettevaatust" } else { "Caution" },
            [200, 54, 54],
            [255, 128, 118],
        ),
        _ => (
            Icon::Info,
            if et { "Märkus" } else { "Note" },
            [36, 104, 214],
            [116, 172, 255],
        ),
    };
    (icon, name, color(if t.dark() { night } else { light }))
}
fn arc(c: Pos2, r: f32, from: f32, to: f32) -> impl Iterator<Item = Pos2> {
    (0..=6).map(move |i| {
        let a = from + (to - from) * i as f32 / 6.;
        c + r * vec2(a.cos(), a.sin())
    })
}
/// One slice of a rounded, outlined panel whose rows are laid out (and skipped) independently.
fn slice(rect: Rect, first: bool, last: bool, radius: f32, fill: Color32, edge: Stroke) -> Shape {
    let top = if first { radius as u8 } else { 0 };
    let bottom = if last { radius as u8 } else { 0 };
    let corners = CornerRadius {
        nw: top,
        ne: top,
        sw: bottom,
        se: bottom,
    };
    let mut shapes = vec![Shape::rect_filled(rect, corners, fill)];
    if edge.is_empty() {
        return shapes.remove(0);
    }
    let r = rect.shrink(0.5);
    let (l, rt, tp, bt) = (r.left(), r.right(), r.top(), r.bottom());
    match (first, last) {
        (true, true) => shapes.push(Shape::rect_stroke(rect, corners, edge, StrokeKind::Inside)),
        (true, false) => shapes.push(Shape::line(
            std::iter::once(pos2(l, bt))
                .chain(arc(pos2(l + radius, tp + radius), radius, PI, 1.5 * PI))
                .chain(arc(
                    pos2(rt - radius, tp + radius),
                    radius,
                    1.5 * PI,
                    2. * PI,
                ))
                .chain([pos2(rt, bt)])
                .collect(),
            edge,
        )),
        (false, true) => shapes.push(Shape::line(
            std::iter::once(pos2(l, tp))
                .chain(arc(pos2(l + radius, bt - radius), radius, PI, 0.5 * PI))
                .chain(arc(pos2(rt - radius, bt - radius), radius, 0.5 * PI, 0.))
                .chain([pos2(rt, tp)])
                .collect(),
            edge,
        )),
        (false, false) => {
            shapes.push(Shape::line_segment([pos2(l, tp), pos2(l, bt)], edge));
            shapes.push(Shape::line_segment([pos2(rt, tp), pos2(rt, bt)], edge));
        }
    }
    Shape::Vec(shapes)
}
pub fn decode(path: &str) -> String {
    let mut out = Vec::with_capacity(path.len());
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = path.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.into())
}
pub struct Page<'a> {
    pub rows: &'a [Block],
    pub doc: &'a Document,
    pub t: &'a Theme,
    pub media: &'a mut MediaCache,
    pub syntax: &'a mut Highlighter,
    pub state: &'a mut Reading,
    pub readonly: bool,
    pub specimen: bool,
    pub et: bool,
    pub change: Option<String>,
    pub expression: Option<Block>,
}
impl Page<'_> {
    fn cell(&self, i: usize) -> Option<usize> {
        match self.rows.get(i)?.kind {
            Kind::Cell { ref table, .. } => Some(table.start),
            _ => None,
        }
    }
    fn listed(b: &Block) -> bool {
        b.indent > 0 && !matches!(b.kind, Kind::Cell { .. })
    }
    /// Space above a block. Margins collapse; a heading holds on to what follows it.
    fn gap(&self, i: usize) -> f32 {
        let s = self.t.spacing;
        let b = &self.rows[i];
        if i == 0 {
            return 0.;
        }
        let prev = &self.rows[i - 1];
        if self.cell(i).is_some() && self.cell(i) == self.cell(i - 1) {
            return 0.;
        }
        if b.group != 0 && b.group == prev.group {
            return 0.;
        }
        let margin = |b: &Block, above: bool| match b.kind {
            Kind::Heading(n) if above => {
                s * [2.6, 2.5, 2., 1.8, 1.6, 1.6][n.clamp(1, 6) as usize - 1]
            }
            Kind::Heading(n) => s * [1.15, 0.85, 0.7, 0.6, 0.6, 0.6][n.clamp(1, 6) as usize - 1],
            Kind::Rule => s * 2.2,
            Kind::Body if b.group == 0 => s * 1.15,
            _ => s * 1.5,
        };
        if matches!(prev.kind, Kind::Heading(_)) && !matches!(b.kind, Kind::Heading(_)) {
            return margin(prev, false);
        }
        if Self::listed(b) && Self::listed(prev) && b.group == prev.group {
            return if matches!(b.kind, Kind::Body) && matches!(prev.kind, Kind::Body) {
                s * 0.42
            } else {
                s * 0.8
            };
        }
        margin(prev, false).max(margin(b, true))
    }
    fn estimate(&self, i: usize, width: f32) -> f32 {
        let t = self.t;
        let b = &self.rows[i];
        let body = t.size * t.leading;
        self.gap(i)
            + match b.kind {
                Kind::Heading(n) => {
                    t.size * SCALE[n.clamp(1, 6) as usize - 1] * t.heading_scale * 1.25
                }
                Kind::Code(_) => {
                    (b.text.lines().count().max(1) as f32 * t.size * 1.35 + 26.).min(4000.)
                }
                Kind::Rule => 1.,
                Kind::Image(_) | Kind::Math(true) => 120.,
                Kind::Cell { .. } => body + 16.,
                _ => {
                    let per_line = (width / (t.size * 0.5)).max(10.);
                    (body * (b.text.len() as f32 / per_line).ceil().max(1.)).min(2500.)
                }
            }
    }
    pub fn render(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.spacing_mut().item_spacing.y = 0.;
        self.begin_tools();
        self.begin_selection(ui);
        if self.rows.is_empty() {
            self.blank(ui);
            return;
        }
        if !self.readonly
            || !ui
                .ctx()
                .plugin::<LabelSelectionState>()
                .lock()
                .has_selection()
        {
            self.state.selected_rows = 0..0;
        }
        let mut i = 0;
        self.state.heights.resize(self.rows.len(), 0.);
        let clip = ui.clip_rect();
        let mut first = false;
        let mut skipped = 0.;
        let mut weights: Option<(Range<usize>, Vec<f32>)> = None;
        while i < self.rows.len() {
            let mut end = i + 1;
            if self.cell(i).is_some() {
                while end < self.rows.len()
                    && !matches!(self.rows[end - 1].kind, Kind::Cell { last: true, .. })
                    && self.cell(end).is_some()
                {
                    end += 1
                }
            }
            let picture = matches!(self.rows[i].kind, Kind::Image(_)).then(|| {
                crate::pictures::Placement::at(&self.doc.text, self.rows[i].range.start).0
            });
            let flow = picture.is_some_and(|p| p.wrap)
                && self.rows.get(i + 1).is_some_and(|next| {
                    matches!(next.kind, Kind::Body)
                        && next.quote.is_none()
                        && next.indent == 0
                        && !next.text.is_empty()
                        && !next
                            .spans
                            .iter()
                            .any(|s| s.mark.image.is_some() || s.mark.math)
                });
            if flow {
                end = i + 2;
            }
            let y = ui.cursor().top() + skipped;
            let h = self.state.heights[i];
            let jump = self
                .state
                .jump
                .filter(|(target, ..)| (i..end).contains(target));
            if !first && y + h.max(t.size * t.leading) > clip.top() + 44. {
                self.state.first = i;
                first = true
            }
            let selected = &self.state.selected_rows;
            if jump.is_none()
                && !(i < selected.end && selected.start < end)
                && self.state.active.is_none_or(|a| !(i..end).contains(&a))
                && (y > clip.bottom() + 200. || h > 0. && y + h < clip.top() - 200.)
            {
                skipped += if h > 0. {
                    h
                } else {
                    self.estimate(i, ui.available_width())
                };
                i = end;
                continue;
            }
            if skipped > 0. {
                ui.add_space(skipped);
                skipped = 0.;
            }
            let gap = self.gap(i);
            if let Some((_, how, left)) = jump {
                let line = Rect::from_min_size(
                    pos2(ui.cursor().left(), y + gap),
                    vec2(ui.available_width(), t.size * t.leading),
                );
                match how {
                    Jump::Near => ui.scroll_to_rect(line.expand2(vec2(0., 48.)), None),
                    Jump::Top => ui.scroll_to_rect_animation(
                        line.translate(vec2(0., -26.)),
                        Some(Align::TOP),
                        ScrollAnimation::none(),
                    ),
                    Jump::Center => ui.scroll_to_rect_animation(
                        line,
                        Some(Align::Center),
                        ScrollAnimation::none(),
                    ),
                }
                self.state.jump = (left > 1).then(|| (jump.unwrap().0, how, left - 1));
                ui.ctx().request_repaint();
            }
            if i == 0 {
                self.gap_line(ui, i, y - 14., 22.);
            } else if gap > 0. {
                self.gap_line(ui, i, y + gap * 0.5, gap);
            }
            ui.add_space(gap);
            let block_top = ui.cursor().min;
            if self.cell(i).is_some() {
                if weights.as_ref().is_none_or(|(r, _)| !r.contains(&i)) {
                    weights = Some(self.columns(i, end - i));
                }
                self.table_row(ui, i, end, &weights.as_ref().unwrap().1);
            } else if let Some(p) = picture {
                self.picture(ui, i, p, flow);
            } else if self.rows[i].quote.is_some() {
                self.quoted(ui, i);
            } else {
                self.item(ui, i);
            }
            let b = &self.rows[i];
            if !matches!(b.kind, Kind::Cell { .. } | Kind::Image(_))
                && (solid(b)
                    || matches!(b.kind, Kind::Heading(_))
                    || b.indent > 0
                    || b.quote.is_some())
            {
                let mut rect =
                    Rect::from_min_max(block_top, pos2(ui.max_rect().right(), ui.cursor().top()));
                if matches!(b.kind, Kind::Rule) {
                    rect = rect.expand2(vec2(0., 6.));
                }
                self.hit(i, rect);
            }
            self.state.heights[i] = (ui.cursor().top() - y).max(1.);
            i = end;
        }
        if skipped > 0. {
            ui.add_space(skipped);
        }
        self.gap_line(ui, self.rows.len(), ui.cursor().top() + 15., 22.);
        self.finish_tools(ui);
        self.finish_selection(ui);
    }

    fn checkbox_glyphs(&mut self, ui: &mut Ui, i: usize, gal: &Galley, origin: Pos2) {
        let b = &self.rows[i];
        if !b.text.contains(['☐', '☒', '☑']) || gal.text() != b.text {
            return;
        }
        let mut byte = 0;
        for row in &gal.rows {
            for g in &row.glyphs {
                if matches!(g.chr, '☐' | '☒' | '☑')
                    && let Some(s) = b.spans.iter().find(|s| s.shown.contains(&byte))
                    && !s.mark.code
                    && !s.mark.math
                    && s.mark.link.is_none()
                {
                    let start = b.location(&self.doc.text, byte, false);
                    let end = start + g.chr.len_utf8();
                    if self.doc.text.get(start..end) == Some(&b.text[byte..byte + g.chr.len_utf8()])
                    {
                        let rect = g
                            .logical_rect()
                            .translate(origin.to_vec2() + row.pos.to_vec2())
                            .expand(1.);
                        let r = ui.interact(
                            rect,
                            ui.id().with(("check", i, byte)),
                            if self.readonly {
                                Sense::hover()
                            } else {
                                Sense::click()
                            },
                        );
                        let checked = g.chr != '☐';
                        let mark = Rect::from_center_size(
                            rect.center(),
                            Vec2::splat(rect.width().clamp(12., 17.)),
                        );
                        if checked {
                            ui.painter().rect_filled(mark, 3., color(self.t.accent));
                            Icon::Check.paint(ui, mark, self.t.on_accent(), mark.width() - 1.);
                        } else if r.hovered() && !self.readonly {
                            ui.painter().rect_stroke(
                                mark,
                                3.,
                                Stroke::new(1.3_f32, color(self.t.accent)),
                                StrokeKind::Inside,
                            );
                        }
                        if r.hovered() && !self.readonly {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        r.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::Checkbox,
                                !self.readonly,
                                checked,
                                &b.text,
                            )
                        });
                        if r.clicked() {
                            let mut next = self.doc.text.to_string();
                            next.replace_range(start..end, if checked { "☐" } else { "☒" });
                            self.change = Some(next);
                        }
                    }
                }
                byte += g.chr.len_utf8();
            }
            byte += usize::from(row.ends_with_newline);
        }
    }
    fn blank(&mut self, ui: &mut Ui) {
        let t = self.t;
        let font = FontId::new(t.size, t.family());
        if self.readonly {
            ui.label(
                RichText::new(if self.et {
                    "See dokument on tühi."
                } else {
                    "This document is empty."
                })
                .font(font)
                .color(t.faint()),
            );
            return;
        }
        let mut s = String::new();
        let r = document_edit(
            ui,
            TextEdit::multiline(&mut s)
                .frame(Frame::NONE)
                .margin(Vec2::ZERO)
                .desired_rows(1)
                .desired_width(f32::INFINITY)
                .font(font.clone())
                .hint_text(
                    RichText::new(if self.et {
                        "Alusta kirjutamist…"
                    } else {
                        "Start writing…"
                    })
                    .font(font)
                    .color(t.faint()),
                ),
        )
        .response;
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        if r.changed() {
            self.state.active = Some(0);
            self.state.focus_caret = Some((0, s.chars().count()));
            // The first visible line can follow numbering or print settings.
            if let Some((_, end)) = crate::pdf::front_matter(&self.doc.text) {
                let mut text = self.doc.text.to_string();
                if end == text.len() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&s);
                self.change = Some(text);
            } else {
                self.change = Some(s);
            }
        }
    }
    /// Table extent and relative column widths, from the longest cell of each column.
    fn columns(&self, i: usize, n: usize) -> (Range<usize>, Vec<f32>) {
        let table = self.cell(i).unwrap();
        let mut start = i;
        while start > 0 && self.cell(start - 1) == Some(table) {
            start -= 1;
        }
        let mut end = i + 1;
        while self.cell(end) == Some(table) {
            end += 1;
        }
        let mut longest = vec![0usize; n.max(1)];
        let mut column = 0;
        for b in &self.rows[start..end] {
            if column < longest.len() {
                let length = b
                    .spans
                    .iter()
                    .map(|span| {
                        // Budget room for a thumbnail independently of the length of its alt text.
                        if span.mark.image.is_some() {
                            22
                        } else {
                            b.text[span.shown.clone()].chars().count()
                        }
                    })
                    .sum();
                longest[column] = longest[column].max(length);
            }
            column = if matches!(b.kind, Kind::Cell { last: true, .. }) {
                0
            } else {
                column + 1
            };
        }
        (
            start..end,
            longest
                .into_iter()
                .map(|c| c.clamp(5, 42) as f32 + 4.)
                .collect(),
        )
    }
    fn table_row(&mut self, ui: &mut Ui, i: usize, end: usize, weights: &[f32]) {
        let t = self.t;
        let header = matches!(self.rows[i].kind, Kind::Cell { header: true, .. });
        let first = i == 0 || self.cell(i - 1) != self.cell(i);
        let last = self.cell(end) != self.cell(i);
        // Keep the row actions outside the text, even in narrow windows. Reserve
        // their space before hover so that moving the mouse never reflows a cell.
        let mut width = ui.available_width();
        if !self.readonly {
            let right = ui.clip_rect().right() - ROW_TOOLS_WIDTH;
            width = width.min((right - ui.cursor().left()).max(1.));
        }
        let total: f32 = (i..end)
            .map(|ix| weights.get(ix - i).copied().unwrap_or(9.))
            .sum();
        // Text hangs from the top of its line box; shift the padding so it looks centred.
        let sag = (t.size * (t.leading - 1.25) * 0.5).clamp(0., 5.) as i8;
        let slot = ui.painter().add(Shape::Noop);
        let origin = ui.cursor().min;
        let mut edges = vec![origin.x];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for ix in i..end {
                let w = (width * weights.get(ix - i).copied().unwrap_or(9.) / total).floor();
                edges.push(edges.last().unwrap() + w);
                let padding = (w * 0.2).min(13.) as i8;
                ui.allocate_ui_with_layout(vec2(w, 0.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    Frame::new()
                        .inner_margin(Margin {
                            left: padding,
                            right: padding,
                            top: 7 + sag,
                            bottom: 8 - sag,
                        })
                        .show(ui, |ui| {
                            ui.set_width((w - 2. * f32::from(padding)).max(1.));
                            self.text(ui, ix);
                        });
                });
            }
        });
        let rect = Rect::from_min_max(origin, pos2(origin.x + width, ui.cursor().top()));
        let edge = Stroke::new(1.0_f32, color(t.line));
        let mut shapes = vec![slice(
            rect,
            first,
            last,
            9.,
            if header {
                color(t.code)
            } else {
                Color32::TRANSPARENT
            },
            edge,
        )];
        if !last {
            shapes.push(Shape::line_segment(
                [
                    pos2(rect.left() + 1., rect.bottom() - 0.5),
                    pos2(rect.right() - 1., rect.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, mix(t.paper, t.line, if header { 1. } else { 0.6 })),
            ));
        }
        *edges.last_mut().unwrap() = rect.right();
        self.cell_tools(ui, i, rect, &edges, &mut shapes);
        if !self.readonly && self.state.tools.cells.is_none() && !self.state.spanning() {
            self.row_tools(ui, i, rect, first && last, &mut shapes);
        }
        ui.painter().set(slot, Shape::Vec(shapes));
    }

    fn row_tools(&mut self, ui: &mut Ui, i: usize, row: Rect, only: bool, shapes: &mut Vec<Shape>) {
        use crate::tables::Action::{RemoveRow, RowAfter};
        let visible = row.intersect(ui.clip_rect());
        if visible.height() < 26. {
            return;
        }
        let center = pos2(row.right() + 19., visible.center().y);
        let add = Rect::from_center_size(center, Vec2::splat(26.));
        let remove = add.translate(vec2(26., 0.));
        if !ui.rect_contains_pointer(row.union(remove)) || self.state.selecting(ui.ctx()) {
            return;
        }
        let t = self.t;
        let l = |et, en| if self.et { et } else { en };
        for (rect, icon, tip, action) in [
            (
                add,
                Icon::Plus,
                l("Lisa rida alla", "Insert row below"),
                RowAfter,
            ),
            (
                remove,
                Icon::Minus,
                l("Kustuta rida", "Delete row"),
                RemoveRow,
            ),
        ] {
            let insert = icon == Icon::Plus;
            if only && !insert {
                continue;
            }
            let id = ui.id().with(("table-row", i, insert));
            let r = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
            let hot = r.hovered() || r.has_focus();
            let (fill, ink) = match (insert, hot) {
                (true, false) => (t.wash(), color(t.accent)),
                (true, true) => (color(t.accent), t.on_accent()),
                (false, false) => (t.hover(), t.muted()),
                (false, true) => {
                    let red = ui.visuals().error_fg_color;
                    (red.gamma_multiply(0.14), red)
                }
            };
            ui.painter().circle_filled(rect.center(), 11., fill);
            icon.paint(ui, rect, ink, 17.);
            if hot && insert {
                shapes.push(Shape::hline(
                    row.x_range(),
                    row.bottom() - 0.5,
                    Stroke::new(2.0_f32, color(t.accent)),
                ));
            } else if hot {
                shapes.push(Shape::rect_filled(row, 6., ink.gamma_multiply(0.10)));
            }
            if r.clicked() {
                self.state.object_action = Some((i, ObjectAction::Table(action)));
            }
            r.on_hover_text(tip);
        }
    }

    fn quoted(&mut self, ui: &mut Ui, i: usize) {
        let t = self.t;
        let b = &self.rows[i];
        let kind = b.quote.unwrap_or(Quote::Plain);
        let first = i == 0 || self.rows[i - 1].group != b.group;
        let last = self.rows.get(i + 1).is_none_or(|n| n.group != b.group);
        let slot = ui.painter().add(Shape::Noop);
        let origin = ui.cursor().min;
        let width = ui.available_width();
        ui.add_space(if first {
            13.
        } else if Self::listed(b) && Self::listed(&self.rows[i - 1]) {
            t.spacing * 0.42
        } else {
            t.spacing * 0.8
        });
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_space(18.);
            ui.vertical(|ui| {
                ui.set_width((width - 34.).max(40.));
                if first && kind != Quote::Plain {
                    let (icon, name, hue) = callout(kind, t, self.et);
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
                    icon.paint(
                        ui,
                        Rect::from_center_size(rect.left_center() + vec2(8., 0.), Vec2::splat(16.)),
                        hue,
                        16.,
                    );
                    ui.painter().text(
                        rect.left_center() + vec2(24., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        ui::semi(13.),
                        hue,
                    );
                    ui.add_space(5.);
                }
                self.item(ui, i);
            });
        });
        ui.add_space(if last {
            (13. - t.size * (t.leading - 1.25) * 0.5).max(7.)
        } else {
            0.
        });
        let rect = Rect::from_min_max(origin, pos2(origin.x + width, ui.cursor().top()));
        let shape = if kind == Quote::Plain {
            let bar = Rect::from_min_max(rect.min, pos2(rect.left() + 3., rect.bottom()));
            let panel = Rect::from_min_max(pos2(rect.left() + 3., rect.top()), rect.max);
            let (top, bottom) = (if first { 8 } else { 0 }, if last { 8 } else { 0 });
            Shape::Vec(vec![
                Shape::rect_filled(
                    panel,
                    CornerRadius {
                        nw: 0,
                        sw: 0,
                        ne: top,
                        se: bottom,
                    },
                    color(t.quote),
                ),
                Shape::rect_filled(bar, 0., mix(t.paper, t.accent, 0.6)),
            ])
        } else {
            let hue = callout(kind, t, self.et).2;
            slice(
                rect,
                first,
                last,
                10.,
                color(t.paper).lerp_to_gamma(hue, if t.dark() { 0.13 } else { 0.075 }),
                Stroke::NONE,
            )
        };
        ui.painter().set(slot, shape);
    }
    /// List geometry: marker gutter, nesting and the content beside it.
    fn item(&mut self, ui: &mut Ui, i: usize) {
        let b = &self.rows[i];
        let t = self.t;
        if !b.number.is_empty() {
            let number = job(ui.ctx(), b, t, &b.number);
            let gal = ui.fonts_mut(|f| f.layout_job(number));
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = t.size * 0.45;
                let (rect, _) = ui.allocate_exact_size(gal.size(), Sense::hover());
                ui.painter().galley(rect.min, gal, color(t.ink));
                ui.vertical(|ui| {
                    ui.set_width((width - rect.width() - t.size * 0.45).max(40.));
                    self.content(ui, i);
                });
            });
            return;
        }
        let marker = !b.prefix.is_empty() || b.task.is_some();
        let level = if matches!(b.kind, Kind::Cell { .. }) {
            0
        } else {
            b.indent
        };
        if level == 0 && !marker {
            return self.content(ui, i);
        }
        let step = (t.size * 1.55).round();
        let line = t.size * t.leading;
        // Markers sit on the first line's x-height, wherever the leading puts the rest of the row.
        let middle = ascent(ui.ctx(), FontId::new(t.size, t.family())) - t.size * 0.27;
        let quiet = mix(t.paper, t.ink, 0.5);
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let indent = level.saturating_sub(1) as f32 * step;
            let mut used = indent;
            ui.add_space(indent);
            if !marker {
                ui.add_space(step);
                used += step;
            } else if let Some((r, on)) = b.task.clone() {
                let (rect, response) = ui.allocate_exact_size(
                    vec2(step, line),
                    if self.readonly {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                );
                used += step;
                response.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Checkbox, !self.readonly, on, &b.text)
                });
                let side = (t.size * 0.94).round().clamp(14., 22.);
                let mark = Rect::from_min_size(
                    pos2(
                        rect.left() + 1.,
                        (rect.top() + middle - t.size * 0.06 - side * 0.5).round(),
                    ),
                    Vec2::splat(side),
                );
                if on {
                    ui.painter().rect_filled(mark, 5., color(t.accent));
                    ui.painter().add(Shape::line(
                        [(0.27, 0.52), (0.44, 0.69), (0.74, 0.33)]
                            .map(|(x, y)| mark.min + side * vec2(x, y))
                            .into(),
                        Stroke::new(side * 0.11, t.on_accent()),
                    ));
                } else {
                    ui.painter().rect_stroke(
                        mark,
                        5.,
                        Stroke::new(
                            1.5_f32,
                            if response.hovered() || response.has_focus() {
                                color(t.accent)
                            } else {
                                mix(t.paper, t.ink, 0.38)
                            },
                        ),
                        StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    let mut s = self.doc.text.to_string();
                    s.replace_range(r, if on { "[ ]" } else { "[x]" });
                    self.change = Some(s)
                }
            } else if b.prefix == "•" {
                let (rect, _) = ui.allocate_exact_size(vec2(step, line), Sense::hover());
                used += step;
                let c = pos2(rect.left() + t.size * 0.5, rect.top() + middle);
                let r = t.size * 0.135;
                match level {
                    0 | 1 => ui.painter().circle_filled(c, r, quiet),
                    2 => ui
                        .painter()
                        .circle_stroke(c, r, Stroke::new(1.2_f32, quiet)),
                    _ => ui.painter().rect_filled(
                        Rect::from_center_size(c, Vec2::splat(r * 1.8)),
                        1.,
                        quiet,
                    ),
                };
            } else {
                // Ordered items and footnotes. Long labels widen their own gutter.
                let note = b.prefix.starts_with('[');
                let label = b.prefix.trim_matches(['[', ']']);
                let font = FontId::new(if note { t.size * 0.8 } else { t.size }, t.family());
                let text = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    font,
                    if note { color(t.accent) } else { quiet },
                );
                let w = step.max(text.size().x + t.size * 0.55);
                let (rect, _) = ui.allocate_exact_size(vec2(w, line), Sense::hover());
                used += w;
                // Same face and row top as the text beside it, so the baselines agree.
                ui.painter().galley(
                    pos2(
                        rect.right() - t.size * 0.45 - text.size().x,
                        rect.top() + if note { t.size * 0.16 } else { 0. },
                    ),
                    text,
                    quiet,
                );
            }
            ui.vertical(|ui| {
                ui.set_width((width - used).max(40.));
                self.content(ui, i);
            });
        });
    }
    fn content(&mut self, ui: &mut Ui, i: usize) {
        let b = &self.rows[i];
        let t = self.t;
        match &b.kind {
            Kind::Toc => self.toc(ui, i),
            Kind::PageBreak => {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
                let text = if self.et {
                    "Leheküljepiir"
                } else {
                    "Page break"
                };
                let label = ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    ui::semi(12.),
                    t.muted(),
                );
                for (a, z) in [
                    (rect.left(), label.left() - 12.),
                    (label.right() + 12., rect.right()),
                ] {
                    ui.painter().extend(Shape::dashed_line(
                        &[pos2(a, rect.center().y), pos2(z, rect.center().y)],
                        Stroke::new(1.0_f32, t.faint()),
                        4.,
                        4.,
                    ));
                }
            }
            Kind::Rule => {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
                ui.painter().hline(
                    rect.x_range(),
                    rect.center().y,
                    Stroke::new(1.0_f32, color(t.line)),
                );
            }
            Kind::Image(path) => {
                if let Some(media) = self.image_media(path) {
                    ui.vertical_centered(|ui| self.media.display(ui, media, t, &b.text));
                } else {
                    self.linked_image(ui, &b.text, path);
                }
            }
            Kind::Math(display) => {
                let r = ui
                    .vertical_centered(|ui| {
                        self.media
                            .display(ui, Media::Formula(b.text.clone(), *display), t, &b.text)
                    })
                    .inner;
                if !self.readonly && r.on_hover_cursor(CursorIcon::PointingHand).double_clicked() {
                    self.expression = Some(b.clone())
                }
            }
            Kind::Code(lang) => self.code(ui, i, lang),
            _ => self.text(ui, i),
        }
    }
    fn picture(&mut self, ui: &mut Ui, i: usize, p: crate::pictures::Placement, flow: bool) {
        use crate::pdf::FieldAlign;
        let Kind::Image(path) = &self.rows[i].kind else {
            return;
        };
        let texture = self
            .image_media(path)
            .and_then(|m| self.media.texture(ui, m, self.t))
            .and_then(Result::ok);
        let Some((id, size)) = texture else {
            let start = ui.cursor().min;
            self.item(ui, i);
            self.hit(
                i,
                Rect::from_min_max(start, pos2(ui.max_rect().right(), ui.cursor().top())),
            );
            if flow {
                self.text(ui, i + 1);
            }
            return;
        };
        let width = ui.available_width().max(1.);
        let start = ui.cursor().min;
        let resize_id = ui.id().with(("resize-image", i));
        let at = self.rows[i].range.start;
        let resizable = !self.readonly && (at == 0 || self.doc.text[..at].ends_with('\n'));
        // Preview against the original source until release, so one drag is one undo.
        let resizing = resizable
            && (ui.ctx().is_being_dragged(resize_id)
                || ui.ctx().drag_stopped_id() == Some(resize_id));
        let mut preview = p;
        if resizing && let Some(pos) = ui.ctx().pointer_interact_pos() {
            preview.width = p.drag_width((pos.x - start.x) / width);
        }
        let w = if preview.width == 0 {
            size.x.min(width)
        } else {
            width * f32::from(preview.width) / 100.
        };
        let size = size * (w / size.x);
        let dx = match p.side {
            FieldAlign::Left => 0.,
            FieldAlign::Center => (width - w) * 0.5,
            FieldAlign::Right => width - w,
        };
        let rect = Rect::from_min_size(start + vec2(dx, 0.), size);
        self.hit(i, rect);
        if flow && width - w >= 120. {
            self.text_flow(
                ui,
                i + 1,
                Some(Wrap {
                    left: p.side == FieldAlign::Left,
                    size: size + vec2(16., 6.),
                }),
            );
            ui.add_space((rect.bottom() - ui.cursor().top()).max(0.));
        } else {
            ui.add_space(size.y);
            if flow {
                ui.add_space(self.t.spacing);
                self.text(ui, i + 1);
            }
        }
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        if !self.readonly {
            let r = ui
                .interact(rect, ui.id().with(("picture", i, path)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resizing {
                self.state.clear_blocks();
                self.state.tools.show = false;
            }
            if r.clicked() || resizing {
                r.request_focus();
                self.state.active = Some(i);
                self.state.caret = at;
                self.state.edit_id = Some(r.id);
                self.state.focus_caret = None;
                self.state.selection = None;
            }
            if r.double_clicked() {
                self.state.object_action = Some((i, ObjectAction::Edit));
            }
            let selected =
                self.state.tools.target == Some(i) || r.has_focus() && self.state.active == Some(i);
            let accent = color(self.t.accent);
            if selected || resizing {
                ui.painter().rect_stroke(
                    rect,
                    2.,
                    Stroke::new(2.0_f32, accent),
                    StrokeKind::Outside,
                );
            }
            if resizable {
                let left = p.side == FieldAlign::Right;
                let corner = if left {
                    rect.left_bottom()
                } else {
                    rect.right_bottom()
                };
                let handle = Rect::from_center_size(corner, Vec2::splat(22.));
                let grip = ui
                    .interact(handle, resize_id, Sense::click_and_drag())
                    .on_hover_and_drag_cursor(if left {
                        CursorIcon::ResizeNeSw
                    } else {
                        CursorIcon::ResizeNwSe
                    });
                if selected || r.hovered() || grip.hovered() || resizing {
                    let painter = ui.painter();
                    painter.circle(
                        corner,
                        6.,
                        accent,
                        Stroke::new(2.0_f32, color(self.t.paper)),
                    );
                    if resizing {
                        let badge = Rect::from_center_size(rect.center(), vec2(56., 26.));
                        painter.rect_filled(badge, 8., accent);
                        painter.text(
                            badge.center(),
                            Align2::CENTER_CENTER,
                            format!("{}%", preview.width),
                            ui::semi(13.),
                            self.t.on_accent(),
                        );
                    }
                }
                if grip.drag_stopped_by(PointerButton::Primary) && preview != p {
                    self.change = Some(preview.apply(&self.doc.text, at));
                }
                grip.on_hover_text(if self.et {
                    "Lohista pildi suuruse muutmiseks"
                } else {
                    "Drag to resize image"
                });
            }
            r.on_hover_text(if self.et {
                "Topeltklõps avab pildi sätted · Del kustutab pildi"
            } else {
                "Double-click for image settings · Del removes the image"
            });
        }
    }
    fn image_media(&self, path: &str) -> Option<Media> {
        if self.specimen && path == "mardiq-mark.svg" {
            return Some(Media::Specimen);
        }
        if path.contains("://") {
            return None;
        }
        match &self.doc.origin {
            Origin::File(p) => p.parent().map(|dir| Media::File(dir.join(decode(path)))),
            Origin::Host { id, .. } => Some(Media::Hosted(id.clone(), path.to_owned())),
            _ => None,
        }
    }
    /// Images that are not loaded from disk stay a labelled link instead of a broken frame.
    fn linked_image(&mut self, ui: &mut Ui, alt: &str, path: &str) {
        let t = self.t;
        let web = path.starts_with("https://") || path.starts_with("http://");
        let label = if alt.is_empty() { path } else { alt };
        let text = ui
            .painter()
            .layout_no_wrap(label.to_owned(), ui::sans(13.), t.muted());
        let (rect, r) = ui.allocate_exact_size(
            vec2((text.size().x + 46.).min(ui.available_width()), 34.),
            if web { Sense::click() } else { Sense::hover() },
        );
        ui.painter().rect_filled(rect, 8., color(t.code));
        Icon::Image.paint(
            ui,
            Rect::from_center_size(rect.left_center() + vec2(18., 0.), Vec2::splat(16.)),
            t.muted(),
            16.,
        );
        ui.painter()
            .with_clip_rect(rect.shrink2(vec2(8., 0.)))
            .galley(
                pos2(rect.left() + 34., rect.center().y - text.size().y * 0.5),
                text,
                t.muted(),
            );
        if web
            && r.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(path)
                .clicked()
        {
            let _ = open::that_detached(path);
        }
    }
    fn code(&mut self, ui: &mut Ui, i: usize, lang: &str) {
        let b = &self.rows[i];
        let t = self.t;
        let diagram = lang.eq_ignore_ascii_case("mermaid");
        let mut edit = false;
        let out = Frame::new()
            .fill(if diagram {
                Color32::TRANSPARENT
            } else {
                color(t.code)
            })
            .stroke(if diagram {
                Stroke::new(1.0_f32, color(t.line))
            } else {
                Stroke::NONE
            })
            .corner_radius(10)
            .inner_margin(Margin {
                left: 17,
                right: 17,
                top: 13,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.set_min_width((ui.available_width() - 1.).max(1.));
                if diagram {
                    let r = ui
                        .vertical_centered(|ui| {
                            self.media
                                .display(ui, Media::Diagram(b.text.clone()), t, &b.text)
                        })
                        .inner;
                    edit = !self.readonly
                        && r.on_hover_cursor(CursorIcon::PointingHand).double_clicked();
                } else {
                    let code = b.text.trim_end_matches(['\n', '\r']);
                    let mut layout = self.syntax.job(code, lang, t, (t.size * 0.85).round());
                    layout.wrap.max_width = ui.available_width();
                    let r = if self.readonly {
                        let galley = ui.fonts_mut(|f| f.layout_job(layout));
                        self.selectable(ui, i, galley)
                    } else {
                        ui.add(Label::new(layout).selectable(false).sense(Sense::click()))
                    };
                    edit = !self.readonly && r.double_clicked();
                }
            });
        if !self.readonly {
            if edit {
                self.state.object_action = Some((i, ObjectAction::Edit));
            }
            return;
        }
        // In reading mode, copying code is still available without editing.
        let rect = out.response.rect;
        let id = ui.id().with(("code", i));
        let copied_at: Option<f64> = ui.data(|d| d.get_temp(id));
        let now = ui.input(|s| s.time);
        let copied = copied_at.is_some_and(|at| now - at < 1.4);
        let near = ui.rect_contains_pointer(rect);
        let k = ui.ctx().animate_bool_with_time(id, near || copied, 0.12);
        if !diagram && !lang.is_empty() && k < 1. {
            ui.painter().text(
                rect.right_top() + vec2(-13., 9.),
                Align2::RIGHT_TOP,
                lang.split([',', ' ', '{']).next().unwrap_or(""),
                ui::sans(11.5),
                mix(t.code, t.ink, 0.5).gamma_multiply(1. - k),
            );
        }
        if k > 0. {
            let mut x = rect.right() - 8.;
            let mut tool = |ui: &mut Ui, n: u8, icon: Icon, label: &str| {
                let r = Rect::from_min_size(pos2(x - 28., rect.top() + 6.), vec2(28., 26.));
                x -= 30.;
                let response = ui.interact(r, id.with(n), Sense::click());
                response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
                ui.painter().rect_filled(
                    r,
                    7.,
                    if response.hovered() {
                        mix(t.code, t.ink, 0.14)
                    } else {
                        mix(t.code, t.ink, 0.07)
                    }
                    .gamma_multiply(k),
                );
                icon.paint(ui, r, color(t.ink).gamma_multiply(k * 0.85), 15.);
                response.on_hover_text(label).clicked()
            };
            if tool(
                ui,
                0,
                if copied { Icon::Check } else { Icon::Copy },
                if self.et { "Kopeeri" } else { "Copy" },
            ) {
                ui.ctx().copy_text(b.text.clone());
                ui.data_mut(|d| d.insert_temp(id, now));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(1450));
            }
        }
    }
    // Label normally skips selection handling outside the clip rect. egui then
    // drops the whole selection if either endpoint is missing from the frame.
    fn selectable(&mut self, ui: &mut Ui, i: usize, galley: Arc<Galley>) -> Response {
        let (_, rect) = ui.allocate_space(galley.size());
        let id = ui.make_persistent_id(("reading-text", i));
        let r = ui.interact(rect, id, Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, galley.text()));
        self.state.track_selection(&r);
        if r.is_pointer_button_down_on()
            && ui.input(|s| s.pointer.primary_pressed() && !s.modifiers.shift)
        {
            self.state.selected_rows = i..i + 1;
        }
        let visible = ui.is_rect_visible(rect);
        if visible && self.state.selecting(ui.ctx()) {
            let rows = &mut self.state.selected_rows;
            rows.start = rows.start.min(i);
            rows.end = rows.end.max(i + 1);
        }
        // The label plugin also paints the glyphs. A custom selection
        // replaces its highlight, but must keep every label on the page.
        if self.state.spanning() || self.state.tools.cells.is_some() {
            ui.painter().galley(rect.min, galley, color(self.t.ink));
        } else if visible || self.state.selected_rows.contains(&i) {
            LabelSelectionState::label_text_selection(
                ui,
                &r,
                rect.min,
                galley,
                color(self.t.ink),
                Stroke::NONE,
            );
        }
        r
    }

    fn text(&mut self, ui: &mut Ui, i: usize) {
        self.text_flow(ui, i, None);
    }
    fn text_flow(&mut self, ui: &mut Ui, i: usize, wrap: Option<Wrap>) {
        let b = &self.rows[i];
        let t = self.t;
        let id = ui.make_persistent_id(("text", i));
        let align = match b.kind {
            Kind::Cell {
                align: Alignment::Center,
                ..
            } => Align::Center,
            Kind::Cell {
                align: Alignment::Right,
                ..
            } => Align::Max,
            _ => Align::Min,
        };
        let finding = !self.state.hits.is_empty();
        let has_media = b
            .spans
            .iter()
            .any(|s| s.mark.math || s.mark.image.is_some());
        if !self.readonly && (self.state.active == Some(i) || !finding && !has_media) {
            let mut text = b.text.clone();
            if let Some((target, n)) = self.state.focus_caret
                && target == i
            {
                cursor(ui.ctx(), id, n, n);
                // A toolbar click can surrender focus to the button later in
                // this frame. Finish the handoff on the next frame as well.
                if ui.input(|input| input.pointer.any_click()) {
                    ui.ctx().request_repaint();
                } else {
                    self.state.focus_caret = None;
                }
            }
            let mut lay = |ui: &Ui, buffer: &dyn TextBuffer, w: f32| {
                layout_paragraph(ui, job(ui.ctx(), b, t, buffer.as_str()), w, wrap)
            };
            let out = document_edit(
                ui,
                TextEdit::multiline(&mut text)
                    .lock_focus(b.indent > 0)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(Vec2::ZERO)
                    .desired_rows(1)
                    .desired_width(f32::INFINITY)
                    .horizontal_align(align)
                    .layouter(&mut lay),
            );
            self.state.focus_in_view(ui, &out);
            self.state.track_selection(&out.response);
            self.text_line(
                i,
                &out.response,
                &out.galley,
                out.galley_pos - vec2(out.galley.rect.left(), 0.),
                &[],
            );
            decorate(ui.painter(), &out.galley, out.galley_pos);
            if !out.response.changed() {
                self.checkbox_glyphs(ui, i, &out.galley, out.galley_pos);
            }
            if out.response.changed() {
                if matches!(b.kind, Kind::Cell { .. }) && text.ends_with(' ') {
                    self.state.cell_spaces =
                        Some((i, text.len() - text.trim_end_matches(' ').len()));
                }
                self.change = Some(b.edit(&self.doc.text, &text));
            }
            if out.response.has_focus() {
                self.state.active = Some(i);
                self.state.edit_id = Some(id);
            }
            if out.response.has_focus()
                && let Some(c) = out.cursor_range
            {
                let row = out.galley.layout_from_cursor(c.primary).row;
                self.state.first_line = row == 0;
                self.state.last_line = row + 1 >= out.galley.rows.len();
                self.state.at_start = c.is_empty() && c.primary.index == 0;
                self.state.set_cursor(b, &self.doc.text, c);
            }
            return;
        }
        let mut j = job(ui.ctx(), b, t, &b.text);
        if finding {
            mark_hits(&mut j, b, &self.state.hits, self.state.hit, t);
        }
        // Reserve room for each inline picture using two invisible, letter-spaced glyphs.
        // `map` leads from laid-out characters back to the original text.
        let space = ui.available_width().max(1.);
        let mut pictures = Vec::new();
        let mut map: Vec<(usize, usize, bool)> = Vec::new();
        if has_media {
            let mut text = String::with_capacity(b.text.len());
            let mut sections = Vec::with_capacity(j.sections.len());
            let mut media_spans = b
                .spans
                .iter()
                .filter(|s| s.mark.math || s.mark.image.is_some())
                .peekable();
            let (mut shown, mut original) = (0, 0);
            for section in &j.sections {
                let piece = &b.text[section.byte_range.clone()];
                let n = piece.chars().count();
                let mut part = section.clone();
                let start = text.len();
                let picture = media_spans
                    .next_if(|s| s.shown == section.byte_range)
                    .and_then(|span| {
                        let media = if let Some(path) = &span.mark.image {
                            self.image_media(path)?
                        } else {
                            Media::Formula(piece.into(), false)
                        };
                        let (tex, mut size) = self.media.texture(ui, media, t)?.ok()?;
                        if span.mark.image.is_some() {
                            size *= ((space - 1.).max(1.) / size.x).min(1.);
                        }
                        Some((span, tex, size))
                    });
                if let Some((span, tex, size)) = picture {
                    text.push_str("xx");
                    part.format.color = Color32::TRANSPARENT;
                    part.format.background = Color32::TRANSPARENT;
                    part.format.underline = Stroke::NONE;
                    part.format.strikethrough = Stroke::NONE;
                    part.format.font_id.size = 0.1;
                    part.format.extra_letter_spacing = size.x;
                    part.format.line_height = Some(size.y.max(t.size * t.leading));
                    part.format.valign = Align::Center;
                    pictures.push((shown, tex, size, span));
                    map.push((shown, original, true));
                    shown += 2;
                } else {
                    text.push_str(piece);
                    map.push((shown, original, false));
                    shown += n;
                }
                original += n;
                part.byte_range = start..text.len();
                sections.push(part);
            }
            map.push((shown, original, false));
            j.text = text;
            j.sections = sections;
        }
        let to_text = |shown: usize| selection::original_index(&map, shown);
        let gal = layout_paragraph(ui, j, space, wrap);
        let shift = match align {
            Align::Center => (space - gal.size().x) * 0.5,
            Align::Max => space - gal.size().x,
            _ => 0.,
        }
        .max(0.);
        let (origin, r) = if self.readonly {
            let r = ui
                .with_layout(Layout::top_down(align), |ui| {
                    self.selectable(ui, i, gal.clone())
                })
                .inner;
            (r.rect.min, r)
        } else {
            let (rect, r) = ui.allocate_exact_size(
                vec2(space, gal.size().y.max(t.size)),
                Sense::click_and_drag(),
            );
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &b.text));
            let origin = rect.min + vec2(shift, 0.);
            ui.painter().galley(origin, Arc::clone(&gal), color(t.ink));
            (origin, r)
        };
        self.text_line(i, &r, &gal, origin, &map);
        decorate(ui.painter(), &gal, origin);
        self.checkbox_glyphs(ui, i, &gal, origin);
        if self.readonly && b.spans.iter().any(|s| s.mark.image.is_some()) {
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &b.text));
        }
        for (shown, tex, size, span) in pictures {
            let mut n = shown;
            let Some((x, row)) = gal.rows.iter().find_map(|row| {
                if let Some(g) = row.glyphs.get(n) {
                    return Some((row.pos.x + g.pos.x, row.rect()));
                }
                n = n.saturating_sub(row.glyphs.len() + usize::from(row.ends_with_newline));
                None
            }) else {
                continue;
            };
            let image_rect =
                Rect::from_min_size(origin + vec2(x, row.center().y - size.y * 0.5), size);
            ui.painter().image(
                tex,
                image_rect,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
            if span.mark.math
                && !self.readonly
                && r.clicked()
                && r.interact_pointer_pos()
                    .is_some_and(|p| image_rect.contains(p))
            {
                let mut part = span.clone();
                part.shown = 0..span.shown.len();
                self.expression = Some(Block {
                    kind: Kind::Math(false),
                    range: span.src.clone(),
                    text: b.text[span.shown.clone()].into(),
                    spans: vec![part],
                    ..Default::default()
                });
                return;
            }
        }
        let at = |p: Pos2| to_text(gal.cursor_from_pos(p - origin).index);
        let link_at = |p: Pos2| {
            let hit = byte_at(&b.text, at(p));
            b.spans
                .iter()
                .find(|s| s.shown.contains(&hit))
                .and_then(|s| s.mark.link.as_deref().or(s.mark.image.as_deref()))
                .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        };
        let follow = self.readonly || ui.input(|s| s.modifiers.command);
        if r.clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            if let Some(url) = link_at(p).filter(|_| follow) {
                let _ = open::that_detached(url);
            } else if !self.readonly {
                self.state.active = Some(i);
                self.state.focus_caret = Some((i, at(p)));
                self.state.selection = None;
                ui.ctx().request_repaint();
            }
        }
        if let Some(p) = r.hover_pos() {
            if let Some(url) = link_at(p).filter(|_| follow) {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                r.on_hover_text(url);
            } else if !self.readonly {
                ui.ctx().set_cursor_icon(CursorIcon::Text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_leave_room_for_descenders_in_the_editor() {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let _ = ctx.run_ui(RawInput::default(), |ui| {
            for theme in Theme::all() {
                for level in 1..=6 {
                    let b = Block {
                        kind: Kind::Heading(level),
                        text: "Lugemine ja liikumine · Õgjpqy".into(),
                        ..Default::default()
                    };
                    let gal = layout_paragraph(ui, job(&ctx, &b, &theme, &b.text), 220., None);
                    for row in &gal.rows {
                        for g in &row.glyphs {
                            assert!(
                                g.line_height >= g.font_height,
                                "{} H{level} {:?}",
                                theme.name,
                                g.chr
                            );
                        }
                    }
                    assert!(
                        gal.mesh_bounds.bottom() <= gal.rect.bottom() + 1.,
                        "{} H{level} {:?} vs {:?}",
                        theme.name,
                        gal.mesh_bounds,
                        gal.rect
                    );
                }
            }
        });
    }

    #[test]
    fn typing_a_word_after_a_space_survives_relayout() {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let theme = Theme::all().remove(0);
        let mut doc = Document::new("test".into(), "Tere".into());
        let mut reading = Reading {
            focus_caret: Some((0, 4)),
            ..Default::default()
        };
        let mut media = MediaCache::new(ctx.clone());
        let mut syntax = Highlighter::default();
        for ch in ["", " ", "õ", "u", "n", ""] {
            let input = RawInput {
                events: if ch.is_empty() {
                    vec![]
                } else {
                    vec![Event::Text(ch.into())]
                },
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                let rows = crate::markdown::parse(&doc.text);
                let mut page = Page {
                    rows: &rows,
                    doc: &doc,
                    t: &theme,
                    media: &mut media,
                    syntax: &mut syntax,
                    state: &mut reading,
                    readonly: false,
                    specimen: false,
                    et: false,
                    change: None,
                    expression: None,
                };
                page.render(ui);
                if let Some(next) = page.change {
                    doc.replace(next);
                }
            });
        }
        assert_eq!(doc.text.as_str(), "Tere õun");
        assert_eq!(reading.caret, doc.text.len());
    }

    #[test]
    fn caret_follows_font_instead_of_line_spacing() {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let mut theme = Theme::all().remove(0);
        theme.leading = 2.;
        let _ = ctx.run_ui(Default::default(), |ui| {
            for b in crate::markdown::parse("Tere\n\n# Pealkiri") {
                let j = job(&ctx, &b, &theme, &b.text);
                let gal = ui.fonts_mut(|f| f.layout_job(j));
                let caret = caret_rect(&gal, gal.end());
                let glyph = &gal.rows[0].glyphs[0];
                assert!((caret.height() - glyph.font_height).abs() < 0.01);
                assert!(caret.top() < glyph.pos.y && caret.bottom() > glyph.pos.y);
                if matches!(b.kind, Kind::Body) {
                    assert!(caret.height() < gal.size().y);
                }
            }
        });
    }

    #[test]
    fn drag_selection_scrolls_at_edges_and_with_wheel() {
        let ctx = Context::default();
        let mut reading = Reading::default();
        let mut text = "a long line of text\n".repeat(100);
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320., 200.))),
                events,
                ..Default::default()
            };
            let mut range = None;
            let mut offset = 0.;
            let _ = ctx.run_ui(input, |ui| {
                offset = ScrollArea::vertical()
                    .animated(!reading.selecting(&ctx))
                    .show(ui, |ui| {
                        let out = TextEdit::multiline(&mut text).show(ui);
                        reading.track_selection(&out.response);
                        range = out.cursor_range;
                        reading.scroll_selection(ui);
                    })
                    .state
                    .offset
                    .y;
            });
            (offset, range)
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        frame(vec![]);
        let start = pos2(20., 25.);
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        let middle = pos2(60., 100.);
        let (_, before) = frame(vec![Event::PointerMoved(middle)]);
        frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            phase: TouchPhase::Move,
            delta: vec2(0., -30.),
            modifiers: Modifiers::NONE,
        }]);
        let (wheel, after) = frame(vec![]);
        assert!(wheel > 0.);
        let (before, after) = (before.unwrap(), after.unwrap());
        assert_eq!(before.secondary, after.secondary);
        assert!(after.primary.index > before.primary.index);
        // Let egui finish smoothing the wheel event before testing the edges.
        for _ in 0..60 {
            if !ctx.input(|i| i.is_scrolling()) {
                break;
            }
            frame(vec![]);
        }
        let (settled, _) = frame(vec![]);
        let (bottom, _) = frame(vec![Event::PointerMoved(pos2(60., 199.))]);
        let (continued, _) = frame(vec![]);
        assert!(continued > bottom && bottom > settled);
        let top = pos2(60., 1.);
        let (up, _) = frame(vec![Event::PointerMoved(top)]);
        assert!(up < continued);
        let (released, _) = frame(vec![button(top, false)]);
        assert_eq!(frame(vec![]).0, released);
    }

    #[test]
    fn entering_edit_mode_keeps_the_viewport_and_focuses_a_visible_line() {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let theme = Theme::all().remove(1);
        let mut media = MediaCache::new(ctx.clone());
        let mut syntax = Highlighter::default();
        for body in [
            "Paragraph in a document.\n\n".repeat(140),
            "A very long paragraph. ".repeat(500),
        ] {
            let doc = Document::new("test".into(), body);
            let rows = crate::markdown::parse(&doc.text);
            let mut state = Reading::default();
            let mut offset = 0.;
            for frame in 0..10 {
                if frame == 4 {
                    state.switch_mode(false);
                }
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(440., 360.))),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input, |ui| {
                    if frame >= 4 {
                        ui.add_space(44.);
                    }
                    let mut area = ScrollArea::vertical().id_salt("doc");
                    if frame == 1 {
                        area = area.vertical_scroll_offset(1250.);
                    }
                    offset = area
                        .show(ui, |ui| {
                            ui.set_width(400.);
                            Page {
                                rows: &rows,
                                doc: &doc,
                                t: &theme,
                                media: &mut media,
                                syntax: &mut syntax,
                                state: &mut state,
                                readonly: frame < 4,
                                specimen: false,
                                et: false,
                                change: None,
                                expression: None,
                            }
                            .render(ui);
                        })
                        .state
                        .offset
                        .y;
                });
            }
            assert!((offset - 1250.).abs() < 1., "offset {offset}");
            assert!(
                state.active.is_some() && state.caret > 0,
                "caret {}",
                state.caret
            );
        }
    }

    #[test]
    fn selecting_cells_keeps_all_read_only_labels_visible() {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let theme = Theme::all().remove(0);
        let doc = Document::new(
            "table".into(),
            "Before\n\n| Header | Unit |\n|---|---|\n| Cable | metre |\n| Clamp | piece |\n\nAfter"
                .into(),
        );
        let rows = crate::markdown::parse(&doc.text);
        let mut reading = Reading::default();
        let mut media = MediaCache::new(ctx.clone());
        let mut syntax = Highlighter::default();
        for anchor in [1, 3] {
            reading.tools.extend(anchor, 4);
            let output = ctx.run_ui(RawInput::default(), |ui| {
                Page {
                    rows: &rows,
                    doc: &doc,
                    t: &theme,
                    media: &mut media,
                    syntax: &mut syntax,
                    state: &mut reading,
                    readonly: true,
                    specimen: false,
                    et: false,
                    change: None,
                    expression: None,
                }
                .render(ui);
            });
            for b in &rows {
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()==b.text)),
                    "missing {}",
                    b.text
                );
            }
        }
    }

    #[test]
    fn reading_selection_survives_scrolling_past_the_first_paragraph() {
        check_selection_scrolling(true);
    }

    #[test]
    fn editor_selection_survives_scrolling_past_the_first_paragraph() {
        check_selection_scrolling(false);
    }

    fn check_selection_scrolling(readonly: bool) {
        let ctx = Context::default();
        ui::fonts(&ctx);
        let theme = Theme::all().remove(0);
        ui::apply(&ctx, &theme);
        let doc = Document::new(
            "test".into(),
            (0..80)
                .map(|i| format!("Paragraph {i:02} with text to select.\n\n"))
                .collect(),
        );
        let rows = crate::markdown::parse(&doc.text);
        let mut reading = Reading::default();
        let mut media = MediaCache::new(ctx.clone());
        let mut syntax = Highlighter::default();
        let mut frame = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420., 200.))),
                events,
                ..Default::default()
            };
            let mut offset = 0.;
            let out = ctx.run_ui(input, |ui| {
                offset = ScrollArea::vertical()
                    .animated(!reading.selecting(&ctx))
                    .show(ui, |ui| {
                        Page {
                            rows: &rows,
                            doc: &doc,
                            t: &theme,
                            media: &mut media,
                            syntax: &mut syntax,
                            state: &mut reading,
                            readonly,
                            specimen: false,
                            et: false,
                            change: None,
                            expression: None,
                        }
                        .render(ui);
                        reading.scroll_selection(ui);
                    })
                    .state
                    .offset
                    .y;
            });
            let copied = out
                .platform_output
                .commands
                .into_iter()
                .find_map(|cmd| match cmd {
                    OutputCommand::CopyText(s) => Some(s),
                    _ => None,
                })
                .unwrap_or_default();
            (offset, copied)
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        frame(vec![]);
        let start = pos2(1., 12.);
        frame(vec![Event::PointerMoved(start), button(start, true)]);
        let edge = pos2(120., 198.);
        frame(vec![Event::PointerMoved(edge)]);
        assert!(frame(vec![Event::Copy]).1.contains("Paragraph 00"));
        let middle = pos2(120., 100.);
        frame(vec![
            Event::PointerMoved(middle),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                phase: TouchPhase::Move,
                delta: vec2(0., -360.),
                modifiers: Modifiers::NONE,
            },
        ]);
        for _ in 0..45 {
            frame(vec![]);
        }
        let (wheel, copied) = frame(vec![Event::Copy]);
        assert!(
            wheel > 250. && copied.starts_with("Paragraph 00"),
            "{wheel} {copied:?}"
        );
        frame(vec![Event::PointerMoved(edge)]);
        for _ in 0..60 {
            frame(vec![]);
        }
        let (offset, copied) = frame(vec![Event::Copy]);
        assert!(offset > wheel + 200., "{offset}");
        assert!(
            copied.starts_with("Paragraph 00") && copied.contains("Paragraph 06"),
            "{copied:?}"
        );
        frame(vec![button(edge, false)]);
        assert_eq!(frame(vec![Event::Copy]).1, copied);
        frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(frame(vec![Event::Copy]).1.is_empty());
    }
}
