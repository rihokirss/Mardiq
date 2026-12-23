//! Connector syntax and geometry shared by the canvas, reader and PDF export.
use super::*;

pub(super) const ROUTE: &str = "%% mardiq-route ";
const NORMAL: f32 = 1.8;
const THICK: f32 = 3.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ends {
    Plain,
    Forward,
    Both,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Route {
    Straight,
    Curve,
    Elbow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Style {
    pub ends: Ends,
    pub route: Route,
    pub dashed: bool,
    pub width: f32,
    pub ink: Option<[u8; 3]>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            ends: Ends::Forward,
            route: Route::Straight,
            dashed: false,
            width: NORMAL,
            ink: None,
        }
    }
}

// Each row is a Mermaid stroke, with no head, one head, or two heads.
const LINKS: [[&str; 3]; 3] = [
    ["---", "-->", "<-->"],
    ["-.-", "-.->", "<-.->"],
    ["===", "==>", "<==>"],
];
const ENDS: [Ends; 3] = [Ends::Plain, Ends::Forward, Ends::Both];

impl Style {
    pub fn parse(s: &str) -> Option<(Self, &str)> {
        for (row, tokens) in LINKS.iter().enumerate() {
            for (&token, ends) in tokens.iter().zip(ENDS).rev() {
                if let Some(tail) = s.strip_prefix(token) {
                    return Some((
                        Self {
                            ends,
                            dashed: row == 1,
                            width: if row == 2 { THICK } else { NORMAL },
                            ..Self::default()
                        },
                        tail.trim_start(),
                    ));
                }
            }
        }
        None
    }
    pub fn token(self) -> &'static str {
        let row = if self.dashed {
            1
        } else if self.width >= THICK {
            2
        } else {
            0
        };
        LINKS[row][self.ends as usize]
    }
    pub fn write(self, out: &mut String, i: usize) {
        let mut properties = Vec::new();
        if let Some([r, g, b]) = self.ink {
            properties.push(format!("stroke:#{r:02x}{g:02x}{b:02x}"));
        }
        let default = if self.token().contains('=') {
            THICK
        } else {
            NORMAL
        };
        if self.width != default {
            properties.push(format!("stroke-width:{}px", self.width));
        }
        if !properties.is_empty() {
            writeln!(out, "  linkStyle {i} {}", properties.join(",")).unwrap();
        }
        let route = match self.route {
            Route::Straight => return,
            Route::Curve => "curve",
            Route::Elbow => "elbow",
        };
        writeln!(out, "  {ROUTE}{i} {route}").unwrap();
    }
    pub fn properties(&mut self, raw: &str) -> Option<()> {
        for prop in raw.split(',') {
            let (key, value) = prop.split_once(':')?;
            let value = value.trim();
            match key.trim() {
                "stroke" => {
                    let rgb = value.strip_prefix('#')?;
                    if rgb.len() != 6 || !rgb.bytes().all(|c| c.is_ascii_hexdigit()) {
                        return None;
                    }
                    let n = u32::from_str_radix(rgb, 16).ok()?;
                    self.ink = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
                }
                "stroke-width" => {
                    let width = value.strip_suffix("px")?.parse().ok()?;
                    if !(0.5..=10.).contains(&width) {
                        return None;
                    }
                    self.width = width;
                }
                _ => return None,
            }
        }
        Some(())
    }
}

pub(super) struct Path {
    pub points: Vec<Pos2>,
    pub label: Rect,
}

