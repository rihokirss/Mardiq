//! A document selection is independent of which TextEdit happens to be visible.
//! Keep endpoints in displayed UTF-8 bytes, resolving to Markdown only for edits.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Point {
    row: usize,
    byte: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Span {
    start: Point,
    end: Point,
    // A drag inside one cell selects text. Ctrl+A can also have both
    // endpoints in one cell when the entire document is a one-cell table.
    cell_text: bool,
}

impl Span {
    fn between(rows: &[Block], a: Point, b: Point) -> Self {
        let (mut start, mut end) = (a.min(b), a.max(b));
        // A selection leaving a table includes the complete table. Within it
        // the existing rectangular selection still owns the gesture.
        if let Some(table) = crate::tables::Selection::at(rows, start.row) {
            start.row = table.first;
            start.byte = 0;
        }
        if let Some(table) = crate::tables::Selection::at(rows, end.row) {
            end.row = table.first + table.rows * table.cols - 1;
            end.byte = rows[end.row].text.len();
        }
        Self {
            start,
            end,
            cell_text: false,
        }
    }

    fn bytes(self, i: usize, b: &Block) -> Range<usize> {
        let start = if i == self.start.row {
            self.start.byte
        } else {
            0
        };
        let end = if i == self.end.row {
            self.end.byte
        } else {
            b.text.len()
        };
        start..end
    }

    fn source(self, rows: &[Block], source: &str) -> Range<usize> {
        if self.cell_text {
            let cell = &rows[self.start.row];
            let start = cell.location(source, self.start.byte, false);
            return start..cell.location(source, self.end.byte, true).max(start);
        }
        let edge = |p: Point, end: bool| {
            let b = &rows[p.row];
            if solid(b) || p.byte == if end { b.text.len() } else { 0 } {
                // A quote panel can contain several independently selectable paragraphs.
                let mut range = extent(source, rows, p.row);
                if b.group != 0 {
                    if p.row > 0 && rows[p.row - 1].group == b.group {
                        range.start = source[..b.range.start].rfind('\n').map_or(0, |i| i + 1);
                    }
                    if rows
                        .get(p.row + 1)
                        .is_some_and(|next| next.group == b.group)
                    {
                        range.end = b.range.start
                            + source[b.range.clone()].trim_end_matches(['\r', '\n']).len();
                    }
                }
                if end { range.end } else { range.start }
            } else {
                b.location(source, p.byte, end)
            }
        };
        let start = edge(self.start, false);
        let end = edge(self.end, true).max(start);
        if self.end.row + 1 == rows.len() && source[end..].trim().is_empty() {
            start..source.len()
        } else {
            start..end
        }
    }

    fn plain(self, rows: &[Block], source: &str) -> String {
        if self.cell_text {
            return rows[self.start.row].text[self.start.byte..self.end.byte].to_owned();
        }
        let mut out = String::new();
        for i in self.start.row..=self.end.row {
            let b = &rows[i];
            let bytes = self.bytes(i, b);
            if bytes.is_empty() && !solid(b) && !b.text.is_empty() {
                continue;
            }
            if i > self.start.row {
                let prev = &rows[i - 1];
                match (&prev.kind, &b.kind) {
                    (Kind::Cell { table: a, last, .. }, Kind::Cell { table: b, .. }) if a == b => {
                        out.push(if *last { '\n' } else { '\t' })
                    }
                    _ if out.is_empty() => (),
                    _ if prev.indent > 0 && b.indent > 0 => out.push('\n'),
                    _ => out.push_str("\n\n"),
                }
            }
            if bytes.start == 0 {
                for _ in 1..b.indent {
                    out.push_str("  ");
                }
                if let Some((_, checked)) = b.task {
                    out.push_str(if checked { "☒ " } else { "☐ " });
                } else {
                    for marker in [&b.number, &b.prefix] {
                        if !marker.is_empty() {
                            out.push_str(marker);
                            out.push(' ');
                        }
                    }
                }
            }
            match &b.kind {
                Kind::Cell { .. } => crate::tables::push_tsv_cell(&mut out, &b.text),
                Kind::Body | Kind::Heading(_) => out.push_str(&b.text[bytes]),
                Kind::Code(lang) if !lang.eq_ignore_ascii_case("mermaid") => {
                    out.push_str(b.text.trim_end_matches(['\n', '\r']))
                }
                // Keep objects with no plain-text equivalent usable on paste.
                _ => out.push_str(source[b.range.clone()].trim_end_matches(['\n', '\r'])),
            }
        }
        out
    }
}

