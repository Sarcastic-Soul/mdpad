//! Lists shown in a dialog where you type to filter and press Enter: the
//! command palette, go to line, jump to heading, quick open and recent files.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::IndexPath;

use super::*;
use crate::state::AppState;

/// Code run on the workspace when an item is chosen or highlighted.
pub(super) type Run = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// One row in a picker.
#[derive(Clone, Default)]
pub(super) struct PickerItem {
    pub label: SharedString,
    /// Muted text on the right, such as a folder.
    pub detail: Option<SharedString>,
    pub checked: bool,
    /// Dispatched to the workspace when chosen. Also shows its key binding.
    pub action: Option<Rc<dyn Action>>,
    /// Run when chosen (instead of, or after, `action`).
    pub run: Option<Run>,
    /// Run when the row is highlighted, for live previews.
    pub preview: Option<Run>,
}

impl PickerItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            ..Default::default()
        }
    }

    pub fn action(mut self, action: impl Action) -> Self {
        self.action = Some(Rc::new(action));
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn run(
        mut self,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        self.run = Some(Rc::new(run));
        self
    }

    pub fn preview(
        mut self,
        preview: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        self.preview = Some(Rc::new(preview));
        self
    }
}

pub(super) struct Picker {
    pub placeholder: SharedString,
    pub items: Vec<PickerItem>,
    /// Filter rows by the typed text. Off for pickers that read the text
    /// themselves (go to line).
    pub filterable: bool,
    /// Row highlighted when the picker opens.
    pub selected: usize,
    /// Run when the picker closes without a choice (Esc, click outside).
    pub on_dismiss: Option<Run>,
}

impl Picker {
    pub fn new(placeholder: impl Into<SharedString>, items: Vec<PickerItem>) -> Self {
        Self {
            placeholder: placeholder.into(),
            items,
            filterable: true,
            selected: 0,
            on_dismiss: None,
        }
    }
}

impl Workspace {
    pub(super) fn open_picker(
        &mut self,
        picker: Picker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Picker {
            placeholder,
            items,
            filterable,
            selected,
            on_dismiss,
        } = picker;
        let items = Rc::new(items);
        self.picker_query = SharedString::default();
        let state = self.picker.clone();
        state.update(cx, |state, cx| state.set_query("", window, cx));

        let workspace = cx.weak_entity();
        let target = self.focus_handle.clone();
        // Set when an item is chosen, so closing does not also count as a dismiss.
        let chosen = Rc::new(Cell::new(false));
        let first_render = Rc::new(Cell::new(true));

        let rows: Vec<CommandItem> = items
            .iter()
            .map(|item| {
                let mut row = CommandItem::new()
                    .label(item.label.clone())
                    .checked(item.checked);
                if let Some(action) = &item.action {
                    row = row.action(action.boxed_clone());
                }
                if let Some(detail) = item.detail.clone() {
                    let label = item.label.clone();
                    row = row.keywords([detail.clone()]).child(move |_, cx| {
                        h_flex()
                            .w_full()
                            .gap_3()
                            .justify_between()
                            .overflow_hidden()
                            .child(div().flex_shrink_0().child(label.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(detail.clone()),
                            )
                    });
                }
                row
            })
            .collect();

        window.open_dialog(cx, move |dialog, window, cx| {
            if first_render.replace(false) {
                let state = state.clone();
                window.defer(cx, move |window, cx| {
                    state.update(cx, |state, cx| {
                        state.set_selected_index(
                            Some(IndexPath::default().row(selected)),
                            window,
                            cx,
                        );
                    });
                    state.read(cx).focus_handle(cx).focus(window, cx);
                });
            }
            let on_close = {
                let workspace = workspace.clone();
                let on_dismiss = on_dismiss.clone();
                let chosen = chosen.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if chosen.get() {
                        return;
                    }
                    if let Some(dismiss) = on_dismiss.clone() {
                        _ = workspace.update(cx, |this, cx| dismiss(this, window, cx));
                    }
                }
            };
            let state = state.clone();
            let rows = rows.clone();
            let items = items.clone();
            let workspace = workspace.clone();
            let target = target.clone();
            let chosen = chosen.clone();
            let placeholder = placeholder.clone();
            let on_dismiss = on_dismiss.clone();
            dialog
                .close_button(false)
                .p_0()
                // The dialog has a 6rem minimum height; a short list (one
                // match) would leave a blank strip under it.
                .min_h_0()
                .w(px(600.))
                .on_close(on_close)
                .content(move |content, _, cx| {
                    let on_select = {
                        let items = items.clone();
                        let workspace = workspace.clone();
                        move |index: IndexPath, window: &mut Window, cx: &mut App| {
                            let preview =
                                items.get(index.row).and_then(|item| item.preview.clone());
                            _ = workspace.update(cx, |this, cx| match preview {
                                Some(preview) => preview(this, window, cx),
                                // Moved off the previewing rows: show the saved settings again.
                                None => this.end_theme_preview(window, cx),
                            });
                        }
                    };
                    let on_confirm = {
                        let items = items.clone();
                        let workspace = workspace.clone();
                        let target = target.clone();
                        let chosen = chosen.clone();
                        move |index: IndexPath, window: &mut Window, cx: &mut App| {
                            let Some(item) = items.get(index.row).cloned() else {
                                return;
                            };
                            chosen.set(true);
                            window.close_dialog(cx);
                            // Undo any preview first; the chosen item applies its own change.
                            _ = workspace.update(cx, |this, cx| this.end_theme_preview(window, cx));
                            if let Some(action) = &item.action {
                                target.dispatch_action(action.as_ref(), window, cx);
                            }
                            if let Some(run) = item.run {
                                _ = workspace.update(cx, |this, cx| run(this, window, cx));
                            }
                        }
                    };
                    let on_query = {
                        let workspace = workspace.clone();
                        move |query: &str, _: &mut Window, cx: &mut App| {
                            let query = SharedString::from(query.to_string());
                            _ = workspace.update(cx, |this, _| this.picker_query = query);
                        }
                    };
                    let on_cancel = {
                        let workspace = workspace.clone();
                        let on_dismiss = on_dismiss.clone();
                        let chosen = chosen.clone();
                        move |window: &mut Window, cx: &mut App| {
                            if let Some(dismiss) = on_dismiss.clone() {
                                if !chosen.replace(true) {
                                    _ = workspace.update(cx, |this, cx| dismiss(this, window, cx));
                                }
                            }
                        }
                    };
                    content.child(
                        Command::new(&state)
                            .bordered(false)
                            .rounded(cx.theme().radius_lg)
                            .placeholder(placeholder.clone())
                            .max_h(px(440.))
                            .filterable(filterable)
                            .items(rows.clone())
                            .on_select(on_select)
                            .on_confirm(on_confirm)
                            .on_query(on_query)
                            .on_cancel(on_cancel),
                    )
                })
        });
    }