impl Graph {
    pub(super) fn path(&self, e: &Edge) -> Path {
        let a = &self.nodes[e.from];
        let b = &self.nodes[e.to];
        let d = b.pos - a.pos;
        let mid = a.pos.lerp(b.pos, 0.5);
        let points = match e.style.route {
            Route::Straight => vec![a.port(b.pos), b.port(a.pos)],
            Route::Curve => {
                // Clip along the endpoint tangents, then flatten the same curve for hit testing and drawing.
                let control = mid + d.normalized().rot90() * (d.length() * 0.32).clamp(54., 160.);
                let (p, q) = (a.port(control), b.port(control));
                (0..=40)
                    .map(|i| {
                        let t = i as f32 / 40.;
                        p.lerp(control, t).lerp(control.lerp(q, t), t)
                    })
                    .collect()
            }
            Route::Elbow => {
                let half = (a.size() + b.size()) * 0.5;
                let horizontal = d.x.abs() - half.x >= d.y.abs() - half.y;
                let (p, q) = if horizontal && d.y.abs() > 12. {
                    (pos2(mid.x, a.pos.y), pos2(mid.x, b.pos.y))
                } else if !horizontal && d.x.abs() > 12. {
                    (pos2(a.pos.x, mid.y), pos2(b.pos.x, mid.y))
                } else if horizontal {
                    let y = (a.pos.y - a.size().y / 2.).min(b.pos.y - b.size().y / 2.) - 34.;
                    (pos2(a.pos.x, y), pos2(b.pos.x, y))
                } else {
                    let x = (a.pos.x + a.size().x / 2.).max(b.pos.x + b.size().x / 2.) + 34.;
                    (pos2(x, a.pos.y), pos2(x, b.pos.y))
                };
                vec![a.port(p), p, q, b.port(q)]
            }
        };
        let m = points.len() / 2;
        let anchor = if points.len() % 2 == 1 {
            points[m]
        } else {
            points[m - 1].lerp(points[m], 0.5)
        };
        let label = Rect::from_center_size(
            anchor - vec2(0., 13.),
            vec2(e.label.chars().count() as f32 * 9. + 8., 20.),
        );
        Path { points, label }
    }
}
impl Path {
    pub fn bounds(&self, has_text: bool) -> Rect {
        let r = Rect::from_points(&self.points);
        if has_text { r.union(self.label) } else { r }
    }
    pub fn hit(&self, p: Pos2, radius: f32, has_text: bool) -> bool {
        (has_text && self.label.contains(p))
            || self.points.windows(2).any(|s| {
                let d = s[1] - s[0];
                let t = ((p - s[0]).dot(d) / d.length_sq().max(0.0001)).clamp(0., 1.);
                p.distance(s[0] + d * t) <= radius
            })
    }
    pub fn heads(&self, style: Style) -> impl Iterator<Item = [Pos2; 3]> + '_ {
        let p = &self.points;
        let n = p.len();
        let size = 8. + style.width * 1.3;
        [
            (style.ends == Ends::Both, p[1], p[0]),
            (style.ends != Ends::Plain, p[n - 2], p[n - 1]),
        ]
        .into_iter()
        .filter(|(show, _, _)| *show)
        .map(move |(_, a, b)| head(a, b, size))
    }
}
pub(super) fn head(a: Pos2, b: Pos2, size: f32) -> [Pos2; 3] {
    let v = (b - a).normalized() * size;
    [b - v + v.rot90() * 0.45, b, b - v - v.rot90() * 0.45]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mermaid_connectors_round_trip() {
        for row in LINKS {
            for token in row {
                let s = format!("flowchart LR\nA {token}|\"Õun #124; pirn\"| B\n");
                let g = Graph::parse(&s).unwrap();
                assert_eq!(g.edges[0].style.token(), token);
                assert_eq!(g.edges[0].label, "Õun | pirn");
                assert_eq!(Graph::parse(&g.source()).unwrap(), g);
            }
        }
    }

    #[test]
    fn styles_follow_the_connection_after_deleting_another_edge() {
        let mut g=Graph::parse("flowchart LR\nA---B<-.->C\nlinkStyle 1 stroke:#927AE4,stroke-width:5px\n%% mardiq-route 1 curve").unwrap();
        g.remove(Item::Edge(0));
        let s = g.source();
        assert!(s.contains("linkStyle 0 stroke:#927ae4,stroke-width:5px"));
        assert!(s.contains("%% mardiq-route 0 curve"));
        assert_eq!(Graph::parse(&s).unwrap(), g);
        let svg = String::from_utf8(svg(&s, &Theme::all()[0]).unwrap()).unwrap();
        assert_eq!(svg.matches("<polygon").count(), 2);
        assert!(svg.contains("stroke-dasharray=") && svg.contains("stroke-width=\"5\""));
        resvg::usvg::Tree::from_data(svg.as_bytes(), &Default::default()).unwrap();
    }
    #[test]
    fn every_route_can_be_selected_and_fits_the_export() {
        let mut g = Graph::parse("flowchart LR\nA-->B").unwrap();
        for pos in [pos2(300., 0.), pos2(0., -220.), pos2(-220., 160.)] {
            g.nodes[1].pos = pos;
            for route in [Route::Straight, Route::Curve, Route::Elbow] {
                g.edges[0].style.route = route;
                let path = g.path(&g.edges[0]);
                assert!(
                    path.points
                        .iter()
                        .all(|p| p.is_finite() && g.bounds().contains(*p))
                );
                for seg in path.points.windows(2) {
                    assert!(path.hit(seg[0].lerp(seg[1], 0.5), 1., false));
                    if route == Route::Elbow {
                        assert!(seg[0].x == seg[1].x || seg[0].y == seg[1].y);
                    }
                }
                if route != Route::Straight && (pos.x == 0. || pos.y == 0.) {
                    assert!(!path.hit(pos2(pos.x * 0.5, pos.y * 0.5), 3., false));
                }
            }
        }
    }
    #[test]
    fn keep_unknown_styles_in_source_mode() {
        for extra in [
            "linkStyle 1 stroke:#aabbcc",
            "linkStyle 0 stroke-width:NaNpx",
            "linkStyle 0 stroke:#aabbcc,class:test",
            "%% mardiq-route 0 unknown",
            "linkStyle 0 stroke:#äää",
        ] {
            assert!(Graph::parse(&format!("graph LR\nA --> B\n{extra}")).is_none());
        }
    }
}
