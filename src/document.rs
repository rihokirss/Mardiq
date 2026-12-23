use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub struct Args {
    pub file: Option<PathBuf>,
    pub pdf: Option<PathBuf>,
    pub view: Option<bool>,
    pub host: bool,
    pub line: usize,
    pub column: usize,
}
impl Args {
    pub fn parse() -> Result<Self> {
        let mut a = Self {
            line: 1,
            column: 1,
            ..Self::default()
        };
        let mut args = std::env::args_os().skip(1);
        let mut literal = false;
        while let Some(arg) = args.next() {
            if !literal {
                match arg.to_str() {
                    Some("--") => {
                        literal = true;
                        continue;
                    }
                    Some("--export-pdf") => {
                        a.pdf = Some(args.next().context("Missing PDF path")?.into());
                        continue;
                    }
                    Some("--view") => {
                        a.view = Some(true);
                        continue;
                    }
                    Some("--edit") => {
                        a.view = Some(false);
                        continue;
                    }
                    Some("--stdio") => {
                        a.host = true;
                        continue;
                    }
                    Some(flag @ ("--line" | "--column")) => {
                        let n = args
                            .next()
                            .context("Missing position")?
                            .to_string_lossy()
                            .parse::<usize>()?;
                        ensure!(n > 0, "Positions start at 1");
                        if flag == "--line" {
                            a.line = n
                        } else {
                            a.column = n
                        }
                        continue;
                    }
                    Some(s) if s.starts_with('-') => bail!("Unknown argument: {s}"),
                    _ => {}
                }
            }
            ensure!(a.file.is_none(), "Expected one document");
            a.file = Some(arg.into());
        }
        Ok(a)
    }
}
pub fn position(text: &str, line: usize, column: usize) -> usize {
    let start = if line <= 1 {
        0
    } else {
        text.match_indices('\n')
            .nth(line - 2)
            .map_or(text.len(), |(p, _)| p + 1)
    };
    let row = text[start..].split(['\r', '\n']).next().unwrap_or("");
    start
        + row
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(row.len(), |(p, _)| p)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Bom,
    Le,
    Be,
}
impl Encoding {
    fn decode(raw: &[u8]) -> Result<(Self, String)> {
        let (enc, data) = if let Some(b) = raw.strip_prefix(&[0xff, 0xfe]) {
            (Self::Le, b)
        } else if let Some(b) = raw.strip_prefix(&[0xfe, 0xff]) {
            (Self::Be, b)
        } else if let Some(b) = raw.strip_prefix(&[0xef, 0xbb, 0xbf]) {
            (Self::Bom, b)
        } else {
            (Self::Utf8, raw)
        };
        let text = match enc {
            Self::Le | Self::Be => {
                ensure!(data.len() % 2 == 0, "Invalid UTF-16");
                let units: Vec<_> = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| {
                        if enc == Self::Le {
                            u16::from_le_bytes([p[0], p[1]])
                        } else {
                            u16::from_be_bytes([p[0], p[1]])
                        }
                    })
                    .collect();
                String::from_utf16(&units)?
            }
            _ => std::str::from_utf8(data)?.to_owned(),
        };
        ensure!(!text.contains('\0'), "Binary document");
        Ok((enc, text))
    }
    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().into(),
            Self::Bom => [&[0xef, 0xbb, 0xbf][..], text.as_bytes()].concat(),
            Self::Le | Self::Be => {
                let mut out = if self == Self::Le {
                    vec![0xff, 0xfe]
                } else {
                    vec![0xfe, 0xff]
                };
                for u in text.encode_utf16() {
                    out.extend(if self == Self::Le {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    });
                }
                out
            }
        }
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

pub fn host_request(request: Value) -> Result<Value> {
    static PIPE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = PIPE.lock().unwrap();
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &request)?;
    out.write_all(b"\n")?;
    out.flush()?;
    let mut line = String::new();
    ensure!(
        std::io::stdin().lock().read_line(&mut line)? > 0,
        "SuperCommander disconnected"
    );
    let reply: Value = serde_json::from_str(&line)?;
    if let Some(e) = reply["error"].as_str() {
        bail!("{e}")
    }
    Ok(reply)
}