    // MARK: Command palette

    fn palette_items(&self, cx: &App) -> Vec<PickerItem> {
        let settings = Settings::global(cx);
        let document = self.active_document().read(cx);
        let view = document.view();
        let format = document.format();
        let command = |label: &str, action: Box<dyn Action>, checked: bool| PickerItem {
            label: label.to_string().into(),
            action: Some(Rc::from(action)),
            checked,
            ..Default::default()
        };
        let mut items = vec![
            command("File: Open…", Box::new(Open), false),
            command("File: Quick Open…", Box::new(QuickOpen), false),
            command("File: Open Recent…", Box::new(OpenRecent), false),
            command("File: Save", Box::new(Save), false),
            command("File: Save As…", Box::new(SaveAs), false),
            command("File: Save All", Box::new(SaveAll), false),
            command("Tab: New", Box::new(NewTab), false),
            command("Tab: Close", Box::new(CloseTab), false),
            command("Tab: Reopen Closed", Box::new(ReopenClosedTab), false),
            command("Tab: Next", Box::new(NextTab), false),
            command("Tab: Previous", Box::new(PreviousTab), false),
            command("Window: New", Box::new(NewWindow), false),
            command("Window: Close", Box::new(CloseWindow), false),
            command("Go: Line…", Box::new(GoToLine), false),
            command("Edit: Duplicate Line", Box::new(DuplicateLine), false),
            command("Edit: Delete Line", Box::new(DeleteLine), false),
            command("Edit: Select Line", Box::new(SelectLine), false),
            command("Edit: Move Line Up", Box::new(MoveLineUp), false),
            command("Edit: Move Line Down", Box::new(MoveLineDown), false),
            command("Edit: Toggle Comment", Box::new(ToggleComment), false),
            command(
                "Edit: Select Next Occurrence",
                Box::new(SelectNextOccurrence),
                false,
            ),
            command("View: Zoom In", Box::new(ZoomIn), false),
            command("View: Zoom Out", Box::new(ZoomOut), false),
            command("View: Reset Zoom", Box::new(ZoomReset), false),
            command(
                "View: Toggle Word Wrap",
                Box::new(ToggleSoftWrap),
                settings.soft_wrap,
            ),
            command(
                "View: Toggle Line Numbers",
                Box::new(ToggleLineNumbers),
                settings.line_numbers,
            ),
            command("View: Toggle Fullscreen", Box::new(ToggleFullscreen), false),
            command(
                "View: Toggle Focus Mode",
                Box::new(ToggleFocusMode),
                self.focus_mode,
            ),
            command(
                "View: Show Whitespace",
                Box::new(ToggleWhitespace),
                settings.show_whitespace,
            ),
            command(
                "View: Indent Guides",
                Box::new(ToggleIndentGuides),
                settings.indent_guides,
            ),
            command("View: Editor Font…", Box::new(ChooseEditorFont), false),
            command("File: Reload from Disk", Box::new(Reload), false),
            command(
                "File: Line Endings LF (Linux, macOS)",
                Box::new(UseLfLineEndings),
                format.line_ending == LineEnding::Lf,
            ),
            command(
                "File: Line Endings CRLF (Windows)",
                Box::new(UseCrlfLineEndings),
                format.line_ending == LineEnding::Crlf,
            ),
            command(
                "File: Save as UTF-8",
                Box::new(UseUtf8),
                format.encoding == encoding_rs::UTF_8 && !format.bom,
            ),
        ];
        if document.is_markdown() {
            items.extend([
                command("Go: Heading…", Box::new(JumpToHeading), false),
                command("Markdown: Bold", Box::new(ToggleBold), false),
                command("Markdown: Italic", Box::new(ToggleItalic), false),
                command("Markdown: Inline Code", Box::new(ToggleInlineCode), false),
                command("Markdown: Insert Link", Box::new(InsertLink), false),
            ]);
        }
        if let Some(kind) = document.preview_kind() {
            let name = kind.label();
            items.push(command(
                &format!("{name}: Edit"),
                Box::new(ShowEditor),
                view == ViewMode::Editor,
            ));
            if kind.has_split() {
                items.push(command(
                    &format!("{name}: Split"),
                    Box::new(ShowSplit),
                    view == ViewMode::Split,
                ));
            }
            items.push(command(
                &format!("{name}: Preview"),
                Box::new(ShowPreview),
                view == ViewMode::Preview,
            ));
            items.extend([
                command(
                    "Preview: Width Readable",
                    Box::new(PreviewWidthReadable),
                    settings.preview_width == PreviewWidth::Readable,
                ),
                command(
                    "Preview: Width Wide",
                    Box::new(PreviewWidthWide),
                    settings.preview_width == PreviewWidth::Wide,
                ),
                command(
                    "Preview: Width Full",
                    Box::new(PreviewWidthFull),
                    settings.preview_width == PreviewWidth::Full,
                ),
            ]);
        }
        items.extend([
            command(
                "Appearance: Follow System",
                Box::new(FollowSystemAppearance),
                settings.appearance == Appearance::System,
            ),
            command(
                "Appearance: Light",
                Box::new(LightAppearance),
                settings.appearance == Appearance::Light,
            ),
            command(
                "Appearance: Dark",
                Box::new(DarkAppearance),
                settings.appearance == Appearance::Dark,
            ),
        ]);
        items.extend([
            command("Appearance: Theme…", Box::new(ChooseTheme), false),
            command("App: Quit", Box::new(Quit), false),
        ]);
        items
    }

