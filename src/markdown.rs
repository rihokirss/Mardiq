pub use pulldown_cmark::Alignment;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Kind {
    #[default]
    Body,
    Heading(u8),
    Code(String),
    Cell {
        header: bool,
        last: bool,
        align: Alignment,
    },
    Rule,
    Math(bool),
    Image(String),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quote {
    Plain,
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}
#[derive(Clone, Default, Debug)]
pub struct Mark {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub math: bool,
    pub note: bool,
    pub link: Option<String>,
    pub image: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Span {
    pub src: Range<usize>,
    pub shown: Range<usize>,
    pub mark: Mark,
}
#[derive(Clone, Default, Debug)]
pub struct Block {
    pub kind: Kind,
    pub range: Range<usize>,
    pub text: String,
    pub spans: Vec<Span>,
    /// End of a final inline construct, including its closing delimiters.
    pub closing_end: Option<usize>,
    pub indent: usize,
    pub prefix: String,
    pub quote: Option<Quote>,
    /// Blocks of one outermost quotation share a non-zero group and render as one panel.
    pub group: u32,
    pub task: Option<(Range<usize>, bool)>,
}
impl Block {
    fn push(&mut self, s: &str, src: Range<usize>, mark: Mark) {
        self.closing_end = None;
        let start = self.text.len();
        self.text.push_str(s);
        self.spans.push(Span {
            src,
            shown: start..self.text.len(),
            mark,
        });
    }
    pub fn location(&self, source: &str, index: usize, end: bool) -> usize {
        let span = if end {
            self.spans
                .iter()
                .rev()
                .find(|s| index > s.shown.start && index <= s.shown.end)
        } else {
            self.spans.iter().find(|s| s.shown.contains(&index))
        };
        if let Some(s) = span {
            let offset = index - s.shown.start;
            if source[s.src.clone()] == self.text[s.shown.clone()] {
                return s.src.start + offset;
            }
            if offset == 0 {
                return s.src.start;
            }
            if offset == s.shown.len() {
                return s.src.end;
            }
            if let Some(p) = source[s.src.clone()].find(&self.text[s.shown.clone()]) {
                return s.src.start + p + offset;
            }
            return if end { s.src.end } else { s.src.start };
        }
        if index == 0 {
            self.spans.first().map_or(self.range.start, |s| s.src.start)
        } else {
            self.spans.last().map_or(self.range.end, |s| s.src.end)
        }
    }
    // Apply just the changed visible text. Delimiters, URLs and untouched source spelling survive.
    pub fn edit(&self, source: &str, next: &str) -> String {
        let prefix: usize = self
            .text
            .chars()
            .zip(next.chars())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let suffix: usize = self.text[prefix..]
            .chars()
            .rev()
            .zip(next[prefix..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let added = &next[prefix..next.len() - suffix];
        let old_end = self.text.len() - suffix;
        let mut out = source.to_owned();
        let mut at = self.location(source, prefix, false);
        if prefix == self.text.len() && added.starts_with(' ') {
            at = self.closing_end.unwrap_or(at);
        }
        for span in self.spans.iter().rev() {
            let lo = prefix.max(span.shown.start);
            let hi = old_end.min(span.shown.end);
            if lo >= hi {
                continue;
            }
            let raw = &source[span.src.clone()];
            let visible = &self.text[span.shown.clone()];
            if let Some(shift) = raw.find(visible) {
                let a = span.src.start + shift + lo - span.shown.start;
                let b = span.src.start + shift + hi - span.shown.start;
                out.replace_range(a..b, "");
                at = a;
            } else {
                let a = lo - span.shown.start;
                let b = hi - span.shown.start;
                out.replace_range(
                    span.src.clone(),
                    &format!("{}{}", &visible[..a], &visible[b..]),
                );
                at = span.src.start + a;
            }
        }
        let added = if source.contains("\r\n") {
            added.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            added.to_owned()
        };
        out.insert_str(at, &added);
        out
    }
}
pub fn parse(source: &str) -> Vec<Block> {
    let opts = Options::ENABLE_GFM
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH;
    let mut rows = Vec::new();
    let mut active: Option<Block> = None;
    let mut lists: Vec<Option<u64>> = vec![];
    let mut prefix = String::new();
    let mut quotes: Vec<Quote> = vec![];
    let mut group = 0u32;
    let mut marks = vec![Mark::default()];
    let mut header = false;
    let mut aligns: Vec<Alignment> = vec![];
    let mut column = 0;
    fn flush(active: &mut Option<Block>, rows: &mut Vec<Block>) {
        if let Some(row) = active.take() {
            rows.push(row)
        }
    }
    let mut events = Parser::new_ext(source, opts).into_offset_iter();
    while let Some((ev, r)) = events.next() {
        let make = |kind, pre: String| Block {
            kind,
            range: r.clone(),
            prefix: pre,
            indent: lists.len(),
            quote: quotes.first().copied(),
            group: if quotes.is_empty() { 0 } else { group },
            ..Block::default()
        };
        match ev {
            Event::Start(
                Tag::Paragraph
                | Tag::HtmlBlock
                | Tag::Heading { .. }
                | Tag::CodeBlock(_)
                | Tag::TableCell,
            ) => {
                flush(&mut active, &mut rows);
                let kind = match ev {
                    Event::Start(Tag::Heading { level, .. }) => Kind::Heading(level as u8),
                    Event::Start(Tag::CodeBlock(k)) => Kind::Code(match k {
                        CodeBlockKind::Fenced(s) => s.to_string(),
                        _ => String::new(),
                    }),
                    Event::Start(Tag::TableCell) => {
                        column += 1;
                        Kind::Cell {
                            header,
                            last: false,
                            align: aligns.get(column - 1).copied().unwrap_or(Alignment::None),
                        }
                    }
                    _ => Kind::Body,
                };
                active = Some(make(kind, std::mem::take(&mut prefix)));
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::HtmlBlock
                | TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::TableCell
                | TagEnd::Item,
            ) => flush(&mut active, &mut rows),
            Event::Start(Tag::Table(a)) => {
                flush(&mut active, &mut rows);
                aligns = a;
            }
            Event::Start(Tag::TableHead) => {
                header = true;
                column = 0;
            }
            Event::Start(Tag::TableRow) => column = 0,
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some(Block {
                    kind: Kind::Cell { last, .. },
                    ..
                }) = rows.last_mut()
                {
                    *last = true
                };
                header = false;
            }
            Event::Start(Tag::List(n)) => {
                flush(&mut active, &mut rows);
                lists.push(n);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                flush(&mut active, &mut rows);
                prefix = match lists.last_mut() {
                    Some(Some(n)) => {
                        let s = format!("{n}.");
                        *n += 1;
                        s
                    }
                    _ => "•".into(),
                };
            }
            Event::Start(Tag::BlockQuote(k)) => {
                flush(&mut active, &mut rows);
                if quotes.is_empty() {
                    group += 1;
                }
                quotes.push(match k {
                    None => Quote::Plain,
                    Some(BlockQuoteKind::Note) => Quote::Note,
                    Some(BlockQuoteKind::Tip) => Quote::Tip,
                    Some(BlockQuoteKind::Important) => Quote::Important,
                    Some(BlockQuoteKind::Warning) => Quote::Warning,
                    Some(BlockQuoteKind::Caution) => Quote::Caution,
                });
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut active, &mut rows);
                quotes.pop();
            }
            Event::Start(Tag::FootnoteDefinition(n)) => prefix = format!("[{n}]"),
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. }) => {
                let mut m = marks.last().unwrap().clone();
                match ev {
                    Event::Start(Tag::Emphasis) => m.italic = true,
                    Event::Start(Tag::Strong) => m.bold = true,
                    Event::Start(Tag::Strikethrough) => m.strike = true,
                    Event::Start(Tag::Link { dest_url, .. }) => m.link = Some(dest_url.to_string()),
                    _ => {}
                }
                marks.push(m);
            }
            Event::End(
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                if let Some(b) = &mut active {
                    b.closing_end = Some(r.end);
                }
                marks.pop();
            }
            Event::Rule => {
                flush(&mut active, &mut rows);
                rows.push(make(Kind::Rule, String::new()));
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                if let Some(cell) = active
                    .as_mut()
                    .filter(|b| matches!(b.kind, Kind::Cell { .. }))
                {
                    let mut mark = marks.last().unwrap().clone();
                    mark.image = Some(dest_url.to_string());
                    let (alt, range) = image_alt(&mut events, r.start + 2);
                    cell.push(&alt, range, mark);
                    continue;
                }
                if active.as_ref().is_some_and(|b| !b.text.is_empty()) {
                    flush(&mut active, &mut rows)
                }
                active = Some(make(
                    Kind::Image(dest_url.to_string()),
                    std::mem::take(&mut prefix),
                ));
            }
            Event::End(TagEnd::Image) => {
                flush(&mut active, &mut rows);
            }
            Event::InlineMath(s) => {
                let b = active.get_or_insert_with(|| make(Kind::Body, std::mem::take(&mut prefix)));
                let mut m = marks.last().unwrap().clone();
                m.math = true;
                let start = r.start + source[r.clone()].find(s.as_ref()).unwrap_or(1);
                b.push(&s, start..start + s.len(), m);
            }
            Event::DisplayMath(ref s) => {
                if active.as_ref().is_some_and(|b| !b.text.is_empty()) {
                    flush(&mut active, &mut rows)
                } else {
                    active = None
                }
                let mut row = make(
                    Kind::Math(matches!(ev, Event::DisplayMath(_))),
                    std::mem::take(&mut prefix),
                );
                let shift = source[r.clone()].find(s.as_ref()).unwrap_or(0);
                row.push(
                    s,
                    r.start + shift..r.start + shift + s.len(),
                    Mark::default(),
                );
                rows.push(row);
            }
            Event::TaskListMarker(on) => {
                let b = active.get_or_insert_with(|| make(Kind::Body, std::mem::take(&mut prefix)));
                b.task = Some((r, on));
            }
            Event::Text(_)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak => {
                let mut m = marks.last().unwrap().clone();
                let mut sr = r.clone();
                let s = match ev {
                    Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => s.to_string(),
                    Event::Code(s) => {
                        m.code = true;
                        if let Some(p) = source[r.clone()].find(s.as_ref()) {
                            sr = r.start + p..r.start + p + s.len();
                        }
                        s.to_string()
                    }
                    Event::FootnoteReference(s) => {
                        m.note = true;
                        format!("[{s}]")
                    }
                    Event::HardBreak => "\n".into(),
                    _ => " ".into(),
                };
                let b = active.get_or_insert_with(|| make(Kind::Body, std::mem::take(&mut prefix)));
                b.range.end = b.range.end.max(r.end);
                let code = m.code;
                b.push(&s, sr, m);
                if code {
                    b.closing_end = Some(r.end);
                }
            }
            _ => {}
        }
    }
    flush(&mut active, &mut rows);
    // Markdown omits spaces at the end of a block. Keep them addressable so
    // the next keystroke lands after them, even after a full reparse.
    for b in &mut rows {
        if matches!(b.kind, Kind::Body | Kind::Heading(_))
            && let Some(last) = b.spans.last()
        {
            let start = b.closing_end.unwrap_or(last.src.end);
            let tail = &source[start..];
            let spaces = tail.len() - tail.trim_start_matches(' ').len();
            if spaces > 0 && (spaces == tail.len() || tail[spaces..].starts_with(['\r', '\n'])) {
                let end = start + spaces;
                b.push(&source[start..end], start..end, Mark::default());
                b.range.end = b.range.end.max(end);
            }
        }
    }
    rows.retain(|b| {
        !b.text.is_empty()
            || matches!(
                b.kind,
                Kind::Rule | Kind::Cell { .. } | Kind::Code(_) | Kind::Image(_)
            )
            || b.task.is_some()
    });
    rows
}

