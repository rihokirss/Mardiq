//! Change Markdown table structure without reserializing the inline content of cells.
use crate::markdown::{Block, Kind};
use std::ops::Range;

pub const NO_HEADER: &str = "<!-- table-no-header -->";

pub fn marker(source: &str, start: usize) -> Option<Range<usize>> {
    let line = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let before = source[..line].strip_suffix('\n')?;
    let at = before.rfind('\n').map_or(0, |i| i + 1);
    (before[at..].trim() == NO_HEADER).then_some(at..line)
}

pub fn create(cols: usize, rows: usize, header: bool, column: &str) -> String {
    let blank = format!("|{}", "   |".repeat(cols));
    let mut text = if header {
        let names = (1..=cols)
            .map(|i| format!("{column} {i}"))
            .collect::<Vec<_>>()
            .join(" | ");
        format!("| {names} |")
    } else {
        format!("{NO_HEADER}\n{blank}")
    };
    text.push_str(&format!("\n|{}", " --- |".repeat(cols)));
    for _ in 1..rows {
        text.push('\n');
        text.push_str(&blank);
    }
    text
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Header,
    RowBefore,
    RowAfter,
    ColumnBefore,
    ColumnAfter,
    RemoveRow,
    RemoveColumn,
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub height: usize,
    pub width: usize,
    pub range: Range<usize>,
    pub first: usize,
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    pub header: bool,
}

