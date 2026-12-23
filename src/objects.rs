//! Object commands shared by the floating toolbar, context menu and keyboard.
use super::*;
use crate::{
    pictures::Placement as Picture,
    reader::{Insert, ObjectAction as Action},
    tables::{Action as Table, Selection},
};
use pdf::FieldAlign::{Center, Left, Right};

const PAGE_BREAK: &str = "<!-- pagebreak -->";

fn insert_break(source: &str, at: usize) -> (String, usize) {
    let (mut text, start) = formatting::insert_at(source, at, PAGE_BREAK);
    let end = start + PAGE_BREAK.len();
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    if text.len() == end {
        text.push_str(&nl.repeat(2));
    }
    let caret = end
        + text[end..]
            .chars()
            .take_while(|c| matches!(c, '\n' | '\r'))
            .count();
    (text, caret)
}
impl App {
    pub(super) fn page_break(&mut self) {
        let at = self.reading.tools.gap.unwrap_or_else(|| {
            let caret = self.target_range(false).start;
            let ix = self
                .reading
                .tools
                .target
                .or(self.reading.active)
                .unwrap_or(self.reading.first);
            if !self.source
                && let Some(b) = self.rows.get(ix)
            {
                let whole = reader::extent(&self.doc.text, &self.rows, ix);
                if !matches!(b.kind, Kind::Body)
                    || b.indent > 0
                    || b.group != 0
                    || b.spans.last().is_some_and(|s| caret == s.src.end)
                {
                    return whole.end;
                }
                if b.spans.first().is_some_and(|s| caret == s.src.start) {
                    return whole.start;
                }
            }
            caret
        });
        let (s, pos) = insert_break(&self.doc.text, at);
        self.formatted(s, pos);
    }

    fn insert_object(&mut self, at: usize, kind: Insert) {
        use Insert::*;
        self.reading.tools.reset();
        let body = match kind {
            Table | Image => {
                self.insert_at = Some(at);
                self.reading.active = None;
                if kind == Table {
                    self.table = Some((3, 4, true));
                } else {
                    self.menu_link = Some(ribbon::LinkForm {
                        text: String::new(),
                        target: String::new(),
                        image: true,
                        range: at..at,
                        placement: Picture::default(),
                        editing: false,
                    });
                }
                return;
            }
            Paragraph => "",
            Heading => "## ",
            List => "- ",
            Code => "~~~\n…\n~~~",
            Formula => "$$x^2$$",
            Diagram => {
                self.insert_at = Some(at);
                self.new_diagram();
                return;
            }
            Quote => "> …",
            Divider => "---",
            Toc => "<!-- toc -->",
            PageBreak => {
                let (s, pos) = insert_break(&self.doc.text, at);
                self.formatted(s, pos);
                return;
            }
        };
        let (s, start) = formatting::insert_at(&self.doc.text, at, body);
        let cursor = if matches!(kind, Heading | List) {
            start + body.len()
        } else {
            start
        };
        self.formatted(s, cursor);
        if let Some(ix) = self.reading.active
            && self.rows.get(ix).is_some_and(reader::solid)
        {
            self.reading.tools.select(ix);
        }
    }

    fn table_change(&mut self, area: &Selection, change: Option<(String, usize)>) {
        if let Some((next, target)) = change {
            self.reading.selection = None;
            self.changed(next);
            self.reparse();
            self.reading.heights.truncate(area.first);
            if let Some(cell) = self.rows.get(target) {
                self.go(cell.location(&self.doc.text, 0, false), true, Jump::Near);
                self.reading.tools.select(target);
            }
        } else {
            self.say(self.tr(
                "Seda tabelit saab muuta lähtekoodivaates",
                "Edit this table in Source view",
            ));
        }
    }