struct Line {
    row: usize,
    rect: Rect,
    origin: Pos2,
    galley: Arc<Galley>,
    // Inline media uses two invisible glyphs in place of its original text.
    map: Vec<(usize, usize, bool)>,
}

impl Line {
    fn at(&self, pos: Pos2, b: &Block) -> Point {
        let index = self.galley.cursor_from_pos(pos - self.origin).index;
        let ch = original_index(&self.map, index);
        Point {
            row: self.row,
            byte: byte_at(&b.text, ch),
        }
    }

    fn paint(&self, painter: &Painter, b: &Block, bytes: Range<usize>, fill: Color32) {
        let cursor = |at| {
            let ch = b.text[..at].chars().count();
            let index = self
                .map
                .iter()
                .rev()
                .find(|(_, original, _)| *original <= ch)
                .map_or(
                    ch,
                    |&(shown, original, atom)| if atom { shown } else { shown + ch - original },
                );
            self.galley.layout_from_cursor(CCursor::new(index))
        };
        let a = cursor(bytes.start);
        let z = cursor(bytes.end);
        for i in a.row..=z.row {
            let row = &self.galley.rows[i];
            let mut r = row.rect().translate(self.origin.to_vec2());
            if i == z.row {
                r.max.x = r.min.x + row.x_offset(z.column);
            }
            if i == a.row {
                r.min.x += row.x_offset(a.column);
            }
            if r.width() > 0. {
                painter.rect_filled(r, 1., fill);
            }
        }
    }
}

pub(super) fn original_index(map: &[(usize, usize, bool)], shown: usize) -> usize {
    map.iter().rev().find(|(start, ..)| *start <= shown).map_or(
        shown,
        |&(start, original, atom)| {
            if atom {
                original
            } else {
                original + shown - start
            }
        },
    )
}

#[derive(Default)]
pub(super) struct DocumentSelection {
    anchor: Option<Point>,
    span: Option<Span>,
    lines: Vec<Line>,
}

impl Reading {
    pub fn selection_clipboard(&mut self, ui: &Ui, rows: &[Block], source: &str) {
        if self.spanning() && !ui.ctx().egui_wants_keyboard_input() {
            if ui.input_mut(|s| s.consume_key(Modifiers::NONE, Key::Escape)) {
                self.clear_blocks();
            } else if let Some(markdown) = ui.input_mut(|s| {
                let i = s.events.iter().position(|e| matches!(e, Event::Copy))?;
                s.events.remove(i);
                // egui-winit replaces the key-down with Copy, which has no
                // modifiers. A quick chord may already be released this frame.
                Some(s.modifiers.shift || s.events[i..].iter().any(|e| matches!(e,
                    Event::Key { key: Key::C, pressed: false, modifiers, .. } if modifiers.shift && modifiers.command)))
            }) {
                self
                    .copy_blocks(ui.ctx(), rows, source, markdown);
            }
        }
    }
    pub fn selected_bytes(&self, row: usize, block: &Block) -> Option<Range<usize>> {
        let span = self.blocks.span?;
        (span.start.row..=span.end.row)
            .contains(&row)
            .then(|| span.bytes(row, block))
    }
    pub fn select_between(
        &mut self,
        ctx: &Context,
        rows: &[Block],
        source: &str,
        a: (usize, usize),
        b: (usize, usize),
    ) {
        let point = |(row, col): (usize, usize)| Point {
            row,
            byte: byte_at(&rows[row].text, col),
        };
        let (a, b) = (point(a), point(b));
        let span = if a.row == b.row && matches!(rows[a.row].kind, Kind::Cell { .. }) {
            Span {
                start: a.min(b),
                end: a.max(b),
                cell_text: true,
            }
        } else {
            Span::between(rows, a, b)
        };
        self.select_span(ctx, rows, source, span);
    }

