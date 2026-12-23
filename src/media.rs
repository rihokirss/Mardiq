use crate::{document::host_request, theme::Theme};
use anyhow::{Context, Result, ensure};
use base64::Engine;
use eframe::egui;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, OnceLock, mpsc},
};

#[derive(Clone, Hash)]
pub enum Media {
    Formula(String, bool),
    Diagram(String),
    File(PathBuf),
    Hosted(String, String),
    Specimen,
}
struct Job {
    id: u64,
    media: Media,
    theme: Theme,
    scale: f32,
}
type Loaded = Result<(egui::ColorImage, f32), String>;
type TextureResult = Result<(egui::TextureHandle, f32), String>;
pub struct MediaCache {
    send: mpsc::Sender<Job>,
    receive: mpsc::Receiver<(u64, Loaded)>,
    items: HashMap<u64, Option<TextureResult>>,
}
impl MediaCache {
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn new(ctx: egui::Context) -> Self {
        let (send, jobs) = mpsc::channel::<Job>();
        let (done, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for job in jobs {
                let item = std::panic::catch_unwind(|| load(&job))
                    .map_err(|_| "Rendering failed".to_owned())
                    .and_then(|r| r.map_err(|e| e.to_string()));
                if done.send((job.id, item)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            send,
            receive,
            items: HashMap::new(),
        }
    }
    pub fn texture(
        &mut self,
        ui: &egui::Ui,
        media: Media,
        t: &Theme,
    ) -> Option<Result<(egui::TextureId, egui::Vec2), String>> {
        while let Ok((id, item)) = self.receive.try_recv() {
            if self.items.contains_key(&id) {
                self.items.insert(
                    id,
                    Some(item.map(|(pixels, scale)| {
                        (
                            ui.ctx().load_texture(
                                format!("media-{id}"),
                                pixels,
                                egui::TextureOptions::LINEAR,
                            ),
                            scale,
                        )
                    })),
                );
            }
        }
        let scale = ui.ctx().pixels_per_point().clamp(1., 3.);
        let mut h = DefaultHasher::new();
        media.hash(&mut h);
        t.ink.hash(&mut h);
        t.code.hash(&mut h);
        t.accent.hash(&mut h);
        (t.paper, t.quote, t.line).hash(&mut h);
        t.size.to_bits().hash(&mut h);
        scale.to_bits().hash(&mut h);
        let id = h.finish();
        if !self.items.contains_key(&id) {
            if self.items.len() > 180 {
                self.items.clear()
            }
            self.items.insert(id, None);
            let _ = self.send.send(Job {
                id,
                media,
                theme: t.clone(),
                scale,
            });
        }
        self.items[&id].as_ref().map(|r| {
            r.as_ref()
                .map(|(tex, k)| (tex.id(), tex.size_vec2() / *k))
                .map_err(Clone::clone)
        })
    }
    pub fn display(
        &mut self,
        ui: &mut egui::Ui,
        media: Media,
        t: &Theme,
        label: &str,
    ) -> egui::Response {
        let photo = matches!(media, Media::File(_) | Media::Hosted(..));
        match self.texture(ui, media, t) {
            Some(Ok((tex, size))) => {
                let width = ui.available_width().max(20.);
                ui.add(
                    egui::Image::new((tex, size * (width / size.x).min(1.)))
                        .corner_radius(if photo { 8 } else { 0 })
                        .sense(egui::Sense::click())
                        .alt_text(label),
                )
            }
            // The source stays readable when it cannot be drawn; the reason is one hover away.
            Some(Err(e)) => ui
                .add(
                    egui::Label::new(egui::RichText::new(label).monospace().color(t.muted()))
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(e),
            None => ui.add(egui::Spinner::new().size(16.).color(t.faint())),
        }
    }
}
pub fn encoded(media: &Media, theme: &Theme) -> Result<(Vec<u8>, bool)> {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    Ok(match media {
        Media::Formula(expr, display) => {
            use ratex_types::{color::Color, math_style::MathStyle};
            let ast = ratex_parser::parser::parse(expr).map_err(|e| anyhow::anyhow!("{e}"))?;
            let [r, g, b] = theme.ink.map(|n| f32::from(n) / 255.);
            let opts = ratex_layout::LayoutOptions::default()
                .with_color(Color::new(r, g, b, 1.))
                .with_style(if *display {
                    MathStyle::Display
                } else {
                    MathStyle::Text
                });
            let b = ratex_layout::layout(&ast, &opts);
            ratex_layout::validate_layout(&b).map_err(anyhow::Error::msg)?;
            let svg = ratex_svg::render_to_svg(
                &ratex_layout::to_display_list(&b),
                &ratex_svg::SvgOptions {
                    embed_glyphs: true,
                    font_size: theme.size as f64,
                    padding: 2.,
                    ..Default::default()
                },
            );
            (svg.into_bytes(), true)
        }
        Media::Diagram(s) => {
            if let Some(svg) = crate::diagram::svg(s, theme) {
                return Ok((svg, true));
            }
            let mut opts = mermaid_rs_renderer::RenderOptions::default();
            let t = &mut opts.theme;
            let look = theme;
            let (paper, ink, accent) = (hex(look.paper), hex(look.ink), hex(look.accent));
            let (soft, tint, rule) = (hex(look.code), hex(look.quote), hex(look.line));
            t.background = paper.clone();
            t.edge_label_background = paper;
            for c in [
                &mut t.primary_color,
                &mut t.tertiary_color,
                &mut t.sequence_actor_fill,
                &mut t.sequence_activation_fill,
            ] {
                *c = soft.clone();
            }
            for c in [
                &mut t.secondary_color,
                &mut t.cluster_background,
                &mut t.sequence_note_fill,
            ] {
                *c = tint.clone();
            }
            for c in [
                &mut t.primary_text_color,
                &mut t.text_color,
                &mut t.pie_title_text_color,
                &mut t.pie_section_text_color,
                &mut t.pie_legend_text_color,
            ] {
                *c = ink.clone();
            }
            for c in [
                &mut t.primary_border_color,
                &mut t.line_color,
                &mut t.sequence_actor_border,
                &mut t.sequence_activation_border,
            ] {
                *c = accent.clone();
            }
            for c in [
                &mut t.cluster_border,
                &mut t.sequence_note_border,
                &mut t.sequence_actor_line,
            ] {
                *c = rule.clone();
            }
            t.font_family = "sans-serif".into();
            (
                mermaid_rs_renderer::render_with_options(s, opts)?.into_bytes(),
                true,
            )
        }
        Media::Specimen => (include_bytes!("../assets/mardiq-mark.svg").to_vec(), true),
        Media::File(p) => {
            ensure!(
                std::fs::metadata(p)?.len() <= 32 << 20,
                "Image exceeds 32 MiB"
            );
            (
                std::fs::read(p)?,
                p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("svg")),
            )
        }
        Media::Hosted(_, path) => {
            let v = host_request(serde_json::json!({"op":"asset","path":path}))?;
            (
                base64::engine::general_purpose::STANDARD
                    .decode(v["bytes"].as_str().context("Missing image")?)?,
                path.to_ascii_lowercase().ends_with(".svg"),
            )
        }
    })
}
fn load(j: &Job) -> Result<(egui::ColorImage, f32)> {
    let (bytes, svg) = encoded(&j.media, &j.theme)?;
    if !svg {
        let im = image::load_from_memory(&bytes)?.to_rgba8();
        return Ok((
            egui::ColorImage::from_rgba_unmultiplied(
                [im.width() as usize, im.height() as usize],
                im.as_raw(),
            ),
            1.,
        ));
    }
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    static NO_FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    // Equations arrive as outlines. Only drawings with live text pay for the system font scan.
    let fontdb = if matches!(j.media, Media::Formula(..) | Media::Specimen) {
        NO_FONTS.get_or_init(Default::default).clone()
    } else {
        FONTS
            .get_or_init(|| {
                let mut f = resvg::usvg::fontdb::Database::new();
                f.load_system_fonts();
                f.set_sans_serif_family(if cfg!(windows) {
                    "Segoe UI"
                } else {
                    "DejaVu Sans"
                });
                Arc::new(f)
            })
            .clone()
    };
    let opts = resvg::usvg::Options {
        fontdb,
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(&bytes, &opts)?;
    let size = tree.size();
    let k = j.scale.min(3072. / size.width().max(size.height()));
    let mut px = resvg::tiny_skia::Pixmap::new(
        (size.width() * k).ceil().max(1.) as u32,
        (size.height() * k).ceil().max(1.) as u32,
    )
    .context("Image size")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut px.as_mut(),
    );
    Ok((
        egui::ColorImage::from_rgba_premultiplied(
            [px.width() as usize, px.height() as usize],
            px.data(),
        ),
        k,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equations_and_diagrams_render_in_every_preset() {
        for theme in Theme::all() {
            for media in [
                Media::Formula(r"\frac{a}{b}".into(), true),
                Media::Diagram("flowchart LR\n A[Read] --> B[Edit]".into()),
            ] {
                let (pixels, _) = load(&Job {
                    id: 0,
                    media,
                    theme: theme.clone(),
                    scale: 1.5,
                })
                .unwrap();
                assert!(pixels.width() > 5 && pixels.height() > 5);
                assert!(pixels.pixels.iter().any(|p| p.a() != 0));
            }
        }
    }
}