fn image_alt<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>,
    empty_at: usize,
) -> (String, Range<usize>) {
    let mut alt = String::new();
    let mut range = None::<Range<usize>>;
    let mut nested = 0;
    for (event, at) in events {
        match event {
            Event::End(_) if nested == 0 => break,
            Event::Start(_) => {
                nested += 1;
                continue;
            }
            Event::End(_) => {
                nested -= 1;
                continue;
            }
            Event::Text(s) | Event::Code(s) | Event::InlineHtml(s) => alt.push_str(&s),
            Event::InlineMath(s) => {
                alt.push('$');
                alt.push_str(&s);
                alt.push('$');
            }
            Event::SoftBreak | Event::HardBreak => alt.push(' '),
            _ => continue,
        }
        if let Some(range) = &mut range {
            range.end = at.end;
        } else {
            range = Some(at);
        }
    }
    (alt, range.unwrap_or(empty_at..empty_at))
}
/// Fast path for a literal paragraph or heading. Structural edits use the full parser.
pub fn update_literal(rows: &mut [Block], ix: usize, old: &str, next: &str) -> bool {
    let Some(b) = rows.get(ix) else { return false };
    if !matches!(b.kind, Kind::Heading(_) | Kind::Body)
        || b.spans.len() != 1
        || b.indent != 0
        || b.quote.is_some()
    {
        return false;
    }
    let span = &b.spans[0];
    if span.mark.code
        || span.mark.math
        || span.mark.note
        || span.mark.link.is_some()
        || span.mark.bold
        || span.mark.italic
        || span.mark.strike
    {
        return false;
    }
    let r = span.src.clone();
    if old.get(r.clone()) != Some(b.text.as_str())
        || !next.starts_with(&old[..r.start])
        || !next.ends_with(&old[r.end..])
    {
        return false;
    }
    let Some(end) = next.len().checked_sub(old.len() - r.end) else {
        return false;
    };
    let Some(body) = next.get(r.start..end) else {
        return false;
    };
    if !body.starts_with(char::is_alphanumeric)
        || !body
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | ','))
        || !body.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | ','))
    {
        return false;
    }
    let delta = next.len() as isize - old.len() as isize;
    let b = &mut rows[ix];
    b.text = body.to_owned();
    b.range.end = b.range.end.saturating_add_signed(delta);
    b.spans[0].src.end = end;
    b.spans[0].shown = 0..body.len();
    let shift = |r: &mut Range<usize>| {
        r.start = r.start.saturating_add_signed(delta);
        r.end = r.end.saturating_add_signed(delta);
    };
    for b in &mut rows[ix + 1..] {
        shift(&mut b.range);
        if let Some(end) = &mut b.closing_end {
            *end = end.saturating_add_signed(delta);
        }
        for span in &mut b.spans {
            shift(&mut span.src)
        }
        if let Some((r, _)) = &mut b.task {
            shift(r)
        }
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_after_trailing_spaces_keeps_word_boundaries() {
        for line in [
            "Kõik",
            "## Kõik",
            "- Kõik",
            "> Kõik",
            "**Kõik**",
            "[Kõik](url)",
            "`Kõik`",
            "Kõik!",
        ] {
            for ending in ["", "\r\n\r\nNext"] {
                let mut md = format!("{line}{ending}");
                for suffix in [" ", "  ", "  hästi"] {
                    let b = &parse(&md)[0];
                    md = b.edit(&md, &format!("{}{}", b.text.trim_end(), suffix));
                    assert_eq!(md, format!("{line}{suffix}{ending}"));
                    assert!(parse(&md)[0].text.ends_with(suffix), "{md:?}");
                }
            }
        }
        assert_eq!(parse("a  \nb")[0].text, "a\nb");
    }
    #[test]
    fn edit_link_with_unicode() {
        let md = "## A **paks** ja [vaata õuna😀](./p.md)\r\n";
        let b = &parse(md)[0];
        assert_eq!(
            b.edit(md, &b.text.replace("õuna", "ploomi")),
            md.replace("õuna", "ploomi")
        );
    }
    #[test]
    fn rich_content() {
        let md = "- [x] ok\n  - nest\n\n| A | B |\n|---|---|\n| c | d |\n\n> [!NOTE]\n> hi\n\n$x$";
        let b = parse(md);
        assert!(b.iter().any(|b| b.task.is_some()));
        assert!(b.iter().any(|b| b.indent == 2));
        assert_eq!(
            b.iter()
                .filter(|b| matches!(b.kind, Kind::Cell { .. }))
                .count(),
            4
        );
        assert!(b.iter().any(|b| b.spans.iter().any(|s| s.mark.math)));
    }
}

