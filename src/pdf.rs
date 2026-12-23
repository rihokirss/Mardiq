//! Only the built-in template is executable. Document text and images are
//! passed as data, with no filesystem or network resolver in the Typst world.
use crate::{
    document::{Document, Origin, atomic_write},
    markdown::{self, Block, Kind},
    media::{self, Media},
    theme::Theme,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use typst_as_lib::{TypstEngine, typst_kit_options::TypstKitFontOptions};
use yaml_rust::YamlLoader;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldAlign {
    Left,
    Center,
    Right,
}

const ALIGN_KEYS: [&str; 5] = [
    "header-left-align",
    "header-right-align",
    "footer-left-align",
    "footer-center-align",
    "footer-right-align",
];

#[derive(Clone, Serialize)]
pub struct Settings {
    pub header: [String; 2],
    pub footer: [String; 3],
    // Unset fields follow the selected layout when switching styles.
    pub header_align: [Option<FieldAlign>; 2],
    pub footer_align: [Option<FieldAlign>; 3],
    pub report: bool,
    pub logo: String,
    pub style: String,
    pub cover: bool,
    #[serde(skip)]
    pub remember: bool,
}

pub fn front_matter(source: &str) -> Option<(&str, usize)> {
    let (yaml, end) = fenced_header(source)?;
    yaml.lines()
        .any(|l| {
            l.starts_with("heading-numbering:")
                || l.starts_with("pdf-cover:")
                || l.starts_with("pdf-style:")
                || l.starts_with("pdf-layout:")
                || l.starts_with("header-")
                || l.starts_with("footer-")
        })
        .then_some((yaml, end))
}

pub fn fenced_header(source: &str) -> Option<(&str, usize)> {
    let first = source.split_inclusive('\n').next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut end = first.len();
    for line in source[end..].split_inclusive('\n') {
        if line.trim_end() == "---" {
            let yaml = &source[first.len()..end];
            return Some((yaml, end + line.len()));
        }
        end += line.len();
    }
    None
}

impl Settings {
    // Rewrite only Mardiq's own simple, one-line fields. Leave documents
    // with arbitrary YAML, comments or multiline scalars to the source editor.
    pub fn can_remember(source: &str) -> bool {
        let Some((yaml, _)) = front_matter(source) else {
            return source
                .lines()
                .next()
                .is_none_or(|line| line.trim_end() != "---");
        };
        yaml.lines().all(|line| {
            line.split_once(':').is_some_and(|(key, value)| {
                (ALIGN_KEYS.contains(&key)
                    || matches!(
                        key,
                        "header-left"
                            | "header-right"
                            | "footer-left"
                            | "footer-right"
                            | "footer-center"
                            | "pdf-layout"
                            | "header-logo"
                            | "pdf-style"
                            | "heading-numbering"
                            | "pdf-cover"
                    ))
                    && !value.contains('#')
                    && !value.trim().is_empty()
            })
        })
    }

    pub fn with_metadata(&self, source: &str) -> String {
        let end = front_matter(source).map_or(0, |(_, end)| end);
        let layout = if self.report { "report" } else { "standard" };
        let mut yaml = format!("---\npdf-cover: {}\npdf-layout: {layout}\n", self.cover);
        if let Some((a, b)) = crate::numbering::levels(source) {
            yaml.push_str(&format!("heading-numbering: {a}-{b}\n"));
        }
        for (key, value) in [
            ("pdf-style", &self.style),
            ("header-logo", &self.logo),
            ("header-left", &self.header[0]),
            ("header-right", &self.header[1]),
            ("footer-left", &self.footer[0]),
            ("footer-center", &self.footer[1]),
            ("footer-right", &self.footer[2]),
        ] {
            yaml.push_str(&format!(
                "{key}: {}\n",
                serde_json::to_string(value).unwrap()
            ));
        }
        for (key, align) in ALIGN_KEYS
            .into_iter()
            .zip(self.header_align.into_iter().chain(self.footer_align))
        {
            if let Some(align) = align {
                yaml.push_str(&format!(
                    "{key}: {}\n",
                    serde_json::to_string(&align).unwrap()
                ));
            }
        }
        yaml.push_str("---\n");
        if source.contains("\r\n") {
            yaml = yaml.replace('\n', "\r\n");
        }
        yaml + &source[end..]
    }

    // Also recognise existing report styles exported before pdf-layout was added.
    pub fn report_style(name: &str) -> bool {
        name.split('·')
            .next_back()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("Seletuskiri"))
    }
    pub fn new(source: &str, theme: &Theme) -> Result<Self> {
        let mut settings = Self {
            header: Default::default(),
            header_align: Default::default(),
            footer_align: Default::default(),
            footer: [String::new(), String::new(), "{page} / {pages}".into()],
            report: Self::report_style(&theme.name),
            logo: String::new(),
            style: theme.name.clone(),
            cover: false,
            remember: false,
        };
        if let Some((yaml, _)) = front_matter(source) {
            let docs = YamlLoader::load_from_str(yaml).context("PDF metadata")?;
            let data = docs.first().context("Missing PDF metadata")?;
            if let Some(name) = data["pdf-style"].as_str() {
                settings.style = name.to_owned();
            }
            settings.cover = data["pdf-cover"].as_bool().unwrap_or(false);
            settings.report = match data["pdf-layout"].as_str() {
                Some("report") => true,
                Some("standard") => false,
                _ => Self::report_style(&settings.style),
            };
            for (field, key) in settings.header.iter_mut().chain(&mut settings.footer).zip([
                "header-left",
                "header-right",
                "footer-left",
                "footer-center",
                "footer-right",
            ]) {
                if let Some(value) = data[key].as_str() {
                    *field = value.to_owned();
                }
            }
            for (key, align) in ALIGN_KEYS.into_iter().zip(
                settings
                    .header_align
                    .iter_mut()
                    .chain(&mut settings.footer_align),
            ) {
                *align = match data[key].as_str() {
                    Some("left") => Some(FieldAlign::Left),
                    Some("center") => Some(FieldAlign::Center),
                    Some("right") => Some(FieldAlign::Right),
                    _ => None,
                };
            }
            settings.logo = data["header-logo"].as_str().unwrap_or_default().into();
        }
        Ok(settings)
    }
}

