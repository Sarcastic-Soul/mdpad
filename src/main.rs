//! mdpad: a small, fast text editor with a markdown preview.

mod actions;
mod csv;
mod document;
mod drafts;
mod editing;
mod instance;
mod json;
mod mermaid;
mod settings;
mod state;
mod textfile;
mod themes;
mod workspace;

use std::path::PathBuf;

use futures::StreamExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::settings::Settings;
use crate::state::AppState;
use crate::workspace::Workspace;

const USAGE: &str = "\
Usage: mdpad [OPTIONS] [FILE]...

Open files in mdpad. If mdpad is already running, the files open as tabs in
its window.

Options:
  -n, --new-instance  Start a separate mdpad, even if one is running
  -h, --help          Show this help
";

/// Open a window with one tab per path (plus recovered drafts), or one empty tab.
pub fn open_window(paths: Vec<PathBuf>, drafts: Vec<drafts::Draft>, cx: &mut App) {
    let saved = AppState::global(cx).window;
    let size = saved
        .map(|saved| size(px(saved.width.max(420.)), px(saved.height.max(280.))))
        .unwrap_or_else(|| size(px(1100.), px(760.)));
    let centered = WindowBounds::centered(None, size, cx);
    let bounds = match saved {
        Some(saved) if saved.maximized => WindowBounds::Maximized(centered.get_bounds()),
        _ => centered,
    };
    let options = WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(gpui_kit::size(px(420.), px(280.))),
        app_id: Some("mdpad".into()),
        // We draw our own title bar (file name, window buttons) on Linux.
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        #[cfg(target_os = "linux")]
        window_background: WindowBackgroundAppearance::Opaque,
        ..TitleBar::window_options()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        let workspace = cx.new(|cx| Workspace::new(paths, drafts, window, cx));
        themes::apply(Some(window), cx);
        workspace
    })
    .detach_and_log_err(cx);
}

fn main() {
    let mut new_instance = false;
    let mut paths = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("-h" | "--help") => {
                print!("{USAGE}");
                return;
            }
            Some("-n" | "--new-instance") => new_instance = true,
            Some(flag) if flag.starts_with('-') && flag != "-" => {
                eprintln!("mdpad: unknown option {flag}\n\n{USAGE}");
                std::process::exit(2);
            }
            _ => {
                let path = PathBuf::from(arg);
                paths.push(std::path::absolute(&path).unwrap_or(path));
            }
        }
    }

    // Hand the files to a running mdpad, if there is one.
    if !new_instance && instance::forward(&paths) {
        return;
    }
    let incoming = if new_instance {
        None
    } else {
        instance::listen()
    };
    // Drafts are left only when mdpad stopped without closing its tabs. A
    // separate instance must not take the running one's drafts.
    let drafts = if incoming.is_some() {
        drafts::left_over()
    } else {
        Vec::new()
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            // Lets the preview load images from the web.
            match reqwest_client::ReqwestClient::user_agent("mdpad") {
                Ok(client) => cx.set_http_client(std::sync::Arc::new(client)),
                Err(err) => eprintln!("mdpad: web images disabled: {err}"),
            }
            cx.set_global(Settings::load());
            cx.set_global(AppState::load());
            themes::init(cx);
            themes::apply(None, cx);
            actions::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    instance::cleanup();
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);

            if let Some(mut incoming) = incoming {
                cx.spawn(async move |cx| {
                    while let Some(paths) = incoming.next().await {
                        _ = cx.update(|cx| workspace::open_from_another_launch(paths, cx));
                    }
                })
                .detach();
            }

            // With no files named, open the files from last time.
            let mut paths = paths;
            if paths.is_empty() && Settings::global(cx).restore_session {
                let state = AppState::global(cx);
                let mut session: Vec<PathBuf> = state
                    .session
                    .iter()
                    .filter(|path| path.is_file())
                    .cloned()
                    .collect();
                // Open the active one last, so it is the selected tab.
                let active = state.session.get(state.session_active).cloned();
                if let Some(active) = active
                    && let Some(index) = session.iter().position(|path| *path == active)
                {
                    let active = session.remove(index);
                    session.push(active);
                }
                paths = session;
            }
            open_window(paths, drafts, cx);
        });
}
