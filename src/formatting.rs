use std::ops::Range;

/// Without a selection, inline commands act on the word at the caret.
pub fn word(text: &str, at: usize) -> Range<usize> {
    let at = text.floor_char_boundary(at.min(text.len()));
    let is_word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let before: usize = text[..at]
        .chars()
        .rev()
        .take_while(|&c| is_word(c))
        .map(char::len_utf8)
        .sum();
    let after: usize = text[at..]
        .chars()
        .take_while(|&c| is_word(c))
        .map(char::len_utf8)
        .sum();
    at - before..at + after
}
pub fn inline(
    text: &str,
    range: Range<usize>,
    left: &str,
    right: &str,
    placeholder: &str,
) -> (String, usize) {
    let mut s = text.to_owned();
    let (a, b) = (range.start, range.end);
    if left == right && s[..a].ends_with(left) && s[b..].starts_with(right) {
        s.replace_range(b..b + right.len(), "");
        s.replace_range(a - left.len()..a, "");
        return (s, b - left.len());
    }
    let body = if a == b { placeholder } else { &text[range] };
    s.replace_range(a..b, &format!("{left}{body}{right}"));
    (s, a + left.len() + body.len())
}
pub fn lines(text: &str, r: Range<usize>, prefix: &str) -> (String, usize) {
    let a = text[..r.start].rfind('\n').map_or(0, |p| p + 1);
    let b = text[r.end..].find('\n').map_or(text.len(), |p| r.end + p);
    let mut parts = Vec::new();
    for (i, line) in text[a..b].split('\n').enumerate() {
        let plain = line.trim_start_matches([' ', '\t']);
        let indent = &line[..line.len() - plain.len()];
        let body = if let Some((marker, body)) = plain.split_once(' ') {
            if ["-", "+", "*", ">"].contains(&marker)
                || (marker.len() <= 6 && marker.bytes().all(|c| c == b'#'))
                || marker
                    .strip_suffix('.')
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            {
                body.strip_prefix("[ ] ")
                    .or_else(|| body.strip_prefix("[x] "))
                    .or_else(|| body.strip_prefix("[X] "))
                    .unwrap_or(body)
            } else {
                plain
            }
        } else {
            plain
        };
        let prefix = if prefix == "1. " {
            format!("{}. ", i + 1)
        } else {
            prefix.to_owned()
        };
        parts.push(format!("{indent}{prefix}{body}"));
    }
    let mut s = text.to_owned();
    s.replace_range(a..b, &parts.join("\n"));
    (s, a + prefix.len())
}
/// Length of the block markers that open a line: indentation, quote bars, list and task markers, heading hashes.
pub fn markers(line: &str) -> usize {
    let mut rest = line.trim_start_matches([' ', '\t']);
    while let Some(inner) = rest.strip_prefix('>') {
        rest = inner.trim_start_matches([' ', '\t']);
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let hashes = rest.bytes().take_while(|&c| c == b'#').count();
    if let Some(item) = ["- ", "+ ", "* "].iter().find_map(|m| rest.strip_prefix(m)) {
        rest = item;
    } else if digits > 0 && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") ")) {
        rest = &rest[digits + 2..];
    } else if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        rest = rest[hashes..].trim_start_matches(' ');
    }
    for task in ["[ ] ", "[x] ", "[X] "] {
        rest = rest.strip_prefix(task).unwrap_or(rest);
    }
    line.len() - rest.len()
}
/// What to delete so the block that starts at `current` continues the line ending after `above`.
/// Refuses when anything but whitespace and block markers lies between them.
pub fn join(text: &str, above: usize, current: usize) -> Option<Range<usize>> {
    let stop = text[above..].find('\n').map_or(text.len(), |p| above + p);
    let stop = stop - usize::from(text[..stop].ends_with('\r'));
    let line = text[..current].rfind('\n').map_or(0, |p| p + 1);
    let end = text[line..].find('\n').map_or(text.len(), |p| line + p);
    let start = line + markers(&text[line..end]);
    (stop < line
        && text[stop..start]
            .chars()
            .all(|c| " \t\r\n>-+*#.)[]xX0123456789".contains(c)))
    .then_some(stop..start)
}
/// Normalize new input to the document's line ending without rewriting untouched mixed lines.
pub fn source_newlines(before: &str, mut after: String) -> String {
    if !before.contains("\r\n") {
        return after;
    }
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let suffix: usize = before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let end = after.len() - suffix;
    let mut add = String::new();
    let mut cr = after[..start].ends_with('\r');
    for c in after[start..end].chars() {
        if c == '\n' && !cr {
            add.push('\r')
        }
        add.push(c);
        cr = c == '\r';
    }
    after.replace_range(start..end, &add);
    after
}
/// Add or remove one quotation level without stripping headings, lists or inline markup.
pub fn quote(source: &str, range: Range<usize>, remove: bool) -> (String, usize) {
    let a = source[..range.start].rfind('\n').map_or(0, |p| p + 1);
    let b = source[range.end..]
        .find('\n')
        .map_or(source.len(), |p| range.end + p);
    let mut next = source[..a].to_owned();
    let mut at = range.start;
    for (i, line) in source[a..b].split('\n').enumerate() {
        if i > 0 {
            next.push('\n');
        }
        if remove {
            let plain = line.trim_start_matches([' ', '\t']);
            let indent = line.len() - plain.len();
            let rest = plain
                .strip_prefix('>')
                .map_or(plain, |s| s.strip_prefix(' ').unwrap_or(s));
            next.push_str(&line[..indent]);
            next.push_str(rest);
            if i == 0 {
                at = a + (range.start - a).saturating_sub(plain.len() - rest.len());
            }
        } else {
            next.push_str("> ");
            next.push_str(line);
            if i == 0 {
                at += 2;
            }
        }
    }
    next.push_str(&source[b..]);
    (next, at)
}