    pub(super) fn object_action(&mut self, ctx: &Context, ix: usize, action: Action) {
        use Action::*;
        if (self.read_only || self.sample)
            && !matches!(action, Copy(_) | Navigate(_) | SelectTable | ToggleToc)
        {
            return;
        }
        if let Insert(at, kind) = action {
            self.insert_object(at, kind);
            return;
        }
        let Some(b) = self.rows.get(ix) else { return };
        let source = &self.doc.text;
        let range = reader::extent(source, &self.rows, ix);
        let area = self
            .reading
            .tools
            .area(&self.rows)
            .filter(|a| a.coordinates(ix).is_some())
            .or_else(|| Selection::at(&self.rows, ix));
        match action {
            Insert(..) => unreachable!(),
            Navigate(j) => {
                if let Some(row) = self.rows.get(j) {
                    self.go(row.range.start, false, Jump::Top);
                }
            }
            ToggleToc => {
                ctx.data_mut(|d| {
                    let id = Id::new(("toc-fold", ix));
                    d.insert_temp(id, !d.get_temp::<bool>(id).unwrap_or_default());
                });
            }
            Copy(_) | Cut => {
                let markdown = matches!(action, Copy(true));
                let text = if let Some(ref a) = area {
                    if markdown {
                        a.markdown(source)
                    } else {
                        Some(a.text(&self.rows))
                    }
                } else if markdown {
                    Some(source[range].to_owned())
                } else {
                    Some(b.text.clone())
                };
                if let Some(text) = text {
                    ctx.copy_text(text);
                } else {
                    self.say(self.tr("Kopeeri lähtekoodivaates", "Copy in Source view"));
                    return;
                }
                if matches!(action, Cut)
                    && let Some(a) = area
                {
                    self.table_change(&a, a.replace(source, None));
                }
            }
            SelectTable => {
                if let Some(a) = area {
                    self.reading
                        .tools
                        .extend(a.first, a.index(a.rows - 1, a.cols - 1));
                }
            }
            Table(op) => {
                if let Some(a) = area {
                    self.table_change(&a, a.edit(source, op));
                }
            }
            Clear => {
                if let Some(a) = area {
                    self.table_change(&a, a.replace(source, None));
                }
            }
            Paste => {
                if let Some(a) = area {
                    match arboard::Clipboard::new().and_then(|mut clip| clip.get_text()) {
                        Ok(text) => self.table_change(&a, a.replace(source, Some(&text))),
                        Err(_) => {
                            self.say(self.tr("Lõikelaual pole teksti", "No text on clipboard"))
                        }
                    }
                }
            }
            Delete => self.delete_object(ix),
            Duplicate => {
                let (s, pos) = formatting::insert_at(source, range.end, &source[range]);
                self.formatted(s, pos);
            }
            Align(_) | Wrap => {
                let (mut p, _) = Picture::at(source, b.range.start);
                if let Align(side) = action {
                    p.side = side;
                    if side == Center {
                        p.wrap = false
                    }
                } else {
                    p.wrap = !p.wrap;
                    if p.wrap {
                        if p.side == Center {
                            p.side = Left
                        }
                        if p.width == 0 || p.width > 75 {
                            p.width = 40
                        }
                    }
                }
                let next = p.apply(source, b.range.start);
                self.changed(next);
                self.reparse();
                self.reading.tools.select(ix);
                if let Some(row) = self.rows.get(ix) {
                    self.reading.caret = row.range.start;
                }
            }
            Indent(out) => {
                self.reading.caret = b.range.start;
                self.indent_item(out);
            }
            Prefix(prefix) => {
                let (s, at) = formatting::lines(source, range.start..range.start, prefix);
                self.formatted(s, at);
            }
            QuoteType(label) => {
                let mut next = source.to_string();
                let mut end = range.start;
                if b.quote != Some(markdown::Quote::Plain)
                    && let Some((first, _)) = source[range.clone()].split_once('\n')
                    && first.trim().starts_with("> [!")
                {
                    end += first.len() + 1;
                }
                let nl = if source.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let marker = if label.is_empty() {
                    String::new()
                } else {
                    format!("> [!{label}]{nl}")
                };
                next.replace_range(range.start..end, &marker);
                self.formatted(next, range.start + marker.len() + 2);
            }
            Edit => match &b.kind {
                Kind::Cell { .. } => self.go(b.location(source, 0, false), true, Jump::Near),
                Kind::Image(path) => {
                    self.menu_link = Some(ribbon::LinkForm {
                        text: b.text.clone(),
                        target: path.clone(),
                        image: true,
                        range,
                        placement: Picture::at(source, b.range.start).0,
                        editing: true,
                    })
                }
                Kind::Code(_) | Kind::Math(_) => self.expression = Some(Expression::new(b.clone())),
                _ => {
                    let (mut s, at) = if b.quote.is_some() {
                        formatting::quote(source, range.clone(), true)
                    } else {
                        formatting::lines(source, range.clone(), "")
                    };
                    if b.quote.is_some_and(|q| q != markdown::Quote::Plain)
                        && let Some((first, _)) = s[at..].split_once('\n')
                        && first.trim().starts_with("[!")
                    {
                        s.replace_range(at..at + first.len() + 1, "");
                    }
                    self.formatted(s, at);
                }
            },
        }
    }
    pub(super) fn delete_object(&mut self, ix: usize) {
        let range = reader::extent(&self.doc.text, &self.rows, ix);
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

    fn focus_gap(&mut self, ctx: &Context, ix: usize) -> bool {
        let Some(at) = reader::boundary(&self.doc.text, &self.rows, ix) else {
            return false;
        };
        if let Some(id) = self.reading.edit_id.take() {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        self.reading.active = None;
        self.reading.selection = None;
        self.reading.focus_caret = None;
        self.reading.caret = at;
        self.reading.tools.reset();
        self.reading.tools.gap = Some(at);
        self.reading
            .go(ix.min(self.rows.len().saturating_sub(1)), Jump::Near);
        true
    }

    pub(super) fn move_to(&mut self, ix: usize) {
        let Some(b) = self.rows.get(ix) else { return };
        let solid = reader::solid(b);
        self.go(b.location(&self.doc.text, 0, false), true, Jump::Near);
        if solid {
            self.reading.tools.select(ix);
        }
    }

    pub(super) fn selection_keys(&mut self, ctx: &Context) -> bool {
        let Some(range) = self.reading.selection.clone() else {
            return false;
        };
        let key = |k| ctx.input_mut(|s| s.consume_key(Modifiers::NONE, k));
        if key(Key::ArrowLeft) || key(Key::ArrowUp) {
            self.go(range.start, true, Jump::Near);
            return true;
        }
        if key(Key::ArrowRight) || key(Key::ArrowDown) {
            self.go(range.end, true, Jump::Near);
            return true;
        }
        if self.read_only {
            return false;
        }
        let mut replace = None;
        let mut cut = false;
        ctx.input_mut(|s| {
            s.events.retain(|e| {
                match e {
                    Event::Cut => cut = true,
                    Event::Text(text) | Event::Paste(text) if !text.is_empty() => {
                        replace.get_or_insert_with(String::new).push_str(text)
                    }
                    _ => return true,
                }
                false
            })
        });
        if cut {
            self.reading
                .copy_blocks(ctx, &self.rows, &self.doc.text, false);
        }
        if key(Key::Enter) {
            replace = Some("\n\n".into());
        }
        if !cut && replace.is_none() && !key(Key::Delete) && !key(Key::Backspace) {
            return false;
        }
        let mut text = self.doc.text.to_string();
        let mut insert = replace.unwrap_or_default();
        if text.contains("\r\n") {
            insert = insert.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        let at = range.start + insert.len();
        text.replace_range(range, &insert);
        self.formatted(text, at);
        true
    }

    pub(super) fn object_keys(&mut self, ctx: &Context) -> bool {
        let key = |m, k| ctx.input_mut(|s| s.consume_key(m, k));
        let editing = !self.read_only;
        if editing && let Some(at) = self.reading.tools.gap {
            let input = ctx.input_mut(|s| {
                let mut text = String::new();
                s.events.retain(|event| match event {
                    Event::Text(v) | Event::Paste(v) => {
                        text.push_str(v);
                        false
                    }
                    _ => true,
                });
                text
            });
            if !input.is_empty() || key(Modifiers::NONE, Key::Enter) {
                let (s, start) = formatting::insert_at(&self.doc.text, at, &input);
                let len = input
                    .replace("\r\n", "\n")
                    .replace(
                        '\n',
                        if self.doc.text.contains("\r\n") {
                            "\r\n"
                        } else {
                            "\n"
                        },
                    )
                    .len();
                self.formatted(s, start + len);
                return true;
            }
            let boundary = self.rows.partition_point(|b| b.range.start < at);
            if key(Modifiers::NONE, Key::ArrowUp) {
                if let Some(ix) = boundary.checked_sub(1) {
                    self.move_to(ix)
                }
                return true;
            }
            if key(Modifiers::NONE, Key::ArrowDown) {
                self.move_to(boundary);
                return true;
            }
            return false;
        }
        let focused = self
            .reading
            .edit_id
            .is_some_and(|id| ctx.memory(|m| m.has_focus(id)));
        let Some(ix) = self
            .reading
            .tools
            .target
            .or(self.reading.active.filter(|_| focused))
        else {
            return false;
        };
        let Some(b) = self.rows.get(ix) else {
            return false;
        };
        let grid = self.reading.tools.cells;
        let area = Selection::at(&self.rows, ix);
        let object = reader::solid(b) && area.is_none();
        if let Some(ref a) = area {
            for (k, dr, dc) in [
                (Key::ArrowUp, -1, 0),
                (Key::ArrowDown, 1, 0),
                (Key::ArrowLeft, 0, -1),
                (Key::ArrowRight, 0, 1),
            ] {
                if key(Modifiers::SHIFT, k) {
                    let end = a.index(
                        a.row.saturating_add_signed(dr).min(a.rows - 1),
                        a.col.saturating_add_signed(dc).min(a.cols - 1),
                    );
                    self.reading
                        .tools
                        .extend(grid.map_or(ix, |c| c.anchor), end);
                    self.reading.go(end, Jump::Near);
                    return true;
                }
            }
        }
        let selected = grid.is_some()
            || object && editing
            || (area.is_some() && editing && self.reading.selection.is_none());
        let event = ctx.input_mut(|s| {
            let n = s.events.iter().position(|event| match event {
                Event::Copy => selected,
                Event::Cut => editing && selected,
                Event::Paste(v) => {
                    editing && area.is_some() && (grid.is_some() || v.contains(['\n', '\t', '\r']))
                }
                _ => false,
            })?;
            Some(s.events.remove(n))
        });
        if let Some(event) = event {
            match event {
                Event::Copy => self.object_action(ctx, ix, Action::Copy(object)),
                Event::Cut if object => {
                    self.object_action(ctx, ix, Action::Copy(true));
                    self.delete_object(ix);
                }
                Event::Cut => self.object_action(ctx, ix, Action::Cut),
                Event::Paste(text) => {
                    if let Some(a) = self.reading.tools.area(&self.rows).or(area) {
                        self.table_change(&a, a.replace(&self.doc.text, Some(&text)));
                    }
                }
                _ => {}
            }
            return true;
        }
        if !editing {
            return false;
        }
        if grid.is_some()
            && let Some(a) = &area
        {
            for (k, dc) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
                if key(Modifiers::NONE, k) {
                    self.move_to(a.index(a.row, a.col.saturating_add_signed(dc).min(a.cols - 1)));
                    return true;
                }
            }
            if key(Modifiers::NONE, Key::Enter) {
                self.move_to(ix);
                return true;
            }
        }
        if (grid.is_some() || object) && key(Modifiers::NONE, Key::Delete) {
            self.object_action(
                ctx,
                ix,
                if object {
                    Action::Delete
                } else {
                    Action::Clear
                },
            );
            return true;
        }
        if object && key(Modifiers::NONE, Key::Enter) {
            if matches!(b.kind, Kind::Code(_) | Kind::Math(_) | Kind::Image(_)) {
                self.object_action(ctx, ix, Action::Edit);
            } else if matches!(b.kind, Kind::Toc) {
                self.object_action(ctx, ix, Action::ToggleToc);
            } else {
                self.focus_gap(ctx, ix + 1);
            }
            return true;
        }
        if object || area.is_some() {
            for (k, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
                if (object
                    || grid.is_some()
                    || if up {
                        self.reading.first_line
                    } else {
                        self.reading.last_line
                    })
                    && key(Modifiers::NONE, k)
                {
                    if let Some(a) = area {
                        if up && a.row > 0 {
                            self.move_to(ix - a.cols);
                        } else if !up && a.row + 1 < a.rows {
                            self.move_to(ix + a.cols);
                        } else {
                            let edge = if up {
                                a.first
                            } else {
                                a.first + a.rows * a.cols
                            };
                            if !self.focus_gap(ctx, edge) {
                                self.move_to(edge.saturating_sub(usize::from(up)));
                            }
                        }
                    } else if !self.focus_gap(ctx, ix + usize::from(!up)) {
                        self.move_to(if up { ix.saturating_sub(1) } else { ix + 1 });
                    }
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Copy)]
struct Command {
    icon: Icon,
    label: &'static str,
    action: Action,
    active: bool,
    enabled: bool,
    hint: &'static str,
}
impl Command {
    fn new(icon: Icon, label: &'static str, action: Action) -> Self {
        Self {
            icon,
            label,
            action,
            active: false,
            enabled: true,
            hint: "",
        }
    }
    fn active(mut self, value: bool) -> Self {
        self.active = value;
        self
    }
    fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    fn hint(mut self, value: &'static str) -> Self {
        self.hint = value;
        self
    }
}

fn command_menu(
    ui: &mut Ui,
    t: &Theme,
    items: &[Command],
    preview: &mut Option<Table>,
) -> Option<Action> {
    ui.set_width(252.);
    ui.set_max_height((ui.ctx().content_rect().height() - 60.).max(95.));
    ui.spacing_mut().item_spacing.y = 1.;
    let mut choice = None;
    ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() - 60.).max(95.))
        .show(ui, |ui| {
            for &cmd in items {
                let mut danger;
                let theme = if matches!(cmd.action, Action::Delete) {
                    ui::hairline(ui, t);
                    danger = t.clone();
                    danger.ink = if t.dark() {
                        [255, 133, 135]
                    } else {
                        [186, 44, 55]
                    };
                    &danger
                } else {
                    t
                };
                let r = ui.add_enabled_ui(cmd.enabled, |ui| {
                    ui::menu_item(ui, theme, Some(cmd.icon), cmd.label, cmd.hint, cmd.active)
                });
                if r.inner {
                    choice = Some(cmd.action);
                }
                if cmd.enabled
                    && ui.rect_contains_pointer(r.response.rect)
                    && let Action::Table(op) = cmd.action
                {
                    *preview = Some(op);
                }
            }
        });
    choice
}

impl App {
    fn commands(&self, ix: usize) -> (Vec<Command>, Vec<Command>) {
        use Action as A;
        use Command as C;
        use Icon as I;
        let l = |a: &'static str, b: &'static str| if self.prefs.et { a } else { b };
        let b = &self.rows[ix];
        let mut bar = vec![];
        let mut menu = vec![];
        let range = reader::extent(&self.doc.text, &self.rows, ix);
        let before = C::new(
            I::ChevronUp,
            l("Lisa lõik ette", "Paragraph before"),
            A::Insert(range.start, Insert::Paragraph),
        );
        let after = C::new(
            I::ChevronDown,
            l("Lisa lõik järele", "Paragraph after"),
            A::Insert(range.end, Insert::Paragraph),
        );
        let copy =
            C::new(I::Copy, l("Kopeeri lahtrid", "Copy cells"), A::Copy(false)).hint("Ctrl+C");
        let markdown = C::new(
            I::CodeXml,
            l("Kopeeri Markdownina", "Copy as Markdown"),
            A::Copy(true),
        );
        let normal = C::new(
            I::Pilcrow,
            l("Muuda tavatekstiks", "Convert to text"),
            A::Edit,
        );
        let delete = C::new(
            I::Trash,
            if matches!(b.kind, Kind::Cell { .. }) {
                l("Kustuta tabel", "Delete table")
            } else {
                l("Kustuta plokk", "Delete block")
            },
            A::Delete,
        );
        if self.read_only {
            return (vec![copy, markdown], menu);
        }
        match &b.kind {
            Kind::Cell { .. } => {
                let Some(a) = self
                    .reading
                    .tools
                    .area(&self.rows)
                    .or_else(|| Selection::at(&self.rows, ix))
                else {
                    return (bar, menu);
                };
                bar.extend([
                    C::new(
                        I::RowPlus,
                        l("Lisa rida alla", "Insert row below"),
                        A::Table(Table::RowAfter),
                    ),
                    C::new(
                        I::ColumnPlus,
                        l("Lisa veerg paremale", "Insert column right"),
                        A::Table(Table::ColumnAfter),
                    ),
                    C::new(
                        I::RowMinus,
                        l("Kustuta rida", "Delete row"),
                        A::Table(Table::RemoveRow),
                    )
                    .enabled(a.height < a.rows),
                    C::new(
                        I::ColumnMinus,
                        l("Kustuta veerg", "Delete column"),
                        A::Table(Table::RemoveColumn),
                    )
                    .enabled(a.width < a.cols),
                    copy,
                ]);
                menu.extend([
                    C::new(
                        I::Table2,
                        l("Vali kogu tabel", "Select whole table"),
                        A::SelectTable,
                    ),
                    C::new(
                        I::RowPlus,
                        l("Lisa rida üles", "Insert row above"),
                        A::Table(Table::RowBefore),
                    ),
                    C::new(
                        I::ColumnPlus,
                        l("Lisa veerg vasakule", "Insert column left"),
                        A::Table(Table::ColumnBefore),
                    ),
                    C::new(
                        I::Table2,
                        l("Päiserida", "Header row"),
                        A::Table(Table::Header),
                    )
                    .active(a.header),
                    C::new(
                        I::Clipboard,
                        l("Kleebi lahtritesse", "Paste into cells"),
                        A::Paste,
                    )
                    .hint("Ctrl+V"),
                    C::new(I::Minus, l("Tühjenda lahtrid", "Clear cells"), A::Clear).hint("Del"),
                ]);
            }
            Kind::Image(_) => {
                let p = Picture::at(&self.doc.text, b.range.start).0;
                for (icon, label, side) in [
                    (I::AlignLeft, l("Vasakule", "Left"), Left),
                    (I::AlignCenter, l("Keskele", "Centre"), Center),
                    (I::AlignRight, l("Paremale", "Right"), Right),
                ] {
                    bar.push(C::new(icon, label, A::Align(side)).active(p.side == side));
                }
                bar.push(
                    C::new(I::WrapText, l("Tekst ümber pildi", "Wrap text"), A::Wrap)
                        .active(p.wrap),
                );
                bar.push(C::new(
                    I::Settings2,
                    l("Suurus ja pildi sätted", "Size and image settings"),
                    A::Edit,
                ));
            }
            Kind::Code(_) | Kind::Math(_) => {
                bar.push(C::new(I::Pencil, l("Muuda", "Edit"), A::Edit));
                bar.push(C::new(
                    I::Copy,
                    l("Kopeeri sisu", "Copy source"),
                    A::Copy(false),
                ));
            }
            Kind::Toc => bar.push(C::new(
                I::ListOrdered,
                l("Ava või sule sisukord", "Expand or collapse contents"),
                A::ToggleToc,
            )),
            Kind::Rule | Kind::PageBreak => bar.extend([before, after, delete]),
            _ if b.quote.is_some() => {
                use markdown::Quote::*;
                for (icon, label, tag, q) in [
                    (I::Quote, l("Tsitaat", "Quote"), "", Plain),
                    (I::Info, l("Märkus", "Note"), "NOTE", Note),
                    (I::Lightbulb, l("Vihje", "Tip"), "TIP", Tip),
                    (
                        I::MessageSquareWarning,
                        l("Oluline", "Important"),
                        "IMPORTANT",
                        Important,
                    ),
                    (
                        I::TriangleAlert,
                        l("Hoiatus", "Warning"),
                        "WARNING",
                        Warning,
                    ),
                    (
                        I::OctagonAlert,
                        l("Ettevaatust", "Caution"),
                        "CAUTION",
                        Caution,
                    ),
                ] {
                    bar.push(C::new(icon, label, A::QuoteType(tag)).active(b.quote == Some(q)));
                }
                bar.push(normal);
            }
            Kind::Heading(n) => {
                for (i, prefix) in ["# ", "## ", "### ", "#### ", "##### ", "###### "]
                    .into_iter()
                    .enumerate()
                {
                    bar.push(
                        C::new(
                            I::Type,
                            l("Pealkirja tase", "Heading level"),
                            A::Prefix(prefix),
                        )
                        .active(i + 1 == *n as usize),
                    );
                }
                bar.push(normal);
            }
            _ if b.indent > 0 => {
                let numbered = b.prefix.ends_with('.');
                bar.extend([
                    C::new(I::List, l("Täpploend", "Bullet list"), A::Prefix("- "))
                        .active(!numbered && b.task.is_none()),
                    C::new(
                        I::ListOrdered,
                        l("Nummerdatud loend", "Numbered list"),
                        A::Prefix("1. "),
                    )
                    .active(numbered),
                    C::new(
                        I::ListChecks,
                        l("Ülesanded", "Task list"),
                        A::Prefix("- [ ] "),
                    )
                    .active(b.task.is_some()),
                    C::new(I::Outdent, l("Vähenda taanet", "Outdent"), A::Indent(true)),
                    C::new(I::Indent, l("Suurenda taanet", "Indent"), A::Indent(false)),
                    normal,
                ]);
            }
            _ => return (bar, menu),
        }
        menu.push(markdown);
        menu.push(C::new(
            I::Copy,
            l("Dubleeri plokk", "Duplicate block"),
            A::Duplicate,
        ));
        if !matches!(b.kind, Kind::Rule | Kind::PageBreak) {
            menu.extend([before, after]);
        }
        menu.push(
            C::new(
                I::PageBreak,
                l("Lisa leheküljepiir", "Insert page break"),
                A::Insert(range.end, Insert::PageBreak),
            )
            .hint("Ctrl+Enter"),
        );
        menu.push(delete);
        (bar, menu)
    }

    fn gap_menu(&mut self, ctx: &Context, t: &Theme, at: usize, pos: Pos2) {
        use Insert::*;
        let items = [
            (Icon::Pilcrow, "Tavalõik", "Paragraph", Paragraph),
            (Icon::Type, "Pealkiri", "Heading", Heading),
            (Icon::List, "Loend", "List", List),
            (Icon::Table2, "Tabel…", "Table…", Table),
            (Icon::Image, "Pilt…", "Image…", Image),
            (Icon::Quote, "Tsitaat", "Quote", Quote),
            (Icon::SquareCode, "Koodiplokk", "Code block", Code),
            (Icon::Sigma, "Valem", "Equation", Formula),
            (Icon::Workflow, "Diagramm", "Diagram", Diagram),
            (Icon::Minus, "Eraldusjoon", "Divider", Divider),
            (Icon::ListOrdered, "Sisukord", "Contents", Toc),
            (Icon::PageBreak, "Leheküljepiir", "Page break", PageBreak),
        ]
        .map(|(icon, et, en, k)| Command::new(icon, self.tr(et, en), Action::Insert(at, k)));
        let mut choice = None;
        let r = Area::new(Id::new("insert-gap"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .show(ctx, |ui| {
                ui::popup_frame(t).inner_margin(6).show(ui, |ui| {
                    choice = command_menu(ui, t, &items, &mut None);
                });
            });
        if let Some(action) = choice {
            self.object_action(ctx, 0, action);
        } else if r.response.clicked_elsewhere()
            && !ctx.input(|s| {
                s.pointer.any_released()
                    && pos.distance(s.pointer.interact_pos().unwrap_or_default()) < 25.
            })
        {
            self.reading.tools.menu_gap = None;
        }
    }

    pub(super) fn object_bar(&mut self, ctx: &Context, t: &Theme, view: Rect) {
        if self.source
            || self.sample
            || self.gallery
            || self.menu_link.is_some()
            || self.expression.is_some()
            || self.table.is_some()
            || self.pending.is_some()
            || self.pdf_dialog.is_some()
            || self.recovery.is_some()
        {
            return;
        }
        if let Some(p) = ctx.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.any_pressed()))
            && !view.contains(p)
            && ctx
                .layer_id_at(p)
                .is_none_or(|id| id.order <= Order::Middle)
        {
            self.reading.tools.reset();
        }
        let tools = &self.reading.tools;
        if let Some((at, p)) = tools.menu_gap {
            self.gap_menu(ctx, t, at, p);
            return;
        }
        let (Some(ix), Some(bounds)) = (tools.target, tools.bounds) else {
            return;
        };
        if !tools.show
            || ix >= self.rows.len()
            || !view.intersects(tools.table_bounds.unwrap_or(bounds))
            || tools.drag.is_some()
            || self.read_only && tools.cells.is_none()
            || self.reading.selecting(ctx)
        {
            return;
        }
        let (bar, menu) = self.commands(ix);
        if bar.is_empty() {
            return;
        }
        let width = (bar.len() + usize::from(!menu.is_empty())) as f32 * 33. + 9.;
        let id = Id::new(("more-actions", ix));
        let context = self.reading.tools.context.take();
        if context.is_some() && !menu.is_empty() {
            Popup::open_id(ctx, id);
        }
        let mut choice = None;
        let mut preview = None;
        let top = self.reading.tools.table_bounds.unwrap_or(bounds).top();
        let y = if top >= view.top() + 47. {
            top - 45.
        } else if bounds.top() >= view.top() + 47. || bounds.bottom() < view.top() {
            view.top() + 2.
        } else if bounds.bottom() + 48. < view.bottom() {
            bounds.bottom() + 6.
        } else {
            view.top() + 3.
        };
        let pos = pos2(
            bounds.left().clamp(
                view.left() + 3.,
                (view.right() - width - 8.).max(view.left() + 3.),
            ),
            y,
        );
        let area = Area::new(Id::new("object-actions"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .default_size(vec2(width, 40.))
            .constrain_to(view);
        area.show(ctx, |ui| {
            ui::popup_frame(t).inner_margin(4).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(1., 0.);
                    for cmd in bar {
                        let response = ui
                            .add_enabled_ui(cmd.enabled, |ui| {
                                if let Action::Prefix(prefix) = cmd.action
                                    && prefix.starts_with('#')
                                {
                                    let level = prefix.trim().len();
                                    let text = format!("H{level}");
                                    let label = format!("{} {level}", cmd.label);
                                    let (r, res) =
                                        ui.allocate_exact_size(vec2(32., 30.), Sense::click());
                                    if cmd.active || res.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            6.,
                                            if cmd.active { t.wash() } else { t.hover() },
                                        );
                                    }
                                    ui.painter().text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        text,
                                        ui::semi(13.),
                                        if cmd.active {
                                            color(t.accent)
                                        } else {
                                            color(t.ink)
                                        },
                                    );
                                    res.on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(label)
                                } else {
                                    ui::icon_button(ui, t, cmd.icon, cmd.label, cmd.active)
                                }
                            })
                            .inner;
                        if response.hovered()
                            && let Action::Table(op) = cmd.action
                        {
                            preview = Some(op);
                        }
                        if response.clicked() {
                            choice = Some(cmd.action);
                        }
                    }
                    if !menu.is_empty() {
                        let more = ui::icon_button(
                            ui,
                            t,
                            Icon::Ellipsis,
                            self.tr("Veel toiminguid", "More actions"),
                            Popup::is_id_open(ctx, id),
                        );
                        if more.clicked() {
                            Popup::toggle_id(ctx, id);
                        }
                        ui::popup(t, id, &more, |ui| {
                            if let Some(action) = command_menu(ui, t, &menu, &mut preview) {
                                choice = Some(action);
                                Popup::close_id(ctx, id);
                            }
                        });
                    }
                });
            });
        });
        if self.reading.tools.preview != preview {
            self.reading.tools.preview = preview;
            ctx.request_repaint();
        }
        if let Some(action) = choice {
            self.object_action(ctx, ix, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn break_is_standalone_and_focus_follows_it() {
        for src in ["ÕunPuu", "Õun\r\n\r\nPuu", "Õun"] {
            let (s, at) = insert_break(src, "Õun".len());
            let rows = markdown::parse(&s);
            assert_eq!(rows[1].kind, Kind::PageBreak, "{s}");
            assert_eq!(rows[2].range.start, at);
            assert_eq!(&s[at..], if src.ends_with("Puu") { "Puu" } else { "" });
            if src.contains('\r') {
                assert!(!s.replace("\r\n", "").contains('\n'));
            }
        }
    }
    fn test_app(ctx: &Context, text: &str) -> App {
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        App::new(
            &cc,
            Document::new("test".into(), text.into()),
            Preferences::default(),
            Args {
                view: Some(false),
                ..Default::default()
            },
        )
    }
    fn press(app: &mut App, ctx: &Context, key: Key, modifiers: Modifiers) {
        let e = Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        };
        let _ = ctx.run_ui(
            RawInput {
                events: vec![e],
                modifiers,
                ..Default::default()
            },
            |_| app.shortcut(ctx),
        );
    }
    #[test]
    fn f4_switches_both_ways_in_continuous_and_page_view() {
        let ctx = Context::default();
        let mut app = test_app(&ctx, "Tekst");
        for enabled in [false, true] {
            app.pages.enabled = enabled;
            assert!(!app.read_only);
            press(&mut app, &ctx, Key::F4, Modifiers::NONE);
            assert!(app.read_only);
            press(&mut app, &ctx, Key::F4, Modifiers::NONE);
            assert!(!app.read_only);
            assert_eq!(app.show_pages(), enabled);
        }
        app.drafts.finish();
    }

    #[test]
    fn shortcut_in_table_and_gap_respects_the_whole_object() {
        let ctx = Context::default();
        let text = "| A | B |\n|---|---|\n| 1 | 2 |\n\n<!-- table-no-header -->\n| C |\n|---|";
        let mut app = test_app(&ctx, text);
        app.reading.tools.select(2);
        app.reading.last_line = true;
        press(&mut app, &ctx, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(app.reading.tools.gap, text.find("<!--"));
        assert_eq!(&*app.doc.text, text);
        press(&mut app, &ctx, Key::Enter, Modifiers::COMMAND);
        assert_eq!(
            &*app.doc.text,
            &text.replace("<!--", "<!-- pagebreak -->\n\n<!--")
        );
        press(&mut app, &ctx, Key::Z, Modifiers::COMMAND);
        assert_eq!(&*app.doc.text, text);
        app.reading.tools.select(1);
        press(&mut app, &ctx, Key::Enter, Modifiers::COMMAND);
        assert_eq!(
            &*app.doc.text,
            &text.replace("<!--", "<!-- pagebreak -->\n\n<!--")
        );
        app.drafts.finish();
    }

    #[test]
    fn select_all_copies_body_and_replaces_it_in_one_undo_step() {
        let ctx = Context::default();
        let meta = "---\r\npdf-layout: report\r\n---\r\n\r\n";
        let body = "# Õun\r\n\r\n| A | B |\r\n|---|---|\r\n| 1 | 2 |\r\n\r\n**Viimane**\r\n";
        let source = format!("{meta}{body}");
        let mut app = test_app(&ctx, &source);
        let theme = app.theme.clone();
        let frame = |app: &mut App, events, modifiers| {
            ctx.run_ui(
                RawInput {
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ui| {
                    app.shortcut(&ctx);
                    app.reparse();
                    app.content(ui, &theme);
                },
            )
            .platform_output
            .commands
            .into_iter()
            .find_map(|c| match c {
                OutputCommand::CopyText(t) => Some(t),
                _ => None,
            })
        };
        for readonly in [true, false] {
            app.set_reading(readonly);
            app.reading.tools.extend(1, 2);
            press(&mut app, &ctx, Key::A, Modifiers::COMMAND);
            assert!(app.reading.tools.cells.is_none());
            assert_eq!(
                frame(&mut app, vec![Event::Copy], Modifiers::COMMAND).unwrap(),
                "Õun\n\nA\tB\n1\t2\n\nViimane"
            );
            assert_eq!(
                frame(
                    &mut app,
                    vec![Event::Copy],
                    Modifiers::COMMAND | Modifiers::SHIFT
                )
                .unwrap(),
                body
            );
            let release = Event::Key {
                key: Key::C,
                physical_key: None,
                modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
                pressed: false,
                repeat: false,
            };
            assert_eq!(
                frame(&mut app, vec![Event::Copy, release], Modifiers::NONE).unwrap(),
                body
            );
            frame(
                &mut app,
                vec![Event::Paste("Tere\n\nMaailm".into())],
                Modifiers::NONE,
            );
            if readonly {
                assert_eq!(&*app.doc.text, &source);
            } else {
                assert_eq!(&*app.doc.text, &format!("{meta}Tere\r\n\r\nMaailm"));
                press(&mut app, &ctx, Key::Z, Modifiers::COMMAND);
                assert_eq!(&*app.doc.text, &source);
                assert!(!app.reading.spanning());
            }
        }
        app.drafts.finish();
    }

    #[test]
    fn grid_keys_clipboard_undo_and_read_only_guards() {
        let ctx = Context::default();
        let text = "| A | B | C |\n|---|---|---|\n| 1 | 2 | 3 |";
        let mut app = test_app(&ctx, text);
        app.reading.tools.select(1);
        press(&mut app, &ctx, Key::ArrowDown, Modifiers::SHIFT);
        press(&mut app, &ctx, Key::ArrowRight, Modifiers::SHIFT);
        let clipboard = |app: &mut App, e: Event| {
            ctx.run_ui(
                RawInput {
                    events: vec![e],
                    ..Default::default()
                },
                |_| app.shortcut(&ctx),
            )
            .platform_output
            .commands
        };
        app.read_only = true;
        let events = clipboard(&mut app, Event::Copy);
        assert!(
            events
                .iter()
                .any(|e| matches!(e,OutputCommand::CopyText(t) if t=="B\tC\n2\t3"))
        );
        clipboard(&mut app, Event::Cut);
        clipboard(&mut app, Event::Paste("fail\tbad".into()));
        press(&mut app, &ctx, Key::Delete, Modifiers::NONE);
        assert_eq!(&*app.doc.text, text);
        app.read_only = false;
        clipboard(&mut app, Event::Paste("a\tb\tc\nx\ty\tz\n4\t5\t6".into()));
        assert_eq!(app.rows.len(), 12);
        assert_eq!(app.rows[11].text, "6");
        press(&mut app, &ctx, Key::Z, Modifiers::COMMAND);
        assert_eq!(&*app.doc.text, text);
        app.drafts.finish();
    }
}