    pub(super) fn on_command_palette(
        &mut self,
        _: &CommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.palette_items(cx);
        let picker = Picker::new("Type a command…", items);
        self.open_picker(picker, window, cx);
    }

    /// Theme picker. Highlighting a theme shows it; Enter keeps it, Esc goes back.
    pub(super) fn on_choose_theme(
        &mut self,
        _: &ChooseTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = Settings::global(cx);
        let mode = themes::effective_mode(Some(window), cx);
        let mut items = Vec::new();
        for (theme_mode, current) in [
            (ThemeMode::Light, &settings.light_theme),
            (ThemeMode::Dark, &settings.dark_theme),
        ] {
            let kind = if theme_mode.is_dark() {
                "dark"
            } else {
                "light"
            };
            for name in themes::theme_names(theme_mode, cx) {
                let checked = name.as_ref() == current.as_str() && mode == theme_mode;
                let preview_name = name.clone();
                items.push(
                    PickerItem::new(name.clone())
                        .detail(kind)
                        .action(SetTheme(name))
                        .checked(checked)
                        .preview(move |this, window, cx| {
                            this.preview_theme(&preview_name, window, cx);
                        }),
                );
            }
        }
        let selected = items.iter().position(|item| item.checked).unwrap_or(0);
        let mut picker = Picker::new("Theme…", items);
        picker.selected = selected;
        picker.on_dismiss = Some(Rc::new(|this, window, cx| {
            this.end_theme_preview(window, cx)
        }));
        self.open_picker(picker, window, cx);
    }