    pub fn spanning(&self) -> bool {
        self.blocks.span.is_some()
    }

    pub fn clear_blocks(&mut self) {
        self.blocks.anchor = None;
        if self.blocks.span.take().is_some() {
            self.selection = None;
        }
    }

    pub(super) fn dragging_blocks(&self) -> bool {
        self.blocks.anchor.is_some() && self.spanning()
    }

    fn select_span(&mut self, ctx: &Context, rows: &[Block], source: &str, span: Span) {
        if self.blocks.span == Some(span) {
            return;
        }
        if !self.spanning() {
            ctx.stop_dragging();
            ctx.plugin::<LabelSelectionState>().lock().clear_selection();
            self.selected_rows = 0..0;
            self.tools.reset();
            self.active = None;
            self.focus_visible = false;
            self.focus_caret = None;
            if let Some(id) = self.edit_id.take() {
                ctx.memory_mut(|m| m.surrender_focus(id));
                let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
                state.cursor.set_char_range(None);
                TextEdit::store_state(ctx, id, state);
            }
        }
        let range = span.source(rows, source);
        self.caret = range.start;
        self.selection = Some(range);
        self.blocks.span = Some(span);
        ctx.request_repaint();
    }

    pub fn select_all(&mut self, ctx: &Context, rows: &[Block], source: &str) {
        if let Some(last) = rows.last() {
            self.blocks.anchor = None;
            self.select_span(
                ctx,
                rows,
                source,
                Span {
                    start: Point { row: 0, byte: 0 },
                    cell_text: false,
                    end: Point {
                        row: rows.len() - 1,
                        byte: last.text.len(),
                    },
                },
            );
        }
    }

    pub fn copy_blocks(&self, ctx: &Context, rows: &[Block], source: &str, markdown: bool) {
        if let Some(span) = self.blocks.span {
            ctx.copy_text(if markdown {
                source[span.source(rows, source)].to_owned()
            } else {
                span.plain(rows, source)
            });
        }
    }
}

