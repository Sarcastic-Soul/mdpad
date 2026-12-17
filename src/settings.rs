//! User settings, saved as JSON in `~/.config/mdpad/settings.json`.

use std::path::PathBuf;

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};

pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;
pub const ZOOM_STEP: f32 = 0.1;

/// Which of the two chosen themes is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the desktop's light/dark setting.
    System,
    Light,
    Dark,
}

/// Which panes a markdown document shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Editor,
    Split,
    Preview,
}

/// How wide the preview text may get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewWidth {
    /// A column that is easy to read.
    Readable,
    /// Room for wide tables.
    Wide,
    /// The whole pane.
    Full,
}

impl PreviewWidth {
    /// Largest width in pixels at 100% zoom, or `None` for no limit.
    pub fn max_px(self) -> Option<f32> {
        match self {
            Self::Readable => Some(860.),
            Self::Wide => Some(1400.),
            Self::Full => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Theme used when the appearance is light.
    pub light_theme: String,
    /// Theme used when the appearance is dark.
    pub dark_theme: String,
    pub appearance: Appearance,
    /// Text zoom for the editor and the preview. 1.0 is 100%.
    pub zoom: f32,
    /// Base editor font size in pixels, before zoom.
    pub editor_font_size: f32,
    /// Base preview font size in pixels, before zoom.
    pub preview_font_size: f32,
    /// Editor font. Empty means the theme's monospace font.
    pub editor_font_family: String,
    pub markdown_view: ViewMode,
    pub preview_width: PreviewWidth,
    pub soft_wrap: bool,
    pub line_numbers: bool,
    /// Remove spaces at line ends on save (never for markdown, where two
    /// trailing spaces are a line break).
    pub trim_trailing_whitespace: bool,
    /// End files with a newline on save.
    pub ensure_final_newline: bool,
    /// With no files named, open the files that were open last time.
    pub restore_session: bool,
    /// Mark spaces and tabs in the editor.
    pub show_whitespace: bool,
    /// Draw lines at each indent level in the editor.
    pub indent_guides: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            light_theme: "GitHub Light".into(),
            dark_theme: "GitHub Dark".into(),
            appearance: Appearance::System,
            zoom: 1.0,
            editor_font_size: 14.0,
            preview_font_size: 16.0,
            editor_font_family: String::new(),
            markdown_view: ViewMode::Split,
            preview_width: PreviewWidth::Readable,
            soft_wrap: true,
            line_numbers: true,
            trim_trailing_whitespace: false,
            ensure_final_newline: true,
            restore_session: true,
            show_whitespace: false,
            indent_guides: true,
        }
    }
}

impl Global for Settings {}

impl Settings {
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("mdpad").join("settings.json"))
    }

    /// Load from disk, falling back to defaults when the file is missing or
    /// broken. A broken file is kept as `settings.json.bad` so edits are not lost.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(json) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&json) {
            Ok(settings) => settings.clamped(),
            Err(err) => {
                eprintln!("mdpad: ignoring broken {}: {err}", path.display());
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                Self::default()
            }
        }
    }

    fn clamped(mut self) -> Self {
        if !self.zoom.is_finite() {
            self.zoom = 1.0;
        }
        self.zoom = self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.editor_font_size = self.editor_font_size.clamp(6.0, 72.0);
        self.preview_font_size = self.preview_font_size.clamp(6.0, 72.0);
        self
    }

    /// Write to disk through a temporary file, so a crash never leaves half a file.
    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        let result = (|| -> anyhow::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
            std::fs::rename(&tmp, &path)?;
            Ok(())
        })();
        if let Err(err) = result {
            eprintln!("mdpad: could not save settings: {err}");
        }
    }

    /// Change the settings, save them, and redraw every window.
    pub fn update(cx: &mut App, edit: impl FnOnce(&mut Self)) {
        let mut settings = Self::global(cx).clone();
        edit(&mut settings);
        let settings = settings.clamped();
        settings.save();
        cx.set_global(settings);
        cx.refresh_windows();
    }
}