pub struct Export {
    pub title: String,
    pub text: std::sync::Arc<String>,
    pub file: Option<PathBuf>,
    pub hosted: bool,
    pub settings: Settings,
}
impl Export {
    pub fn new(doc: &Document, settings: Settings) -> Self {
        Self {
            title: doc.title.clone(),
            text: doc.text.clone(),
            settings,
            file: match &doc.origin {
                Origin::File(p) => Some(p.clone()),
                _ => None,
            },
            hosted: matches!(doc.origin, Origin::Host { .. }),
        }
    }

    fn image(&self, path: &str) -> Result<Media> {
        let decoded = crate::reader::decode(path);
        ensure!(
            !decoded.contains("://") && !decoded.starts_with(['/', '\\']) && !decoded.contains(':'),
            "Expected a relative image path: {path}"
        );
        if self.hosted {
            return Ok(Media::Hosted(String::new(), path.into()));
        }
        let base = self
            .file
            .as_deref()
            .and_then(Path::parent)
            .context("Save the Markdown file before including local images")?;
        let path = base
            .join(decoded)
            .canonicalize()
            .with_context(|| format!("Image: {path}"))?;
        ensure!(
            path.starts_with(base.canonicalize()?),
            "Image outside document folder"
        );
        Ok(Media::File(path))
    }