pub enum Origin {
    New,
    File(PathBuf),
    Host {
        id: String,
        revision: String,
        writable: bool,
    },
}
pub struct Document {
    pub title: String,
    pub text: Arc<String>,
    pub saved: Arc<String>,
    pub origin: Origin,
    pub encoding: Encoding,
    past: Vec<Arc<String>>,
    future: Vec<Arc<String>>,
}
impl Document {
    pub fn new(title: String, text: String) -> Self {
        let saved = Arc::new(text);
        Self {
            title,
            text: saved.clone(),
            saved,
            origin: Origin::New,
            encoding: Encoding::Utf8,
            past: vec![],
            future: vec![],
        }
    }
    pub fn file(path: PathBuf) -> Result<Self> {
        let path = path
            .canonicalize()
            .with_context(|| path.display().to_string())?;
        let (encoding, text) = Encoding::decode(&fs::read(&path)?)?;
        let mut d = Self::new(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            text,
        );
        d.origin = Origin::File(path);
        d.encoding = encoding;
        Ok(d)
    }
    pub fn host() -> Result<Self> {
        let v = host_request(json!({"op":"open","version":1}))?;
        ensure!(v["version"] == 1, "Incompatible host");
        let s = |k: &str| {
            v[k].as_str()
                .context("Invalid host document")
                .map(str::to_owned)
        };
        let mut d = Self::new(s("title")?, s("text")?);
        d.origin = Origin::Host {
            id: s("id")?,
            revision: s("revision")?,
            writable: v["writable"] == true,
        };
        Ok(d)
    }
    pub fn key(&self) -> String {
        match &self.origin {
            Origin::File(p) => p.to_string_lossy().into(),
            Origin::Host { id, .. } => id.clone(),
            Origin::New => format!("new:{}", self.title),
        }
    }
    pub fn dirty(&self) -> bool {
        !Arc::ptr_eq(&self.text, &self.saved) && self.text != self.saved
    }
    pub fn writable(&self) -> bool {
        !matches!(
            self.origin,
            Origin::Host {
                writable: false,
                ..
            }
        )
    }
    pub fn opens_in_reading_view(&self, view: Option<bool>) -> bool {
        !self.writable() || view.unwrap_or(!matches!(self.origin, Origin::New))
    }
    pub fn replace(&mut self, next: String) {
        if next == *self.text {
            return;
        }
        self.past
            .push(std::mem::replace(&mut self.text, Arc::new(next)));
        // Bound both count and retained bytes for long editing sessions.
        let mut bytes = 0;
        let keep = self
            .past
            .iter()
            .rev()
            .take(180)
            .take_while(|s| {
                bytes += s.len();
                bytes <= 48 * 1024 * 1024
            })
            .count()
            .max(1);
        self.past.drain(..self.past.len().saturating_sub(keep));
        self.future.clear();
    }
    pub fn has_history(&self, redo: bool) -> bool {
        if redo {
            !self.future.is_empty()
        } else {
            !self.past.is_empty()
        }
    }
    pub fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(s) = from.pop() {
            to.push(std::mem::replace(&mut self.text, s));
        }
    }
    pub fn save(&mut self) -> Result<()> {
        match &mut self.origin {
            Origin::New => bail!("Choose a destination"),
            Origin::File(path) => {
                ensure!(
                    fs::read(&*path)? == self.encoding.encode(&self.saved),
                    "File changed on disk. Save a copy."
                );
                atomic_write(path, &self.encoding.encode(&self.text))?;
            }
            Origin::Host {
                revision, writable, ..
            } => {
                ensure!(*writable, "Read-only document");
                let reply = host_request(
                    json!({"op":"save","text":self.text.as_str(),"revision":revision}),
                )?;
                *revision = reply["revision"]
                    .as_str()
                    .context("Missing revision")?
                    .into();
            }
        }
        self.saved = self.text.clone();
        Ok(())
    }
    pub fn save_copy(&mut self, path: PathBuf) -> Result<()> {
        if let Origin::File(current) = &self.origin
            && path.canonicalize().ok().as_ref() == Some(current)
        {
            return self.save();
        }
        atomic_write(&path, &self.encoding.encode(&self.text))?;
        self.title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into();
        self.origin = Origin::File(path.canonicalize()?);
        self.saved = self.text.clone();
        Ok(())
    }
}
pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("MARDIQ_DATA_DIR") {
        return PathBuf::from(path);
    }
    directories::ProjectDirs::from("ee", "", "Mardiq")
        .map(|p| p.data_local_dir().to_owned())
        .unwrap_or_else(std::env::temp_dir)
}
#[derive(Serialize, Deserialize)]
pub struct Draft {
    pub key: String,
    pub base: String,
    pub text: String,
}
pub fn draft_path(key: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    key.hash(&mut h);
    data_dir().join(format!("draft-{:x}.json", h.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_roundtrip_and_conflict() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("õ.md");
        for enc in [Encoding::Utf8, Encoding::Bom, Encoding::Le, Encoding::Be] {
            let original = enc.encode("# Õ😀\r\n\n**a**\n");
            fs::write(&p, &original)?;
            let mut d = Document::file(p.clone())?;
            d.save()?;
            assert_eq!(fs::read(&p)?, original);
            d.replace(d.text.replace("**a**", "**b**"));
            d.save()?;
            assert_eq!(fs::read(&p)?, enc.encode("# Õ😀\r\n\n**b**\n"));
            fs::write(&p, "external")?;
            assert!(d.save().is_err());
        }
        Ok(())
    }
}