pub(crate) fn push_tsv_cell(out: &mut String, text: &str) {
    if text.contains(['"', '\t', '\n', '\r']) {
        out.push('"');
        out.push_str(&text.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(text);
    }
}

impl Selection {
    pub fn at(blocks: &[Block], ix: usize) -> Option<Self> {
        let Kind::Cell { ref table, .. } = blocks.get(ix)?.kind else {
            return None;
        };
        let same = |b: &Block| matches!(&b.kind,Kind::Cell{table:other,..} if other==table);
        let first = blocks[..ix].partition_point(|b| b.range.start < table.start);
        let cells = &blocks[first..];
        let count = cells.partition_point(same);
        let cols = cells[..count]
            .iter()
            .position(|b| matches!(b.kind, Kind::Cell { last: true, .. }))?
            + 1;
        if count % cols != 0 || ix < first || ix >= first + count {
            return None;
        }
        Some(Self {
            height: 1,
            width: 1,
            range: table.clone(),
            first,
            row: (ix - first) / cols,
            col: (ix - first) % cols,
            rows: count / cols,
            cols,
            header: matches!(cells[0].kind, Kind::Cell { header: true, .. }),
        })
    }

    pub fn between(blocks: &[Block], anchor: usize, end: usize) -> Option<Self> {
        let mut area = Self::at(blocks, anchor)?;
        let (r, c) = area.coordinates(end)?;
        area.width = area.col.abs_diff(c) + 1;
        area.height = area.row.abs_diff(r) + 1;
        area.row = area.row.min(r);
        area.col = area.col.min(c);
        Some(area)
    }

    pub fn coordinates(&self, index: usize) -> Option<(usize, usize)> {
        let n = index.checked_sub(self.first)?;
        (n < self.rows * self.cols).then_some((n / self.cols, n % self.cols))
    }

    pub fn index(&self, row: usize, col: usize) -> usize {
        self.first + row * self.cols + col
    }

    pub fn text(&self, blocks: &[Block]) -> String {
        let mut out = String::new();
        for row in self.row..self.row + self.height {
            if row > self.row {
                out.push('\n');
            }
            for col in self.col..self.col + self.width {
                if col > self.col {
                    out.push('\t');
                }
                push_tsv_cell(&mut out, &blocks[self.index(row, col)].text);
            }
        }
        out
    }

    fn lines<'a>(&self, source: &'a str) -> Option<(Vec<&'a str>, &'a str)> {
        let raw = source.get(self.range.clone())?;
        let start = source[..self.range.start].rfind('\n').map_or(0, |i| i + 1);
        // Never reconstruct a table over an outer quote or a list marker.
        if !source[start..self.range.start].trim().is_empty() {
            return None;
        }
        let mut lines: Vec<_> = raw.lines().collect();
        if lines.len() != self.rows + 1 || lines.len() < 2 {
            return None;
        }
        let separator = lines.remove(1);
        Some((lines, separator))
    }

    pub fn markdown(&self, source: &str) -> Option<String> {
        let (lines, separator) = self.lines(source)?;
        let slice = |line: &str| {
            let mut cells = split_cells(line);
            cells.resize(self.cols, " ");
            format!("|{}|", cells[self.col..self.col + self.width].join("|"))
        };
        let mut data: Vec<_> = lines[self.row..self.row + self.height]
            .iter()
            .map(|line| slice(line))
            .collect();
        data.insert(1, slice(separator));
        if !self.header || self.row != 0 {
            data.insert(0, NO_HEADER.into());
        }
        Some(data.join("\n"))
    }

    fn write(
        &self,
        source: &str,
        mut lines: Vec<String>,
        separator: String,
        target: usize,
    ) -> (String, usize) {
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        lines.insert(1, separator);
        let mut replacement = lines.join(nl);
        if source[self.range.clone()].ends_with('\n') {
            replacement.push_str(nl);
        }
        let mut next = source.to_owned();
        next.replace_range(self.range.clone(), &replacement);
        (next, target)
    }

    pub fn edit(&self, source: &str, action: Action) -> Option<(String, usize)> {
        let (raw, sep) = self.lines(source)?;
        let (mut row, mut col, mut cols) = (self.row, self.col, self.cols);
        let mut lines: Vec<_> = raw.into_iter().map(str::to_owned).collect();
        let mut separator = sep.to_owned();
        match action {
            Action::Header => {
                let mut next = source.to_owned();
                if let Some(mark) = marker(source, self.range.start) {
                    next.replace_range(mark, "");
                } else {
                    let nl = if source.contains("\r\n") {
                        "\r\n"
                    } else {
                        "\n"
                    };
                    let start = source[..self.range.start].rfind('\n').map_or(0, |i| i + 1);
                    next.insert_str(start, &format!("{NO_HEADER}{nl}"));
                }
                return Some((next, self.index(row, col)));
            }
            Action::RowBefore | Action::RowAfter => {
                if action == Action::RowAfter {
                    row += self.height;
                }
                let blank = format!("|{}", "   |".repeat(cols));
                lines.splice(row..row, std::iter::repeat_n(blank, self.height));
            }
            Action::RemoveRow => {
                if self.rows <= self.height {
                    return None;
                }
                lines.drain(row..row + self.height);
                row = row.min(lines.len() - 1);
            }
            Action::ColumnBefore | Action::ColumnAfter | Action::RemoveColumn => {
                let remove = action == Action::RemoveColumn;
                if remove && cols <= self.width {
                    return None;
                }
                if action == Action::ColumnAfter {
                    col += self.width;
                }
                let change = |line: &str, blank: &str| {
                    let mut cells = split_cells(line);
                    if cells.len() < cols {
                        cells.resize(cols, "   ");
                    }
                    if remove {
                        cells.drain(col..col + self.width);
                    } else {
                        cells.splice(col..col, std::iter::repeat_n(blank, self.width));
                    }
                    format!("|{}|", cells.join("|"))
                };
                separator = change(&separator, " --- ");
                for line in &mut lines {
                    *line = change(line, "   ");
                }
                cols = if remove {
                    cols - self.width
                } else {
                    cols + self.width
                };
                col = col.min(cols - 1);
            }
        }
        Some(self.write(source, lines, separator, self.first + row * cols + col))
    }

    /// None clears a rectangle. Pasting starts at the top-left and preserves
    /// unaffected Markdown, including links, escapes, column alignment and padding.
    pub fn replace(&self, source: &str, paste: Option<&str>) -> Option<(String, usize)> {
        let (raw, sep) = self.lines(source)?;
        let fields = paste.map(parse_tsv);
        let (height, width) = if let Some(data) = &fields {
            (data.len(), data.iter().map(Vec::len).max()?)
        } else {
            (self.height, self.width)
        };
        let rows = self.rows.max(self.row + height);
        let cols = self.cols.max(self.col + width);
        // Ragged clipboard data can expand quadratically when padded.
        if rows.checked_mul(cols)? > 1_000_000 && (cols != self.cols || rows != self.rows) {
            return None;
        }
        let separator = if cols > self.cols {
            let mut cells = split_cells(sep);
            cells.resize(cols, " --- ");
            format!("|{}|", cells.join("|"))
        } else {
            sep.to_owned()
        };
        let mut lines = Vec::with_capacity(rows);
        for r in 0..rows {
            let old = raw.get(r).copied().unwrap_or("");
            let hit = (self.row..self.row + height).contains(&r);
            if !hit && cols == self.cols {
                lines.push(old.to_owned());
                continue;
            }
            let mut cells = split_cells(old)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            cells.resize_with(cells.len().max(cols), || "   ".to_owned());
            if hit {
                let values = fields.as_ref().map(|f| &f[r - self.row]);
                for c in 0..width {
                    let value = values.and_then(|v| v.get(c)).map_or("", String::as_str);
                    cells[self.col + c] = format!(" {} ", escape_cell(value));
                }
            }
            lines.push(format!("|{}|", cells.join("|")));
        }
        Some(self.write(
            source,
            lines,
            separator,
            self.first + self.row * cols + self.col,
        ))
    }
}

