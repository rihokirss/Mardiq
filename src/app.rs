#[path = "objects.rs"]
mod objects;
#[path = "pages.rs"]
mod pages;
#[path = "ribbon.rs"]
mod ribbon;
#[path = "shell.rs"]
mod shell;
#[path = "styles.rs"]
mod styles;
use crate::icons::Icon;
use crate::{
    document::*,
    formatting,
    markdown::{self, Block, Kind},
    media::{Media, MediaCache},
    pdf,
    reader::{self, Jump, Page, Reading, byte_at},
    syntax::{self, Highlighter},
    theme::{Appearance, Placement, Preferences, Theme, color, mix},
    ui::{self, Tone},
    update::{self, Updates},
};
use anyhow::{Result, ensure};
use eframe::egui::*;
use std::{
    fs,
    ops::Range,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const MIN_ZOOM: f32 = 0.7;
const MAX_ZOOM: f32 = 2.;
const ZOOM_STEP: f32 = 0.1;

fn set_zoom(ctx: &Context, zoom: f32) {
    ctx.set_zoom_factor(zoom.clamp(MIN_ZOOM, MAX_ZOOM));
}

fn zoom_input(ctx: &Context) {
    use gui_zoom::kb_shortcuts::*;

    let current = ctx.zoom_factor();
    let zoom = ctx.input_mut(|input| {
        if input.consume_shortcut(&ZOOM_RESET) {
            return 1.;
        }
        let zoom = current * input.zoom_delta();
        let step = if input.consume_shortcut(&ZOOM_IN) || input.consume_shortcut(&ZOOM_IN_SECONDARY)
        {
            ZOOM_STEP
        } else if input.consume_shortcut(&ZOOM_OUT) {
            -ZOOM_STEP
        } else {
            0.
        };
        zoom + step
    });
    set_zoom(ctx, zoom);
}

pub fn handbook(et: bool) -> Document {
    if et {
        Document::new(
            "Käsiraamat.md".into(),
            include_str!("../assets/welcome.et.md").into(),
        )
    } else {
        Document::new(
            "Handbook.md".into(),
            include_str!("../assets/welcome.en.md").into(),
        )
    }
}
/// Case-insensitive search. Ranges index the original text.
pub fn find_all(hay: &str, query: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut hits = Vec::new();
    let Some(&first) = needle.first() else {
        return hits;
    };
    let matches = |from: &str| {
        let mut n = 0;
        for (i, c) in from.char_indices() {
            for low in c.to_lowercase() {
                if needle.get(n) != Some(&low) {
                    return None;
                }
                n += 1;
            }
            if n == needle.len() {
                return Some(i + c.len_utf8());
            }
        }
        None
    };
    let mut resume = 0;
    for (i, c) in hay.char_indices() {
        let low = if c.is_ascii() {
            c.to_ascii_lowercase()
        } else {
            c.to_lowercase().next().unwrap_or(c)
        };
        if i >= resume
            && low == first
            && let Some(len) = matches(&hay[i..])
        {
            hits.push(i..i + len);
            resume = i + len;
        }
    }
    hits
}
#[cfg(windows)]
fn screen_reader() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut core::ffi::c_void,
            update: u32,
        ) -> i32;
    }
    let mut on = 0i32;
    // SPI_GETSCREENREADER
    unsafe { SystemParametersInfoW(0x0046, 0, (&raw mut on).cast(), 0) != 0 && on != 0 }
}
#[cfg(not(windows))]
fn screen_reader() -> bool {
    // Elsewhere the channel only opens for real assistive technology.
    true
}
#[derive(Clone)]
enum Pending {
    Close,
    New,
    Open,
    Path(PathBuf),
}
impl Expression {
    fn new(block: Block) -> Self {
        let text = block.text.clone();
        let diagram =
            matches!(&block.kind,Kind::Code(s) if s.trim().eq_ignore_ascii_case("mermaid"))
                .then(|| crate::diagram::Editor::new(&text));
        Self {
            block,
            text,
            diagram,
        }
    }
}
struct Expression {
    diagram: Option<crate::diagram::Editor>,
    block: Block,
    text: String,
}
struct Toast {
    text: String,
    error: bool,
    at: Instant,
}
enum DraftOp {
    Write {
        path: PathBuf,
        key: String,
        base: Arc<String>,
        text: Arc<String>,
    },
    Remove(PathBuf),
}
/// Recovery drafts are written in order on their own thread, so a large document never stalls typing.
struct Drafts {
    send: Option<mpsc::Sender<DraftOp>>,
    errors: mpsc::Receiver<String>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drafts {
    fn new() -> Self {
        let (send, ops) = mpsc::channel();
        let (report, errors) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for op in ops {
                let result = match op {
                    DraftOp::Write {
                        path,
                        key,
                        base,
                        text,
                    } => fs::create_dir_all(data_dir())
                        .map_err(anyhow::Error::from)
                        .and_then(|_| {
                            Ok(serde_json::to_vec(
                                &serde_json::json!({"key":key,"base":base.as_str(),"text":text.as_str()}),
                            )?)
                        })
                        .and_then(|bytes| atomic_write(&path, &bytes)),
                    DraftOp::Remove(path) => {
                        let _ = fs::remove_file(path);
                        Ok(())
                    }
                };
                if let Err(e) = result {
                    let _ = report.send(e.to_string());
                }
            }
        });
        Self {
            send: Some(send),
            errors,
            worker: Some(worker),
        }
    }
    fn push(&self, op: DraftOp) {
        if let Some(send) = &self.send {
            let _ = send.send(op);
        }
    }
    fn finish(&mut self) {
        self.send = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
/// Coloured source text, valid for one document text and one set of find hits.
type SourceJob = (Arc<String>, (usize, Option<usize>), text::LayoutJob);
/// Development aid: `MARDIQ_CAPTURE=shot.png` saves one settled frame and exits.
struct Capture {
    path: PathBuf,
    started: Instant,
    sent: bool,
    scroll: Option<f32>,
}
pub struct App {
    doc: Document,
    prefs: Preferences,
    theme: Theme,
    applied: Option<Theme>,
    rows: Arc<Vec<Block>>,
    parsed: Arc<String>,
    headings: Vec<(usize, u8)>,
    media: MediaCache,
    syntax: Highlighter,
    reading: Reading,
    pages: pages::PageView,
    source: bool,
    source_job: Option<SourceJob>,
    read_only: bool,
    focus: bool,
    compact_outline: bool,
    outline_at: Option<usize>,
    dark: bool,
    gallery: bool,
    style_edit: Option<Theme>,
    style_origin: Option<String>,
    sample: bool,
    sample_rows: Arc<Vec<Block>>,
    sample_state: Reading,
    find: bool,
    query: String,
    searched: Option<(String, usize)>,
    focus_find: bool,
    source_cursor: Option<usize>,
    menu_link: Option<ribbon::LinkForm>,
    insert_at: Option<usize>,
    table: Option<(usize, usize, bool)>,
    expression: Option<Expression>,
    pdf_dialog: Option<pdf::Settings>,
    pdf_job: Option<mpsc::Receiver<Result<()>>>,
    toast: Option<Toast>,
    pending: Option<Pending>,
    allow_close: bool,
    recovery: Option<Draft>,
    draft_due: Option<Instant>,
    drafts: Drafts,
    updates: Updates,
    words: usize,
    title: String,
    window_look: Option<(Appearance, [u8; 3])>,
    scrolled: bool,
    view_save_due: Option<Instant>,
    assistive_paused: bool,
    capture: Option<Capture>,
}
impl App {
    pub fn new(
        cc: &eframe::CreationContext,
        doc: Document,
        prefs: Preferences,
        args: Args,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        ui::fonts(ctx);
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        set_zoom(ctx, prefs.zoom);
        egui_extras::install_image_loaders(ctx);
        syntax::warm(ctx.clone());
        let dark = prefs.appearance.dark(ctx);
        let t = prefs.for_doc(&doc.key(), dark);
        let media = MediaCache::new(ctx.clone());
        let target = position(&doc.text, args.line, args.column);
        let mut a = Self {
            parsed: Arc::new(String::new()),
            rows: Default::default(),
            headings: vec![],
            media,
            syntax: Highlighter::default(),
            theme: t,
            applied: None,
            reading: Reading::default(),
            pages: Default::default(),
            source: false,
            source_job: None,
            read_only: doc.opens_in_reading_view(args.view),
            focus: false,
            compact_outline: false,
            outline_at: None,
            dark,
            gallery: false,
            style_edit: None,
            style_origin: None,
            sample: false,
            sample_rows: Arc::new(markdown::parse(include_str!("../assets/specimen.md"))),
            sample_state: Reading::default(),
            find: false,
            query: String::new(),
            searched: None,
            focus_find: false,
            source_cursor: None,
            menu_link: None,
            insert_at: None,
            table: None,
            expression: None,
            pdf_dialog: None,
            pdf_job: None,
            toast: None,
            pending: None,
            allow_close: false,
            recovery: None,
            draft_due: None,
            drafts: Drafts::new(),
            updates: if cfg!(test) {
                Updates::default()
            } else {
                Updates::start(ctx.clone())
            },
            words: 0,
            title: String::new(),
            window_look: None,
            scrolled: false,
            view_save_due: None,
            assistive_paused: false,
            capture: None,
            doc,
            prefs,
        };
        a.reparse();
        a.remember();
        if target > 0 {
            a.go(target, true, Jump::Center)
        } else {
            a.return_to_place();
        }
        if !cfg!(test) {
            a.check_draft();
            if let Some(error) = update::take_error() {
                a.fail(error);
            }
            a.capture_setup(ctx);
        }
        a
    }
    fn capture_setup(&mut self, ctx: &Context) {
        let Some(path) = std::env::var_os("MARDIQ_CAPTURE") else {
            return;
        };
        let mut scroll = None;
        for part in std::env::var("MARDIQ_CAPTURE_STATE")
            .unwrap_or_default()
            .split(',')
        {
            match part.split_once('=').unwrap_or((part, "")) {
                ("pdf", _) => self.start_pdf(),
                ("logos", _) => {
                    self.start_pdf();
                    Popup::open_id(ctx, Id::new("pdf-logos"));
                }
                ("ribbon", key) => {
                    let icon = match key {
                        "list" => Icon::List,
                        "insert" => Icon::Plus,
                        _ => Icon::Type,
                    };
                    Popup::open_id(ctx, Id::new(("ribbon", icon as u8)));
                }
                ("source", _) => self.source = true,
                ("read", _) => self.read_only = true,
                ("pages", _) => self.pages.enabled = true,
                ("gallery", _) => self.gallery = true,
                ("editor", _) => {
                    self.gallery = true;
                    self.style_edit = Some(self.theme.clone());
                }
                ("specimen", _) => self.sample = true,
                ("focus", _) => self.focus = true,
                ("find", q) => {
                    self.find = true;
                    self.query = q.into();
                }
                ("scroll", y) => scroll = y.parse().ok(),
                ("menu", _) => Popup::open_id(ctx, Id::new("app-menu")),
                ("leave", _) => self.pending = Some(Pending::Close),
                ("toast", text) => self.say(text),
                ("link", _) => self.link_form(false),
                ("table", value) => self.table = Some((3, 4, value != "plain")),
                ("cell", value) => {
                    if let Some((ix, b)) = self
                        .rows
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| matches!(b.kind, Kind::Cell { .. }))
                        .nth(value.parse().unwrap_or(0))
                    {
                        self.go(b.location(&self.doc.text, 0, false), true, Jump::Near);
                        self.reading.active = Some(ix);
                        self.reading.tools.select(ix);
                    }
                }
                ("dirty", _) => {
                    self.read_only = false;
                    self.changed(format!("{} ", self.doc.text));
                    self.reparse();
                }
                ("heading", n) => {
                    if let Some(&(row, _)) = self.headings.get(n.parse().unwrap_or(0)) {
                        self.go(self.rows[row].range.start, false, Jump::Top);
                    }
                }
                _ => {}
            }
        }
        self.capture = Some(Capture {
            path: path.into(),
            started: Instant::now(),
            sent: false,
            scroll,
        });
    }
    fn tr<'a>(&self, et: &'a str, en: &'a str) -> &'a str {
        if self.prefs.et { et } else { en }
    }
    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            error: false,
            at: Instant::now(),
        });
    }
    fn fail(&mut self, e: impl ToString) {
        self.toast = Some(Toast {
            text: e.to_string(),
            error: true,
            at: Instant::now(),
        });
    }
    /// The style on screen: the one being edited, or the document's.
    fn look(&self) -> &Theme {
        self.style_edit.as_ref().unwrap_or(&self.theme)
    }
    fn reparse(&mut self) {
        if !Arc::ptr_eq(&self.parsed, &self.doc.text) {
            self.reading.clear_blocks();
            self.rows = Arc::new(markdown::parse(&self.doc.text));
            self.parsed = self.doc.text.clone();
            self.words = self.doc.text.split_whitespace().count();
            self.headings = self
                .rows
                .iter()
                .enumerate()
                .filter_map(|(i, b)| match b.kind {
                    Kind::Heading(n) => Some((i, n)),
                    _ => None,
                })
                .collect();
        }
    }
    fn remember(&mut self) {
        if let Origin::File(p) = &self.doc.origin {
            let path = p.to_string_lossy().into_owned();
            if self.prefs.recent.first() != Some(&path) {
                self.prefs.remember(&path);
                let _ = self.prefs.save();
            }
        }
    }
    fn check_draft(&mut self) {
        let key = self.doc.key();
        self.recovery = fs::read(draft_path(&key))
            .ok()
            .and_then(|b| serde_json::from_slice::<Draft>(&b).ok())
            .filter(|d| d.key == key && d.text != *self.doc.text && self.doc.writable());
    }
    fn persist_draft(&mut self) {
        let key = self.doc.key();
        let path = draft_path(&key);
        self.drafts.push(if self.doc.dirty() {
            DraftOp::Write {
                path,
                key,
                base: self.doc.saved.clone(),
                text: self.doc.text.clone(),
            }
        } else {
            DraftOp::Remove(path)
        });
        self.draft_due = None;
    }
    fn changed(&mut self, s: String) {
        self.reading.clear_blocks();
        self.reading.tools.reset();
        let ix = self.reading.active;
        let old_words = ix
            .and_then(|i| self.rows.get(i))
            .map_or(0, |b| b.text.split_whitespace().count());
        let fast = Arc::ptr_eq(&self.parsed, &self.doc.text)
            && ix.is_some_and(|i| {
                markdown::update_literal(
                    Arc::make_mut(&mut self.rows).as_mut_slice(),
                    i,
                    &self.doc.text,
                    &s,
                )
            });
        self.doc.replace(s);
        if fast {
            self.parsed = self.doc.text.clone();
            self.words = self.words.saturating_sub(old_words)
                + self.rows[ix.unwrap()].text.split_whitespace().count();
        }
        self.draft_due = Some(Instant::now() + Duration::from_millis(650));
    }
    /// Note how far the reader got, so the document reopens there.
    fn keep_place(&mut self) -> bool {
        if self.source || self.sample || !matches!(self.doc.origin, Origin::File(_)) {
            return false;
        }
        let at = self
            .rows
            .get(self.reading.first)
            .filter(|_| self.reading.first > 0)
            .map_or(0, |b| b.range.start);
        self.prefs.set_place(&self.doc.key(), at)
    }
    fn return_to_place(&mut self) {
        if let Some(at) = self.prefs.place(&self.doc.key()) {
            self.go(at, false, Jump::Top);
        }
    }
    /// Remember window placement and zoom shortly after they settle.
    fn track_window(&mut self, ctx: &Context) {
        let (outer, inner, maximized, hidden) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.outer_rect,
                v.inner_rect,
                v.maximized.unwrap_or(false),
                v.minimized.unwrap_or(false) || v.fullscreen.unwrap_or(false),
            )
        });
        if let (false, Some(inner)) = (hidden, inner) {
            // Viewport rectangles are in zoomed points; the window is created before zoom applies.
            let zoom = ctx.zoom_factor();
            let mut next = self.prefs.window.unwrap_or(Placement {
                pos: None,
                size: [1160., 800.],
                maximized,
            });
            next.maximized = maximized;
            // While maximized, keep the size and place to restore to.
            if !maximized && inner.width() > 100. {
                next.size = [inner.width(), inner.height()].map(|v| (v * zoom).round());
                next.pos = outer.map(|r| [r.min.x, r.min.y].map(|v| (v * zoom).round()));
            }
            if self.prefs.window != Some(next) {
                self.prefs.window = Some(next);
                self.view_save_due = Some(Instant::now() + Duration::from_millis(700));
            }
        }
        if let Some(due) = self.view_save_due {
            if due <= Instant::now() {
                self.view_save_due = None;
                self.keep_place();
                let _ = self.prefs.save();
            } else {
                ctx.request_repaint_after(due - Instant::now());
            }
        }
    }
    fn load(&mut self, doc: Document) {
        self.keep_place();
        self.pdf_dialog = None;
        self.doc = doc;
        self.theme = self.prefs.for_doc(&self.doc.key(), self.dark);
        self.reading = Reading::default();
        self.pages = Default::default();
        self.insert_at = None;
        self.reading.go(0, Jump::Top);
        self.source_cursor = None;
        self.read_only = self.doc.opens_in_reading_view(None);
        self.source = false;
        self.query.clear();
        self.find = false;
        self.searched = None;
        self.expression = None;
        self.menu_link = None;
        self.table = None;
        self.draft_due = None;
        self.outline_at = None;
        self.reparse();
        self.remember();
        self.return_to_place();
        let _ = self.prefs.save();
        self.check_draft();
    }
    fn save(&mut self, copy: bool) -> Result<bool> {
        if self.read_only && !copy {
            return Ok(false);
        }
        let old = draft_path(&self.doc.key());
        if copy || matches!(self.doc.origin, Origin::New) {
            let path = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown"])
                .set_file_name(&self.doc.title)
                .save_file();
            let Some(p) = path else { return Ok(false) };
            self.doc.save_copy(p)?;
            self.read_only = false;
            self.remember();
        } else {
            self.doc.save()?
        }
        self.drafts.push(DraftOp::Remove(old));
        self.draft_due = None;
        self.say(self.tr("Salvestatud", "Saved"));
        Ok(true)
    }
    fn save_or_report(&mut self, copy: bool) {
        if let Err(e) = self.save(copy) {
            self.fail(e)
        }
    }
    fn request(&mut self, action: Pending, ctx: &Context) {
        if matches!(action, Pending::Close) && self.pdf_job.is_some() {
            self.say(self.tr("PDF-i loomine on pooleli", "PDF export in progress"));
            return;
        }
        if self.doc.dirty() {
            self.pending = Some(action)
        } else {
            self.perform(action, ctx)
        }
    }
    fn perform(&mut self, action: Pending, ctx: &Context) {
        let open = |a: &mut Self, p: PathBuf| match Document::file(p) {
            Ok(d) => a.load(d),
            Err(e) => a.fail(e),
        };
        match action {
            Pending::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Pending::New => self.load(Document::new(
                self.tr("Nimetu.md", "Untitled.md").into(),
                String::new(),
            )),
            Pending::Open => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Markdown", &["md", "markdown", "mdown", "mkd", "txt"])
                    .pick_file()
                {
                    open(self, p)
                }
            }
            Pending::Path(p) => open(self, p),
        }
    }
    fn go(&mut self, at: usize, activate: bool, how: Jump) {
        self.reading.clear_blocks();
        self.reading.tools.reset();
        self.reading.caret = self
            .doc
            .text
            .floor_char_boundary(at.min(self.doc.text.len()));
        let i = self
            .rows
            .iter()
            .rposition(|b| b.range.start <= at)
            .unwrap_or(0);
        self.reading.go(i, how);
        if self.source {
            self.source_cursor = Some(self.reading.caret);
        } else if activate
            && !self.read_only
            && let Some(b) = self.rows.get(i)
        {
            let offset = b.spans.iter().find(|s| s.src.contains(&at)).map_or_else(
                || {
                    b.spans
                        .iter()
                        .take_while(|s| s.src.end <= at)
                        .map(|s| b.text[s.shown.clone()].chars().count())
                        .sum()
                },
                |s| {
                    let mut n = (at - s.src.start).min(s.shown.len());
                    while !b.text.is_char_boundary(s.shown.start + n) {
                        n -= 1
                    }
                    b.text[..s.shown.start + n].chars().count()
                },
            );
            self.reading.active = Some(i);
            self.reading.focus_caret = Some((i, offset));
        }
    }
    fn toggle_source(&mut self) {
        let at = if !self.source && self.reading.active.is_none() {
            self.rows
                .get(self.reading.first)
                .map_or(0, |b| b.range.start)
        } else {
            self.reading.caret
        };
        self.source = !self.source;
        self.go(at, true, Jump::Top);
    }
    fn set_reading(&mut self, reading: bool) {
        if !reading && !self.doc.writable() {
            self.say(self.tr(
                "See dokument on kirjutuskaitstud",
                "This document is read-only",
            ));
            return;
        }
        self.read_only = reading;
        self.source_cursor = None;
        self.reading.switch_mode(reading);
        if self.show_pages() {
            self.pages.reset_input();
            self.reading.focus_visible = false;
        }
    }
    fn close_find(&mut self) {
        self.find = false;
        self.searched = None;
        self.reading.hits = Default::default();
        self.reading.hit = None;
    }
    /// Keep the hit list in step with the query and the text.
    fn refresh_hits(&mut self) {
        if !self.find || self.query.is_empty() {
            if !self.reading.hits.is_empty() {
                self.reading.hits = Default::default();
                self.reading.hit = None;
            }
            self.searched = None;
            return;
        }
        let stamp = Arc::as_ptr(&self.doc.text) as usize;
        if self
            .searched
            .as_ref()
            .is_some_and(|(q, at)| *q == self.query && *at == stamp)
        {
            return;
        }
        let retyped = self.searched.as_ref().is_none_or(|(q, _)| *q != self.query);
        let anchor = match self.reading.current_hit() {
            Some(hit) => hit.start,
            None if self.source => self.reading.caret,
            None => self
                .rows
                .get(self.reading.first)
                .map_or(0, |b| b.range.start),
        };
        let hits = find_all(&self.doc.text, &self.query);
        self.reading.hit =
            (!hits.is_empty()).then(|| hits.partition_point(|h| h.start < anchor) % hits.len());
        self.reading.hits = Arc::new(hits);
        self.searched = Some((self.query.clone(), stamp));
        if retyped {
            self.show_hit();
        }
    }
    fn show_hit(&mut self) {
        if let Some(at) = self.reading.current_hit().map(|h| h.start) {
            self.reading.active = None;
            self.go(at, false, Jump::Center);
        }
    }
    fn step_hit(&mut self, back: bool) {
        let n = self.reading.hits.len();
        if n == 0 {
            return;
        }
        let i = self.reading.hit.unwrap_or(0);
        self.reading.hit = Some(if back { (i + n - 1) % n } else { (i + 1) % n });
        self.show_hit();
    }
    fn match_appearance(&mut self) {
        if self.theme.dark() != self.dark {
            self.dark = self.theme.dark();
            self.prefs.appearance = if self.dark {
                Appearance::Dark
            } else {
                Appearance::Light
            };
        }
    }
    fn prefs_save(&mut self) {
        if let Err(e) = self.prefs.save() {
            self.fail(e)
        }
    }
    fn block_keys(&mut self, ctx: &Context) {
        if self.source
            || self.read_only
            || self.sample
            || !self
                .reading
                .edit_id
                .is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
        {
            return;
        }
        let Some(ix) = self.reading.active else {
            return;
        };
        let Some(b) = self.rows.get(ix) else { return };
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if reader::solid(b) && !matches!(b.kind, Kind::Cell { .. }) {
            return;
        }
        if b.indent > 0 && !matches!(b.kind, Kind::Cell { .. }) {
            let outdent = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
            if outdent || key(Key::Tab) {
                self.indent_item(outdent);
                return;
            }
        }
        let target = if self.reading.first_line && key(Key::ArrowUp) {
            ix.checked_sub(1)
        } else if self.reading.last_line && key(Key::ArrowDown) {
            ix.checked_add(1)
        } else {
            None
        };
        if let Some(next) = target
            && next < self.rows.len()
        {
            self.move_to(next);
            return;
        }
        // Backspace at the start of a paragraph joins it to the one above.
        let text_like = |b: &Block| matches!(b.kind, Kind::Body | Kind::Heading(_));
        if self.reading.at_start
            && self.reading.selection.is_none()
            && ix > 0
            && text_like(b)
            && text_like(&self.rows[ix - 1])
            && ctx.input(|i| i.key_pressed(Key::Backspace) && i.modifiers.is_none())
        {
            let above = &self.rows[ix - 1];
            let range = formatting::join(
                &self.doc.text,
                above.spans.last().map_or(above.range.end, |s| s.src.end),
                b.spans.first().map_or(b.range.start, |s| s.src.start),
            );
            if let Some(range) = range {
                key(Key::Backspace);
                let at = range.start;
                let mut s = self.doc.text.to_string();
                s.replace_range(range, "");
                self.changed(s);
                self.reparse();
                self.go(at, true, Jump::Near);
                return;
            }
        }
        let presses = ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::Enter));
        if presses == 0 {
            return;
        }
        if let Kind::Cell { .. } = b.kind {
            if let Some(next) = self.rows.get(ix + 1) {
                self.go(
                    next.spans.first().map_or(next.range.start, |s| s.src.start),
                    true,
                    Jump::Near,
                );
            }
            return;
        }
        let mut range = self.target_range(false);
        // Hitting Enter after a final styled span starts the paragraph outside its closing markers.
        if range.is_empty() && b.spans.last().is_some_and(|s| range.start == s.src.end) {
            let end = b.range.start
                + self.doc.text[b.range.clone()]
                    .trim_end_matches(['\r', '\n'])
                    .len();
            range = end.max(range.start)..end.max(range.start);
        }
        let pos = range.start;
        let line = self.doc.text[..pos].rfind('\n').map_or(0, |p| p + 1);
        let line_text = &self.doc.text[line..pos];
        let indent =
            &line_text[..line_text.len() - line_text.trim_start_matches([' ', '\t']).len()];
        let prefix = if b.task.is_some() {
            format!("{indent}- [ ] ")
        } else if b.indent > 0 {
            if let Ok(n) = b.prefix.trim_end_matches('.').parse::<u64>() {
                let delim = if line_text
                    .trim_start()
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(')')
                {
                    ')'
                } else {
                    '.'
                };
                format!("{indent}{}{delim} ", n + 1)
            } else {
                format!("{indent}- ")
            }
        } else if b.quote.is_some() {
            "> ".into()
        } else {
            String::new()
        };
        let eol = if self.doc.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut insertion = if prefix.is_empty() {
            eol.repeat(2)
        } else {
            format!("{eol}{prefix}")
        };
        if let Kind::Heading(n) = b.kind {
            insertion.push_str(&"#".repeat(n as usize));
            insertion.push(' ');
        }
        // egui can deliver several keystrokes in one frame.
        let insertion = insertion.repeat(presses);
        let at = pos + insertion.len();
        let (quote, group, level) = (b.quote, b.group, b.indent);
        let mut s = self.doc.text.to_string();
        s.replace_range(range, &insertion);
        self.changed(s);
        self.reparse();
        if !prefix.is_empty()
            && (self.doc.text[at..].starts_with(['\r', '\n']) || at == self.doc.text.len())
            && !self
                .rows
                .iter()
                .any(|b| b.range.contains(&at) || b.range.end == at)
        {
            // Empty list and quote markers can be omitted by CommonMark.
            let rows = Arc::make_mut(&mut self.rows);
            let ix = rows.partition_point(|b| b.range.start < at);
            let listed = quote.is_none();
            rows.insert(
                ix,
                Block {
                    range: at..at,
                    prefix: if !listed {
                        String::new()
                    } else if let Some(number) = prefix.trim().strip_suffix(['.', ')']) {
                        format!("{number}.")
                    } else {
                        "•".into()
                    },
                    indent: if listed { level.max(1) } else { 0 },
                    quote,
                    group,
                    ..Default::default()
                },
            );
            self.headings = rows
                .iter()
                .enumerate()
                .filter_map(|(i, b)| match b.kind {
                    Kind::Heading(n) => Some((i, n)),
                    _ => None,
                })
                .collect();
        }
        self.go(at, true, Jump::Near);
    }
    fn shortcut(&mut self, ctx: &Context) {
        let key = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        let ctrl = Modifiers::COMMAND;
        if ctx.input(|i| i.viewport().close_requested()) && self.pdf_job.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.say(self.tr("PDF-i loomine on pooleli", "PDF export in progress"));
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.doc.dirty() {
            self.pdf_dialog = None;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pending = Some(Pending::Close);
        }
        if self.pending.is_some() || self.recovery.is_some() {
            return;
        }
        if self.pdf_dialog.is_some() {
            if key(Modifiers::NONE, Key::Escape) {
                self.pdf_dialog = None;
            }
            return;
        }
        if key(ctrl, Key::P) {
            self.start_pdf();
            return;
        }
        if key(Modifiers::NONE, Key::F10) {
            self.request(Pending::Close, ctx)
        }
        if key(Modifiers::NONE, Key::Escape) {
            if Popup::is_any_open(ctx) {
                Popup::close_all(ctx);
                return;
            }
            if self.menu_link.take().is_some() || self.table.take().is_some() {
                self.insert_at = None;
                return;
            }
            if self.expression.is_some() {
                self.insert_at = None;
                self.expression = None
            } else if self.find {
                self.close_find()
            } else if self.gallery {
                self.gallery = false;
                self.style_edit = None;
                self.sample = false
            } else if self.reading.spanning() {
                self.reading.clear_blocks();
                return;
            } else if self.reading.tools.show
                || self.reading.tools.gap.is_some()
                || self.reading.tools.menu_gap.is_some()
            {
                self.reading.tools.reset();
                self.reading.selection = None;
                self.reading.focus_caret = None;
                self.reading.active = None;
                if let Some(id) = self.reading.edit_id.take() {
                    ctx.memory_mut(|m| m.surrender_focus(id));
                }
                return;
            } else if self.focus {
                self.focus = false
            } else if matches!(self.doc.origin, Origin::Host { .. }) {
                self.request(Pending::Close, ctx)
            } else {
                self.reading.active = None;
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id)
                    }
                });
            }
        }
        if self.expression.is_some()
            || self.style_edit.is_some()
            || self.menu_link.is_some()
            || self.table.is_some()
        {
            return;
        }
        if key(ctrl | Modifiers::SHIFT, Key::S) {
            self.save_or_report(true)
        } else if key(ctrl, Key::S) || key(Modifiers::NONE, Key::F2) {
            self.save_or_report(false)
        }
        if key(ctrl, Key::O) {
            self.request(Pending::Open, ctx)
        }
        if key(ctrl, Key::N) {
            self.request(Pending::New, ctx)
        }
        if key(ctrl, Key::F) {
            self.reading.tools.reset();
            self.find = true;
            self.focus_find = true;
        }
        if self.find {
            if key(Modifiers::SHIFT, Key::F3) {
                self.step_hit(true)
            } else if key(Modifiers::NONE, Key::F3) {
                self.step_hit(false)
            }
        }
        if key(ctrl | Modifiers::SHIFT, Key::M) {
            self.toggle_source();
        }
        if key(ctrl, Key::E) || key(Modifiers::NONE, Key::F4) {
            self.set_reading(!self.read_only);
        }
        if key(Modifiers::NONE, Key::F11) {
            self.focus = !self.focus;
        }
        // egui-winit consumes Ctrl+V key-down even when the clipboard has
        // no text. Its key-up still reaches us for bitmap-only pastes.
        if !self.read_only && !self.sample && !self.gallery && !self.find
            && ctx.input(|i|i.events.iter().any(|e| matches!(e,Event::Key{key:Key::V,pressed:false,modifiers,..} if modifiers.command)))
            && let Err(e)=self.paste_picture() {
            self.fail(e);
        }
        if !self.sample && !self.gallery && !ctx.memory(|m| m.has_focus(Id::new("document-find"))) {
            if !self.source && key(ctrl, Key::A) {
                self.reading.select_all(ctx, &self.rows, &self.doc.text);
                return;
            }
            if self.reading.spanning() && self.selection_keys(ctx) {
                return;
            }
            if !self.read_only && key(ctrl, Key::Enter) {
                self.page_break();
                return;
            }
            if !self.source && self.object_keys(ctx) {
                return;
            }
        }
        if self.show_pages() && self.page_arrows(ctx) {
            return;
        }
        self.block_keys(ctx);
        if !self.read_only {
            if !self.sample && !ctx.memory(|m| m.has_focus(Id::new("document-find"))) {
                for (k, mark) in [(Key::B, "**"), (Key::I, "*")] {
                    if key(ctrl, k) {
                        self.inline_mark(mark);
                    }
                }
                if key(ctrl, Key::K) {
                    self.link_form(false);
                }
                for (n, k) in [
                    Key::Num0,
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                ]
                .into_iter()
                .enumerate()
                {
                    if key(ctrl | Modifiers::ALT, k) {
                        self.set_prefix(&if n == 0 {
                            String::new()
                        } else {
                            format!("{} ", "#".repeat(n))
                        });
                    }
                }
            }
            let redo = key(ctrl | Modifiers::SHIFT, Key::Z) || key(ctrl, Key::Y);
            if redo || key(ctrl, Key::Z) {
                self.doc.history(redo);
                self.after_history();
            }
        }
    }
    fn drops(&mut self, ctx: &Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(path) = dropped
            && self.pending.is_none()
            && self.recovery.is_none()
        {
            self.request(Pending::Path(path), ctx);
        }
    }
    fn source_view(&mut self, ui: &mut Ui, t: &Theme) {
        let mut s = self.doc.text.to_string();
        let id = Id::new("source-text");
        let mut reveal = None;
        if let Some(at) = self.source_cursor.take() {
            let ch = s[..s.floor_char_boundary(at.min(s.len()))].chars().count();
            let hit = self.reading.current_hit().is_some_and(|h| h.start == at);
            reader::cursor(ui.ctx(), id, ch, ch);
            reveal = Some((ch, hit));
            if self.find {
                ui.ctx()
                    .memory_mut(|m| m.request_focus(Id::new("document-find")));
            }
        }
        let size = (t.size * 0.86).round();
        let stamp = (Arc::as_ptr(&self.reading.hits) as usize, self.reading.hit);
        if self
            .source_job
            .as_ref()
            .is_none_or(|(text, hits, _)| !Arc::ptr_eq(text, &self.doc.text) || *hits != stamp)
        {
            let mut job = syntax::markdown(&self.doc.text, t, size);
            syntax::tint(&mut job, &self.reading.hits, self.reading.hit, t);
            self.source_job = Some((self.doc.text.clone(), stamp, job));
        }
        let cached = self.source_job.as_ref().unwrap();
        let mut lay = |ui: &Ui, buffer: &dyn TextBuffer, w: f32| {
            let text = buffer.as_str();
            let mut job = if text == cached.0.as_str() {
                cached.2.clone()
            } else {
                syntax::markdown(text, t, size)
            };
            job.wrap.max_width = w;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let mut view = self.doc.text.as_str();
        let buffer: &mut dyn TextBuffer = if self.read_only { &mut view } else { &mut s };
        let edit = TextEdit::multiline(buffer)
            .id(id)
            .frame(Frame::NONE)
            .margin(Vec2::ZERO)
            .desired_width(f32::INFINITY)
            .desired_rows(12)
            .lock_focus(true)
            .layouter(&mut lay);
        let o = if self.read_only {
            edit.show(ui)
        } else {
            reader::document_edit(ui, edit)
        };
        self.reading.focus_in_view(ui, &o);
        self.reading.track_selection(&o.response);
        if let Some((ch, hit)) = reveal {
            let line = o
                .galley
                .pos_from_cursor(text::CCursor::new(ch))
                .translate(o.galley_pos.to_vec2());
            if hit {
                ui.scroll_to_rect_animation(
                    line,
                    Some(Align::Center),
                    style::ScrollAnimation::none(),
                );
            } else {
                ui.scroll_to_rect_animation(
                    line.translate(vec2(0., -30.)),
                    Some(Align::TOP),
                    style::ScrollAnimation::none(),
                );
            }
        }
        if o.response.has_focus()
            && let Some(c) = o.cursor_range
        {
            self.reading.caret = byte_at(&s, c.primary.index);
            let [a, b] = c.sorted_cursors();
            self.reading.selection =
                (!c.is_empty()).then(|| byte_at(&s, a.index)..byte_at(&s, b.index));
        }
        if o.response.changed() {
            self.changed(formatting::source_newlines(&self.doc.text, s));
        }
    }
    fn content(&mut self, ui: &mut Ui, t: &Theme) {
        if self.source && !self.sample {
            return self.source_view(ui, t);
        }
        if self.show_pages() {
            return self.sheets(ui, t);
        }
        let mut page = Page {
            rows: if self.sample {
                &self.sample_rows
            } else {
                &self.rows
            },
            doc: &self.doc,
            t,
            media: &mut self.media,
            syntax: &mut self.syntax,
            state: if self.sample {
                &mut self.sample_state
            } else {
                &mut self.reading
            },
            readonly: self.read_only || self.sample,
            specimen: self.sample,
            et: self.prefs.et,
            change: None,
            expression: None,
        };
        page.render(ui);
        page.state.focus_visible = false;
        let expression = page.expression;
        let change = page.change.take();
        let cell_spaces = page.state.cell_spaces.take();
        if let Some((ix, action)) = page.state.object_action.take() {
            self.object_action(ui.ctx(), ix, action);
            return;
        }
        if let Some(block) = expression {
            self.expression = Some(Expression::new(block));
        }
        if let Some(s) = change {
            self.changed(s);
            // TextEdit's cursor already refers to the new text. Resolve it
            // against the new spans before the next frame handles Enter.
            self.reparse();
            if let Some((i, count)) = cell_spaces
                && let Some(cell) = Arc::make_mut(&mut self.rows).get_mut(i)
            {
                cell.restore_cell_spaces(&self.doc.text, count);
            }
            if let Some(id) = self.reading.edit_id
                && ui.memory(|m| m.has_focus(id))
                && let Some(cursor) =
                    TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range())
                && let Some(b) = self.reading.active.and_then(|i| self.rows.get(i))
            {
                self.reading.set_cursor(b, &self.doc.text, cursor);
            }
        }
    }
    /// egui describes every glyph of a text field to assistive technology on every frame. For a
    /// large source view that costs tens of milliseconds, and Windows input services keep the
    /// channel open on most machines. Unless a screen reader is running, pause it for that view.
    fn assistive_load(&mut self, ctx: &Context) {
        let heavy =
            self.source && !self.sample && self.doc.text.len() > 192 * 1024 && !screen_reader();
        if heavy {
            if ctx
                .accesskit_node_builder(Id::new("assistive-probe"), |_| ())
                .is_some()
            {
                self.assistive_paused = true;
                ctx.disable_accesskit();
            }
        } else if std::mem::take(&mut self.assistive_paused) {
            ctx.enable_accesskit();
        }
    }
    /// Match the OS window frame to the page so the title bar reads as part of the document.
    fn window_look(&mut self, ctx: &Context, frame: &eframe::Frame, t: &Theme) {
        let look = (self.prefs.appearance, t.paper);
        if self.window_look == Some(look) {
            return;
        }
        #[cfg(windows)]
        let first = self.window_look.is_none();
        if self.window_look.is_none_or(|(a, _)| a != look.0) {
            ctx.send_viewport_cmd(ViewportCommand::SetTheme(match look.0 {
                Appearance::System => SystemTheme::SystemDefault,
                Appearance::Light => SystemTheme::Light,
                Appearance::Dark => SystemTheme::Dark,
            }));
        }
        self.window_look = Some(look);
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            #[link(name = "dwmapi")]
            unsafe extern "system" {
                fn DwmSetWindowAttribute(
                    window: isize,
                    attribute: u32,
                    value: *const core::ffi::c_void,
                    size: u32,
                ) -> i32;
            }
            #[repr(C)]
            struct Point(i32, i32);
            #[link(name = "user32")]
            unsafe extern "system" {
                fn GetWindowRect(window: isize, rect: *mut [i32; 4]) -> i32;
                fn MonitorFromPoint(point: Point, flags: u32) -> isize;
            }
            if let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                // A remembered position can point at a screen that is no longer attached. If the
                // title bar is on no monitor, bring the window back to the primary one.
                let mut r = [0i32; 4];
                if first
                    && unsafe { GetWindowRect(h.hwnd.get(), &raw mut r) } != 0
                    && unsafe { MonitorFromPoint(Point((r[0] + r[2]) / 2, r[1] + 16), 0) } == 0
                {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(80., 80.)));
                }
                let rgb =
                    |c: Color32| u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16;
                // Border, caption and caption text. Windows 10 ignores these and keeps its own frame.
                for (attribute, value) in [
                    (34u32, rgb(mix(t.paper, t.ink, 0.2))),
                    (35, rgb(color(t.paper))),
                    (36, rgb(color(t.ink))),
                ] {
                    unsafe {
                        DwmSetWindowAttribute(
                            h.hwnd.get(),
                            attribute,
                            (&raw const value).cast(),
                            4,
                        );
                    }
                }
            }
        }
        #[cfg(not(windows))]
        let _ = frame;
    }
    fn capture(&mut self, ctx: &Context) {
        let Some(c) = &mut self.capture else { return };
        ctx.request_repaint();
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(im) = shot {
            let saved = image::save_buffer(
                &c.path,
                im.as_raw(),
                im.width() as u32,
                im.height() as u32,
                image::ColorType::Rgba8,
            );
            std::process::exit(if saved.is_ok() { 0 } else { 1 });
        }
        if !c.sent && c.started.elapsed() > Duration::from_millis(1600) {
            c.sent = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, root: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        zoom_input(ctx);
        let dark = self.prefs.appearance.dark(ctx);
        if dark != self.dark {
            self.dark = dark;
            self.theme = self.prefs.for_doc(&self.doc.key(), dark);
        }
        self.shortcut(ctx);
        self.assistive_load(ctx);
        self.drops(ctx);
        self.reparse();
        self.refresh_hits();
        let zoom = ctx.zoom_factor();
        if zoom != self.prefs.zoom {
            self.prefs.zoom = zoom;
            self.view_save_due = Some(Instant::now() + Duration::from_millis(700));
            self.reading.heights.clear();
            self.sample_state.heights.clear();
            let reading = if self.sample {
                &mut self.sample_state
            } else {
                &mut self.reading
            };
            if reading.first > 0 && reading.jump.is_none() {
                reading.go(reading.first, Jump::Top);
            }
        }
        let t = self.look().clone();
        if self.applied.as_ref() != Some(&t) {
            if self.applied.is_some() && self.reading.jump.is_none() {
                self.reading.go(self.reading.first, Jump::Top);
            }
            ui::apply(ctx, &t);
            root.set_style(ctx.global_style());
            self.applied = Some(t.clone());
            self.source_job = None;
            self.reading.heights.clear();
            self.sample_state.heights.clear();
        }
        self.window_look(ctx, frame, &t);
        self.track_window(ctx);
        let title = format!(
            "{}{} · Mardiq",
            if self.doc.dirty() { "● " } else { "" },
            self.doc.title
        );
        // Sending a viewport command schedules a repaint, so only speak when the title changes.
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.bar(root, ctx, &t);
        self.status(root, &t);
        self.gallery(root, &t);
        self.side(root, ctx, &t);
        self.page(root, ctx, &t);
        self.dialogs(ctx, &t);
        self.pdf_ui(ctx, &t);
        self.toast(ctx, &t);
        self.drop_hint(ctx, &t);
        if let Some(version) = self.updates.news() {
            self.say(if self.prefs.et {
                format!("Mardiq {version} paigaldatakse, kui rakenduse sulged")
            } else {
                format!("Mardiq {version} will be installed when you close the app")
            });
        }
        while let Ok(e) = self.drafts.errors.try_recv() {
            self.fail(e);
        }
        if let Some(due) = self.draft_due {
            if due <= Instant::now() {
                self.persist_draft();
            } else {
                ctx.request_repaint_after(due - Instant::now());
            }
        }
        self.capture(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.keep_place();
        let _ = self.prefs.save();
        if self.draft_due.is_some() {
            self.persist_draft();
        }
        self.drafts.finish();
        self.updates.install_on_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ribbon_before_first_click_preserves_hidden_metadata() {
        let cc = eframe::CreationContext::_new_kittest(Context::default());
        let mut app = App::new(
            &cc,
            Document::new(
                "test".into(),
                "---\npdf-layout: report\n---\n\nEsimene\n\nTeine".into(),
            ),
            Preferences::default(),
            Args {
                view: Some(false),
                ..Default::default()
            },
        );
        assert_eq!(&app.doc.text[app.target_range(true)], "Esimene");
        app.reading.first = 1;
        app.set_prefix("- [ ] ");
        assert_eq!(
            &*app.doc.text,
            "---\npdf-layout: report\n---\n\nEsimene\n\n- [ ] Teine"
        );
        app.drafts.finish();
    }

    #[test]
    fn enter_continues_headings_and_keeps_each_paragraph() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(
            &cc,
            Document::new("test".into(), "## Üks".into()),
            Preferences::default(),
            Args {
                view: Some(false),
                ..Default::default()
            },
        );
        let theme = app.theme.clone();
        let frame = |app: &mut App, events: Vec<Event>| {
            let _ = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.block_keys(&ctx);
                    app.reparse();
                    app.content(ui, &theme);
                },
            );
        };
        let enter = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        app.go(app.doc.text.len(), true, Jump::Near);
        frame(&mut app, vec![]);
        frame(&mut app, vec![enter.clone()]);
        frame(&mut app, vec![Event::Text("Kaks".into())]);
        assert_eq!(&*app.doc.text, "## Üks\n\n## Kaks");
        frame(&mut app, vec![enter.clone()]);
        assert_eq!(&*app.doc.text, "## Üks\n\n## Kaks\n\n## ");
        app.set_prefix("");
        frame(&mut app, vec![]);
        frame(&mut app, vec![Event::Text("Lõik".into())]);
        frame(&mut app, vec![enter.clone()]);
        frame(&mut app, vec![enter.clone()]);
        frame(&mut app, vec![Event::Text("Lõpp".into())]);
        frame(&mut app, vec![enter.clone(), enter]);
        assert_eq!(
            &*app.doc.text,
            "## Üks\n\n## Kaks\n\nLõik\n\n\n\nLõpp\n\n\n\n"
        );
        assert_eq!(app.rows.len(), 7);
        assert_eq!(app.reading.active, Some(6));
        app.drafts.finish();
    }

    #[test]
    fn search_ignores_case_and_reports_source_ranges() {
        let text = "Õun ja õunad. ÕUNAPUU! straße";
        let hits = find_all(text, "õun");
        assert_eq!(hits.len(), 3);
        assert!(hits.iter().all(|h| text[h.clone()].to_lowercase() == "õun"));
        assert_eq!(find_all(text, "STRASSE").len(), 0);
        assert_eq!(find_all(text, "Straße").len(), 1);
        assert!(find_all(text, "").is_empty());
        assert_eq!(find_all("aaaa", "aa"), vec![0..2, 2..4]);
    }
}
