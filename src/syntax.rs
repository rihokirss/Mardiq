//! Code colouring that takes its palette from the reading style. Grammars load off the UI thread.
use crate::theme::{Theme, color, mix};
use eframe::egui::{Color32, Context, FontId, TextFormat, text::LayoutJob};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::OnceLock,
};
use syntect::{
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
    util::LinesWithEndings,
};

static GRAMMARS: OnceLock<(SyntaxSet, Vec<(Scope, Class)>)> = OnceLock::new();

#[derive(Clone, Copy)]
enum Class {
    Comment,
    Text,
    Keyword,
    Constant,
    Function,
    Type,
    Quiet,
}
pub fn warm(ctx: Context) {
    std::thread::spawn(move || {
        GRAMMARS.get_or_init(|| {
            // The first matching prefix of the innermost classified scope wins.
            let table = [
                ("punctuation.definition.comment", Class::Comment),
                ("punctuation.definition.string", Class::Text),
                ("comment", Class::Comment),
                ("constant.character.escape", Class::Constant),
                ("string", Class::Text),
                ("constant", Class::Constant),
                ("keyword.operator", Class::Quiet),
                ("keyword", Class::Keyword),
                ("storage", Class::Keyword),
                ("variable.language", Class::Keyword),
                ("entity.name.tag", Class::Keyword),
                ("entity.name.function", Class::Function),
                ("support.function", Class::Function),
                ("variable.function", Class::Function),
                ("entity.other.attribute-name", Class::Function),
                ("entity.name", Class::Type),
                ("entity.other.inherited-class", Class::Type),
                ("support.type", Class::Type),
                ("support.class", Class::Type),
                ("punctuation", Class::Quiet),
            ]
            .into_iter()
            .filter_map(|(s, c)| Scope::new(s).ok().map(|s| (s, c)))
            .collect();
            (SyntaxSet::load_defaults_newlines(), table)
        });
        ctx.request_repaint();
    });
}
fn palette(t: &Theme, class: Class) -> Color32 {
    let dark = t.dark();
    // Fixed hues are pulled toward the ink so they sit in the page instead of on top of it.
    let hue = |light: [u8; 3], night: [u8; 3]| mix(if dark { night } else { light }, t.ink, 0.12);
    match class {
        Class::Comment => mix(t.code, t.ink, 0.5),
        Class::Text => hue([24, 120, 86], [140, 214, 170]),
        Class::Keyword => color(t.accent),
        Class::Constant => hue([178, 88, 18], [240, 172, 112]),
        Class::Function => hue([30, 98, 196], [128, 182, 255]),
        Class::Type => hue([134, 62, 168], [214, 160, 238]),
        Class::Quiet => mix(t.code, t.ink, 0.72),
    }
}
/// Light structure for the source view: headings, block markers and fences. Linear and line-local.
pub fn markdown(text: &str, t: &Theme, size: f32) -> LayoutJob {
    let font = FontId::monospace(size);
    let format = |c: Color32| TextFormat {
        font_id: font.clone(),
        color: c,
        line_height: Some((size * 1.62).round()),
        ..Default::default()
    };
    let (ink, quiet, accent) = (
        format(mix(t.paper, t.ink, 0.9)),
        format(mix(t.paper, t.ink, 0.5)),
        format(color(t.accent)),
    );
    let code = format(mix(t.paper, t.ink, 0.78));
    let mut job = LayoutJob::default();
    let mut fence: Option<(u8, usize)> = None;
    for line in text.split_inclusive('\n') {
        let body = line.trim_start_matches([' ', '\t']);
        let run = |c: u8| body.bytes().take_while(|&b| b == c).count();
        if let Some((c, n)) = fence {
            let closes = run(c) >= n && body[run(c)..].trim().is_empty();
            if closes {
                fence = None;
            }
            job.append(line, 0., if closes { quiet.clone() } else { code.clone() });
            continue;
        }
        if let Some(c) = b"\x60~".iter().copied().find(|&c| run(c) >= 3) {
            fence = Some((c, run(c)));
            job.append(line, 0., quiet.clone());
            continue;
        }
        let hashes = run(b'#');
        if (1..=6).contains(&hashes) && body[hashes..].starts_with([' ', '\t', '\r', '\n']) {
            job.append(line, 0., accent.clone());
            continue;
        }
        let cut = crate::formatting::markers(line.trim_end_matches(['\r', '\n']));
        if cut > line.len() - body.len() {
            job.append(&line[..cut], 0., accent.clone());
            job.append(&line[cut..], 0., ink.clone());
        } else {
            job.append(line, 0., ink.clone());
        }
    }
    job
}
/// Give every hit a background. `job.text` must be the text the ranges index.
pub fn tint(job: &mut LayoutJob, hits: &[Range<usize>], current: Option<usize>, t: &Theme) {
    if hits.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(job.sections.len() + hits.len() * 2);
    for section in &job.sections {
        let r = section.byte_range.clone();
        let mut at = r.start;
        let mut k = hits.partition_point(|h| h.end <= r.start);
        let mut push = |range: Range<usize>, fill: Option<Color32>| {
            if !range.is_empty() {
                let mut part = section.clone();
                part.byte_range = range;
                if let Some(fill) = fill {
                    part.format.background = fill;
                }
                out.push(part);
            }
        };
        while k < hits.len() && hits[k].start < r.end {
            let (lo, hi) = (hits[k].start.max(at), hits[k].end.min(r.end));
            push(at..lo, None);
            push(
                lo..hi,
                Some(mix(
                    t.paper,
                    t.accent,
                    if current == Some(k) { 0.55 } else { 0.22 },
                )),
            );
            at = hi.max(at);
            k += 1;
        }
        push(at..r.end, None);
    }
    job.sections = out;
}
#[derive(Default)]
pub struct Highlighter {
    jobs: HashMap<u64, LayoutJob>,
}
impl Highlighter {
    /// A wrapped-width-agnostic job. Plain until the grammars are ready or when the block is very large.
    pub fn job(&mut self, code: &str, lang: &str, t: &Theme, size: f32) -> LayoutJob {
        let font = FontId::monospace(size);
        let format = |c: Color32, italics: bool| TextFormat {
            font_id: font.clone(),
            color: c,
            italics,
            line_height: Some((size * 1.55).round()),
            ..Default::default()
        };
        let plain =
            |code: &str| LayoutJob::single_section(code.into(), format(color(t.ink), false));
        let lang = lang
            .split([',', ' ', '{', '\t'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let lang = match lang.as_str() {
            "ts" | "tsx" | "typescript" | "jsx" | "javascript" | "mjs" => "js",
            "sh" | "shell" | "zsh" | "console" => "bash",
            "c++" | "cxx" | "hpp" => "cpp",
            "c#" | "csharp" => "cs",
            "jsonc" | "json5" => "json",
            "toml" | "ini" | "conf" | "env" => "properties",
            "yml" => "yaml",
            "py3" => "py",
            "html5" | "vue" | "svelte" => "html",
            other => other,
        };
        let Some((set, table)) = GRAMMARS.get() else {
            return plain(code);
        };
        if lang.is_empty() || code.len() > 96 * 1024 {
            return plain(code);
        }
        let Some(syntax) = set.find_syntax_by_token(lang) else {
            return plain(code);
        };
        let mut h = DefaultHasher::new();
        (code, lang, t.ink, t.accent, t.code, size.to_bits()).hash(&mut h);
        let key = h.finish();
        if let Some(job) = self.jobs.get(&key) {
            return job.clone();
        }
        let mut job = LayoutJob::default();
        let mut state = ParseState::new(syntax);
        let mut stack = ScopeStack::new();
        let classify = |stack: &ScopeStack| {
            stack
                .as_slice()
                .iter()
                .rev()
                .find_map(|scope| {
                    table
                        .iter()
                        .find(|(prefix, _)| prefix.is_prefix_of(*scope))
                        .map(|(_, class)| *class)
                })
                .map_or((color(t.ink), false), |class| {
                    (palette(t, class), matches!(class, Class::Comment))
                })
        };
        for line in LinesWithEndings::from(code) {
            let Ok(ops) = state.parse_line(line, set) else {
                return plain(code);
            };
            let mut at = 0;
            for (to, op) in ops {
                let to = to.min(line.len());
                if to > at {
                    let (c, italics) = classify(&stack);
                    job.append(&line[at..to], 0., format(c, italics));
                    at = to;
                }
                if stack.apply(&op).is_err() {
                    return plain(code);
                }
            }
            if at < line.len() {
                let (c, italics) = classify(&stack);
                job.append(&line[at..], 0., format(c, italics));
            }
        }
        if self.jobs.len() > 200 {
            self.jobs.clear();
        }
        self.jobs.insert(key, job.clone());
        job
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_keywords_and_keeps_the_text() {
        warm(Context::default());
        while GRAMMARS.get().is_none() {
            std::thread::yield_now();
        }
        let t = Theme::all().remove(1);
        let code = "fn main() {\n    // tere\n    println!(\"õ\");\n}";
        let job = Highlighter::default().job(code, "rust", &t, 14.);
        assert_eq!(job.text, code);
        assert!(job.sections.len() > 4);
        assert!(
            job.sections
                .iter()
                .any(|s| s.format.color == color(t.accent))
        );
        assert_eq!(
            Highlighter::default()
                .job(code, "nope", &t, 14.)
                .sections
                .len(),
            1
        );
    }
}
