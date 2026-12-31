use crate::document::{atomic_write, data_dir};
use anyhow::{Result, ensure};
use eframe::egui::{Color32, FontFamily};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Theme {
    pub version: u8,
    pub name: String,
    pub serif: bool,
    pub size: f32,
    pub leading: f32,
    pub width: f32,
    pub heading_scale: f32,
    pub spacing: f32,
    pub paper: [u8; 3],
    pub ink: [u8; 3],
    pub accent: [u8; 3],
    pub code: [u8; 3],
    pub quote: [u8; 3],
    pub line: [u8; 3],
}
impl Theme {
    pub fn all() -> Vec<Self> {
        static ITK: LazyLock<Theme> = LazyLock::new(|| {
            serde_json::from_str(include_str!("../assets/ITK.mardiq-theme.json"))
                .expect("valid bundled ITK theme")
        });
        // name, serif, paper, ink, accent, code, quote, line
        vec![
            (
                "Paber",
                true,
                [250, 247, 239],
                [43, 41, 37],
                [31, 99, 82],
                [241, 237, 226],
                [243, 239, 229],
                [222, 215, 200],
            ),
            (
                "Stuudio",
                false,
                [255, 255, 255],
                [30, 31, 41],
                [83, 75, 201],
                [245, 245, 250],
                [245, 244, 255],
                [226, 226, 236],
            ),
            (
                "Öö",
                false,
                [23, 23, 28],
                [228, 228, 236],
                [170, 163, 255],
                [33, 33, 41],
                [35, 34, 49],
                [58, 58, 71],
            ),
            (
                "Kontrast",
                false,
                [255, 255, 255],
                [10, 11, 14],
                [15, 63, 172],
                [233, 236, 244],
                [232, 239, 247],
                [74, 79, 88],
            ),
            (
                "Hämarik",
                true,
                [29, 27, 25],
                [233, 227, 215],
                [228, 172, 106],
                [39, 36, 33],
                [43, 39, 35],
                [70, 64, 56],
            ),
        ]
        .into_iter()
        .map(
            |(name, serif, paper, ink, accent, code, quote, line)| Self {
                version: 1,
                name: name.into(),
                serif,
                size: if serif { 17. } else { 16. },
                leading: if serif { 1.65 } else { 1.6 },
                width: if serif { 720. } else { 700. },
                heading_scale: 1.,
                spacing: 12.,
                paper,
                ink,
                accent,
                code,
                quote,
                line,
            },
        )
        .chain(std::iter::once(ITK.clone()))
        .collect()
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1 && !self.name.trim().is_empty() && self.name.chars().count() <= 80,
            "Invalid theme name or version"
        );
        ensure!(
            (12.0..=32.0).contains(&self.size)
                && (1.0..=2.2).contains(&self.leading)
                && (380.0..=1100.0).contains(&self.width)
                && (0.7..=1.6).contains(&self.heading_scale)
                && (2.0..=32.0).contains(&self.spacing),
            "Invalid typography"
        );
        Ok(())
    }
    pub fn family(&self) -> FontFamily {
        if self.serif {
            FontFamily::Name("serif".into())
        } else {
            FontFamily::Proportional
        }
    }
    pub fn dark(&self) -> bool {
        self.paper.iter().map(|&v| u16::from(v)).sum::<u16>() < 340
    }
    // Chrome colours are derived, so every reading style brings its own matching interface.
    /// Secondary text.
    pub fn muted(&self) -> Color32 {
        mix(self.paper, self.ink, 0.64)
    }
    /// Tertiary text, idle icons.
    pub fn faint(&self) -> Color32 {
        mix(self.paper, self.ink, 0.44)
    }
    /// Sidebars and other quiet chrome.
    pub fn surface(&self) -> Color32 {
        mix(self.paper, self.ink, if self.dark() { 0.045 } else { 0.03 })
    }
    pub fn hover(&self) -> Color32 {
        mix(self.paper, self.ink, 0.075)
    }
    pub fn pressed(&self) -> Color32 {
        mix(self.paper, self.ink, 0.13)
    }
    pub fn hairline(&self) -> Color32 {
        mix(self.paper, self.ink, 0.11)
    }
    /// Selected rows and active tools.
    pub fn wash(&self) -> Color32 {
        mix(
            self.paper,
            self.accent,
            if self.dark() { 0.2 } else { 0.12 },
        )
    }
    /// Menus, dialogs and floating bars.
    pub fn raised(&self) -> Color32 {
        if self.dark() {
            mix(self.paper, self.ink, 0.07)
        } else {
            color(self.paper)
        }
    }
    /// Text on an accent fill.
    pub fn on_accent(&self) -> Color32 {
        let luma = |c: [u8; 3]| 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
        let a = luma(self.accent);
        if (luma(self.paper) - a).abs() >= (luma(self.ink) - a).abs() {
            color(self.paper)
        } else {
            color(self.ink)
        }
    }
}
pub fn color([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    color(std::array::from_fn(|i| {
        (a[i] as f32 * (1. - t) + b[i] as f32 * t) as u8
    }))
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}
impl Appearance {
    pub fn dark(self, ctx: &eframe::egui::Context) -> bool {
        match self {
            Self::System => ctx.system_theme() == Some(eframe::egui::Theme::Dark),
            Self::Dark => true,
            Self::Light => false,
        }
    }
}
/// Where the window was left, in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Placement {
    pub pos: Option<[f32; 2]>,
    pub size: [f32; 2],
    pub maximized: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub et: bool,
    pub zoom: f32,
    pub appearance: Appearance,
    pub dark_default: String,
    pub default: String,
    pub per_file: BTreeMap<String, String>,
    pub custom: Vec<Theme>,
    pub outline: bool,
    pub recent: Vec<String>,
    pub window: Option<Placement>,
    /// Reading position per document, newest first: key and source offset of the top block.
    pub places: Vec<(String, usize)>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            et: sys_locale::get_locale()
                .unwrap_or_default()
                .starts_with("et"),
            zoom: 1.,
            appearance: Appearance::System,
            dark_default: "Öö".into(),
            default: "Stuudio".into(),
            per_file: BTreeMap::new(),
            custom: vec![],
            outline: true,
            recent: vec![],
            window: None,
            places: vec![],
        }
    }
}
impl Preferences {
    pub fn load() -> Self {
        std::fs::read(data_dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(data_dir())?;
        atomic_write(
            &data_dir().join("settings.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
    pub fn themes(&self) -> Vec<Theme> {
        let mut all = Theme::all();
        // Older profiles can contain an imported copy of a newer preset.
        // Keep local edits and resolve the name identically in the UI and PDF.
        for custom in self.custom.iter().filter(|t| t.validate().is_ok()) {
            if let Some(preset) = all.iter_mut().find(|t| t.name == custom.name) {
                preset.clone_from(custom);
            } else {
                all.push(custom.clone());
            }
        }
        all
    }
    pub fn for_doc(&self, id: &str, dark: bool) -> Theme {
        let mode_key = Self::file_key(id, dark);
        let all = self.themes();
        for name in [
            self.per_file.get(&mode_key),
            self.per_file.get(id),
            Some(if dark {
                &self.dark_default
            } else {
                &self.default
            }),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(t) = all.iter().find(|t| &t.name == name && t.dark() == dark) {
                return t.clone();
            }
        }
        Theme::all().remove(if dark { 2 } else { 1 })
    }
    pub fn place(&self, key: &str) -> Option<usize> {
        self.places.iter().find(|(k, _)| k == key).map(|p| p.1)
    }
    /// Returns whether anything changed.
    pub fn set_place(&mut self, key: &str, at: usize) -> bool {
        if self.place(key).unwrap_or(0) == at {
            return false;
        }
        self.places.retain(|(k, _)| k != key);
        if at > 0 {
            self.places.insert(0, (key.into(), at));
            self.places.truncate(120);
        }
        true
    }
    pub fn remember(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.into());
        self.recent.truncate(8);
    }
    pub fn file_key(id: &str, dark: bool) -> String {
        format!("{}|{id}", if dark { "dark" } else { "light" })
    }
    pub fn unique(&self, name: &str) -> String {
        let all = self.themes();
        if !all.iter().any(|t| t.name == name) {
            return name.into();
        }
        (2..)
            .map(|i| format!("{name} {i}"))
            .find(|s| !all.iter().any(|t| t.name == *s))
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn itk_is_available_without_import_and_keeps_customizations_on_upgrade() {
        let name = "ITK · Seletuskiri";
        let mut prefs = Preferences::default();
        let source = format!("---\npdf-style: \"{name}\"\n---\n\n# Pealkiri");
        let pdf = crate::pdf::Settings::new(&source, &prefs.for_doc("report", false)).unwrap();
        assert!(pdf.report);
        assert_eq!(pdf.style, name);
        let preset = prefs
            .themes()
            .into_iter()
            .find(|t| t.name == pdf.style)
            .unwrap();
        assert_eq!(preset.ink, [24, 40, 58]);
        assert_eq!(
            (preset.width, preset.spacing, preset.leading),
            (760., 14., 1.65)
        );
        prefs
            .per_file
            .insert(Preferences::file_key("report", false), name.into());
        assert!(prefs.for_doc("report", false) == preset);
        let mut edited = preset.clone();
        edited.size = 19.;
        prefs.custom.push(edited.clone());
        assert_eq!(prefs.themes().iter().filter(|t| t.name == name).count(), 1);
        assert!(prefs.for_doc("report", false) == edited);
        prefs.custom.clear();
        assert!(prefs.for_doc("report", false) == preset);
        assert_eq!(prefs.for_doc("other", false).name, "Stuudio");
    }

    #[test]
    fn separate_day_and_night_document_styles() {
        let mut p = Preferences::default();
        p.per_file
            .insert(Preferences::file_key("guide", false), "Stuudio".into());
        p.per_file
            .insert(Preferences::file_key("guide", true), "Öö".into());
        assert_eq!(p.for_doc("guide", false).name, "Stuudio");
        assert_eq!(p.for_doc("guide", true).name, "Öö");
    }
    #[test]
    fn places_and_window_survive_a_settings_roundtrip() {
        let mut p = Preferences::default();
        assert!(p.set_place("a.md", 40));
        assert!(p.set_place("b.md", 7));
        assert!(!p.set_place("a.md", 40));
        assert!(p.set_place("b.md", 0));
        p.window = Some(Placement {
            pos: Some([-1200., 80.]),
            size: [900., 700.],
            maximized: true,
        });
        let back: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!((back.place("a.md"), back.place("b.md")), (Some(40), None));
        assert_eq!(back.window, p.window);
        // Settings written by earlier versions have neither field.
        let old: Preferences = serde_json::from_str(r#"{"et":true}"#).unwrap();
        assert!(old.window.is_none() && old.places.is_empty());
    }
    #[test]
    fn theme_files_roundtrip_and_validate() {
        for t in Theme::all() {
            let imported: Theme =
                serde_json::from_slice(&serde_json::to_vec_pretty(&t).unwrap()).unwrap();
            assert!(t == imported);
            imported.validate().unwrap();
        }
        let mut bad = Theme::all().remove(0);
        bad.width = 0.;
        assert!(bad.validate().is_err());
    }
}
