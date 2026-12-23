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

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Header,
    RowBefore,
    RowAfter,
    ColumnBefore,
    ColumnAfter,
    RemoveRow,
    RemoveColumn,
}

pub struct Selection {
    pub range: Range<usize>,
    pub first: usize,
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    pub header: bool,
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
        Some(Self {
            range: table.clone(),
            first,
            row: (ix - first) / cols,
            col: (ix - first) % cols,
            rows: count / cols,
            cols,
            header: matches!(cells[0].kind, Kind::Cell { header: true, .. }),
        })
    }

    pub fn edit(&self, source: &str, action: Action) -> Option<(String, usize)> {
        let mut next = source.to_owned();
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let (mut row, mut col, mut cols) = (self.row, self.col, self.cols);
        let raw = &source[self.range.clone()];
        let line = source[..self.range.start].rfind('\n').map_or(0, |i| i + 1);
        let prefix = &source[line..self.range.start];
        // Do not turn list or quote prefixes into table data.
        if !prefix.trim().is_empty() {
            return None;
        }
        if matches!(action, Action::Header) {
            if let Some(mark) = marker(source, self.range.start) {
                next.replace_range(mark, "");
            } else {
                next.insert_str(line, &format!("{NO_HEADER}{nl}"));
            }
            return Some((next, self.first + row * cols + col));
        }
        let mut lines: Vec<String> = raw.lines().map(str::to_owned).collect();
        if lines.len() != self.rows + 1 || lines.len() < 2 {
            return None;
        }
        let mut separator = lines.remove(1);
        match action {
            Action::Header => unreachable!(),
            Action::RowBefore | Action::RowAfter => {
                row += usize::from(matches!(action, Action::RowAfter));
                lines.insert(row, format!("|{}", "   |".repeat(cols)));
            }
            Action::RemoveRow => {
                if self.rows <= 1 {
                    return None;
                }
                lines.remove(row);
                row = row.min(lines.len() - 1);
            }
            Action::ColumnBefore | Action::ColumnAfter | Action::RemoveColumn => {
                let remove = matches!(action, Action::RemoveColumn);
                if remove && cols <= 1 {
                    return None;
                }
                col += usize::from(matches!(action, Action::ColumnAfter));
                let change = |line: &str, blank: &str| {
                    let mut cells = split_cells(line);
                    if cells.len() < cols {
                        cells.resize(cols, "   ");
                    }
                    if remove {
                        cells.remove(col);
                    } else {
                        cells.insert(col, blank);
                    }
                    format!("|{}|", cells.join("|"))
                };
                separator = change(&separator, " --- ");
                for line in &mut lines {
                    *line = change(line, "   ");
                }
                cols = if remove { cols - 1 } else { cols + 1 };
                col = col.min(cols - 1);
            }
        }
        lines.insert(1, separator);
        let mut replacement = lines.join(nl);
        if raw.ends_with('\n') {
            replacement.push_str(nl);
        }
        next.replace_range(self.range.clone(), &replacement);
        Some((next, self.first + row * cols + col))
    }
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
}
