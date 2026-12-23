//! Document-space hit targets. No overlay participates in paragraph layout.
use super::*;
use crate::tables::Selection;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Insert {
    Paragraph,
    Heading,
    List,
    Table,
    Image,
    Code,
    Formula,
    Diagram,
    Quote,
    Divider,
    Toc,
    PageBreak,
}

#[derive(Clone, Copy)]
pub struct Cells {
    pub anchor: usize,
    pub end: usize,
}

#[derive(Default)]
pub struct Tools {
    pub target: Option<usize>,
    pub bounds: Option<Rect>,
    pub table_bounds: Option<Rect>,
    pub cells: Option<Cells>,
    pub show: bool,
    pub context: Option<Pos2>,
    pub gap: Option<usize>,
    pub menu_gap: Option<(usize, Pos2)>,
    pub preview: Option<crate::tables::Action>,
    pub drag: Option<usize>,
    previous: Option<usize>,
    opening_gap: bool,
    pub(super) hits: Vec<(usize, Rect)>,
}

impl Tools {
    pub fn reset(&mut self) {
        let hits = std::mem::take(&mut self.hits);
        *self = Self {
            hits,
            ..Default::default()
        };
    }
    pub fn area(&self, rows: &[Block]) -> Option<Selection> {
        let c = self.cells?;
        Selection::between(rows, c.anchor, c.end)
    }
    pub fn select(&mut self, i: usize) {
        self.reset();
        self.target = Some(i);
        self.show = true;
    }
    pub fn extend(&mut self, anchor: usize, end: usize) {
        self.target = Some(end);
        self.cells = Some(Cells { anchor, end });
        self.show = true;
    }
}

pub fn solid(b: &Block) -> bool {
    matches!(
        b.kind,
        Kind::Cell { .. }
            | Kind::Code(_)
            | Kind::Image(_)
            | Kind::Rule
            | Kind::Math(_)
            | Kind::Toc
            | Kind::PageBreak
    )
}

/// Include invisible directives and the whole object, never just one table cell.
pub fn extent(source: &str, rows: &[Block], i: usize) -> Range<usize> {
    let b = &rows[i];
    let mut r = match &b.kind {
        Kind::Cell { table, .. } => {
            crate::tables::marker(source, table.start).map_or(table.start, |m| m.start)..table.end
        }
        Kind::Image(_) => crate::pictures::Placement::at(source, b.range.start).1..b.range.end,
        _ if b.group != 0 => {
            let mut first = i;
            let mut last = i;
            while first > 0 && rows[first - 1].group == b.group {
                first -= 1;
            }
            while rows.get(last + 1).is_some_and(|next| next.group == b.group) {
                last += 1;
            }
            rows[first].range.start..rows[last].range.end
        }
        _ => b.range.clone(),
    };
    if !solid(b) && (b.indent > 0 || b.group != 0 || matches!(b.kind, Kind::Heading(_))) {
        r.start = source[..r.start].rfind('\n').map_or(0, |p| p + 1);
    }
    if b.group != 0
        && b.quote != Some(Quote::Plain)
        && let Some(prefix) = source[..r.start].strip_suffix('\n')
    {
        let start = prefix.rfind('\n').map_or(0, |p| p + 1);
        if prefix[start..].trim().starts_with("> [!") {
            r.start = start;
        }
    }
    r.end = r.start + source[r.clone()].trim_end_matches(['\r', '\n']).len();
    r
}

pub fn boundary(source: &str, rows: &[Block], index: usize) -> Option<usize> {
    let before = index.checked_sub(1).and_then(|i| rows.get(i));
    let after = rows.get(index);
    if !before.is_some_and(solid) && !after.is_some_and(solid) {
        return None;
    }
    if let (Some(a), Some(b)) = (before, after) {
        if matches!((&a.kind,&b.kind),(Kind::Cell{table:x,..},Kind::Cell{table:y,..}) if x==y)
            || a.range.is_empty()
            || b.range.is_empty()
        {
            return None;
        }
        if matches!(a.kind, Kind::Image(_))
            && crate::pictures::Placement::at(source, a.range.start).0.wrap
            && matches!(b.kind, Kind::Body)
        {
            return None;
        }
    }
    let at = after.map_or(source.len(), |_| extent(source, rows, index).start);
    if at > 0 && at != source.len() && !source[..at].ends_with('\n') {
        return None;
    }
    Some(at)
}

