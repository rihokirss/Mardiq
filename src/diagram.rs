//! Editable subset of Mermaid flowcharts. Only opt in to manual positioning
//! when the entire graph can be represented without dropping unknown syntax.
use crate::{
    icons::Icon,
    theme::{Theme, color, mix},
    ui,
};
use eframe::egui::{self, *};
use std::fmt::Write;
#[path = "connectors.rs"]
mod connectors;
#[path = "diagram_tools.rs"]
mod diagram_tools;
use connectors::{Ends, ROUTE, Route, Style as EdgeStyle, head};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Box,
    Round,
    Diamond,
}
impl Form {
    fn delimiters(self) -> (char, char) {
        match self {
            Self::Box => ('[', ']'),
            Self::Round => ('(', ')'),
            Self::Diamond => ('{', '}'),
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
struct Node {
    id: String,
    label: String,
    form: Form,
    pos: Pos2,
}
#[derive(Clone, PartialEq, Debug)]
struct Edge {
    style: EdgeStyle,
    from: usize,
    to: usize,
    label: String,
}
#[derive(Clone, PartialEq, Debug)]
struct Graph {
    direction: String,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}
const POS: &str = "%% mardiq-pos ";
const FORMS: [Form; 3] = [Form::Box, Form::Round, Form::Diamond];
fn decode(s: &str) -> Option<String> {
    let s = s.trim();
    let s = if let Some(inner) = s.strip_prefix('"') {
        inner.strip_suffix('"')?
    } else {
        if s.contains(['[', ']', '(', ')', '{', '}', '|', ';']) {
            return None;
        }
        s
    };
    if s.contains(['"', '<', '>', '`']) || s.contains("%%") {
        return None;
    }
    Some(
        s.replace("#quot;", "\"")
            .replace("#124;", "|")
            .replace("#60;", "<")
            .replace("#62;", ">")
            .replace("#96;", "`")
            .replace("#37;", "%")
            .replace("#35;", "#"),
    )
}
fn encode(s: &str) -> String {
    s.replace('#', "#35;")
        .replace('%', "#37;")
        .replace('"', "#quot;")
        .replace('|', "#124;")
        .replace('<', "#60;")
        .replace('>', "#62;")
        .replace('`', "#96;")
}
impl Graph {
    fn parse(source: &str) -> Option<Self> {
        let mut lines = source.lines().map(str::trim).filter(|s| !s.is_empty());
        let header = lines.next()?.trim_end_matches(';');
        let mut words = header.split_whitespace();
        if !matches!(words.next()?, "flowchart" | "graph") {
            return None;
        }
        let direction = words.next()?;
        if !matches!(direction, "LR" | "RL" | "TD" | "TB" | "BT") || words.next().is_some() {
            return None;
        }
        let mut g = Self {
            direction: direction.into(),
            nodes: vec![],
            edges: vec![],
        };
        let mut coords = Vec::new();
        let mut styles = Vec::new();
        for line in lines {
            if let Some(s) = line.strip_prefix(POS) {
                let mut fields = s.split_whitespace();
                let id = fields.next()?;
                let p = pos2(fields.next()?.parse().ok()?, fields.next()?.parse().ok()?);
                if fields.next().is_some()
                    || !p.is_finite()
                    || p.x.abs() > 100000.
                    || p.y.abs() > 100000.
                {
                    return None;
                }
                coords.push((id, p));
                continue;
            }
            let mut s = line.trim_end_matches(';').trim();
            if let Some(raw) = s
                .strip_prefix("linkStyle ")
                .or_else(|| s.strip_prefix(ROUTE))
            {
                let (index, props) = raw.trim().split_once(char::is_whitespace)?;
                styles.push((
                    index.parse::<usize>().ok()?,
                    s.starts_with(ROUTE),
                    props.trim(),
                ));
                continue;
            }
            let (mut from, rest) = g.node(s)?;
            s = rest;
            while !s.is_empty() {
                let (style, tail) = EdgeStyle::parse(s)?;
                s = tail;
                let mut label = String::new();
                if let Some(tail) = s.strip_prefix('|') {
                    let (name, rest) = tail.split_once('|')?;
                    label = decode(name)?;
                    s = rest.trim_start();
                }
                let (to, rest) = g.node(s)?;
                if from == to || g.edges.len() >= 1024 {
                    return None;
                }
                g.edges.push(Edge {
                    from,
                    to,
                    label,
                    style,
                });
                from = to;
                s = rest;
            }
        }
        if g.nodes.is_empty() {
            return None;
        }
        for (i, route, props) in styles {
            let style = &mut g.edges.get_mut(i)?.style;
            if route {
                style.route = match props {
                    "curve" => Route::Curve,
                    "elbow" => Route::Elbow,
                    _ => return None,
                };
            } else {
                style.properties(props)?;
            }
        }
        g.arrange();
        for (id, pos) in coords {
            g.nodes.iter_mut().find(|n| n.id == id)?.pos = pos;
        }
        Some(g)
    }

    fn node<'a>(&mut self, s: &'a str) -> Option<(usize, &'a str)> {
        let n = s
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let id = &s[..n];
        if id.is_empty()
            || matches!(
                id,
                "end" | "subgraph" | "style" | "class" | "click" | "direction"
            )
        {
            return None;
        }
        let mut rest = s[n..].trim_start();
        let existing = self.nodes.iter().position(|v| v.id == id);
        let mut label = id.to_owned();
        let mut form = Form::Box;
        let mut explicit = false;
        if let Some(f) = FORMS
            .into_iter()
            .find(|f| rest.starts_with(f.delimiters().0))
        {
            form = f;
            let close = f.delimiters().1;
            let body = &rest[1..];
            let end = if let Some(quoted) = body.strip_prefix('"') {
                let end = quoted.find('"')? + 2;
                if !body[end..].starts_with(close) {
                    return None;
                }
                end
            } else {
                body.find(close)?
            };
            label = decode(&body[..end])?;
            explicit = true;
            rest = body[end + 1..].trim_start();
        }
        if let Some(i) = existing {
            if explicit {
                self.nodes[i].label = label;
                self.nodes[i].form = form;
            }
            return Some((i, rest));
        }
        if self.nodes.len() >= 512 {
            return None;
        }
        self.nodes.push(Node {
            id: id.into(),
            label,
            form,
            pos: Pos2::ZERO,
        });
        Some((self.nodes.len() - 1, rest))
    }

    fn arrange(&mut self) {
        let horizontal = matches!(self.direction.as_str(), "LR" | "RL");
        let sign = if matches!(self.direction.as_str(), "RL" | "BT") {
            -1.
        } else {
            1.
        };
        let mut level = vec![0; self.nodes.len()];
        let mut incoming = vec![0; self.nodes.len()];
        for e in &self.edges {
            incoming[e.to] += 1;
        }
        let mut order: Vec<_> = (0..self.nodes.len())
            .filter(|&i| incoming[i] == 0)
            .collect();
        let mut cursor = 0;
        while let Some(&from) = order.get(cursor) {
            for e in self.edges.iter().filter(|e| e.from == from) {
                level[e.to] = level[e.to].max(level[from] + 1);
                incoming[e.to] -= 1;
                if incoming[e.to] == 0 {
                    order.push(e.to);
                }
            }
            cursor += 1;
        }
        let mut used = vec![0; self.nodes.len()];
        let stride = self
            .nodes
            .iter()
            .map(|n| n.size().x + 70.)
            .fold(200., f32::max);
        for (i, node) in self.nodes.iter_mut().enumerate() {
            let col = level[i];
            let row = used[col] as f32;
            used[col] += 1;
            let col = col as f32 * sign;
            node.pos = if horizontal {
                pos2(col * stride, row * 130.)
            } else {
                pos2(row * stride, col * 130.)
            };
        }
    }

    fn source(&self) -> String {
        let mut s = format!("flowchart {}\n", self.direction);
        for n in &self.nodes {
            let (a, b) = n.form.delimiters();
            writeln!(s, "  {}{a}\"{}\"{b}", n.id, encode(&n.label)).unwrap();
        }
        for e in &self.edges {
            let tag = if e.label.is_empty() {
                String::new()
            } else {
                format!("|\"{}\"|", encode(&e.label))
            };
            writeln!(
                s,
                "  {} {}{tag} {}",
                self.nodes[e.from].id,
                e.style.token(),
                self.nodes[e.to].id
            )
            .unwrap();
        }
        for (i, e) in self.edges.iter().enumerate() {
            e.style.write(&mut s, i);
        }
        for n in &self.nodes {
            writeln!(s, "  {POS}{} {:.1} {:.1}", n.id, n.pos.x, n.pos.y).unwrap();
        }
        s
    }
    fn bounds(&self) -> Rect {
        if self.nodes.is_empty() {
            return Rect::from_center_size(Pos2::ZERO, vec2(180., 90.));
        }
        let bounds = self.nodes.iter().fold(Rect::NOTHING, |r, n| {
            r.union(Rect::from_center_size(n.pos, n.size()))
        });
        self.edges
            .iter()
            .fold(bounds, |r, e| {
                r.union(self.path(e).bounds(!e.label.is_empty()))
            })
            .expand(24.)
    }
    fn remove(&mut self, item: Item) {
        match item {
            Item::Node(i) => {
                self.edges.retain(|e| e.from != i && e.to != i);
                for e in &mut self.edges {
                    if e.from > i {
                        e.from -= 1
                    }
                    if e.to > i {
                        e.to -= 1
                    }
                }
                self.nodes.remove(i);
            }
            Item::Edge(i) => {
                self.edges.remove(i);
            }
        }
    }
}
impl Node {
    fn size(&self) -> Vec2 {
        let w = (self.label.chars().count() as f32 * 9. + 32.).max(112.);
        if self.form == Form::Diamond {
            vec2(w * 1.35, 84.)
        } else {
            vec2(w, 52.)
        }
    }
    fn port(&self, to: Pos2) -> Pos2 {
        let d = to - self.pos;
        let half = self.size() * 0.5;
        let v = d.abs() / half;
        if self.form == Form::Diamond {
            return self.pos + d / (v.x + v.y).max(1.);
        }
        let delta = d / v.x.max(v.y).max(1.);
        // Clip diagonal arrows to the actual corner arc, including pill ends.
        let radius = if self.form == Form::Round { half.y } else { 6. };
        let centre = half - Vec2::splat(radius);
        if delta.x.abs() <= centre.x || delta.y.abs() <= centre.y {
            return self.pos + delta;
        }
        let unit = delta.normalized();
        let along = unit.abs().dot(centre);
        let reach = along
            + (radius * radius - centre.length_sq() + along * along)
                .max(0.)
                .sqrt();
        self.pos + unit * reach.min(delta.length())
    }
}
fn diamond(r: Rect) -> [Pos2; 4] {
    [
        r.center_top(),
        r.right_center(),
        r.center_bottom(),
        r.left_center(),
    ]
}
/// Preserve the same geometry in the reader and PDF. Other Mermaid viewers
/// ignore the position comments and use their own automatic layout.
pub fn svg(source: &str, t: &Theme) -> Option<Vec<u8>> {
    if !source.contains(POS)
        && !source.contains(ROUTE)
        && !source.contains("linkStyle ")
        && !source.contains("<-")
        && !source.contains("<==")
    {
        return None;
    }
    let g = Graph::parse(source)?;
    let bounds = g.bounds();
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let (stroke, fill, ink) = (hex(t.accent), hex(t.code), hex(t.ink));
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}">"#,
        bounds.width(),
        bounds.height(),
        bounds.left(),
        bounds.top(),
        bounds.width(),
        bounds.height()
    );
    let points = |vertices: &[Pos2]| {
        vertices
            .iter()
            .map(|p| format!("{},{}", p.x, p.y))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let text = |p: Pos2, label: &str| {
        let s = label
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            r#"<text x="{}" y="{}" fill="{ink}" font-family="sans-serif" font-size="15" text-anchor="middle">{s}</text>"#,
            p.x,
            p.y + 5.
        )
    };
    for e in &g.edges {
        let path = g.path(e);
        let line_color = hex(e.style.ink.unwrap_or(t.accent));
        let dash = if e.style.dashed {
            r#" stroke-dasharray="7 5""#
        } else {
            ""
        };
        write!(svg,r#"<polyline points="{}" stroke="{line_color}" stroke-width="{}"{dash} stroke-linejoin="round" fill="none"/>"#,points(&path.points),e.style.width).unwrap();
        for arrow in path.heads(e.style) {
            write!(
                svg,
                r#"<polygon points="{}" fill="{line_color}"/>"#,
                points(&arrow)
            )
            .unwrap();
        }
        if !e.label.is_empty() {
            let at = path.label.center();
            let w = path.label.width();
            write!(
                svg,
                r#"<rect x="{}" y="{}" width="{w}" height="20" rx="4" fill="{}"/>"#,
                at.x - w / 2.,
                at.y - 10.,
                hex(t.paper)
            )
            .unwrap();
            svg.push_str(&text(at, &e.label));
        }
    }
    for n in &g.nodes {
        let r = Rect::from_center_size(n.pos, n.size());
        let shape = if n.form == Form::Diamond {
            format!(r#"polygon points="{}""#, points(&diamond(r)))
        } else {
            format!(
                r#"rect x="{}" y="{}" width="{}" height="{}" rx="{}""#,
                r.left(),
                r.top(),
                r.width(),
                r.height(),
                if n.form == Form::Round { 26 } else { 6 }
            )
        };
        write!(
            svg,
            r#"<{shape} fill="{fill}" stroke="{stroke}" stroke-width="1.6"/>"#
        )
        .unwrap();
        svg.push_str(&text(n.pos, &n.label));
    }
    svg.push_str("</svg>");
    Some(svg.into_bytes())
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Node(usize),
    Edge(usize),
}

#[derive(Default)]
pub struct Editor {
    graph: Option<Graph>,
    selected: Option<Item>,
    connect: Option<usize>,
    linking: bool,
    drag_link: bool,
    source_mode: bool,
    preview: bool,
    pan: Vec2,
    zoom: f32,
    history: egui::util::undoer::Undoer<Graph>,
}
impl Editor {
    pub fn new(source: &str) -> Self {
        let graph = Graph::parse(source);
        Self {
            source_mode: graph.is_none(),
            graph,
            ..Default::default()
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        et: bool,
        source: &mut String,
        media: &mut crate::media::MediaCache,
        height: f32,
    ) {
        let l = |a, b| if et { a } else { b };
        let narrow = ui.available_width() < 670.;
        ui.horizontal(|ui| {
            if !narrow {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(21.), Sense::hover());
                Icon::Workflow.paint(ui, r, color(t.accent), 20.);
            }
            ui.label(RichText::new(l("Diagramm", "Diagram")).font(ui::semi(17.)));
            if !narrow {
                ui::caption(ui, t, "Mermaid");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(i) = ui::segmented(
                    ui,
                    t,
                    "diagram-view",
                    &[
                        (Icon::Workflow, l("Joonis", "Canvas")),
                        (Icon::Code, l("Lähtekood", "Source")),
                        (Icon::Scan, l("Eelvaade", "Preview")),
                    ],
                    if self.preview {
                        2
                    } else {
                        usize::from(self.source_mode)
                    },
                    narrow,
                ) {
                    if i == 0 && self.source_mode {
                        *self = Self::new(source);
                    }
                    self.preview = i == 2;
                    if i == 1 {
                        self.source_mode = true;
                    }
                }
            });
        });
        if self.preview || self.source_mode {
            let preview = self.preview;
            let mut display = |ui: &mut Ui, src: &str| {
                ScrollArea::vertical()
                    .id_salt("diagram-preview")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            match media.texture(ui, crate::media::Media::Diagram(src.into()), t) {
                                Some(Ok((id, size))) => {
                                    let k = (ui.available_width() / size.x)
                                        .min(height / size.y)
                                        .min(1.5);
                                    ui.add_space(((height - size.y * k) / 2.).max(0.));
                                    ui.image((id, size * k));
                                }
                                Some(Err(e)) => {
                                    ui.colored_label(
                                        ui.visuals().error_fg_color,
                                        l("Diagrammi ei saanud kuvada", "Could not render diagram"),
                                    );
                                    ui.label(e);
                                }
                                None => {
                                    ui.spinner();
                                }
                            }
                        });
                    });
            };
            let edit = |ui: &mut Ui, source: &mut String| {
                Frame::new()
                    .fill(color(t.code))
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("diagram-code")
                            .max_height(height - 20.)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    TextEdit::multiline(source)
                                        .code_editor()
                                        .frame(Frame::NONE)
                                        .desired_rows(12)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    });
            };
            if preview {
                display(ui, source);
            } else if narrow {
                edit(ui, source);
            } else {
                ui.columns(2, |cols| {
                    edit(&mut cols[0], source);
                    display(&mut cols[1], source);
                });
            }
            if !preview && Graph::parse(source).is_none() {
                ui::caption(
                    ui,
                    t,
                    l(
                        "Seda Mermaid-süntaksit saab muuta lähtekoodis. Joonistusvaade toetab lihtsaid vooskeeme.",
                        "Edit this syntax in Source. The canvas supports basic flowcharts.",
                    ),
                );
            }
            return;
        }
        let Some(original) = self.graph.clone() else {
            return;
        };
        self.history.feed_state(ui.input(|s| s.time), &original);
        let label_id = Id::new("diagram-item-label");
        let typing = ui.memory(|m| m.has_focus(label_id));
        let add = self.toolbar(ui, t, et, typing);
        self.canvas(ui, t, et, height, add, label_id);

        if let Some(g) = &self.graph
            && *g != original
        {
            *source = g.source();
            ui.request_repaint();
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, t: &Theme, et: bool, typing: bool) -> Option<Form> {
        let l = |a, b| if et { a } else { b };
        let g = self.graph.as_mut()?;
        let mut add = None;
        let mut undo = !typing && ui.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::Z));
        let mut redo = !typing && ui.input_mut(|s| s.consume_key(Modifiers::COMMAND, Key::Y));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2., 2.);
            for (f, icon, name) in [
                (
                    Form::Box,
                    Icon::Square,
                    l("Lisa ristkülik", "Add rectangle"),
                ),
                (
                    Form::Round,
                    Icon::Round,
                    l("Lisa ümar kast", "Add rounded box"),
                ),
                (
                    Form::Diamond,
                    Icon::Diamond,
                    l("Lisa otsus", "Add decision"),
                ),
            ] {
                if ui::icon_button(ui, t, icon, name, false).clicked() {
                    add = Some(f);
                }
            }
            ui.separator();
            if ui::icon_button(
                ui,
                t,
                Icon::ArrowRight,
                l("Ühenda kaks kujundit", "Connect two shapes"),
                self.linking,
            )
            .clicked()
            {
                self.linking = !self.linking;
                self.connect = if self.linking
                    && let Some(Item::Node(i)) = self.selected
                {
                    Some(i)
                } else {
                    None
                };
            }
            if ui::icon_button(
                ui,
                t,
                Icon::Workflow,
                l("Paiguta automaatselt", "Auto arrange"),
                false,
            )
            .clicked()
            {
                g.arrange();
                self.zoom = 0.;
            }
            ui.separator();
            undo |= ui
                .add_enabled_ui(self.history.has_undo(g), |ui| {
                    ui::icon_button(ui, t, Icon::Undo2, l("Võta tagasi", "Undo"), false)
                })
                .inner
                .clicked();
            redo |= ui
                .add_enabled_ui(self.history.has_redo(g), |ui| {
                    ui::icon_button(ui, t, Icon::Redo2, l("Tee uuesti", "Redo"), false)
                })
                .inner
                .clicked();
            ui.separator();
            if ui::icon_button(ui, t, Icon::Minus, l("Vähenda", "Zoom out"), false).clicked() {
                self.zoom = (self.zoom / 1.2).max(0.05);
            }
            if ui::icon_button(
                ui,
                t,
                Icon::Scan,
                l("Mahuta aknasse", "Fit to window"),
                false,
            )
            .clicked()
            {
                self.zoom = 0.;
            }
            if ui::icon_button(ui, t, Icon::Plus, l("Suurenda", "Zoom in"), false).clicked() {
                self.zoom = (self.zoom * 1.2).min(3.);
            }
        });
        if undo || redo {
            if let Some(previous) = if undo {
                self.history.undo(g)
            } else {
                self.history.redo(g)
            } {
                *g = previous.clone();
            }
            self.selected = None;
            self.connect = None;
            self.linking = false;
        }
        add
    }

    fn canvas(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        et: bool,
        height: f32,
        add: Option<Form>,
        label_id: Id,
    ) {
        let Some(g) = self.graph.as_mut() else { return };
        let l = |a, b| if et { a } else { b };
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), (height - 46.).max(100.)),
            Sense::click_and_drag(),
        );
        let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        paint.rect(
            rect,
            9.,
            color(t.paper),
            Stroke::new(1.0_f32, t.hairline()),
            StrokeKind::Inside,
        );
        if self.zoom == 0. {
            let bounds = g.bounds();
            self.zoom = (rect.width() / bounds.width())
                .min(rect.height() / bounds.height())
                .clamp(0.01, 1.);
            self.pan = -bounds.center().to_vec2();
        }
        let k = self.zoom;
        let centre = rect.center() + self.pan * k;
        let screen = |p: Pos2| centre + p.to_vec2() * k;
        let world = |p: Pos2| ((p - centre) / k).to_pos2();
        if let Some(form) = add
            && g.nodes.len() < 512
        {
            let id = (1..)
                .map(|i| format!("N{i}"))
                .find(|id| !g.nodes.iter().any(|n| n.id == *id))
                .unwrap();
            let mut node = Node {
                id,
                label: l("Tekst", "Text").into(),
                form,
                pos: world(rect.center()),
            };
            for row in 0..10 {
                node.pos = world(rect.center())
                    + vec2(0., (row + 1) as f32 * if row % 2 == 0 { 60. } else { -60. });
                if !g.nodes.iter().any(|n| n.pos.distance(node.pos) < 92.) {
                    break;
                }
            }
            g.nodes.push(node);
            self.selected = Some(Item::Node(g.nodes.len() - 1));
            self.linking = false;
            self.connect = None;
            if !rect
                .shrink(32.)
                .contains(screen(g.nodes.last().unwrap().pos))
            {
                self.zoom = 0.;
            }
        }
        let grid = (24. * k).clamp(14., 42.);
        let mut x = rect.left() + (centre.x - rect.left()).rem_euclid(grid);
        while x < rect.right() {
            let mut y = rect.top() + (centre.y - rect.top()).rem_euclid(grid);
            while y < rect.bottom() {
                paint.circle_filled(pos2(x, y), 1., mix(t.paper, t.ink, 0.12));
                y += grid;
            }
            x += grid;
        }
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let node_hit = |p: Pos2| {
            g.nodes
                .iter()
                .rposition(|n| Rect::from_center_size(screen(n.pos), n.size() * k).contains(p))
        };
        let hover = pointer.and_then(node_hit);
        let port = if let Some(Item::Node(i)) = self.selected {
            let n = &g.nodes[i];
            Some((i, screen(n.pos) + vec2(n.size().x * k / 2. + 9., 0.)))
        } else {
            None
        };
        let port_hit = |p: Pos2| port.filter(|(_, c)| p.distance(*c) < 10.).map(|(i, _)| i);
        if response.drag_started()
            && let Some(p) = ui.input(|s| s.pointer.press_origin())
        {
            self.drag_link = false;
            if let Some(i) = port_hit(p).or_else(|| self.linking.then(|| node_hit(p)).flatten()) {
                self.connect = Some(i);
                self.drag_link = true;
            } else {
                self.selected = node_hit(p).map(Item::Node);
            }
        }
        if response.dragged() && !self.drag_link {
            let delta = response.drag_delta() / k;
            if let Some(Item::Node(i)) = self.selected {
                g.nodes[i].pos += delta;
            } else {
                self.pan += delta;
            }
        }
        let mut link = None;
        if response.drag_stopped() && self.drag_link {
            link = self.connect.zip(hover);
            self.drag_link = false;
            self.connect = None;
            self.linking = false;
        }
        if response.clicked()
            && let Some(p) = pointer
        {
            if let Some(i) = port_hit(p) {
                self.linking = true;
                self.connect = Some(i);
            } else if let Some(i) = hover {
                if self.linking {
                    if let Some(from) = self.connect.take() {
                        link = Some((from, i));
                        self.linking = false;
                    } else {
                        self.connect = Some(i);
                    }
                }
                self.selected = Some(Item::Node(i));
                if response.double_clicked() {
                    ui.memory_mut(|m| m.request_focus(label_id));
                }
            } else {
                self.linking = false;
                self.connect = None;
                self.selected = g
                    .edges
                    .iter()
                    .rposition(|e| {
                        g.path(e)
                            .hit(world(p), 8. / k + e.style.width / 2., !e.label.is_empty())
                    })
                    .map(Item::Edge);
                if response.double_clicked() && self.selected.is_some() {
                    ui.memory_mut(|m| m.request_focus(label_id));
                }
            }
        }
        if let Some((from, to)) = link
            && from != to
            && g.edges.len() < 1024
            && !g.edges.iter().any(|e| e.from == from && e.to == to)
        {
            g.edges.push(Edge {
                style: EdgeStyle::default(),
                from,
                to,
                label: String::new(),
            });
            self.selected = Some(Item::Edge(g.edges.len() - 1));
        }
        let accent = color(t.accent);
        for (i, e) in g.edges.iter().enumerate() {
            let path = g.path(e);
            let line: Vec<_> = path.points.iter().copied().map(screen).collect();
            let ink = color(e.style.ink.unwrap_or(t.accent));
            let stroke = Stroke::new((e.style.width * k).max(0.7), ink);
            let selected = self.selected == Some(Item::Edge(i));
            if selected || pointer.is_some_and(|p| path.hit(world(p), 8. / k, !e.label.is_empty()))
            {
                paint.add(Shape::line(
                    line.clone(),
                    Stroke::new(
                        stroke.width + 7.,
                        accent.gamma_multiply(if selected { 0.20 } else { 0.10 }),
                    ),
                ));
            }
            if e.style.dashed {
                paint.extend(Shape::dashed_line(&line, stroke, 7. * k, 5. * k));
            } else {
                paint.add(Shape::line(line, stroke));
            }
            for arrow in path.heads(e.style) {
                paint.add(Shape::convex_polygon(
                    arrow.map(screen).to_vec(),
                    ink,
                    Stroke::NONE,
                ));
            }
            if !e.label.is_empty() {
                let at = screen(path.label.center());
                paint.rect_filled(
                    Rect::from_center_size(at, path.label.size() * k),
                    4.,
                    color(t.paper),
                );
                paint.text(
                    at,
                    Align2::CENTER_CENTER,
                    &e.label,
                    ui::sans(15. * k),
                    color(t.ink),
                );
            }
        }
        if let Some(i) = self.connect
            && let Some(p) = pointer
        {
            let a = screen(g.nodes[i].pos);
            paint.line_segment([a, p], Stroke::new(1.7_f32, accent));
            paint.add(Shape::convex_polygon(
                head(a, p, 10.).to_vec(),
                accent,
                Stroke::NONE,
            ));
        }
        for (i, n) in g.nodes.iter().enumerate() {
            let r = Rect::from_center_size(screen(n.pos), n.size() * k);
            let selected = self.selected == Some(Item::Node(i));
            let ink = if selected || hover == Some(i) {
                accent
            } else {
                mix(t.ink, t.accent, 0.6)
            };
            let stroke = Stroke::new(if selected { 2.4 } else { 1.4_f32 }, ink);
            let fill = if selected { t.wash() } else { color(t.code) };
            if n.form == Form::Diamond {
                paint.add(Shape::convex_polygon(diamond(r).to_vec(), fill, stroke));
            } else {
                paint.rect(
                    r,
                    if n.form == Form::Box {
                        6.
                    } else {
                        r.height() / 2.
                    },
                    fill,
                    stroke,
                    StrokeKind::Inside,
                );
            }
            paint.text(
                r.center(),
                Align2::CENTER_CENTER,
                &n.label,
                ui::sans(15. * k),
                color(t.ink),
            );
            if selected {
                let p = r.right_center() + vec2(9., 0.);
                paint.circle_filled(p, 7., accent);
                paint.circle_filled(p, 2.5, t.on_accent());
            }
        }
        let over_edge = pointer.is_some_and(|p| {
            g.edges
                .iter()
                .any(|e| g.path(e).hit(world(p), 8. / k, !e.label.is_empty()))
        });
        let response =
            response.on_hover_cursor(if self.linking || pointer.and_then(port_hit).is_some() {
                CursorIcon::Crosshair
            } else if hover.is_some() {
                CursorIcon::Grab
            } else if over_edge {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Default
            });
        if let Some(item) = self.selected
            && !response.dragged()
            && !self.linking
        {
            let anchor = match item {
                Item::Node(i) => {
                    let n = &g.nodes[i];
                    Rect::from_center_size(screen(n.pos), n.size() * k)
                }
                Item::Edge(i) => {
                    let e = &g.edges[i];
                    let path = g.path(e);
                    Rect::from_center_size(
                        screen(path.label.center() + vec2(0., 6.)),
                        vec2(18., 34.) * k,
                    )
                }
            };
            if anchor.intersects(rect) {
                self.item_tools(ui, t, et, rect, anchor, label_id);
            }
        } else if self.selected.is_none() && !response.dragged() && rect.width() > 360. {
            let hint = if self.linking {
                l(
                    "Vali ühenduse algus ja lõpp.",
                    "Choose the start and end shapes.",
                )
            } else {
                l(
                    "Ühendamiseks lohista sinisest punktist teise kujundini.",
                    "Drag the blue dot to another shape to connect.",
                )
            };
            let gal = paint.layout_no_wrap(hint.into(), ui::sans(12.), t.muted());
            let bounds = Rect::from_center_size(rect.center_bottom() - vec2(0., 18.), gal.size());
            if !g
                .nodes
                .iter()
                .any(|n| Rect::from_center_size(screen(n.pos), n.size() * k).intersects(bounds))
            {
                paint.rect_filled(bounds.expand(4.), 6., color(t.paper));
                paint.galley(bounds.min, gal, t.muted());
            }
        }
    }

    pub fn ready(&self) -> bool {
        self.source_mode || self.graph.as_ref().is_some_and(|g| !g.nodes.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrows_meet_the_rounded_edge() {
        let g = Graph::parse("flowchart LR\nA(Algus) --> B").unwrap();
        let p = g.nodes[0].port(pos2(200., 120.));
        assert!((p.distance(pos2(30., 0.)) - 26.).abs() < 0.01);
        assert!(p.y < 26.);
    }
    #[test]
    fn manual_flowchart_survives_markdown_and_svg() {
        let src = "flowchart LR\n  A[Algus] --> B{Kas jätkata?}\n  B -->|Jah| C(Lõpp)\n";
        let mut g = Graph::parse(src).unwrap();
        g.nodes[1].pos = pos2(-44., 271.);
        g.nodes[0].label = "Õun & <pirn> \"#\" [A] |".into();
        let text = g.source();
        assert_eq!(Graph::parse(&text).unwrap(), g);
        let svg = svg(&text, &Theme::all()[0]).unwrap();
        let tree = resvg::usvg::Tree::from_data(&svg, &Default::default()).unwrap();
        assert!(tree.size().height() > 300.);
        assert!(
            String::from_utf8(svg)
                .unwrap()
                .contains("&amp; &lt;pirn&gt;")
        );
        let doc = format!("~~~mermaid\r\n{}~~~\r\n\r\nAll", src.replace('\n', "\r\n"));
        let blocks = crate::markdown::parse(&doc);
        let next = blocks[0].edit(&doc, &text);
        assert!(next.ends_with("\r\n~~~\r\n\r\nAll"));
        assert_eq!(
            Graph::parse(&crate::markdown::parse(&next)[0].text).unwrap(),
            g
        );
    }
    #[test]
    fn source_only_for_unrecognized_graphs() {
        for s in [
            "sequenceDiagram\nA->>B: hi",
            "flowchart TD\nA --> B\nstyle A fill:#fff",
            "flowchart LR\nA --> A",
            "flowchart LR\nA((circle))",
            "flowchart LR\n%% keep me\nA --> B",
            "flowchart TD\nA --> B\n%% mardiq-pos A NaN 12",
        ] {
            assert!(Graph::parse(s).is_none(), "{s}");
        }
    }
    #[test]
    fn deleting_shape_removes_attached_edges_and_reindexes_others() {
        let mut g = Graph::parse("graph TD\nA --> B --> C --> D").unwrap();
        g.remove(Item::Node(1));
        assert_eq!(g.edges.len(), 1);
        assert_eq!((g.edges[0].from, g.edges[0].to), (1, 2));
        assert_eq!(Graph::parse(&g.source()).unwrap(), g);
    }
}