    /// Show a theme without saving it. The saved settings come back on dismiss.
    fn preview_theme(&mut self, name: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.saved_settings(cx);
        let (preview, _) = settings_with_theme(&saved, name, window, cx);
        cx.set_global(preview);
        themes::apply(Some(window), cx);
    }

    /// The settings as saved, kept aside while a picker previews changes.
    fn saved_settings(&mut self, cx: &App) -> Settings {
        self.settings_before_preview
            .get_or_insert_with(|| Settings::global(cx).clone())
            .clone()
    }

    /// Editor font picker. Highlighting a font shows it; Enter keeps it.
    pub(super) fn on_choose_editor_font(
        &mut self,
        _: &ChooseEditorFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = Settings::global(cx).editor_font_family.clone();
        let mut names = cx.text_system().all_font_names();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        // Fonts that are probably monospaced first: they suit code and tables.
        const MONO_HINTS: &[&str] = &[
            "mono",
            "code",
            "courier",
            "consol",
            "menlo",
            "hack",
            "iosevka",
            "fira",
            "jetbrains",
            "cascadia",
            "inconsolata",
            "terminus",
            "fixed",
            "sf mono",
            "source code",
        ];
        let is_mono = |name: &str| {
            let name = name.to_lowercase();
            MONO_HINTS.iter().any(|hint| name.contains(hint))
        };
        let (mono, other): (Vec<String>, Vec<String>) = names
            .into_iter()
            .filter(|name| !name.starts_with('.'))
            .partition(|name| is_mono(name));
        let font_item = |family: String, label: String, detail: &str| {
            let chosen = family.clone();
            let shown = family.clone();
            let mut item = PickerItem::new(label);
            if !detail.is_empty() {
                item = item.detail(detail.to_string());
            }
            item.checked(family == current)
                .preview(move |this, _, cx| {
                    let mut preview = this.saved_settings(cx);
                    preview.editor_font_family = shown.clone();
                    cx.set_global(preview);
                    cx.notify();
                })
                .run(move |_, _, cx| {
                    let family = chosen.clone();
                    Settings::update(cx, |settings| settings.editor_font_family = family);
                    cx.notify();
                })
        };
        let mut items = vec![font_item(
            String::new(),
            "Theme default".into(),
            "monospace",
        )];
        items.extend(
            mono.into_iter()
                .map(|name| font_item(name.clone(), name, "monospace")),
        );
        items.extend(
            other
                .into_iter()
                .map(|name| font_item(name.clone(), name, "")),
        );
        let selected = items.iter().position(|item| item.checked).unwrap_or(0);
        let mut picker = Picker::new("Editor font…", items);
        picker.selected = selected;
        picker.on_dismiss = Some(Rc::new(|this, window, cx| {
            this.end_theme_preview(window, cx)
        }));
        self.open_picker(picker, window, cx);
    }