    pub fn write(&self, theme: &Theme, path: &Path) -> Result<()> {
        ensure!(
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("pdf")),
            "Expected a .pdf file"
        );
        ensure!(
            self.file.is_none() || path.canonicalize().ok() != self.file,
            "Cannot overwrite the document"
        );
        let doc = self.layout(theme)?;
        let pdf =
            typst_pdf::pdf(&doc, &Default::default()).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        atomic_write(path, &pdf)
    }

    pub fn layout(&self, theme: &Theme) -> Result<typst_layout::PagedDocument> {
        let mut files = Files {
            theme,
            assets: vec![],
        };
        let logo = if self.settings.logo.is_empty() {
            None
        } else if let Some(name) = self.settings.logo.strip_prefix(crate::logos::PREFIX) {
            let path = crate::logos::Library::default().path(name)?;
            Some(files.add(Media::File(path))?)
        } else {
            Some(files.add(self.image(&self.settings.logo)?)?)
        };
        let rows = markdown::parse_blocks(&self.text, true);
        let mut blocks = Vec::new();
        let mut i = 0;
        while i < rows.len() {
            let b = &rows[i];
            if let Kind::Cell {
                ref table, header, ..
            } = b.kind
            {
                let mut cells = vec![];
                let mut cols = 0;
                while let Some(cell) = rows.get(i) {
                    let Kind::Cell {
                        table: ref next,
                        last,
                        ..
                    } = cell.kind
                    else {
                        break;
                    };
                    if table != next {
                        break;
                    }
                    cells.push(self.inline(cell, &mut files, i)?);
                    if cols == 0 && last {
                        cols = cells.len();
                    }
                    i += 1;
                }
                ensure!(cols > 0, "Invalid table");
                blocks.push(json!({"kind":"table","header":header,"cols":cols,"cells":cells}));
                continue;
            }
            let block = match &b.kind {
                Kind::Body if b.range.is_empty() && b.text.is_empty() => {
                    json!({"kind":"space","row":i})
                }
                Kind::Rule => json!({"kind":"rule"}),
                Kind::Code(lang) if lang.trim().eq_ignore_ascii_case("mermaid") => {
                    json!({"kind":"image","path":files.add(Media::Diagram(b.text.clone()))?})
                }
                Kind::Code(lang) => json!({"kind":"code","text":b.text.trim_end(),"lang":lang}),
                Kind::Image(path) if path.contains("://") => {
                    json!({"kind":"remote","text":b.text,"url":path})
                }
                Kind::Image(path) => {
                    let placement = crate::pictures::Placement::at(&self.text, b.range.start).0;
                    json!({"kind":"image","path":files.add(self.image(path)?)?,"placement":placement})
                }
                Kind::Math(display) => {
                    json!({"kind":"math","path":files.add(Media::Formula(b.text.clone(),*display))?})
                }
                Kind::Heading(n) => {
                    json!({"kind":"heading","level":n,"number":b.number,"runs":self.inline(b,&mut files,i)?})
                }
                Kind::PageBreak => json!({"kind":"break"}),
                Kind::Toc => json!({"kind":"toc"}),
                _ => {
                    let prefix = b
                        .task
                        .as_ref()
                        .map_or(b.prefix.as_str(), |(_, on)| if *on { "☒" } else { "☐" });
                    json!({"kind":"body","runs":self.inline(b,&mut files,i)?,"prefix":prefix,"indent":b.indent,"quote":b.quote.is_some()})
                }
            };
            blocks.push(block);
            i += 1;
        }
        let data = json!({"title":self.title,"theme":theme,"settings":self.settings,"blocks":blocks,"logo":logo});
        files
            .assets
            .push(("document.json".into(), serde_json::to_vec(&data)?));
        let engine = TypstEngine::builder()
            .main_file(include_str!("print.typ"))
            .fonts([
                dejavu::sans::regular(),
                dejavu::sans::bold(),
                dejavu::sans::oblique(),
                dejavu::sans::bold_oblique(),
            ])
            .search_fonts_with(TypstKitFontOptions::default())
            .with_static_file_resolver(
                files
                    .assets
                    .iter()
                    .map(|(name, data)| (name.as_str(), data.as_slice())),
            )
            .build();
        let doc = engine
            .compile()
            .output
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(doc)
    }

    fn inline(&self, b: &Block, files: &mut Files, row: usize) -> Result<Vec<Value>> {
        let mut offset = 0;
        let mut parts = b.spans.iter().map(|span| {
            let text=&b.text[span.shown.clone()];
            let m=&span.mark;
            let image = if m.math {Some(files.add(Media::Formula(text.into(),false))?)}
                else if let Some(path)=&m.image && !path.contains("://") {Some(files.add(self.image(path)?)?)}
                else {None};
            let link=m.link.as_deref().filter(|s|s.starts_with("https://") || s.starts_with("http://") || s.starts_with("mailto:"));
            let start=offset;
            offset+=text.chars().count();
            Ok(json!({"row":row,"start":start,"text":text,"bold":m.bold,"em":m.italic,"strike":m.strike,"code":m.code,"link":link,"image":image,"math":m.math}))
        }).collect::<Result<Vec<_>>>()?;
        if parts.is_empty() {
            parts.push(json!({"row":row,"start":0,"text":"","image":null,"code":false,"bold":false,"em":false,"strike":false,"link":null}));
        }
        Ok(parts)
    }
}
struct Files<'a> {
    theme: &'a Theme,
    assets: Vec<(String, Vec<u8>)>,
}
impl Files<'_> {
    fn add(&mut self, media: Media) -> Result<String> {
        let (bytes, svg) = media::encoded(&media, self.theme)?;
        let ext = if svg {
            "svg"
        } else {
            image::guess_format(&bytes)?.extensions_str()[0]
        };
        let name = format!("asset-{}.{ext}", self.assets.len());
        self.assets.push((name.clone(), bytes));
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_preserves_offsets_and_line_endings() {
        let theme = Theme::all().remove(0);
        let source = "# Õun\r\n\r\nTere\r\n";
        let mut settings = Settings::new(source, &theme).unwrap();
        settings.header[0] = "A \"B\"\nÕun".into();
        settings.footer[1] = "Aadress\nTallinn".into();
        settings.report = true;
        let md = settings.with_metadata(source);
        let roundtrip = Settings::new(&md, &theme).unwrap();
        assert_eq!(roundtrip.footer, settings.footer);
        assert!(roundtrip.report);
        assert!(Settings::can_remember(&md));
        assert!(md.ends_with(source));
        assert_eq!(Settings::new(&md, &theme).unwrap().header, settings.header);
        assert_eq!(settings.with_metadata(&md), md);
        let rows = markdown::parse(&md);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].edit(&md, "Uus"), md.replace("Tere", "Uus"));
        assert!(!Settings::can_remember("---\ntitle: example\n---\n# Hi"));
        assert_eq!(markdown::parse("---\n\nBody\n\n---").len(), 3);
    }

    #[test]
    fn field_alignment_roundtrips_independently() {
        use FieldAlign::*;
        let theme = Theme::all().remove(0);
        let source = "---\npdf-layout: report\nheader-left: A\nfooter-center: B\n---\nText";
        let mut settings = Settings::new(source, &theme).unwrap();
        assert_eq!(settings.header_align, [None; 2]);
        assert_eq!(settings.footer_align, [None; 3]);
        assert!(!settings.with_metadata(source).contains("-align:"));
        settings.header_align = [Some(Right), Some(Center)];
        settings.footer_align = [Some(Center), Some(Right), Some(Left)];
        let saved = settings.with_metadata(source);
        assert!(Settings::can_remember(&saved));
        let next = Settings::new(&saved, &theme).unwrap();
        assert_eq!(next.header_align, settings.header_align);
        assert_eq!(next.footer_align, settings.footer_align);
        assert_eq!(next.with_metadata(&saved), saved);
        assert_eq!(markdown::parse(&saved)[0].text, "Text");
    }

    #[test]
    fn exports_a4_document_and_leaves_existing_file_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("test.pdf");
        let doc=Document::new("Example".into(), "Cover\n\n# Title\n\n<!-- pagebreak -->\n\n<!-- toc -->\n\n## Test\n\n| A | B |\n|---|---|\n| text | **bold** |\n\n- [x] #panic(1)\n\n$E=mc^2$\n".into());
        let theme = Theme::all().remove(1);
        let mut settings = Settings::new(&doc.text, &theme).unwrap();
        settings.cover = true;
        settings.report = true;
        settings.footer[1] = "Tallinn".into();
        settings.header[0] = "Õäöü".into();
        settings.header[1] = "Project".into();
        settings.header_align[0] = Some(FieldAlign::Right);
        settings.footer_align[1] = Some(FieldAlign::Left);
        let mut job = Export::new(&doc, settings);
        job.write(&theme, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(job.write(&theme, &dir.path().join("bad.md")).is_err());
        job.settings.logo = "missing.png".into();
        assert!(job.write(&theme, &out).is_err());
        assert_eq!(std::fs::read(out).unwrap(), bytes);
        assert!(job.image("https://example.com/image.jpg").is_err());
    }
}
