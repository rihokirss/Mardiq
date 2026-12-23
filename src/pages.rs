//! Interactive sheets use the same Typst frames as PDF export. Invisible
//! metadata delimits editable runs, leaving page furniture out of hit testing.
use super::*;
use eframe::egui::emath::GuiRounding;
use typst_layout::PagedDocument;
use typst_library::{
    foundations::Value,
    introspection::{MetadataElem, Tag},
    layout::{Frame as PrintFrame, FrameItem},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct At {
    row: usize,
    col: usize,
}

#[derive(Clone, Debug)]
struct Line {
    row: usize,
    base: f32,
    height: f32,
    stops: Vec<(usize, f32)>,
}
impl Line {
    fn rect(&self) -> Rect {
        let x = self.stops[0].1;
        Rect::from_min_max(
            pos2(x, self.base - self.height * 0.86),
            pos2(
                self.stops.last().unwrap().1.max(x + 3.),
                self.base + self.height * 0.24,
            ),
        )
    }
    fn nearest(&self, x: f32) -> At {
        let mut col = self.stops[0].0;
        for pair in self.stops.windows(2) {
            if x < (pair[0].1 + pair[1].1) * 0.5 {
                break;
            }
            col = pair[1].0;
        }
        At { row: self.row, col }
    }
    fn x(&self, col: usize) -> f32 {
        self.stops[self
            .stops
            .partition_point(|(n, _)| *n < col)
            .min(self.stops.len() - 1)]
        .1
    }
}

#[derive(Default)]
struct Map {
    active: Option<usize>,
    skip: bool,
    col: usize,
    start: Option<Pos2>,
}
impl Map {
    fn frame(&mut self, f: &PrintFrame, origin: Pos2, rows: &[Block], lines: &mut Vec<Line>) {
        for (p, item) in f.items() {
            let at = origin + vec2(p.x.to_pt() as f32, p.y.to_pt() as f32);
            match item {
                FrameItem::Group(g) => self.frame(&g.frame, at, rows, lines),
                FrameItem::Tag(Tag::Start(content, ..)) => {
                    let Some(m) = content.to_packed::<MetadataElem>() else {
                        continue;
                    };
                    let Value::Int(id) = m.value else { continue };
                    match id {
                        -2 => self.skip = true,
                        -3 => self.skip = false,
                        _ if self.skip => (),
                        n if n <= -4 => self.col = (-4 - n) as usize,
                        -1 => {
                            if let Some(i) = self.active
                                && let Some(p) = self.start.take()
                                && rows[i].text.is_empty()
                            {
                                lines.push(Line {
                                    row: i,
                                    base: p.y + 7.,
                                    height: 10.,
                                    stops: vec![(0, p.x)],
                                });
                            }
                            self.active = None;
                        }
                        n if (n as usize) < rows.len() => {
                            self.active = Some(n as usize);
                            self.col = 0;
                            self.start = Some(at);
                        }
                        _ => (),
                    }
                }
                FrameItem::Text(run) if self.active.is_some() && (82.0..780.).contains(&at.y) => {
                    let row = self.active.unwrap();
                    self.start = None;
                    let height = run.size.to_pt() as f32;
                    if lines
                        .last()
                        .is_none_or(|l| l.row != row || (l.base - at.y).abs() > 1.)
                    {
                        lines.push(Line {
                            row,
                            base: at.y,
                            height,
                            stops: vec![],
                        });
                    }
                    let l = lines.last_mut().unwrap();
                    l.height = l.height.max(height);
                    let mut x = at.x;
                    for glyph in &run.glyphs {
                        let advance = glyph.x_advance.at(run.size).to_pt() as f32;
                        let n = run.text[glyph.range()].chars().count();
                        if n > 0 {
                            if l.stops.is_empty() {
                                l.stops.push((self.col, x));
                            }
                            for k in 1..=n {
                                self.col += 1;
                                l.stops.push((self.col, x + advance * k as f32 / n as f32));
                            }
                        }
                        x += advance;
                    }
                    if l.stops.is_empty() {
                        lines.pop();
                    }
                }
                _ => (),
            }
        }
    }
}

struct PrintLayout {
    doc: PagedDocument,
    lines: Vec<Vec<Line>>,
}
impl PrintLayout {
    fn new(job: &pdf::Export, theme: &Theme, rows: &[Block]) -> Result<Self> {
        let doc = job.layout(theme)?;
        let mut map = Map::default();
        let mut lines = vec![];
        for page in doc.pages() {
            let mut list = vec![];
            map.frame(&page.frame, Pos2::ZERO, rows, &mut list);
            lines.push(list);
        }
        Ok(Self { doc, lines })
    }
    fn raster(&self, index: usize, width: usize) -> ColorImage {
        // Render directly from the print frame. Typst prefilters raster images
        // at their target size, so fine lines survive in small header logos.
        let page = &self.doc.pages()[index];
        let opts = typst_render::RenderOptions {
            pixel_per_pt: (width as f64 / page.frame.width().to_pt()).into(),
            ..Default::default()
        };
        let px = typst_render::render(page, &opts);
        ColorImage::from_rgba_premultiplied([px.width() as usize, px.height() as usize], px.data())
    }
}

struct Request {
    text: Arc<String>,
    theme: Theme,
    result: mpsc::Receiver<Result<PrintLayout>>,
}
#[derive(Default)]
pub(super) struct PageView {
    pub(super) enabled: bool,
    layout: Option<PrintLayout>,
    request: Option<Request>,
    rendered: Option<(Arc<String>, Theme)>,
    error: Option<String>,
    textures: std::collections::BTreeMap<usize, (usize, TextureHandle)>,
    current: usize,
    drag: Option<At>,
    caret: Option<(At, At)>,
    focus_pending: bool,
    blink: Option<Instant>,
}

impl PageView {
    pub(super) fn reset_input(&mut self) {
        self.drag = None;
        self.caret = None;
        self.focus_pending = false;
        self.blink = None;
    }

    fn update(
        &mut self,
        ctx: &Context,
        doc: &Document,
        rows: &Arc<Vec<Block>>,
        theme: &Theme,
        prefs: &Preferences,
    ) {
        if let Some(req) = &self.request {
            let result = match req.result.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(anyhow::anyhow!("Page layout failed")),
            };
            let req = self.request.take().unwrap();
            self.rendered = Some((req.text, req.theme));
            self.textures.clear();
            self.error = None;
            self.layout = match result {
                Ok(v) => Some(v),
                Err(e) => {
                    self.error = Some(format!("{e:#}"));
                    None
                }
            };
        }
        if self
            .rendered
            .as_ref()
            .is_some_and(|(text, t)| Arc::ptr_eq(text, &doc.text) && theme == t)
        {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.request = Some(Request {
            text: doc.text.clone(),
            theme: theme.clone(),
            result: rx,
        });
        let ctx = ctx.clone();
        let rows = rows.clone();
        let export = pdf::Settings::new(&doc.text, theme).map(|settings| {
            let print_theme = prefs
                .themes()
                .into_iter()
                .find(|t| t.name == settings.style)
                .unwrap_or_else(|| theme.clone());
            (pdf::Export::new(doc, settings), print_theme)
        });
        std::thread::spawn(move || {
            let result = export.and_then(|(job, t)| PrintLayout::new(&job, &t, &rows));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

impl App {
    pub(super) fn show_pages(&self) -> bool {
        self.pages.enabled && !self.source && !self.sample
    }

    pub(super) fn page_switch(&mut self, ui: &mut Ui, t: &Theme) {
        let et = self.prefs.et;
        let mut target = None;
        ui.allocate_ui_with_layout(vec2(55., 24.), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            for (pages, icon, hint) in [
                (
                    false,
                    Icon::Continuous,
                    if et { "Pidev vaade" } else { "Continuous view" },
                ),
                (
                    true,
                    Icon::Sheets,
                    if et { "Lehevaade" } else { "Page view" },
                ),
            ] {
                let active = !self.source && self.pages.enabled == pages;
                let (r, response) = ui.allocate_exact_size(vec2(27., 23.), Sense::click());
                response.widget_info(|| {
                    WidgetInfo::selected(WidgetType::RadioButton, true, active, hint)
                });
                if active || response.hovered() {
                    ui.painter()
                        .rect_filled(r, 6., if active { t.wash() } else { t.hover() });
                }
                icon.paint(ui, r, if active { color(t.accent) } else { t.muted() }, 16.);
                if response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(hint)
                    .clicked()
                    && !active
                {
                    target = Some(pages);
                }
            }
        });
        if let Some(enable) = target {
            if self.source {
                self.toggle_source();
            }
            let row = self.reading.first.min(self.rows.len().saturating_sub(1));
            self.pages.enabled = enable;
            if !enable {
                self.pages = PageView::default();
            }
            self.pages.reset_input();
            self.reading.tools.reset();
            self.reading.clear_blocks();
            self.reading.selection = None;
            if let Some(id) = self.reading.edit_id.take() {
                ui.memory_mut(|m| m.surrender_focus(id));
            }
            self.reading.focus_caret = None;
            self.reading.active = None;
            self.reading.go(row, Jump::Top);
            ui.request_repaint();
        }
        if self.show_pages() && ui.available_width() > 370. {
            if let Some(l) = &self.pages.layout {
                let count = l.lines.len();
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        (self.pages.current + 1).min(count),
                        count
                    ))
                    .size(12.)
                    .color(t.muted()),
                );
            }
            if self.pages.request.is_some() {
                ui.add(Spinner::new().size(13.));
            }
        }
    }

    pub(super) fn page_arrows(&mut self, ctx: &Context) -> bool {
        let Some((_, at)) = self.pages.caret else {
            return false;
        };
        if self.read_only
            || self.reading.spanning()
            || !self
                .reading
                .edit_id
                .is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
        {
            return false;
        }
        let Some(layout) = &self.pages.layout else {
            return false;
        };
        let upwards = ctx.input(|s| s.key_pressed(Key::ArrowUp));
        if !upwards && !ctx.input(|s| s.key_pressed(Key::ArrowDown)) {
            return false;
        }
        let lines: Vec<_> = layout.lines.iter().flatten().collect();
        let Some(ix) = lines
            .iter()
            .rposition(|l| l.row == at.row && l.stops[0].0 <= at.col)
        else {
            return false;
        };
        let Some(next) = ix
            .checked_add_signed(if upwards { -1 } else { 1 })
            .and_then(|i| lines.get(i))
        else {
            return false;
        };
        if !ctx.input_mut(|s| {
            s.consume_key(
                Modifiers::NONE,
                if upwards {
                    Key::ArrowUp
                } else {
                    Key::ArrowDown
                },
            )
        }) {
            return false;
        }
        let target = next.nearest(lines[ix].x(at.col));
        self.reading.focus_caret = Some((target.row, target.col));
        self.reading.go(target.row, Jump::Near);
        true
    }

    fn page_text_target(&self, row: usize) -> bool {
        match self.rows.get(row) {
            Some(b) => !reader::solid(b) || matches!(b.kind, Kind::Cell { .. }),
            None => self.rows.is_empty() && row == 0,
        }
    }

    fn set_page_cursor(&mut self, ctx: &Context, start: At, end: At) {
        if start.row != end.row
            && crate::tables::Selection::between(&self.rows, start.row, end.row).is_some()
        {
            self.reading.clear_blocks();
            if let Some(id) = self.reading.edit_id.take() {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            self.reading.tools.extend(start.row, end.row);
            self.reading.selection = None;
            self.reading.active = Some(end.row);
            self.pages.caret = None;
            ctx.request_repaint();
            return;
        }
        // Dragging back into the anchor cell ends the rectangular selection.
        if start.row == end.row {
            if self.reading.tools.cells.is_some() {
                self.reading.tools.reset();
                self.reading.active = None;
            }
            if !self.read_only || start == end {
                self.reading.clear_blocks();
            }
            if self.read_only && start == end {
                self.pages.caret = None;
                ctx.request_repaint();
                return;
            }
        }
        if self.read_only || start.row != end.row {
            if start.row < self.rows.len() && end.row < self.rows.len() {
                self.reading.select_between(
                    ctx,
                    &self.rows,
                    &self.doc.text,
                    (start.row, start.col),
                    (end.row, end.col),
                );
            }
            self.pages.caret = None;
            return;
        }
        if !self.page_text_target(end.row) {
            self.pages.caret = None;
            if let Some(id) = self.reading.edit_id.take() {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            return;
        }
        self.reading.active = Some(end.row);
        self.pages.caret = Some((start, end));
        self.pages.focus_pending = true;
        self.pages.blink = Some(Instant::now());
        ctx.request_repaint();
    }

    // The invisible text widget provides native keyboard, clipboard, word
    // movement and IME handling. The page itself supplies the glyphs and caret.
    fn page_input(&mut self, ui: &mut Ui) {
        if self.read_only || self.reading.spanning() || self.reading.tools.cells.is_some() {
            return;
        }
        if let Some((row, col)) = self.reading.focus_caret.take() {
            let at = At { row, col };
            self.set_page_cursor(ui.ctx(), at, at);
        }
        let Some(row) = self.reading.active else {
            return;
        };
        let id = Id::new(("sheet-input", row));
        if !self.page_text_target(row) {
            return;
        }
        // Pointer hits are resolved after page_input. Requesting focus there
        // would give AccessKit an ID absent from this frame's widget tree.
        if std::mem::take(&mut self.pages.focus_pending)
            && let Some((a, b)) = self.pages.caret
            && b.row == row
        {
            reader::cursor(ui.ctx(), id, a.col, b.col);
            self.reading.edit_id = Some(id);
        }
        if self.reading.edit_id != Some(id) {
            return;
        }
        let mut text = self
            .rows
            .get(row)
            .map(|b| b.text.clone())
            .unwrap_or_default();
        let mut hidden = ui.new_child(
            UiBuilder::new()
                .id_salt("sheet-keyboard")
                .max_rect(Rect::from_min_size(ui.cursor().min, vec2(4096., 24.))),
        );
        hidden.set_clip_rect(Rect::NOTHING);
        let out = TextEdit::multiline(&mut text)
            .id(id)
            .desired_width(4096.)
            .desired_rows(1)
            .lock_focus(self.rows.get(row).is_some_and(|b| b.indent > 0))
            .show(&mut hidden);
        if out.response.changed() {
            let source = &self.doc.text;
            let next = if let Some(b) = self.rows.get(row) {
                b.edit(source, &text)
            } else {
                format!("{source}{text}")
            };
            self.changed(next);
            self.reparse();
            if text.ends_with(' ')
                && let Some(b) = Arc::make_mut(&mut self.rows).get_mut(row)
                && matches!(b.kind, Kind::Cell { .. })
            {
                b.restore_cell_spaces(
                    &self.doc.text,
                    text.len() - text.trim_end_matches(' ').len(),
                );
            }
        }
        if out.response.has_focus()
            && let Some(c) = out.cursor_range
        {
            let pair = (
                At {
                    row,
                    col: c.secondary.index,
                },
                At {
                    row,
                    col: c.primary.index,
                },
            );
            if self.pages.caret != Some(pair) || out.response.changed() {
                self.pages.blink = Some(Instant::now());
                self.pages.caret = Some(pair);
                self.reading.go(row, Jump::Near);
            }
            self.reading.at_start = c.is_empty() && c.primary.index == 0;
            self.reading.first_line = true;
            self.reading.last_line = true;
            if let Some(b) = self.rows.get(row) {
                self.reading.set_cursor(b, &self.doc.text, c);
            }
        }
    }
}

impl App {
    pub(super) fn sheets(&mut self, ui: &mut Ui, t: &Theme) {
        self.page_input(ui);
        self.reading
            .selection_clipboard(ui, &self.rows, &self.doc.text);
        self.pages
            .update(ui.ctx(), &self.doc, &self.rows, t, &self.prefs);
        let Some(layout) = &self.pages.layout else {
            ui.vertical_centered(|ui| {
                ui.add_space(32.);
                if let Some(msg) = &self.pages.error {
                    ui.heading(self.tr("Lehevaadet ei saa kuvada", "Cannot lay out pages"));
                    ui.label(msg);
                    if ui.button(self.tr("Proovi uuesti", "Retry")).clicked() {
                        self.pages.rendered = None;
                        ui.request_repaint();
                    }
                } else {
                    ui.spinner();
                    ui.label(self.tr("Küljendan lehti…", "Laying out pages…"));
                }
            });
            return;
        };
        let width = ui.available_width();
        let ppp = ui.ctx().pixels_per_point();
        let pixel_width = (width * ppp).round().max(1.) as usize;
        let max_side = ui.input(|s| s.max_texture_side);
        let clip = ui.clip_rect();
        let ready = self.pages.request.is_none();
        let pointer = ui.ctx().pointer_interact_pos();
        let (pressed, down, released) = ui.input(|s| {
            (
                s.pointer.primary_pressed(),
                s.pointer.primary_down(),
                s.pointer.primary_released(),
            )
        });
        let mut target = None;
        let mut visible = vec![];
        let mut anchor = None;
        let mut last_distance = f32::INFINITY;
        let mut caret_rect = None;
        let mut has_focus = self
            .reading
            .edit_id
            .is_some_and(|id| ui.memory(|m| m.has_focus(id)));
        if self.reading.spanning() || self.read_only {
            has_focus = false;
        }
        let mut jump = None;
        let mut pending = None;
        if ready && let Some((row, how, _)) = self.reading.jump.take() {
            pending = Some((row, how));
        }
        let grid = self.reading.tools.area(&self.rows);
        let mut clicked = false;
        for (page, lines) in layout.lines.iter().enumerate() {
            let frame = &layout.doc.pages()[page].frame;
            let k = width / frame.width().to_pt() as f32;
            let height = frame.height().to_pt() as f32 * k;
            let limit = (max_side as f32 * width / height.max(width)).floor() as usize;
            let texture_width = pixel_width.min(limit.clamp(1, 4096));
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
            let rect = rect.translate(rect.min.round_to_pixels(ppp) - rect.min);
            ui.add_space(16.);
            let transform = |p: Pos2| rect.min + p.to_vec2() * k;
            let screen = |r: Rect| Rect::from_min_max(transform(r.min), transform(r.max));
            if let Some((row, how)) = pending {
                let col = self
                    .pages
                    .caret
                    .filter(|(_, p)| p.row == row && how == Jump::Near)
                    .map_or(0, |(_, p)| p.col);
                if let Some(line) = lines
                    .iter()
                    .rev()
                    .find(|l| l.row == row && l.stops[0].0 <= col)
                {
                    let target = if how == Jump::Top && lines.first().is_some_and(|l| l.row == row)
                    {
                        Rect::from_min_size(rect.min, vec2(1., 1.))
                    } else {
                        screen(line.rect())
                    };
                    jump = Some((target, how));
                }
            }
            if !clip.intersects(rect) {
                continue;
            }
            visible.push(page);
            let area = rect.intersect(clip);
            if anchor.is_none() && area.height() > 25. {
                anchor = lines
                    .iter()
                    .find(|l| transform(l.rect().max).y > clip.top())
                    .map(|l| l.row);
            }
            if rect.contains(clip.center()) || visible.len() == 1 {
                self.pages.current = page;
            }
            let paint = ui.painter();
            paint.rect_filled(
                rect.translate(vec2(0., 2.)).expand(1.),
                3.,
                Color32::from_black_alpha(16),
            );
            paint.rect_filled(rect, 1., Color32::WHITE);
            if self
                .pages
                .textures
                .get(&page)
                .is_none_or(|(w, _)| *w != texture_width)
            {
                let img = layout.raster(page, texture_width);
                let texture =
                    ui.ctx()
                        .load_texture(format!("sheet-{page}"), img, TextureOptions::LINEAR);
                self.pages.textures.insert(page, (texture_width, texture));
            }
            let tex = &self.pages.textures[&page].1;
            // Fractional scrolling or DPI scaling must not blend adjacent
            // pixels of already antialiased glyphs a second time.
            let image_rect = if texture_width == pixel_width {
                Rect::from_min_size(rect.min, tex.size_vec2() / ppp)
            } else {
                rect.round_to_pixels(ppp)
            };
            ui.painter().image(
                tex.id(),
                image_rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            self.reading.track_selection(&response);
            if ready && (response.clicked() || response.is_pointer_button_down_on() && pressed) {
                clicked = true;
            }
            if ready
                && let Some(pos) = pointer
                && (response.hovered()
                    || response.is_pointer_button_down_on()
                    || self.pages.drag.is_some())
            {
                let p = (clip.clamp(pos) - rect.min).to_pos2() / k;
                let near = lines.iter().min_by(|a, b| {
                    let distance = |l: &Line| {
                        let r = l.rect();
                        r.distance_sq_to_pos(p)
                            + r.distance_sq_to_pos(pos2(r.center().x, p.y)) * 12.
                    };
                    distance(a).total_cmp(&distance(b))
                });
                if let Some(line) = near.filter(|line| {
                    self.pages.drag.is_some()
                        || (line.base - p.y).abs() <= line.height.max(14.) * 1.25
                }) {
                    let distance = rect.distance_sq_to_pos(pos);
                    if distance < last_distance {
                        last_distance = distance;
                        target = Some(line.nearest(p.x));
                    }
                } else if self.rows.is_empty() {
                    target = Some(At::default());
                }
                if response.hovered() && target.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                }
            }
            for line in lines {
                let Some(b) = self.rows.get(line.row) else {
                    continue;
                };
                let rect = screen(line.rect());
                if !clip.intersects(rect) {
                    continue;
                }
                if grid.as_ref().is_some_and(|g| {
                    g.coordinates(line.row).is_some_and(|(r, c)| {
                        (g.row..g.row + g.height).contains(&r)
                            && (g.col..g.col + g.width).contains(&c)
                    })
                }) {
                    ui.painter().rect_filled(
                        rect.expand(2.),
                        1.,
                        color(t.accent).gamma_multiply(0.25),
                    );
                }
                let mut selected = None;
                if let Some(bytes) = self.reading.selected_bytes(line.row, b) {
                    selected = Some(
                        b.text[..bytes.start].chars().count()..b.text[..bytes.end].chars().count(),
                    );
                } else if has_focus
                    && let Some((a, z)) = self.pages.caret
                    && line.row == z.row
                {
                    selected = Some(a.col.min(z.col)..a.col.max(z.col));
                    if z.col >= line.stops[0].0
                        && (z.col <= line.stops.last().unwrap().0
                            || z.col >= b.text.chars().count())
                    {
                        let x = transform(pos2(line.x(z.col), 0.)).x;
                        caret_rect = Some(Rect::from_min_max(
                            pos2(x, rect.top()),
                            pos2(x + 1.5, rect.bottom()),
                        ));
                    }
                }
                if let Some(r) = selected
                    && !r.is_empty()
                {
                    let a = transform(pos2(line.x(r.start), 0.)).x;
                    let z = transform(pos2(line.x(r.end), 0.)).x;
                    if z > a {
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(a, rect.top()), pos2(z, rect.bottom())),
                            0.,
                            color(t.accent).gamma_multiply(0.26),
                        );
                    }
                }
            }
            if self.rows.is_empty() && page == 0 && has_focus {
                caret_rect = Some(Rect::from_min_size(
                    transform(pos2(56.7, 87.9)),
                    vec2(1.5, 12. * k),
                ));
            }
        }
        if let Some(row) = anchor {
            self.reading.first = row;
        }
        self.pages.textures.retain(|p, _| visible.contains(p));
        if let Some((r, how)) = jump {
            use eframe::egui::style::ScrollAnimation;
            let r = if how == Jump::Near {
                caret_rect.unwrap_or(r).expand(30.)
            } else {
                r.translate(vec2(0., -24.))
            };
            ui.scroll_to_rect_animation(
                r,
                match how {
                    Jump::Center => Some(Align::Center),
                    Jump::Top => Some(Align::TOP),
                    Jump::Near => None,
                },
                ScrollAnimation::none(),
            );
        }
        if let Some(r) = caret_rect
            && let Some(blink) = self.pages.blink
        {
            if blink.elapsed().as_millis() % 1000 < 570 {
                ui.painter().rect_filled(r, 0., color(t.accent));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(110));
        }
        if clicked {
            self.reading.clear_blocks();
            self.reading.tools.reset();
            self.reading.selection = None;
            self.pages.drag = target;
            if target.is_none() {
                self.pages.caret = None;
                self.reading.active = None;
                if let Some(id) = self.reading.edit_id.take() {
                    ui.memory_mut(|m| m.surrender_focus(id));
                }
            }
        }
        if (clicked || down || released)
            && let (Some(a), Some(b)) = (self.pages.drag, target)
            && (clicked || ui.input(|s| s.pointer.delta() != Vec2::ZERO) || a != b)
        {
            self.set_page_cursor(ui.ctx(), a, b);
        }
        if !down {
            self.pages.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_click_never_focuses_a_missing_accessibility_node() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(
            &cc,
            Document::new("Page".into(), "Lõik\n\n| Nimi |\n|---|\n| Õun |".into()),
            Preferences::default(),
            Args {
                view: Some(true),
                ..Default::default()
            },
        );
        app.pages.enabled = true;
        app.set_reading(false);
        for row in [0, 1, 2, 0] {
            let at = At { row, col: 1 };
            for click in [true, false] {
                let output = ctx.run_ui(RawInput::default(), |ui| {
                    app.page_input(ui);
                    if click {
                        app.set_page_cursor(&ctx, at, at);
                    }
                });
                let tree = output.platform_output.accesskit_update.unwrap();
                assert!(
                    tree.nodes.iter().any(|(id, _)| *id == tree.focus),
                    "missing focus node on row {row}, click={click}"
                );
            }
            assert!(ctx.memory(|m| m.has_focus(Id::new(("sheet-input", row)))));
        }
        app.drafts.finish();
    }

    #[test]
    fn page_click_and_drag_distinguish_cell_text_grid_and_document() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let source = "| Nimi | Ühik |\n|---|---|\n| Õunapuu | tk |\n\nLõpp";
        let mut app = App::new(
            &cc,
            Document::new("Page".into(), source.into()),
            Preferences::default(),
            Args {
                view: Some(true),
                ..Default::default()
            },
        );
        app.pages.enabled = true;
        let a = At { row: 2, col: 3 };
        let b = At { row: 2, col: 0 };
        let _ = ctx.run_ui(RawInput::default(), |_| {
            for row in 0..4 {
                let at = At { row, col: 1 };
                app.set_page_cursor(&ctx, at, at);
                assert!(!app.reading.spanning());
                assert!(app.reading.selection.is_none());
                assert!(app.reading.tools.cells.is_none());
            }
            app.set_page_cursor(&ctx, a, At { row: 1, col: 1 });
            let grid = app.reading.tools.area(&app.rows).unwrap();
            assert_eq!(grid.text(&app.rows), "Nimi\tÜhik\nÕunapuu\ttk");
            app.set_page_cursor(&ctx, a, b);
            assert!(app.reading.tools.cells.is_none());
            assert_eq!(&source[app.reading.selection.clone().unwrap()], "Õun");
            assert_eq!(
                app.reading.selected_bytes(2, &app.rows[2]),
                Some(0.."Õun".len())
            );
            app.set_page_cursor(&ctx, a, At { row: 4, col: 2 });
            assert_eq!(
                &source[app.reading.selection.clone().unwrap()],
                source.trim_end_matches("pp")
            );
            app.set_page_cursor(&ctx, a, a);
            assert!(!app.reading.spanning());
            app.set_reading(false);
            app.set_page_cursor(&ctx, a, a);
            assert_eq!(app.pages.caret, Some((a, a)));
            assert!(app.reading.selection.is_none());
        });
        app.drafts.finish();
    }

    #[test]
    fn page_downsamples_fine_logo_details_before_display() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("page.md");
        fs::write(&file, "Text").unwrap();
        // Alternating black and white stripes should average to grey when
        // shrunk into the header, even at non-integer scale factors.
        let stripes = image::RgbImage::from_fn(1600, 600, |x, _| {
            image::Rgb([if x % 2 == 0 { 0 } else { 255 }; 3])
        });
        stripes.save(dir.path().join("logo.png")).unwrap();
        let doc = Document::file(file).unwrap();
        let theme = Theme::all().remove(1);
        let mut settings = pdf::Settings::new(&doc.text, &theme).unwrap();
        settings.logo = "logo.png".into();
        let job = pdf::Export::new(&doc, settings);
        let layout = PrintLayout::new(&job, &theme, &markdown::parse(&doc.text)).unwrap();
        let page = layout.raster(0, 794);
        let grey = page.pixels[..794 * 110]
            .iter()
            .filter(|c| (120..=135).contains(&c.r()))
            .count();
        assert!(grey > 2700, "only {grey} filtered pixels");
    }

    #[test]
    fn empty_table_heading_preserves_equal_width_columns() {
        let doc = Document::new(
            "Page".into(),
            "| A |  |\n|---|---|\n| Left | Right |".into(),
        );
        let rows = markdown::parse(&doc.text);
        let theme = Theme::all().remove(0);
        let job = pdf::Export::new(&doc, pdf::Settings::new(&doc.text, &theme).unwrap());
        let layout = PrintLayout::new(&job, &theme, &rows).unwrap();
        let lines = &layout.lines[0];
        let right = lines.iter().find(|l| rows[l.row].text == "Right").unwrap();
        let center = layout.doc.pages()[0].frame.width().to_pt() as f32 / 2.;
        assert!((right.x(0) - center - 6.).abs() < 1.);
        assert!(lines.iter().any(|l| l.row == 1 && l.stops.len() == 1));
    }

    #[test]
    fn typing_on_a_page_edits_only_the_target_text() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(
            &cc,
            Document::new("Page".into(), "Õun\n\n<!-- pagebreak -->\n\nPirn".into()),
            Preferences::default(),
            Args {
                view: Some(false),
                ..Default::default()
            },
        );
        app.pages.enabled = true;
        for (row, col, input) in [(0, 3, "apuu"), (1, 0, "X"), (2, 0, "Üks ")] {
            app.reading.focus_caret = Some((row, col));
            let _ = ctx.run_ui(
                RawInput {
                    events: vec![Event::Text(input.into())],
                    ..Default::default()
                },
                |ui| app.page_input(ui),
            );
        }
        assert_eq!(&*app.doc.text, "Õunapuu\n\n<!-- pagebreak -->\n\nÜks Pirn");
        app.drafts.finish();
    }

    #[test]
    fn page_editor_matches_export_and_maps_text_and_table_cells() {
        let theme = Theme::all().remove(0);
        let doc = Document::new("Page".into(), include_str!("../docs/proovileht.md").into());
        let rows = markdown::parse(&doc.text);
        let job = pdf::Export::new(&doc, pdf::Settings::new(&doc.text, &theme).unwrap());
        let layout = PrintLayout::new(&job, &theme, &rows).unwrap();
        assert_eq!(layout.lines.len(), 2);
        assert_eq!(layout.doc.pages().len(), layout.lines.len());
        let exported = typst_pdf::pdf(&layout.doc, &Default::default()).unwrap();
        assert!(exported.starts_with(b"%PDF-"));
        let lines = &layout.lines[0];
        let first = lines.iter().find(|l| l.row == 4).unwrap();
        assert_eq!(first.nearest(first.x(12)), At { row: 4, col: 12 });
        let cell = lines.iter().find(|l| rows[l.row].text == "Kaabel").unwrap();
        assert_eq!(cell.nearest(cell.x(3)).col, 3);
        assert_eq!(layout.lines[1][0].row, 28);
        assert_eq!(layout.raster(0, 800).width(), 800);
    }

    #[test]
    fn a_paragraph_continues_across_pages_without_selecting_the_footer() {
        let theme = Theme::all().remove(0);
        let text = "Õun ja pirn ning veel üks sõna. ".repeat(480);
        let doc = Document::new("Long".into(), text.clone());
        let rows = markdown::parse(&doc.text);
        let job = pdf::Export::new(&doc, pdf::Settings::new(&doc.text, &theme).unwrap());
        let layout = PrintLayout::new(&job, &theme, &rows).unwrap();
        assert!(layout.lines.len() > 1);
        let last = layout
            .lines
            .iter()
            .flatten()
            .last()
            .unwrap()
            .stops
            .last()
            .unwrap()
            .0;
        assert!(
            last.abs_diff(text.chars().count()) <= 1,
            "{last} vs {}",
            text.chars().count()
        );
    }
}