impl Page<'_> {
    pub(super) fn begin_selection(&mut self, ui: &Ui) {
        self.state.blocks.lines.clear();
        if self.specimen {
            return;
        }
        let ctx = ui.ctx();
        if ui.input(|s| s.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| {
                ui.clip_rect().contains(p) && ctx.layer_id_at(p) == Some(ui.layer_id())
            })
        {
            self.state.clear_blocks();
        }
    }

    pub(super) fn text_line(
        &mut self,
        i: usize,
        r: &Response,
        galley: &Arc<Galley>,
        origin: Pos2,
        map: &[(usize, usize, bool)],
    ) {
        if self.specimen || solid(&self.rows[i]) {
            return;
        }
        let pressed = r.is_pointer_button_down_on() && r.ctx.input(|s| s.pointer.primary_pressed());
        if !pressed && self.state.blocks.anchor.is_none() && !self.state.spanning() {
            return;
        }
        let line = Line {
            row: i,
            rect: r.rect,
            origin,
            galley: galley.clone(),
            map: map.to_vec(),
        };
        if pressed && let Some(p) = r.interact_pointer_pos() {
            self.state.blocks.anchor = Some(line.at(p, &self.rows[i]));
        }
        self.state.blocks.lines.push(line);
    }

    fn nearest_point(&self, pos: Pos2) -> Option<Point> {
        let distance = |r: Rect| (r.top() - pos.y).max(pos.y - r.bottom()).max(0.);
        let line = self
            .state
            .blocks
            .lines
            .iter()
            .min_by(|a, b| distance(a.rect).total_cmp(&distance(b.rect)));
        let object = self
            .state
            .tools
            .hits
            .iter()
            .filter(|(i, _)| solid(&self.rows[*i]))
            .min_by(|(_, a), (_, b)| {
                a.distance_sq_to_pos(pos)
                    .total_cmp(&b.distance_sq_to_pos(pos))
            });
        if let Some(&(row, rect)) = object
            && line.is_none_or(|l| rect.contains(pos) || distance(rect) < distance(l.rect))
        {
            return Some(Point { row, byte: 0 });
        }
        line.map(|l| l.at(pos, &self.rows[l.row]))
    }

    pub(super) fn finish_selection(&mut self, ui: &Ui) {
        if self.specimen {
            return;
        }
        let (pos, pressed, down, released, dragging) = ui.input(|s| {
            (
                s.pointer.interact_pos(),
                s.pointer.primary_pressed(),
                s.pointer.primary_down(),
                // Releasing at rest must not select one extra row after an
                // edge scroll moves the page between the last two frames.
                s.pointer.primary_released() && s.pointer.delta() != Vec2::ZERO,
                s.pointer.is_decidedly_dragging(),
            )
        });
        if pressed
            && let Some(i) = self.state.tools.drag.or(self.state.tools.target)
            && solid(&self.rows[i])
            && self
                .state
                .tools
                .bounds
                .is_some_and(|r| pos.is_some_and(|p| r.contains(p)))
        {
            self.state.blocks.anchor = Some(Point { row: i, byte: 0 });
        }
        if let Some(anchor) = self.state.blocks.anchor
            && (down || released)
            && (dragging || self.state.spanning() || self.state.tools.cells.is_some())
            && let Some(p) = pos
            && let Some(end) = self.nearest_point(ui.clip_rect().shrink(1.).clamp(p))
            && (self.state.spanning()
                || (anchor.row != end.row
                    && crate::tables::Selection::between(self.rows, anchor.row, end.row).is_none()))
        {
            let span = Span::between(self.rows, anchor, end);
            self.state
                .select_span(ui.ctx(), self.rows, &self.doc.text, span);
        }
        if !down {
            self.state.blocks.anchor = None;
        }
        self.state
            .selection_clipboard(ui, self.rows, &self.doc.text);
        let Some(span) = self.state.blocks.span else {
            return;
        };
        let fill = color(self.t.accent).gamma_multiply(if self.t.dark() { 0.35 } else { 0.23 });
        let selected = span.start.row..=span.end.row;
        for line in &self.state.blocks.lines {
            if selected.contains(&line.row) && ui.is_rect_visible(line.rect) {
                let b = &self.rows[line.row];
                line.paint(ui.painter(), b, span.bytes(line.row, b), fill);
            }
        }
        for &(i, rect) in &self.state.tools.hits {
            if selected.contains(&i) && solid(&self.rows[i]) {
                ui.painter().rect_filled(rect, 2., fill);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    #[test]
    fn reversed_selection_across_lists_tables_and_objects() {
        let source = "Algus õun\n\n## **Pealkiri**\n\n1. Üks\n2. Kaks\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![Pilt](foto.png)\n\nLõpp siin";
        let rows = parse(source);
        let a = Point {
            row: 0,
            byte: "Algus ".len(),
        };
        let z = Point {
            row: rows.len() - 1,
            byte: "Lõpp".len(),
        };
        let span = Span::between(&rows, z, a);
        assert_eq!(Span::between(&rows, a, z), span);
        assert_eq!(
            span.plain(&rows, source),
            "õun\n\nPealkiri\n\n1. Üks\n2. Kaks\n\nA\tB\n1\t2\n\n![Pilt](foto.png)\n\nLõpp"
        );
        assert_eq!(
            &source[span.source(&rows, source)],
            &source["Algus ".len()..source.len() - 5]
        );
        let cell = Point { row: 5, byte: 0 };
        let from_table = Span::between(&rows, cell, z);
        assert!(
            from_table
                .plain(&rows, source)
                .starts_with("A\tB\n1\t2\n\n")
        );
        assert!(source[from_table.source(&rows, source)].starts_with("| A | B |"));
        let to_table = Span::between(&rows, a, cell);
        assert!(to_table.plain(&rows, source).ends_with("A\tB\n1\t2"));
        assert!(source[to_table.source(&rows, source)].ends_with("| 1 | 2 |"));
    }

    #[test]
    fn quote_selection_does_not_expand_to_unselected_paragraphs() {
        let s = "> Esimene\n>\n> Teine\n>\n> Kolmas\n\nLõpp";
        let rows = parse(s);
        let span = Span::between(&rows, Point { row: 1, byte: 0 }, Point { row: 3, byte: 3 });
        assert_eq!(&s[span.source(&rows, s)], "> Teine\n>\n> Kolmas\n\nLõ");
    }
}