/// Delete a whole object and one adjacent paragraph separator, leaving unrelated text intact.
pub fn remove_object(source: &str, mut range: Range<usize>) -> (String, usize) {
    let line = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = range.start + source[range.clone()].trim_end_matches(['\r', '\n']).len();
    let line_end = source[end..].find('\n').map_or(source.len(), |i| end + i);
    if source[line..range.start].trim().is_empty() && source[end..line_end].trim().is_empty() {
        range.start = line;
        range.end = (line_end + 1).min(source.len());
        let tail = &source[range.end..];
        if tail.starts_with("\r\n") {
            range.end += 2;
        } else if tail.starts_with('\n') {
            range.end += 1;
        } else if range.end == source.len() {
            let limit = crate::pdf::front_matter(source).map_or(0, |(_, n)| n);
            let before = &source[limit..range.start];
            if before.ends_with("\r\n\r\n") {
                range.start -= 4;
            } else if before.ends_with("\n\n") {
                range.start -= 2;
            }
        }
    }
    let at = range.start;
    let mut next = source.to_owned();
    next.replace_range(range, "");
    (next, at)
}

/// Move a complete Markdown list item, including continuation lines and child items.
pub fn indent_item(source: &str, caret: usize, outdent: bool) -> Option<(String, usize)> {
    use pulldown_cmark::{Event, Parser, Tag};
    let start = crate::pdf::front_matter(source).map_or(0, |(_, n)| n);
    let at = caret.checked_sub(start)?;
    let raw = &source[start..];
    let mut previous = Vec::new();
    let mut current = None;
    let line_start = |at: usize| raw[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = line_start(at);
    for (event, r) in Parser::new_ext(
        raw,
        pulldown_cmark::Options::ENABLE_TASKLISTS | pulldown_cmark::Options::ENABLE_TABLES,
    )
    .into_offset_iter()
    {
        if r.start > at {
            break;
        }
        if matches!(event, Event::Start(Tag::Item)) {
            if r.start >= line && r.end >= at {
                current = Some(r);
                break;
            }
            previous.push(r);
        }
    }
    let item = current?;
    let indent = &raw[line..item.start];
    if !indent.trim().is_empty() {
        return None;
    }
    let old = indent.len();
    let mut target = None;
    for prev in previous.iter().rev() {
        let left = line_start(prev.start);
        let prefix = &raw[left..prev.start];
        if !prefix.trim().is_empty() {
            break;
        }
        if outdent {
            if prev.end > item.start && prefix.len() < old {
                target = Some(prefix.len());
                break;
            }
        } else if prefix.len() <= old {
            if prev.end > item.start || !raw[prev.end..item.start].trim().is_empty() {
                break;
            }
            let rest = &raw[prev.start..prev.end];
            let marker = rest.split_whitespace().next()?;
            let spaces = rest[marker.len()..]
                .bytes()
                .take_while(|c| *c == b' ')
                .count()
                .clamp(1, 4);
            target = Some(prefix.len() + marker.len() + spaces);
            break;
        }
    }
    let new = if outdent {
        target.unwrap_or(0)
    } else {
        target?
    };
    if old == new || (!outdent && new < old) {
        return None;
    }
    let mut body = String::new();
    for part in raw[line..item.end].split_inclusive('\n') {
        if part.trim().is_empty() {
            body.push_str(part);
        } else if new > old {
            body.push_str(&" ".repeat(new - old));
            body.push_str(part);
        } else {
            let remove = part
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count()
                .min(old - new);
            body.push_str(&part[remove..]);
        }
    }
    let mut result = source.to_owned();
    result.replace_range(start + line..start + item.end, &body);
    Some((result, caret - old + new))
}

/// Insert at a block boundary. Reuse existing separators, never rewrite the
/// neighbouring object's directive or the document's YAML header.
pub fn insert_at(text: &str, at: usize, block: &str) -> (String, usize) {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let gap = nl.repeat(2);
    let mut out = text[..at].to_owned();
    let header = crate::pdf::front_matter(text).map_or(0, |(_, n)| n);
    if at > header && !out.ends_with(&gap) {
        if !out.ends_with(nl) {
            out.push_str(nl);
        }
        out.push_str(nl);
    }
    let start = out.len();
    out.push_str(&block.replace("\r\n", "\n").replace('\n', nl));
    let tail = &text[at..];
    if !tail.is_empty() && !tail.starts_with(&gap) {
        out.push_str(nl);
        if !tail.starts_with(nl) {
            out.push_str(nl);
        }
    }
    out.push_str(tail);
    (out, start)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backspace_joins_blocks_and_drops_their_markers() {
        let s = "A **b**\r\n\r\n- [ ] c\r\n\r\n> ## d\n\n<!-- x -->\n\ne";
        let cut = |above: &str, current: &str| {
            let r = join(
                s,
                s.find(above).unwrap() + above.len(),
                s.find(current).unwrap(),
            )?;
            let mut out = s.to_owned();
            out.replace_range(r, "");
            Some(out)
        };
        assert!(cut("b", "c").unwrap().starts_with("A **b**c\r\n"));
        assert!(cut("c", "d").unwrap().contains("- [ ] cd\n"));
        assert_eq!(cut("d", "e"), None);
        assert_eq!(markers("  1. [x] õ"), 9);
    }
    #[test]
    fn indent_moves_children_and_respects_numbered_markers() {
        let s = "5. STANDARDID\r\n- Üks\r\n  - Kaks\r\n6. JUHENDID";
        let at = s.find("Üks").unwrap();
        let (nested, caret) = indent_item(s, at, false).unwrap();
        assert_eq!(
            nested,
            "5. STANDARDID\r\n   - Üks\r\n     - Kaks\r\n6. JUHENDID"
        );
        assert_eq!(
            indent_item(&nested, caret, true).unwrap(),
            (s.to_owned(), at)
        );
        let s = "10. A\n11. B\n12. C";
        assert!(
            indent_item(s, s.find('B').unwrap(), false)
                .unwrap()
                .0
                .contains("\n    11. B")
        );
        assert!(indent_item(s, s.find('A').unwrap(), false).is_none());
    }
    #[test]
    fn reversible_quote_and_object_removal() {
        let src = "### Üks\r\nJätkub";
        let (quoted, _) = quote(src, 0..src.len(), false);
        assert_eq!(quote(&quoted, 0..quoted.len(), true).0, src);
        for object in [
            "---",
            "![Pilt](a.png)",
            "$$x^2$$",
            "~~~rust\nlet a = 1;\n~~~",
            "| A | B |\n|---|---|\n| 1 | 2 |",
        ] {
            let s = format!("Enne\n\n{object}\n\nPärast");
            let rows = crate::markdown::parse(&s);
            let range = match &rows[1].kind {
                crate::markdown::Kind::Cell { table, .. } => table.clone(),
                _ => rows[1].range.clone(),
            };
            assert_eq!(remove_object(&s, range).0, "Enne\n\nPärast", "{s}");
        }
    }
    #[test]
    fn selected_word_and_lists() {
        let s = "## Õunad\r\n";
        let r = word(s, 5);
        assert_eq!(&s[r.clone()], "Õunad");
        assert_eq!(inline(s, r, "**", "**", "").0, "## **Õunad**\r\n");
        assert_eq!(
            lines("  - [x] üks\r\n  - kaks", 2..19, "1. ").0,
            "  1. üks\r\n  2. kaks"
        );
    }
}
