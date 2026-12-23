use crate::pdf::FieldAlign;
use anyhow::{Context, Result, ensure};
use image::ImageEncoder;
use std::{fs, ops::Range, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Placement {
    pub side: FieldAlign,
    pub width: u8,
    pub wrap: bool,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            side: FieldAlign::Center,
            width: 0,
            wrap: false,
        }
    }
}
impl Placement {
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line
            .trim()
            .strip_prefix("<!-- image: ")?
            .strip_suffix(" -->")?
            .split_whitespace();
        let side = match parts.next()? {
            "left" => FieldAlign::Left,
            "right" => FieldAlign::Right,
            "center" => FieldAlign::Center,
            _ => return None,
        };
        let width = parts.next()?.parse::<u8>().ok()?;
        if width > 100 {
            return None;
        }
        let wrap = match parts.next() {
            None => false,
            Some("wrap") => true,
            _ => return None,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            side,
            width,
            wrap: wrap && side != FieldAlign::Center && (1..=75).contains(&width),
        })
    }
    pub fn at(source: &str, at: usize) -> (Self, usize) {
        if let Some(before) = source[..at].strip_suffix('\n') {
            let from = before.rfind('\n').map_or(0, |p| p + 1);
            if let Some(p) = Self::parse(&before[from..]) {
                return (p, from);
            }
        }
        (Self::default(), at)
    }
    pub fn max_width(self) -> u8 {
        if self.wrap { 75 } else { 100 }
    }

    // The opposite edge stays fixed. A centred picture expands equally on both sides.
    pub fn drag_width(self, x: f32) -> u8 {
        let fraction = match self.side {
            FieldAlign::Left => x,
            FieldAlign::Right => 1. - x,
            FieldAlign::Center => 2. * x - 1.,
        };
        ((100. * fraction).round() as u8).clamp(10, self.max_width())
    }

    pub fn apply(self, source: &str, at: usize) -> String {
        let (_, start) = Self::at(source, at);
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut next = source.to_owned();
        next.replace_range(start..at, &self.marker(nl));
        next
    }

    pub fn marker(self, nl: &str) -> String {
        if self == Self::default() {
            return String::new();
        }
        let side = match self.side {
            FieldAlign::Left => "left",
            FieldAlign::Center => "center",
            FieldAlign::Right => "right",
        };
        let wrap = if self.wrap { " wrap" } else { "" };
        format!("<!-- image: {side} {}{wrap} -->{nl}", self.width)
    }
}

pub fn clipboard() -> Result<Option<arboard::ImageData<'static>>> {
    let mut clip = arboard::Clipboard::new()?;
    // egui-winit already sent any plain text to the focused editor on key-down.
    if clip.get_text().is_ok_and(|s| !s.is_empty()) {
        return Ok(None);
    }
    match clip.get_image() {
        Ok(image) => Ok(Some(image)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_png(file: &Path, image: arboard::ImageData<'_>) -> Result<String> {
    let base = file.parent().context("Missing document folder")?;
    let dir = base.join("images");
    fs::create_dir_all(&dir)?;
    ensure!(
        dir.canonicalize()?.starts_with(base.canonicalize()?),
        "Image folder outside document"
    );
    let mut f = tempfile::Builder::new()
        .prefix("image-")
        .suffix(".png")
        .tempfile_in(&dir)?;
    image::codecs::png::PngEncoder::new(f.as_file_mut()).write_image(
        &image.bytes,
        image.width.try_into()?,
        image.height.try_into()?,
        image::ExtendedColorType::Rgba8,
    )?;
    ensure!(
        f.as_file().metadata()?.len() <= 32 << 20,
        "Image exceeds 32 MiB"
    );
    let (_, path) = f.keep()?;
    Ok(format!(
        "images/{}",
        path.file_name().unwrap().to_string_lossy()
    ))
}

pub fn insert(source: &str, range: Range<usize>, md: &str, standalone: bool) -> (String, usize) {
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let gap = nl.repeat(2);
    let mut output = source[..range.start].to_owned();
    if standalone && !output.is_empty() && !output.ends_with(&gap) {
        if !output.ends_with(nl) {
            output.push_str(nl);
        }
        output.push_str(nl);
    }
    output.push_str(md);
    let tail = &source[range.end..];
    let mut at = output.len();
    if standalone {
        if !tail.starts_with(&gap) {
            output.push_str(nl);
            if !tail.starts_with(nl) {
                output.push_str(nl);
            }
        }
        at += gap.len();
    }
    output.push_str(tail);
    (output, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_is_unique_and_keeps_alpha() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("test.md");
        let img = arboard::ImageData {
            width: 1,
            height: 1,
            bytes: std::borrow::Cow::Borrowed(&[7, 10, 75, 120]),
        };
        let path = save_png(&file, img.clone())?;
        assert_ne!(path, save_png(&file, img)?);
        assert_eq!(
            image::open(dir.path().join(path))?.to_rgba8().as_raw(),
            &[7, 10, 75, 120]
        );
        Ok(())
    }
    #[test]
    fn resize_preserves_anchor_wrapping_and_original_link() {
        let link = "![Skeem](<kaust/pilt 1.png> \"Märkus\")";
        let md = format!("Ülal\r\n\r\n<!-- image: right 35 wrap -->\r\n{link}\r\n\r\nAll");
        let at = md.find("![").unwrap();
        let mut p = Placement::at(&md, at).0;
        assert_eq!(p.drag_width(0.), 75);
        p.width = p.drag_width(0.55);
        assert_eq!(p.apply(&md, at), md.replace("35", "45"));
        assert_eq!(Placement::default().drag_width(0.75), 50);
        p.side = FieldAlign::Left;
        assert_eq!(p.drag_width(0.02), 10);
        assert_eq!(p.drag_width(0.63), 63);
    }

    #[test]
    fn positioned_picture_roundtrips_with_following_paragraph() {
        let placement = Placement {
            side: FieldAlign::Right,
            width: 40,
            wrap: true,
        };
        let md = placement.marker("\r\n") + "![A](images/test.png)";
        let (source, at) = insert("Üks\r\n\r\nKaks", 4..4, &md, true);
        let rows = crate::markdown::parse(&source);
        assert_eq!(rows.len(), 3, "{source:?} {rows:?}");
        assert_eq!(Placement::at(&source, rows[1].range.start).0, placement);
        assert_eq!(&source[at..], "Kaks");
    }
}
