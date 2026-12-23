//! Document-wide heading counters. Generated numbers never enter editable text.
use crate::{
    markdown::{Block, Kind},
    pdf::front_matter,
};

const KEY: &str = "heading-numbering:";

pub fn levels(source: &str) -> Option<(u8, u8)> {
    let (yaml, _) = front_matter(source)?;
    let value = yaml.lines().find_map(|line| line.strip_prefix(KEY))?;
    let (a, b) = value.trim().trim_matches(['"', '\'']).split_once('-')?;
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (1 <= a && a <= b && b <= 6).then_some((a, b))
}

pub fn apply(rows: &mut [Block], source: &str, start: usize) {
    let Some((first, last)) = levels(source) else {
        return;
    };
    // Count siblings by actual nesting depth. A skipped level (H1, H3, H2)
    // must not produce either a zero component or two identical labels.
    let mut parents: Vec<u8> = Vec::new();
    let mut counters = [0usize; 6];
    for b in rows {
        let Kind::Heading(n) = b.kind else { continue };
        if b.range.start < start
            || !(first..=last).contains(&n)
            || b.indent > 0
            || b.quote.is_some()
        {
            continue;
        }
        while parents.last().is_some_and(|&parent| parent >= n) {
            parents.pop();
        }
        let i = parents.len();
        parents.push(n);
        counters[i] += 1;
        counters[i + 1..].fill(0);
        b.number = counters[..=i]
            .iter()
            .filter(|&&n| n > 0)
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(".");
    }
}

/// Only offer to remove literal prefixes that match the computed numbers.
/// Formatting delimiters, years and unrelated numeric titles must survive.
pub fn manual_prefixes(text: &str) -> Vec<std::ops::Range<usize>> {
    crate::markdown::parse(text)
        .iter()
        .filter_map(|b| {
            if b.number.is_empty() {
                return None;
            }
            let span = b.spans.first()?;
            let raw = text.get(span.src.clone())?;
            let rest = raw.strip_prefix(&b.number)?;
            let name = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(' '))?;
            if name.trim().is_empty() && b.spans.len() == 1 {
                return None;
            }
            Some(span.src.start..span.src.end - name.len())
        })
        .collect()
}

// Change just one key. Preserve the rest of the front matter and its line endings.
pub fn set(source: &str, levels: Option<(u8, u8)>, caret: usize) -> (String, usize) {
    let eol = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let field = levels.map_or_else(String::new, |(a, b)| format!("{KEY} {a}-{b}{eol}"));
    let mut text = source.to_owned();
    let header = front_matter(source).or_else(|| {
        crate::pdf::fenced_header(source).filter(|(yaml, _)| {
            yaml_rust::YamlLoader::load_from_str(yaml)
                .is_ok_and(|docs| docs.first().is_some_and(|doc| doc.as_hash().is_some()))
        })
    });
    if let Some((yaml, end)) = header {
        let mut pos = source.find('\n').unwrap() + 1;
        if field.is_empty() && yaml.trim().starts_with(KEY) && yaml.trim().lines().count() == 1 {
            text.replace_range(..end, "");
        } else {
            for line in yaml.split_inclusive('\n') {
                if line.starts_with(KEY) {
                    break;
                }
                pos += line.len();
            }
            let len = if source[pos..].starts_with(KEY) {
                source[pos..].split_inclusive('\n').next().unwrap().len()
            } else {
                0
            };
            text.replace_range(pos..pos + len, &field);
        }
    } else if !field.is_empty() {
        text.insert_str(0, &format!("---{eol}{field}---{eol}"));
    }
    let at = text
        .len()
        .saturating_sub(source.len().saturating_sub(caret));
    (text, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{markdown, pdf::Settings, theme::Theme};

    #[test]
    fn keeps_unrelated_yaml_when_toggling() {
        let doc = "---\ntitle: Test\n---\n# Intro";
        let (s, at) = set(doc, Some((1, 6)), doc.len());
        assert_eq!(s.matches("---").count(), 2);
        assert_eq!(set(&s, None, at), (doc.to_owned(), doc.len()));
    }

    #[test]
    fn only_matching_manual_prefixes_are_offered_for_conversion() {
        let doc = "# 1. One\n### 1.1 **A**\n## 1.2 B\n# 2026 Budget\n";
        let (mut text, _) = set(doc, Some((1, 6)), 0);
        let matches = manual_prefixes(&text);
        assert_eq!(matches.len(), 3);
        for r in matches.into_iter().rev() {
            text.replace_range(r, "");
        }
        assert!(text.ends_with("# One\n### **A**\n## B\n# 2026 Budget\n"));
    }

    #[test]
    fn headings_follow_document_structure_and_keep_source_offsets() {
        let doc = "# Cover\r\n\r\n## Revision\r\n\r\n<!-- pagebreak -->\r\n# Index\r\n\r\n<!-- toc -->\r\n\r\n# Title\r\n## Õun\r\n### A\r\n###### Note\r\n### B\r\n## Pear\r\n### C\r\n";
        let (s, at) = set(doc, Some((2, 5)), doc.find("Õun").unwrap());
        assert!(s[at..].starts_with("Õun"));
        let labels = |s: &str, print| {
            markdown::parse_blocks(s, print)
                .into_iter()
                .filter(|b| !b.number.is_empty())
                .map(|b| b.number)
                .collect::<Vec<_>>()
        };
        for print in [true, false] {
            assert_eq!(labels(&s, print), ["1", "1.1", "1.2", "2", "2.1"]);
            assert_eq!(
                labels(&s.replace("### A", "## A"), print),
                ["1", "2", "2.1", "3", "3.1"]
            );
        }
        let rows = markdown::parse(&s);
        let b = rows.iter().find(|b| b.number == "1").unwrap();
        assert_eq!(b.edit(&s, "Puu"), s.replace("Õun", "Puu"));
        assert_eq!(
            set(&s, None, at),
            (doc.to_owned(), doc.find("Õun").unwrap())
        );
        let settings = Settings::new(&s, &Theme::all()[0]).unwrap();
        assert_eq!(levels(&settings.with_metadata(&s)), Some((2, 5)));
    }
}
