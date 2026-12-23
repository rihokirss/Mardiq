#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod diagram;
mod document;
mod formatting;
mod icons;
mod logos;
mod markdown;
mod media;
mod numbering;
mod pdf;
mod pictures;
mod reader;
mod syntax;
mod tables;
mod theme;
mod ui;
mod update;
use document::{Args, Document};
use eframe::egui;
fn run() -> anyhow::Result<()> {
    let args = Args::parse()?;
    let prefs = theme::Preferences::load();
    let doc = if args.host {
        Document::host()?
    } else if let Some(p) = args.file.as_ref() {
        Document::file(p.clone())?
    } else {
        app::handbook(prefs.et)
    };
    if let Some(path) = &args.pdf {
        let theme = prefs.for_doc(&doc.key(), false);
        let settings = pdf::Settings::new(&doc.text, &theme)?;
        let theme = prefs
            .themes()
            .into_iter()
            .find(|t| t.name == settings.style)
            .unwrap_or(theme);
        return pdf::Export::new(&doc, settings).write(&theme, path);
    }
    let title = format!("{} · Mardiq", doc.title);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_inner_size([1160., 800.])
        .with_min_inner_size([620., 420.])
        .with_icon(std::sync::Arc::new(icon()));
    // Reopen where the window was left. The app checks after creation that it is still on a screen.
    if let Some(w) = prefs.window {
        viewport = viewport
            .with_inner_size([w.size[0].clamp(620., 8000.), w.size[1].clamp(420., 8000.)])
            .with_maximized(w.maximized);
        if let Some(pos) = w.pos {
            viewport = viewport.with_position(pos);
        }
    }
    let opts = eframe::NativeOptions {
        vsync: false,
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Mardiq",
        opts,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, doc, prefs, args)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn icon() -> egui::IconData {
    let im = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("application icon")
        .to_rgba8();
    egui::IconData {
        width: im.width(),
        height: im.height(),
        rgba: im.into_raw(),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("mardiq: {e}");
        if std::env::args_os().any(|a| a == "--export-pdf") {
            std::process::exit(1);
        }
        rfd::MessageDialog::new()
            .set_title("Mardiq")
            .set_description(e.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
        std::process::exit(1);
    }
}