#[cfg(test)]
mod structure_tests {
    use super::*;
    #[test]
    fn table_images_keep_cell_boundaries_and_alt_text() {
        let md = "| A | B |\n| :-: | --: |\n| **Before** ![Õun](apple.png) after | ![](one.png) ![](two.png) |\n\n![Standalone](standalone.png)";
        let blocks = parse(md);
        assert_eq!(blocks.len(), 5);
        let first = &blocks[2];
        assert_eq!(first.text, "Before Õun after");
        let image = first.spans.iter().find(|s| s.mark.image.is_some()).unwrap();
        assert_eq!(image.mark.image.as_deref(), Some("apple.png"));
        assert_eq!(&md[image.src.clone()], "Õun");
        assert_eq!(
            first.edit(md, "Before Õun later"),
            md.replace("after", "later")
        );
        let last = &blocks[3];
        assert_eq!(
            last.kind,
            Kind::Cell {
                header: false,
                last: true,
                align: Alignment::Right
            }
        );
        let paths: Vec<_> = last
            .spans
            .iter()
            .filter_map(|s| s.mark.image.as_deref())
            .collect();
        assert_eq!(paths, ["one.png", "two.png"]);
        assert_eq!(blocks[4].kind, Kind::Image("standalone.png".into()));
    }

