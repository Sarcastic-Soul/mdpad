//! Built-in color themes and light/dark switching.

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;

use crate::settings::{Appearance, Settings};

/// Theme files compiled into the binary. Each file holds one or more themes.
const THEME_FILES: &[(&str, &str)] = &[
    ("github", include_str!("../themes/github.json")),
    ("catppuccin", include_str!("../themes/catppuccin.json")),
    ("gruvbox", include_str!("../themes/gruvbox.json")),
    ("everforest", include_str!("../themes/everforest.json")),
    ("tokyonight", include_str!("../themes/tokyonight.json")),
    ("solarized", include_str!("../themes/solarized.json")),
    ("ayu", include_str!("../themes/ayu.json")),
    ("flexoki", include_str!("../themes/flexoki.json")),
    (
        "macos-classic",
        include_str!("../themes/macos-classic.json"),
    ),
];

/// Register the built-in themes. Call after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    for (name, content) in THEME_FILES {
        if let Err(err) = registry.load_themes_from_str(content) {
            eprintln!("mdpad: could not load theme file {name}: {err}");
        }
    }
}

/// Names of all registered themes of one mode, sorted.
pub fn theme_names(mode: ThemeMode, cx: &App) -> Vec<SharedString> {
    let mut names: Vec<SharedString> = ThemeRegistry::global(cx)
        .themes()
        .values()
        .filter(|theme| theme.mode == mode)
        .map(|theme| theme.name.clone())
        .collect();
    names.sort();
    names
}

/// The light/dark mode the app should use right now.
pub fn effective_mode(window: Option<&Window>, cx: &App) -> ThemeMode {
    match Settings::global(cx).appearance {
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
        Appearance::System => window
            .map(|window| window.appearance())
            .unwrap_or_else(|| cx.window_appearance())
            .into(),
    }
}

/// Apply the chosen light and dark themes and pick one for the current mode.
pub fn apply(window: Option<&Window>, cx: &mut App) {
    let settings = Settings::global(cx).clone();
    let registry = ThemeRegistry::global(cx);
    let light = registry
        .themes()
        .get(&SharedString::from(settings.light_theme))
        .cloned();
    let dark = registry
        .themes()
        .get(&SharedString::from(settings.dark_theme))
        .cloned();
    let mode = effective_mode(window, cx);

    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
    Theme::change(mode, None, cx);
}