impl Page<'_> {
    pub(super) fn begin_tools(&mut self) {
        let tools = &mut self.state.tools;
        tools.previous = self.state.active;
        tools.opening_gap = false;
        tools.hits.clear();
        tools.bounds = None;
        tools.table_bounds = None;
    }

    pub(super) fn hit(&mut self, i: usize, rect: Rect) {
        self.state.tools.hits.push((i, rect));
    }

    pub(super) fn finish_tools(&mut self, ui: &mut Ui) {
        if self.specimen {
            return;
        }
        let (pos, pressed, right, shift, down, released) = ui.input(|s| {
            (
                s.pointer.interact_pos(),
                s.pointer.primary_pressed(),
                s.pointer.secondary_pressed(),
                s.modifiers.shift,
                s.pointer.primary_down(),
                s.pointer.primary_released(),
            )
        });
        let clip = ui.clip_rect();
        let tools = &mut self.state.tools;
        let hit = |pos: Pos2| {
            tools
                .hits
                .iter()
                .rev()
                .find(|(_, r)| r.contains(pos))
                .copied()
        };
        let under = pos.and_then(hit);
        let on_page =
            pos.is_some_and(|p| clip.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id()));
        if (pressed || right) && on_page && !tools.opening_gap {
            let previous = tools
                .cells
                .map(|c| c.anchor)
                .or(tools.target)
                .or(tools.previous);
            if let Some((i, _)) = under {
                let b = &self.rows[i];
                let cell = matches!(b.kind, Kind::Cell { .. });
                let inside = tools.area(self.rows).is_some_and(|a| {
                    a.coordinates(i).is_some_and(|(r, c)| {
                        (a.row..a.row + a.height).contains(&r)
                            && (a.col..a.col + a.width).contains(&c)
                    })
                });
                if !(right && inside) {
                    tools.select(i);
                    if cell
                        && shift
                        && let Some(anchor) = previous
                        && Selection::between(self.rows, anchor, i).is_some()
                    {
                        tools.extend(anchor, i);
                    }
                }
                if cell
                    && pressed
                    && !self.readonly
                    && !shift
                    && (self.state.active != Some(i)
                        || !self
                            .state
                            .edit_id
                            .is_some_and(|id| ui.memory(|m| m.has_focus(id))))
                {
                    self.state.active = Some(i);
                    self.state.caret = b.location(&self.doc.text, 0, false);
                    self.state.focus_caret = Some((i, 0));
                    self.state.selection = None;
                }
                if cell && pressed {
                    tools.drag = Some(tools.cells.map_or(i, |c| c.anchor));
                }
                if right {
                    tools.context = pos;
                }
                if !self.readonly && !cell && solid(b) {
                    self.state.active = Some(i);
                    self.state.caret = b.range.start;
                    self.state.selection = None;
                }
            } else {
                tools.reset();
            }
            ui.request_repaint();
        }
        if let Some(anchor) = tools.drag
            && (down || released)
            && let Some(pos) = pos
        {
            let p = clip.shrink(1.).clamp(pos);
            let area = Selection::at(self.rows, anchor);
            if let Some(area) = area {
                let nearest = tools
                    .hits
                    .iter()
                    .filter(|(ix, _)| area.coordinates(*ix).is_some())
                    .min_by(|(_, a), (_, b)| {
                        a.distance_sq_to_pos(p).total_cmp(&b.distance_sq_to_pos(p))
                    });
                if let Some(&(end, _)) = nearest
                    && (end != anchor || tools.cells.is_some())
                    && (tools.cells.is_some() || ui.input(|s| s.pointer.is_decidedly_dragging()))
                {
                    if tools.cells.is_none() {
                        ui.ctx().stop_dragging();
                    }
                    if tools.cells.is_none_or(|c| c.end != end) {
                        ui.request_repaint();
                    }
                    tools.extend(anchor, end);
                }
            }
        }
        if !down {
            tools.drag = None;
        }
        if let Some(c) = tools.cells {
            self.state.selection = None;
            self.state.selected_rows = 0..0;
            ui.ctx()
                .plugin::<LabelSelectionState>()
                .lock()
                .clear_selection();
            if let Some(id) = self.state.edit_id.take() {
                ui.memory_mut(|m| m.surrender_focus(id));
                let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(None);
                TextEdit::store_state(ui.ctx(), id, state);
            }
            self.state.active = Some(c.end);
            self.state.focus_caret = None;
        }
        if let Some(ix) = tools.target {
            if let Some(a) = Selection::at(self.rows, ix) {
                tools.table_bounds = tools
                    .hits
                    .iter()
                    .filter(|(i, _)| a.coordinates(*i).is_some())
                    .map(|(_, r)| *r)
                    .reduce(Rect::union);
            }
            tools.bounds = tools
                .hits
                .iter()
                .find(|(i, _)| *i == ix)
                .map(|(_, r)| *r)
                .or(tools.table_bounds);
        }
        if let Some(ix) = tools.target
            && !matches!(self.rows.get(ix).map(|b| &b.kind), Some(Kind::Cell { .. }))
            && let Some(rect) = tools.bounds
            && solid(&self.rows[ix])
            && tools.show
            && !self.readonly
            && !matches!(self.rows[ix].kind, Kind::Image(_))
        {
            ui.painter().rect_stroke(
                rect.expand(2.),
                7.,
                Stroke::new(1.5_f32, color(self.t.accent)),
                StrokeKind::Outside,
            );
        }
    }

    pub(super) fn gap_line(&mut self, ui: &mut Ui, index: usize, y: f32, height: f32) {
        if self.readonly || height < 6. || self.state.selecting(ui.ctx()) {
            return;
        }
        let Some(at) = boundary(&self.doc.text, self.rows, index) else {
            return;
        };
        let rect = Rect::from_center_size(
            pos2(ui.max_rect().center().x, y),
            vec2(ui.max_rect().width(), height.min(21.)),
        );
        let plus = Rect::from_center_size(rect.left_center() - vec2(11., 0.), Vec2::splat(21.));
        let active = self.state.tools.gap == Some(at);
        let hover = ui.rect_contains_pointer(rect.union(plus));
        if !active && !hover && self.state.tools.menu_gap.is_none_or(|(a, _)| a != at) {
            return;
        }
        let t = self.t;
        let accent = color(t.accent);
        let id = ui.id().with(("gap", at));
        let r = ui
            .interact(rect, id, Sense::click())
            .on_hover_cursor(CursorIcon::Text);
        let add = ui
            .interact(plus, id.with("plus"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().hline(
            rect.x_range(),
            y,
            Stroke::new(1.0_f32, mix(t.paper, t.accent, 0.5)),
        );
        ui.painter().circle_filled(
            plus.center(),
            9.,
            if add.hovered() { accent } else { t.wash() },
        );
        Icon::Plus.paint(
            ui,
            plus,
            if add.hovered() { t.on_accent() } else { accent },
            15.,
        );
        if active {
            ui.painter().vline(
                rect.left() + 2.,
                y - 8. ..=y + 8.,
                Stroke::new(2.0_f32, accent),
            );
        }
        if add.clicked() {
            self.state.tools.reset();
            self.state.tools.menu_gap = Some((at, plus.right_bottom()));
            self.state.tools.opening_gap = true;
        } else if r.clicked() {
            self.state.object_action = Some((index, ObjectAction::Insert(at, Insert::Paragraph)));
        }
        add.on_hover_text(if self.et {
            "Lisa plokk"
        } else {
            "Insert block"
        });
    }
}

impl Page<'_> {
    pub(super) fn cell_tools(
        &mut self,
        ui: &Ui,
        first: usize,
        row: Rect,
        edges: &[f32],
        shapes: &mut Vec<Shape>,
    ) {
        use crate::tables::Action::*;
        for (c, x) in edges.windows(2).enumerate() {
            self.hit(
                first + c,
                Rect::from_min_max(pos2(x[0], row.top()), pos2(x[1], row.bottom())),
            );
        }
        let tools = &self.state.tools;
        let Some(ix) = tools.target else { return };
        if self.cell(first) != self.cell(ix) {
            return;
        }
        let Some(area) = tools
            .area(self.rows)
            .or_else(|| Selection::at(self.rows, ix))
        else {
            return;
        };
        let Some((r, _)) = area.coordinates(first) else {
            return;
        };
        let Some(&x1) = edges.get(area.col + area.width) else {
            return;
        };
        let x0 = edges[area.col];
        let rows = area.row..area.row + area.height;
        let ink = color(self.t.accent);
        let edge = Stroke::new(1.5_f32, ink);
        let strip = Rect::from_min_max(pos2(x0, row.top()), pos2(x1, row.bottom()));
        if tools.cells.is_none() && tools.show && !self.readonly && rows.contains(&r) {
            shapes.push(Shape::rect_stroke(
                strip.shrink(0.5),
                4.,
                Stroke::new(1.2_f32, ink.gamma_multiply(0.6)),
                StrokeKind::Inside,
            ));
        }
        if tools.cells.is_some() && rows.contains(&r) {
            shapes.push(Shape::rect_filled(strip, 0., self.t.wash()));
            shapes.push(Shape::vline(x0, strip.y_range(), edge));
            shapes.push(Shape::vline(x1, strip.y_range(), edge));
            if r == rows.start {
                shapes.push(Shape::hline(strip.x_range(), row.top(), edge));
            }
            if r + 1 == rows.end {
                shapes.push(Shape::hline(strip.x_range(), row.bottom() - 1., edge));
            }
        }
        let red = ui.visuals().error_fg_color.gamma_multiply(0.13);
        match tools.preview {
            Some(RemoveColumn) => shapes.push(Shape::rect_filled(strip, 0., red)),
            Some(RemoveRow) if rows.contains(&r) => shapes.push(Shape::rect_filled(row, 0., red)),
            Some(ColumnBefore) => shapes.push(Shape::vline(x0, strip.y_range(), edge)),
            Some(ColumnAfter) => shapes.push(Shape::vline(x1, strip.y_range(), edge)),
            Some(RowBefore) if r == rows.start => {
                shapes.push(Shape::hline(row.x_range(), row.top(), edge))
            }
            Some(RowAfter) if r + 1 == rows.end => {
                shapes.push(Shape::hline(row.x_range(), row.bottom() - 1., edge))
            }
            _ => {}
        }
    }

    pub(super) fn toc(&mut self, ui: &mut Ui, i: usize) {
        let t = self.t;
        let et = self.et;
        let id = Id::new(("toc-fold", i));
        let folded = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
        let headings: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .skip(i + 1)
            .filter_map(|(j, b)| {
                if let Kind::Heading(n @ 1..=3) = b.kind {
                    Some((j, b, n))
                } else {
                    None
                }
            })
            .collect();
        Frame::new()
            .fill(t.surface())
            .stroke(Stroke::new(1.0_f32, t.hairline()))
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                    Icon::ListOrdered.paint(ui, r, color(t.accent), 18.);
                    ui.label(
                        RichText::new(if et {
                            "Automaatne sisukord"
                        } else {
                            "Table of contents"
                        })
                        .font(ui::semi(14.)),
                    );
                    ui.label(
                        RichText::new(headings.len().to_string())
                            .color(t.muted())
                            .size(12.),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::icon_button(
                            ui,
                            t,
                            if folded {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronUp
                            },
                            if et {
                                "Ava või sule sisukord"
                            } else {
                                "Expand or collapse contents"
                            },
                            false,
                        )
                        .clicked()
                        {
                            ui.data_mut(|d| d.insert_temp(id, !folded));
                        }
                    });
                });
                if folded {
                    return;
                }
                ui::hairline(ui, t);
                if headings.is_empty() {
                    ui.label(
                        RichText::new(if et {
                            "Lisa sisukorra järele pealkirju tasemel 1–3."
                        } else {
                            "Add headings of levels 1–3 below this block."
                        })
                        .color(t.muted()),
                    );
                }
                for (j, b, n) in headings {
                    let name = if b.number.is_empty() {
                        b.text.clone()
                    } else {
                        format!("{}  {}", b.number, b.text)
                    };
                    let (r, res) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let res = res.on_hover_cursor(CursorIcon::PointingHand);
                    if res.hovered() {
                        ui.painter().rect_filled(r, 5., t.hover());
                    }
                    let at = r.left() + 6. + (n - 1) as f32 * 16.;
                    let mut job = LayoutJob::simple_singleline(
                        name.clone(),
                        if n == 1 {
                            ui::semi(14.)
                        } else {
                            ui::sans(13.5)
                        },
                        if res.hovered() {
                            color(t.accent)
                        } else {
                            color(t.ink)
                        },
                    );
                    job.wrap =
                        text::TextWrapping::truncate_at_width((r.right() - at - 6.).max(40.));
                    let gal = ui.fonts_mut(|f| f.layout_job(job));
                    ui.painter().galley(
                        pos2(at, r.center().y - gal.size().y / 2.),
                        gal,
                        color(t.ink),
                    );
                    if res.on_hover_text(name).clicked() {
                        self.state.object_action = Some((i, ObjectAction::Navigate(j)));
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{formatting, markdown::parse};
    #[test]
    fn adjacent_tables_accept_a_real_paragraph_without_splitting_metadata() {
        let text = "---\npdf-cover: true\n---\n\n| A | B |\n|---|---|\n\n<!-- table-no-header -->\n| U | V |\n|---|---|\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 4);
        assert_eq!(boundary(text, &blocks, 1), None);
        let at = boundary(text, &blocks, 2).unwrap();
        assert!(text[at..].starts_with(crate::tables::NO_HEADER));
        let (s, start) = formatting::insert_at(text, at, "");
        let all = parse(&s);
        assert_eq!(all.len(), 5);
        assert_eq!(all[2].range, start..start);
        assert_eq!(
            all[2].edit(&s, "Vahele"),
            text.replace("<!--", "Vahele\n\n<!--")
        );
        assert!(matches!(all[3].kind, Kind::Cell { header: false, .. }));
    }
    #[test]
    fn directives_are_objects_and_escaped_or_fenced_examples_are_text() {
        let text = "<!-- toc -->\n\n# Õun\n\n<!-- pagebreak -->\n\n\\<!-- toc -->\n\n~~~md\n<!-- toc -->\n~~~";
        let blocks = parse(text);
        assert_eq!(blocks.iter().filter(|b| b.kind == Kind::Toc).count(), 1);
        assert_eq!(blocks[2].kind, Kind::PageBreak);
        assert_eq!(&text[extent(text, &blocks, 0)], "<!-- toc -->");
        assert_eq!(&text[extent(text, &blocks, 2)], "<!-- pagebreak -->");
    }
    #[test]
    fn block_extent_keeps_the_callout_and_picture_settings() {
        let text = "> [!NOTE]\n> A\n>\n> B\n\n<!-- image: left 38 wrap -->\n![Logo](logo.png)\n";
        let rows = parse(text);
        assert_eq!(&text[extent(text, &rows, 1)], "> [!NOTE]\n> A\n>\n> B");
        assert_eq!(
            &text[extent(text, &rows, 2)],
            "<!-- image: left 38 wrap -->\n![Logo](logo.png)"
        );
    }
}