fn escape_cell(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("<br>"),
            '\\' | '|' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '~' | '$' | '&' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

// Excel and Calc double quotes inside quoted fields. Preserve empty rows and
// cells, including the final column, without treating a final CRLF as data.
fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut chars = text.strip_suffix('\n').unwrap_or(&text).chars().peekable();
    let mut rows = vec![];
    let mut row = vec![];
    let mut value = String::new();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                value.push('"');
            }
            '"' if quoted || value.is_empty() => quoted = !quoted,
            '\t' | '\n' if !quoted => {
                row.push(std::mem::take(&mut value));
                if c == '\n' {
                    rows.push(std::mem::take(&mut row));
                }
            }
            _ => value.push(c),
        }
    }
    row.push(value);
    rows.push(row);
    rows
}

// Pipe escapes are part of the original cell text and must survive structural edits.
fn split_cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let mut start = usize::from(line.starts_with('|'));
    let mut cells = Vec::new();
    let mut escaped = false;
    for (i, c) in line.char_indices().skip(start) {
        if c == '|' && !escaped {
            cells.push(&line[start..i]);
            start = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    if start < line.len() {
        cells.push(&line[start..]);
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{parse, parse_blocks};
    #[test]
    fn headerless_tables_are_editable_and_separate() {
        for n in 1..=3 {
            let md = create(n, 3, false, "Column");
            let blocks = parse(&md);
            assert_eq!(blocks.len(), n * 3, "{md} {blocks:?}");
            let t = Selection::at(&blocks, 0).unwrap();
            assert!(!t.header);
            assert_eq!(t.rows, 3);
            let filled = blocks[0].edit(&md, "Õun");
            assert_eq!(parse(&filled)[0].text, "Õun");
            let pair = format!("{filled}\n\n{}", create(2, 2, true, "New"));
            let parsed = parse_blocks(&pair, true);
            assert_eq!(parsed.len(), n * 3 + 4);
            let second = Selection::at(&parsed, n * 3 + 2).unwrap();
            assert!(second.header);
            assert_eq!(second.rows, 2);
        }
    }

    #[test]
    fn structural_edits_keep_alignment_formatting_and_neighbours() {
        let src = "Ülal\r\n\r\n| A | B |\r\n| :--- | ---: |\r\n| **Üks** | a\\|b |\r\n\r\nAll";
        let apply = |s: &str, i, action| {
            Selection::at(&parse(s), i)
                .unwrap()
                .edit(s, action)
                .unwrap()
        };
        let (no_header, i) = apply(src, 4, Action::Header);
        assert!(no_header.contains(NO_HEADER));
        assert_eq!(apply(&no_header, i, Action::Header).0, src);
        let (with_col, i) = apply(src, 4, Action::ColumnBefore);
        assert!(with_col.contains("| :--- | --- | ---: |"));
        assert_eq!(apply(&with_col, i, Action::RemoveColumn).0, src);
        let (with_row, i) = apply(src, 3, Action::RowAfter);
        assert_eq!(apply(&with_row, i, Action::RemoveRow).0, src);
        let (less, _) = apply(src, 1, Action::RemoveRow);
        assert!(less.contains("| **Üks** | a\\|b |\r\n| :--- | ---: |"));
    }
    #[test]
    fn rectangular_copy_preserves_source_markdown_and_plain_tsv() {
        let s = "| A | B | C |\n| :--- | ---: | --- |\n| **Üks** | a\\|b | z |\n| [Link](x) | 2 | f |\n\n| D |\n|---|";
        let b = parse(s);
        let a = Selection::between(&b, 7, 3).unwrap();
        assert_eq!((a.row, a.col, a.height, a.width), (1, 0, 2, 2));
        assert_eq!(a.text(&b), "Üks\ta|b\nLink\t2");
        assert_eq!(
            a.markdown(s).unwrap(),
            format!("{NO_HEADER}\n| **Üks** | a\\|b |\n| :--- | ---: |\n| [Link](x) | 2 |")
        );
        assert!(Selection::between(&b, 0, 9).is_none());
        let next = a.replace(s, None).unwrap().0;
        assert!(next.contains("|  |  | z |\n|  |  | f |"));
        assert!(next.ends_with("| D |\n|---|"));
    }
    #[test]
    fn spreadsheet_paste_expands_in_both_directions() {
        let src = "| A | B |\r\n| :--- | ---: |\r\n| **Üks** | x |\r\n\r\nPärast";
        let cells = Selection::at(&parse(src), 3).unwrap();
        let data = "a|b\t\"kaks\r\nrida\"\r\n**x**\t\"a\"\"b\"\r\n";
        let (s, at) = cells.replace(src, Some(data)).unwrap();
        assert_eq!(at, 4);
        assert!(s.contains("| :--- | ---: | --- |\r\n| **Üks** | a\\|b | kaks<br>rida |"));
        assert!(s.ends_with("\r\n\r\nPärast"));
        let b = parse(&s);
        assert_eq!(
            Selection::between(&b, 4, 8).unwrap().text(&b),
            "a|b\t\"kaks\nrida\"\n**x**\t\"a\"\"b\""
        );
        assert_eq!(parse_tsv("\t\r\n\t\r\n"), [["", ""], ["", ""]]);
    }
    #[test]
    fn structure_uses_entire_selection_and_protects_last_row_and_column() {
        let s = create(3, 3, false, "");
        let b = parse(&s);
        let all = Selection::between(&b, 0, 8).unwrap();
        assert!(all.edit(&s, Action::RemoveColumn).is_none());
        assert!(all.edit(&s, Action::RemoveRow).is_none());
        let a = Selection::between(&b, 4, 8).unwrap();
        for (op, rows, cols) in [
            (Action::RemoveRow, 1, 3),
            (Action::RemoveColumn, 3, 1),
            (Action::RowAfter, 5, 3),
            (Action::ColumnBefore, 3, 5),
        ] {
            let (next, ix) = a.edit(&s, op).unwrap();
            let t = Selection::at(&parse(&next), ix).unwrap();
            assert_eq!((t.rows, t.cols, t.header), (rows, cols, false));
        }
    }
    #[test]
    fn typed_pipes_and_pasted_html_stay_in_one_cell() {
        let src = "| A | B |\n|---|---|\n| a | b |";
        let s = parse(src)[2].edit(src, "a|x");
        assert_eq!(parse(&s)[2].text, "a|x");
        assert_eq!(parse(&s)[3].text, "b");
        let a = Selection::at(&parse(src), 2).unwrap();
        let data = "&amp; <br>\t\"one\ntwo\"";
        let (s, _) = a.replace(src, Some(data)).unwrap();
        let blocks = parse(&s);
        assert_eq!(blocks[3].text, "one\ntwo");
        assert_eq!(
            Selection::between(&blocks, 2, 3).unwrap().text(&blocks),
            data
        );
    }
}