    #[test]
    fn quotations_group_and_tables_align() {
        let md = "> one\n>\n> - two\n\n> [!WARNING]\n> three\n\nfour[^n]\n\n| a | b |\n| :-: | --: |\n| c | d |\n\n[^n]: five";
        let b = parse(md);
        let find = |text: &str| b.iter().find(|b| b.text == text).unwrap();
        assert_eq!(find("one").quote, Some(Quote::Plain));
        assert_eq!(find("one").group, find("two").group);
        assert_eq!((find("two").indent, find("two").prefix.as_str()), (1, "•"));
        assert_eq!(find("three").quote, Some(Quote::Warning));
        assert_ne!(find("three").group, find("one").group);
        assert_eq!(find("four[n]").group, 0);
        assert!(find("four[n]").spans.last().unwrap().mark.note);
        assert_eq!(
            find("d").kind,
            Kind::Cell {
                header: false,
                last: true,
                align: Alignment::Right
            }
        );
        assert_eq!(
            find("a").kind,
            Kind::Cell {
                header: true,
                last: false,
                align: Alignment::Center
            }
        );
        assert_eq!(find("five").prefix, "[n]");
    }
}

#[cfg(test)]
mod incremental_tests {
    use super::*;
    #[test]
    fn literal_edit_matches_full_parse_and_moves_later_ranges() {
        let old = "# Õunad\r\n\r\nA **fold**.\r\n\r\n- [x] ok\r\n";
        let new = old.replace("Õunad", "Ploomid");
        let mut rows = parse(old);
        assert!(update_literal(&mut rows, 0, old, &new));
        let full = parse(&new);
        assert_eq!(format!("{rows:?}"), format!("{full:?}"));
        assert!(!update_literal(
            &mut rows,
            0,
            &new,
            &new.replace("Ploomid", "**Ploomid**")
        ));
    }
}