    /// Restore the settings from before a preview (theme or font).
    pub(super) fn end_theme_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(saved) = self.settings_before_preview.take() {
            cx.set_global(saved);
            themes::apply(Some(window), cx);
            cx.notify();
        }
    }

    // MARK: Go to line and heading

    pub(super) fn on_go_to_line(
        &mut self,
        _: &GoToLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self
            .active_document()
            .read(cx)
            .editor
            .read(cx)
            .text()
            .lines_len();
        let item = PickerItem::new(format!(
            "Go to line (1–{lines}). Type a number, or line:column"
        ))
        .run(|this, window, cx| {
            if let Some((line, column)) = editing::parse_line_column(&this.picker_query) {
                this.go_to(line, column, window, cx);
            }
        });
        let mut picker = Picker::new("Line number, or line:column", vec![item]);
        picker.filterable = false;
        self.open_picker(picker, window, cx);
    }

    /// Move the caret to a 0-based line and column, showing the editor.
    pub(super) fn go_to(
        &mut self,
        line: u32,
        column: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = self.active_document().clone();
        if document.read(cx).view() == ViewMode::Preview {
            let split = document
                .read(cx)
                .preview_kind()
                .is_some_and(|kind| kind.has_split());
            let view = if split {
                ViewMode::Split
            } else {
                ViewMode::Editor
            };
            document.update(cx, |document, cx| document.set_view(view, cx));
        }
        let editor = document.read(cx).editor.clone();
        window.defer(cx, move |window, cx| {
            editor.update(cx, |editor, cx| {
                let last = editor.text().lines_len().saturating_sub(1) as u32;
                let position = Position::new(line.min(last), column);
                editor.set_cursor_position(position, window, cx);
            });
        });
        cx.notify();
    }

    pub(super) fn on_jump_to_heading(
        &mut self,
        _: &JumpToHeading,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = self.active_document().read(cx);
        if !document.is_markdown() {
            return;
        }
        let text = document.editor.read(cx).value().to_string();
        let caret_line = document.editor.read(cx).cursor_position().line;
        let headings = editing::headings(&text);
        if headings.is_empty() {
            notify(window, Notification::info("No headings in this file."), cx);
            return;
        }
        // Highlight the heading the caret is under.
        let selected = headings
            .iter()
            .rposition(|heading| heading.line <= caret_line)
            .unwrap_or(0);
        let items = headings
            .into_iter()
            .map(|heading| {
                let indent = "    ".repeat(heading.level - 1);
                let line = heading.line;
                PickerItem::new(format!("{indent}{}", heading.title))
                    .detail(format!("H{} · line {}", heading.level, line + 1))
                    .run(move |this, window, cx| {
                        // In preview-only view, scroll the preview and leave the view as it is.
                        if this.active_document().read(cx).view() != ViewMode::Preview {
                            this.go_to(line, 0, window, cx);
                        }
                        this.scroll_preview_to_line(line, cx);
                    })
            })
            .collect();
        let mut picker = Picker::new("Jump to heading…", items);
        picker.selected = selected;
        self.open_picker(picker, window, cx);
    }

    // MARK: Files

    pub(super) fn on_quick_open(
        &mut self,
        _: &QuickOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self
            .active_document()
            .read(cx)
            .path()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let files = list_files(&folder);
        if files.is_empty() {
            notify(window, Notification::info("No files in this folder."), cx);
            return;
        }
        let items = files
            .into_iter()
            .map(|path| {
                let relative = path.strip_prefix(&folder).unwrap_or(&path);
                let name = relative
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default();
                let parent = relative
                    .parent()
                    .map(|parent| parent.display().to_string())
                    .filter(|parent| !parent.is_empty());
                let mut item = PickerItem::new(name);
                if let Some(parent) = parent {
                    item = item.detail(parent);
                }
                item.run(move |this, window, cx| this.open_path(path.clone(), window, cx))
            })
            .collect();
        let placeholder = format!("Open a file in {}…", tilde_path(&folder));
        self.open_picker(Picker::new(placeholder, items), window, cx);
    }

    pub(super) fn on_open_recent(
        &mut self,
        _: &OpenRecent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items: Vec<PickerItem> = AppState::global(cx)
            .recent
            .iter()
            .filter(|path| path.is_file())
            .map(|path| {
                let path = path.clone();
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default();
                let folder = path.parent().map(tilde_path).unwrap_or_default();
                PickerItem::new(name)
                    .detail(folder)
                    .run(move |this, window, cx| this.open_path(path.clone(), window, cx))
            })
            .collect();
        if items.is_empty() {
            notify(window, Notification::info("No recent files yet."), cx);
            return;
        }
        self.open_picker(Picker::new("Open a recent file…", items), window, cx);
    }
}

/// Files under `folder` for quick open: up to 4 levels deep, skipping hidden
/// folders and build output, at most 5000 files.
fn list_files(folder: &Path) -> Vec<PathBuf> {
    const SKIP: &[&str] = &[
        "target",
        "node_modules",
        "__pycache__",
        "dist",
        "build",
        "venv",
    ];
    const MAX_FILES: usize = 5000;
    const MAX_DEPTH: usize = 4;
    let mut files = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth + 1 < MAX_DEPTH && !SKIP.contains(&name.as_ref()) {
                    stack.push((entry.path(), depth + 1));
                }
            } else if kind.is_file() || kind.is_symlink() {
                files.push(entry.path());
                if files.len() >= MAX_FILES {
                    return files;
                }
            }
        }
    }
    // Files near the top first, then by name.
    files.sort_by(|a, b| {
        let depth = |path: &Path| path.components().count();
        depth(a).cmp(&depth(b)).then_with(|| a.cmp(b))
    });
    files
}
