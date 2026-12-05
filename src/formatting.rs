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
