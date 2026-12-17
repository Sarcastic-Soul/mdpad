//! One mdpad window: a title bar, tabs of open files, and the active file's
//! editor and markdown preview.

use std::path::{Path, PathBuf};

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, ThemeMode, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    clipboard::Clipboard,
    command::{Command, CommandItem, CommandState},
    h_flex,
    input::Position,
    input::{Editor, Enter, Paste, RopeExt as _},
    menu::ContextMenuExt as _,
    menu::DropdownMenu as _,
    notification::Notification,
    resizable::{h_resizable, resizable_panel},
    tab::{Tab, TabBar},
    text::TextView,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::document::{DiskChange, Document, DocumentChanged, language_for, language_label};
use crate::drafts::Draft;
use crate::editing::{self, Edit};
use crate::mermaid::MermaidPlugin;
use crate::settings::{
    Appearance, MAX_ZOOM, MIN_ZOOM, PreviewWidth, Settings, ViewMode, ZOOM_STEP,
};
use crate::state::AppState;
use crate::textfile::{FileFormat, LineEnding, TextFile};
use crate::{actions::*, themes};

mod closing;
mod edit_actions;
mod picker;

use closing::OpenWorkspaces;

pub struct Workspace {
    focus_handle: FocusHandle,
    documents: Vec<Entity<Document>>,
    active: usize,
    /// Set once the window may close without asking about unsaved changes.
    close_confirmed: bool,
    mermaid: MermaidPlugin,
    /// Shared state of the picker dialog (command palette, quick open, ...).
    picker: Entity<CommandState>,
    /// What is typed in the open picker.
    picker_query: SharedString,
    /// Saved settings while the palette previews a theme.
    settings_before_preview: Option<Settings>,
    /// Files of closed tabs, most recent last, for Reopen Closed Tab.
    closed: Vec<PathBuf>,
    /// Hide tabs and status text, and center the text.
    focus_mode: bool,
    _disk_watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// A tab being dragged to a new place.
#[derive(Clone)]
struct DraggedTab {
    index: usize,
    label: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_sm()
            .child(self.label.clone())
    }
}

impl Workspace {
    pub fn new(
        paths: Vec<PathBuf>,
        drafts: Vec<Draft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker = cx.new(|cx| CommandState::new(window, cx));
        let handle = (window.window_handle(), cx.weak_entity());
        cx.default_global::<OpenWorkspaces>().0.push(handle);
        let _subscriptions = vec![cx.observe_window_appearance(window, |_, window, cx| {
            if Settings::global(cx).appearance == Appearance::System {
                themes::apply(Some(window), cx);
            }
        })];

        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.should_close_window(window, cx))
                .unwrap_or(true)
        });

        let mut workspace = Self {
            focus_handle: cx.focus_handle(),
            documents: Vec::new(),
            active: 0,
            close_confirmed: false,
            mermaid: MermaidPlugin::default(),
            picker,
            picker_query: SharedString::default(),
            settings_before_preview: None,
            closed: Vec::new(),
            focus_mode: false,
            _disk_watch: Self::watch_disk(window, cx),
            _subscriptions,
        };
        for path in paths {
            workspace.open_path(path, window, cx);
        }
        // A draft that matches its file adds nothing (a save raced the draft write).
        let drafts: Vec<Draft> = drafts
            .into_iter()
            .filter(|draft| {
                let same = match &draft.path {
                    Some(path) => {
                        crate::textfile::read(path).is_ok_and(|file| file.text == draft.text)
                    }
                    None => draft.text.is_empty(),
                };
                if same {
                    crate::drafts::remove(&draft.id);
                }
                !same
            })
            .collect();
        let recovered = drafts.len();
        for draft in drafts {
            workspace.recover_draft(draft, window, cx);
        }
        if recovered > 0 {
            notify(
                window,
                Notification::warning(format!(
                    "Recovered unsaved changes in {recovered} {} from the last session.",
                    if recovered == 1 { "tab" } else { "tabs" }
                )),
                cx,
            );
        }
        if workspace.documents.is_empty() {
            workspace.new_document(None, TextFile::default(), window, cx);
        }
        workspace.activate(0, window, cx);
        workspace
    }

    fn active_document(&self) -> &Entity<Document> {
        &self.documents[self.active]
    }

    fn update_title(&self, window: &mut Window, cx: &App) {
        let document = self.active_document().read(cx);
        let marker = if document.is_dirty() { "• " } else { "" };
        window.set_window_title(&format!("{marker}{} — mdpad", document.display_name()));
    }

    // MARK: Tabs

    fn new_document(
        &mut self,
        path: Option<PathBuf>,
        TextFile { text, format }: TextFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let document = cx.new(|cx| Document::new(path, text, format, window, cx));
        cx.subscribe_in(
            &document,
            window,
            |this, _, _: &DocumentChanged, window, cx| {
                this.update_title(window, cx);
                cx.notify();
            },
        )
        .detach();
        self.documents.push(document);
        self.documents.len() - 1
    }

    /// Open a file in a tab. Reuses a tab that already has it, or an empty
    /// untitled tab; otherwise adds a new tab.
    fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if let Some(index) = self
            .documents
            .iter()
            .position(|document| document.read(cx).path() == Some(path.as_path()))
        {
            self.activate(index, window, cx);
            return;
        }

        let file = if path.exists() {
            match crate::textfile::read(&path) {
                Ok(file) => file,
                Err(message) => {
                    notify(window, Notification::error(message), cx);
                    return;
                }
            }
        } else {
            // A path that does not exist yet opens empty and is created on save.
            TextFile::default()
        };

        let reuse = self
            .documents
            .get(self.active)
            .filter(|document| document.read(cx).is_blank(cx))
            .cloned();
        let index = match reuse {
            Some(document) => {
                document.update(cx, |document, cx| {
                    document.load(path.clone(), file, window, cx)
                });
                self.active
            }
            None => self.new_document(Some(path.clone()), file, window, cx),
        };
        self.activate(index, window, cx);
        self.restore_position(&path, window, cx);
        if path.exists() {
            AppState::update(cx, |state| state.add_recent(&path));
        }
    }

    /// Open a tab with text that was not saved when mdpad last stopped.
    fn recover_draft(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        let index = match &draft.path {
            Some(path) => {
                self.open_path(path.clone(), window, cx);
                self.documents
                    .iter()
                    .position(|document| document.read(cx).path() == Some(path.as_path()))
            }
            None => None,
        };
        let index = index.unwrap_or_else(|| {
            self.new_document(draft.path.clone(), TextFile::default(), window, cx)
        });
        self.documents[index]
            .clone()
            .update(cx, |document, cx| document.restore_draft(draft, window, cx));
        self.activate(index, window, cx);
    }

    /// Check open files for changes by other programs every 1.5 seconds.
    fn watch_disk(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1500))
                    .await;
                if this
                    .update_in(cx, |this, window, cx| this.check_disk(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            return;
        }
        for document in self.documents.clone() {
            let change = document.update(cx, |document, cx| document.check_disk(window, cx));
            let name = document.read(cx).display_name();
            match change {
                Some(DiskChange::Conflict) => notify(
                    window,
                    Notification::warning(format!(
                        "{name} changed on disk. Your edits are kept; run \"File: Reload\" to load the disk version instead."
                    )),
                    cx,
                ),
                Some(DiskChange::Deleted) => notify(
                    window,
                    Notification::warning(format!(
                        "{name} was deleted or moved. Save to write it again."
                    )),
                    cx,
                ),
                Some(DiskChange::Reloaded) | None => {}
            }
        }
    }

    fn on_reload(&mut self, _: &Reload, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.active_document().clone();
        if let Err(err) = document.update(cx, |document, cx| document.reload(window, cx)) {
            notify(
                window,
                Notification::error(format!("Could not reload: {err}")),
                cx,
            );
        }
    }

    /// Put the caret back where it was when this file was last closed.
    fn restore_position(&self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = AppState::global(cx).positions.get(path).copied() else {
            return;
        };
        let editor = self.active_document().read(cx).editor.clone();
        window.defer(cx, move |window, cx| {
            editor.update(cx, |editor, cx| {
                if (saved.line as usize) < editor.text().lines_len() {
                    editor.set_cursor_position(Position::new(saved.line, saved.column), window, cx);
                }
            });
        });
    }

    /// Move a tab to another place in the tab bar.
    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to || from >= self.documents.len() || to >= self.documents.len() {
            return;
        }
        let active = self.documents[self.active].clone();
        let document = self.documents.remove(from);
        self.documents.insert(to, document);
        self.active = self
            .documents
            .iter()
            .position(|doc| *doc == active)
            .unwrap_or(0);
        cx.notify();
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.documents.len() {
            return;
        }
        self.active = index;
        let document = self.documents[index].clone();
        document.update(cx, |document, cx| {
            if document.view() != ViewMode::Editor {
                document.sync_preview(cx);
            }
        });
        self.focus_document(window, cx);
        self.update_title(window, cx);
        cx.notify();
    }

    fn on_new_tab(&mut self, _: &NewTab, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.new_document(None, TextFile::default(), window, cx);
        self.activate(index, window, cx);
    }

    fn on_next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        let next = (self.active + 1) % self.documents.len();
        self.activate(next, window, cx);
    }

    fn on_previous_tab(&mut self, _: &PreviousTab, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.documents.len();
        self.activate((self.active + count - 1) % count, window, cx);
    }

    /// Alt+1..8 go to that tab, Alt+9 to the last one. A missing tab is ignored.
    fn on_activate_tab(
        &mut self,
        action: &ActivateTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(last) = self.documents.len().checked_sub(1) else {
            return;
        };
        let index = if action.0 == usize::MAX {
            last
        } else {
            action.0
        };
        if index <= last {
            self.activate(index, window, cx);
        }
    }

    // MARK: Files

    fn on_open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            _ = this.update_in(cx, |this, window, cx| {
                for path in paths {
                    this.open_path(path, window, cx);
                }
            });
        })
        .detach();
    }

    fn on_save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .active_document()
            .read(cx)
            .path()
            .map(Path::to_path_buf);
        match path {
            Some(path) => self.save_active_to(path, window, cx),
            None => self.on_save_as(&SaveAs, window, cx),
        }
    }

    fn on_save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.active_document().clone();
        let path = self.prompt_save_path(&document, cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            _ = this.update_in(cx, |this, window, cx| {
                this.save_document_to(&document, path, window, cx);
            });
        })
        .detach();
    }

    fn on_save_all(&mut self, _: &SaveAll, window: &mut Window, cx: &mut Context<Self>) {
        for document in self.documents.clone() {
            let path = document.read(cx).path().map(Path::to_path_buf);
            if let Some(path) = path
                && document.read(cx).is_dirty()
            {
                self.save_document_to(&document, path, window, cx);
            }
        }
    }

    /// Ask where to save a document, starting in its folder.
    fn prompt_save_path(
        &self,
        document: &Entity<Document>,
        cx: &mut App,
    ) -> futures::channel::oneshot::Receiver<anyhow::Result<Option<PathBuf>>> {
        let document = document.read(cx);
        let directory = document
            .path()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = if document.path().is_some() {
            document.display_name()
        } else {
            "Untitled.md".into()
        };
        cx.prompt_for_new_path(&directory, Some(&suggested))
    }

    fn save_active_to(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.active_document().clone();
        self.save_document_to(&document, path, window, cx);
    }

    /// Write a document to `path`. Shows an error and returns false if it fails.
    fn save_document_to(
        &mut self,
        document: &Entity<Document>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let result = document.update(cx, |document, cx| {
            document.write_to(path.clone(), window, cx)
        });
        match result {
            Err(err) => {
                notify(
                    window,
                    Notification::error(format!("Could not save {}: {err}", path.display())),
                    cx,
                );
                return false;
            }
            Ok(Some(note)) => notify(window, Notification::warning(note), cx),
            Ok(None) => {}
        }
        AppState::update(cx, |state| state.add_recent(&path));
        self.update_title(window, cx);
        cx.notify();
        true
    }

    fn on_copy_tab_path(&mut self, action: &CopyTabPath, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self
            .documents
            .get(action.0)
            .and_then(|doc| doc.read(cx).path())
        {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
        }
    }

    fn on_show_tab_in_files(
        &mut self,
        action: &ShowTabInFiles,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self
            .documents
            .get(action.0)
            .and_then(|doc| doc.read(cx).path())
        {
            cx.reveal_path(path);
        }
    }

    /// Scroll the preview so the given 0-based source line is in view.
    fn scroll_preview_to_line(&self, line: u32, cx: &mut App) {
        self.active_document()
            .update(cx, |document, cx| document.reveal_line(line, cx));
    }

    /// A task box clicked in the preview: change `[ ]` / `[x]` in the text.
    fn on_toggle_task(&mut self, action: &ToggleTask, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_document().read(cx).editor.clone();
        let text = editor.read(cx).value().to_string();
        let marker = action.marker.clone();
        let is_marker = text
            .get(marker.clone())
            .is_some_and(|found| matches!(found, "[ ]" | "[x]" | "[X]"));
        if !is_marker {
            return;
        }
        let new_marker = if action.checked { "[x]" } else { "[ ]" };
        editor.update(cx, |editor, cx| {
            let position = editor.cursor_position();
            editor.set_selected_range(marker, cx);
            editor.replace(new_marker, window, cx);
            editor.set_cursor_position(position, window, cx);
        });
    }

    /// A link clicked in the preview. Web links open in the browser, `#name`
    /// jumps to a heading, and links to text files open in a tab.
    fn on_open_link(&mut self, action: &OpenLink, window: &mut Window, cx: &mut Context<Self>) {
        let url = action.0.as_ref();
        if url.contains("://") || url.starts_with("mailto:") {
            cx.open_url(url);
            return;
        }
        let (target, anchor) = match url.split_once('#') {
            Some((target, anchor)) => (target, Some(anchor.to_string())),
            None => (url, None),
        };
        if !target.is_empty() {
            let base = self
                .active_document()
                .read(cx)
                .path()
                .and_then(Path::parent)
                .map(Path::to_path_buf);
            let raw = target.replace("%20", " ");
            let path = match raw.strip_prefix("~/") {
                Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
                None => match &base {
                    Some(base) if Path::new(&raw).is_relative() => base.join(&raw),
                    _ => PathBuf::from(&raw),
                },
            };
            if !path.exists() {
                notify(
                    window,
                    Notification::warning(format!("Link target not found: {}", path.display())),
                    cx,
                );
                return;
            }
            if path.is_dir() || !is_text_file(&path) {
                cx.open_with_system(&path);
                return;
            }
            self.open_path(path, window, cx);
        }
        if let Some(anchor) = anchor {
            let document = self.active_document().read(cx);
            let text = document.editor.read(cx).value().to_string();
            let anchor = anchor.to_lowercase();
            if let Some(heading) = editing::headings(&text)
                .into_iter()
                .find(|heading| editing::slug(&heading.title) == anchor)
            {
                let line = heading.line;
                if self.active_document().read(cx).view() != ViewMode::Preview {
                    self.go_to(line, 0, window, cx);
                }
                // The preview of a just-opened file renders on the next frame.
                let document = self.active_document().clone();
                window.defer(cx, move |_, cx| {
                    document.update(cx, |document, cx| document.reveal_line(line, cx));
                });
            }
        }
    }

    fn on_drop_paths(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths.paths().iter().filter(|path| path.is_file()) {
            self.open_path(path.clone(), window, cx);
        }
    }

    fn on_new_window(&mut self, _: &NewWindow, _: &mut Window, cx: &mut Context<Self>) {
        crate::open_window(Vec::new(), Vec::new(), cx);
    }

    // MARK: View

    fn set_zoom(zoom: f32, cx: &mut App) {
        Settings::update(cx, |settings| settings.zoom = (zoom * 10.).round() / 10.);
    }

    fn on_zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        Self::set_zoom((Settings::global(cx).zoom + ZOOM_STEP).min(MAX_ZOOM), cx);
    }

    fn on_zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        Self::set_zoom((Settings::global(cx).zoom - ZOOM_STEP).max(MIN_ZOOM), cx);
    }

    fn on_zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        Self::set_zoom(1.0, cx);
    }

    /// Change the active tab's view. New markdown tabs start in the last
    /// markdown view used; JSON tabs always start as the raw file.
    fn set_view(&mut self, view: ViewMode, window: &mut Window, cx: &mut Context<Self>) {
        let is_markdown = self.active_document().update(cx, |document, cx| {
            document.set_view(view, cx);
            document.is_markdown()
        });
        if is_markdown {
            Settings::update(cx, |settings| settings.markdown_view = view);
        }
        self.focus_document(window, cx);
        cx.notify();
    }

    /// Focus the editor, or the window itself when only the preview shows, so
    /// key bindings keep working.
    fn focus_document(&self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.active_document().clone();
        let workspace_focus = self.focus_handle.clone();
        window.defer(cx, move |window, cx| {
            let document = document.read(cx);
            let focus = if document.view() == ViewMode::Preview {
                workspace_focus
            } else {
                document.editor.read(cx).focus_handle(cx)
            };
            focus.focus(window, cx);
        });
    }

    fn on_show_editor(&mut self, _: &ShowEditor, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view(ViewMode::Editor, window, cx);
    }

    fn on_show_split(&mut self, _: &ShowSplit, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view(ViewMode::Split, window, cx);
    }

    fn on_show_preview(&mut self, _: &ShowPreview, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view(ViewMode::Preview, window, cx);
    }

    fn set_preview_width(&mut self, width: PreviewWidth, cx: &mut Context<Self>) {
        Settings::update(cx, |settings| settings.preview_width = width);
    }

    fn on_preview_width_readable(
        &mut self,
        _: &PreviewWidthReadable,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_preview_width(PreviewWidth::Readable, cx);
    }

    fn on_preview_width_wide(
        &mut self,
        _: &PreviewWidthWide,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_preview_width(PreviewWidth::Wide, cx);
    }

    fn on_preview_width_full(
        &mut self,
        _: &PreviewWidthFull,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_preview_width(PreviewWidth::Full, cx);
    }

    fn on_toggle_soft_wrap(
        &mut self,
        _: &ToggleSoftWrap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wrap = !Settings::global(cx).soft_wrap;
        Settings::update(cx, |settings| settings.soft_wrap = wrap);
        for document in self.documents.clone() {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.set_soft_wrap(wrap, window, cx));
        }
    }

    /// Change how the active file is written on save.
    fn change_format(&mut self, change: impl FnOnce(&mut FileFormat), cx: &mut Context<Self>) {
        let document = self.active_document().clone();
        document.update(cx, |document, cx| {
            let mut format = document.format();
            change(&mut format);
            document.set_format(format, cx);
        });
    }

    fn on_use_lf(&mut self, _: &UseLfLineEndings, _: &mut Window, cx: &mut Context<Self>) {
        self.change_format(|format| format.line_ending = LineEnding::Lf, cx);
    }

    fn on_use_crlf(&mut self, _: &UseCrlfLineEndings, _: &mut Window, cx: &mut Context<Self>) {
        self.change_format(|format| format.line_ending = LineEnding::Crlf, cx);
    }

    fn on_use_utf8(&mut self, _: &UseUtf8, _: &mut Window, cx: &mut Context<Self>) {
        self.change_format(
            |format| {
                format.encoding = encoding_rs::UTF_8;
                format.bom = false;
            },
            cx,
        );
    }

    fn on_toggle_whitespace(
        &mut self,
        _: &ToggleWhitespace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = !Settings::global(cx).show_whitespace;
        Settings::update(cx, |settings| settings.show_whitespace = show);
        for document in self.documents.clone() {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |editor, cx| {
                editor.set_show_whitespaces(show, window, cx)
            });
        }
    }

    fn on_toggle_indent_guides(
        &mut self,
        _: &ToggleIndentGuides,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = !Settings::global(cx).indent_guides;
        Settings::update(cx, |settings| settings.indent_guides = show);
        for document in self.documents.clone() {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.set_indent_guides(show, window, cx));
        }
    }

    /// Focus mode: no tabs or status text, and the text in a centered column.
    fn on_toggle_focus_mode(
        &mut self,
        _: &ToggleFocusMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_mode = !self.focus_mode;
        self.focus_document(window, cx);
        cx.notify();
    }

    fn on_toggle_line_numbers(
        &mut self,
        _: &ToggleLineNumbers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = !Settings::global(cx).line_numbers;
        Settings::update(cx, |settings| settings.line_numbers = show);
        for document in self.documents.clone() {
            let editor = document.read(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.set_line_number(show, window, cx));
        }
    }

    fn on_toggle_fullscreen(
        &mut self,
        _: &ToggleFullscreen,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.toggle_fullscreen();
    }

    // MARK: Themes

    fn set_appearance(appearance: Appearance, window: &mut Window, cx: &mut App) {
        Settings::update(cx, |settings| settings.appearance = appearance);
        themes::apply(Some(window), cx);
    }

    fn on_follow_system(
        &mut self,
        _: &FollowSystemAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Self::set_appearance(Appearance::System, window, cx);
    }

    fn on_light_mode(&mut self, _: &LightAppearance, window: &mut Window, cx: &mut Context<Self>) {
        Self::set_appearance(Appearance::Light, window, cx);
    }

    fn on_dark_mode(&mut self, _: &DarkAppearance, window: &mut Window, cx: &mut Context<Self>) {
        Self::set_appearance(Appearance::Dark, window, cx);
    }

    /// Use the theme for its mode. If the window is showing the other mode,
    /// switch to this theme's mode so the choice is visible.
    fn on_set_theme(&mut self, action: &SetTheme, window: &mut Window, cx: &mut Context<Self>) {
        // A palette preview may have changed the in-memory settings; start from the saved ones.
        if let Some(saved) = self.settings_before_preview.take() {
            cx.set_global(saved);
        }
        let (settings, switched) = settings_with_theme(Settings::global(cx), &action.0, window, cx);
        Settings::update(cx, |current| *current = settings);
        themes::apply(Some(window), cx);
        if switched {
            notify(
                window,
                Notification::info(
                    "Switched light/dark to match this theme. Run \"Appearance: Follow System\" to go back.",
                ),
                cx,
            );
        }
    }

    // MARK: Render

    fn render_title_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let settings = Settings::global(cx);
        let muted = cx.theme().muted_foreground;
        let document = self.active_document().read(cx);
        let position = document.editor.read(cx).cursor_position();
        let folder = document
            .path()
            .and_then(|path| path.parent())
            .map(tilde_path);
        let view = document.view();
        let preview_width = settings.preview_width;
        let close_target = self.focus_handle.clone();
        let palette_target = self.focus_handle.clone();
        let menu_target = self.focus_handle.clone();

        TitleBar::new()
            .on_close_window(move |_, window, cx| {
                close_target.dispatch_action(&CloseWindow, window, cx);
            })
            // Left: commands and, for files with a preview, the view selector.
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("commands")
                            .label("Commands")
                            .ghost()
                            .xsmall()
                            .on_click(move |_, window, cx| {
                                palette_target.dispatch_action(&CommandPalette, window, cx)
                            }),
                    )
                    .when_some(document.preview_kind(), |this, kind| {
                        this.child(
                            Button::new("view-mode")
                                .label(view_label(view))
                                .ghost()
                                .xsmall()
                                .dropdown_caret(true)
                                .dropdown_menu(move |menu, _, _| {
                                    menu.action_context(menu_target.clone())
                                        .menu_with_check(
                                            "Edit",
                                            view == ViewMode::Editor,
                                            Box::new(ShowEditor),
                                        )
                                        .when(kind.has_split(), |menu| {
                                            menu.menu_with_check(
                                                "Split",
                                                view == ViewMode::Split,
                                                Box::new(ShowSplit),
                                            )
                                        })
                                        .menu_with_check(
                                            "Preview",
                                            view == ViewMode::Preview,
                                            Box::new(ShowPreview),
                                        )
                                        .separator()
                                        .menu_with_check(
                                            "Width: Readable",
                                            preview_width == PreviewWidth::Readable,
                                            Box::new(PreviewWidthReadable),
                                        )
                                        .menu_with_check(
                                            "Width: Wide",
                                            preview_width == PreviewWidth::Wide,
                                            Box::new(PreviewWidthWide),
                                        )
                                        .menu_with_check(
                                            "Width: Full",
                                            preview_width == PreviewWidth::Full,
                                            Box::new(PreviewWidthFull),
                                        )
                                }),
                        )
                    }),
            )
            // Middle: file name, unsaved marker, folder.
            .child(
                h_flex()
                    .flex_1()
                    .justify_center()
                    .gap_2()
                    .overflow_hidden()
                    .text_sm()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{}{}",
                        if document.is_dirty() { "• " } else { "" },
                        document.display_name()
                    )))
                    .when_some(folder, |this, folder| {
                        this.child(div().text_xs().text_color(muted).truncate().child(folder))
                    }),
            )
            // Right: cursor, language, zoom.
            .child(
                h_flex()
                    .when(self.focus_mode, |this| this.invisible())
                    .gap_3()
                    .pr_2()
                    .text_xs()
                    .text_color(muted)
                    .when(document.is_markdown(), |this| {
                        let words = document.words();
                        // About 230 words a minute.
                        let minutes = words.div_ceil(230).max(1);
                        this.child(format!(
                            "{words} {} · {minutes} min read",
                            if words == 1 { "word" } else { "words" }
                        ))
                    })
                    .child(format!(
                        "Ln {}, Col {}",
                        position.line + 1,
                        position.character + 1
                    ))
                    .when_some(document.format().label(), |this, label| this.child(label))
                    .child(language_label(document.path()))
                    .when((settings.zoom - 1.0).abs() > f32::EPSILON, |this| {
                        this.child(format!("{:.0}%", settings.zoom * 100.))
                    }),
            )
    }

    /// Tabs, shown only when more than one file is open (like GNOME Text Editor).
    fn render_tabs(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        if self.documents.len() < 2 {
            return None;
        }
        let labels = tab_labels(&self.documents, cx);
        Some(
            TabBar::new("tabs")
                .selected_index(self.active)
                .on_click(cx.listener(|this, index: &usize, window, cx| {
                    this.activate(*index, window, cx);
                }))
                .children(self.documents.iter().enumerate().zip(labels).map(
                    |((index, document), (name, folder))| {
                        let document = document.read(cx);
                        let has_path = document.path().is_some();
                        let label: SharedString =
                            format!("{}{}", if document.is_dirty() { "• " } else { "" }, name)
                                .into();
                        let menu_target = self.focus_handle.clone();
                        let drag_label = label.clone();
                        let content = h_flex()
                            .id(("tab-content", index))
                            .gap_1()
                            .child(label)
                            .when_some(folder, |this, folder| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(folder),
                                )
                            })
                            .context_menu(move |menu, _, _| {
                                let menu = menu
                                    .action_context(menu_target.clone())
                                    .menu("Close", Box::new(CloseTabAt(index)))
                                    .menu("Close Others", Box::new(CloseOtherTabs(index)))
                                    .menu("Close to the Right", Box::new(CloseTabsToRight(index)))
                                    .menu("Reopen Closed Tab", Box::new(ReopenClosedTab));
                                if has_path {
                                    menu.separator()
                                        .menu("Copy Path", Box::new(CopyTabPath(index)))
                                        .menu("Show in Files", Box::new(ShowTabInFiles(index)))
                                } else {
                                    menu
                                }
                            });
                        Tab::new()
                            .child(content)
                            .suffix(
                                Button::new(("close-tab", index))
                                    .label("×")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_tab(index, window, cx);
                                    })),
                            )
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(index, window, cx);
                                }),
                            )
                            .on_drag(
                                DraggedTab {
                                    index,
                                    label: drag_label,
                                },
                                |drag, _, _, cx| cx.new(|_| drag.clone()),
                            )
                            .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().accent))
                            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                                this.move_tab(drag.index, index, cx);
                            }))
                    },
                )),
        )
    }

    fn render_document(&self, cx: &Context<Self>) -> impl IntoElement {
        let settings = Settings::global(cx);
        let theme = cx.theme();
        let document = self.active_document().read(cx);
        let editor_font = if settings.editor_font_family.is_empty() {
            theme.mono_font_family.clone()
        } else {
            settings.editor_font_family.clone().into()
        };
        let zoom = settings.zoom;

        let focus_mode = self.focus_mode;
        let editor = div()
            .id("editor")
            .size_full()
            .flex()
            .justify_center()
            .child(
                // Font and size go on the editor itself: it sets the theme's
                // mono font and size, which win over the parent's text style.
                Editor::new(&document.editor)
                    .font_family(editor_font)
                    .text_size(px(settings.editor_font_size * zoom))
                    .h(relative(1.))
                    .w_full()
                    .when(focus_mode, |this| this.max_w(px(760. * zoom)).pt_6())
                    .p_0()
                    .border_0(),
            );

        let base_dir = document
            .path()
            .and_then(|path| path.parent().map(Path::to_path_buf));
        let preview = div()
            .id("preview")
            .size_full()
            .flex()
            .justify_center()
            .child(
                TextView::new(&document.preview)
                    .image_source(move |uri| resolve_image(uri, base_dir.as_deref()))
                    .plugin(self.mermaid.clone())
                    .code_block_actions(|code_block, _, _| {
                        Clipboard::new("copy").value(code_block.code())
                    })
                    .on_link_click({
                        let target = self.focus_handle.clone();
                        move |url, event, window, cx| {
                            if !event.is_right_click() {
                                target.dispatch_action(&OpenLink(url.clone()), window, cx);
                            }
                        }
                    })
                    .on_task_toggle({
                        let target = self.focus_handle.clone();
                        move |event, window, cx| {
                            let action = ToggleTask {
                                marker: event.marker_range(),
                                checked: event.checked(),
                            };
                            target.dispatch_action(&action, window, cx);
                        }
                    })
                    .text_size(px(settings.preview_font_size * zoom))
                    .w_full()
                    .when_some(settings.preview_width.max_px(), |this, width| {
                        this.max_w(px(width * zoom))
                    })
                    .px_6()
                    .py_4()
                    .scrollable(true)
                    .selectable(true),
            );

        div()
            .flex_1()
            .overflow_hidden()
            .map(|this| match document.view() {
                ViewMode::Editor => this.child(editor),
                ViewMode::Preview => this.child(preview),
                ViewMode::Split => this.child(
                    h_resizable("split")
                        .child(resizable_panel().child(editor))
                        .child(resizable_panel().child(preview)),
                ),
            })
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("workspace")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(Self::on_open))
            .on_action(cx.listener(Self::on_save))
            .on_action(cx.listener(Self::on_save_as))
            .on_action(cx.listener(Self::on_save_all))
            .on_action(cx.listener(Self::on_reload))
            .on_action(cx.listener(Self::on_close_tab_at))
            .on_action(cx.listener(Self::on_close_other_tabs))
            .on_action(cx.listener(Self::on_close_tabs_to_right))
            .on_action(cx.listener(Self::on_reopen_closed_tab))
            .on_action(cx.listener(Self::on_copy_tab_path))
            .on_action(cx.listener(Self::on_show_tab_in_files))
            .on_action(cx.listener(Self::on_go_to_line))
            .on_action(cx.listener(Self::on_jump_to_heading))
            .on_action(cx.listener(Self::on_quick_open))
            .on_action(cx.listener(Self::on_open_recent))
            .on_action(cx.listener(Self::on_toggle_task))
            .on_action(cx.listener(Self::on_open_link))
            .on_action(cx.listener(Self::on_new_tab))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_next_tab))
            .on_action(cx.listener(Self::on_previous_tab))
            .on_action(cx.listener(Self::on_activate_tab))
            .on_action(cx.listener(Self::on_new_window))
            .on_action(cx.listener(Self::on_close_window))
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_zoom_reset))
            .on_action(cx.listener(Self::on_show_editor))
            .on_action(cx.listener(Self::on_show_split))
            .on_action(cx.listener(Self::on_show_preview))
            .on_action(cx.listener(Self::on_preview_width_readable))
            .on_action(cx.listener(Self::on_preview_width_wide))
            .on_action(cx.listener(Self::on_preview_width_full))
            .on_action(cx.listener(Self::on_toggle_soft_wrap))
            .on_action(cx.listener(Self::on_toggle_line_numbers))
            .on_action(cx.listener(Self::on_toggle_fullscreen))
            .on_action(cx.listener(Self::on_follow_system))
            .on_action(cx.listener(Self::on_light_mode))
            .on_action(cx.listener(Self::on_dark_mode))
            .on_action(cx.listener(Self::on_set_theme))
            .on_action(cx.listener(Self::on_command_palette))
            .capture_action(cx.listener(Self::on_enter_capture))
            .capture_action(cx.listener(Self::on_paste_capture))
            .on_action(cx.listener(Self::on_toggle_bold))
            .on_action(cx.listener(Self::on_toggle_italic))
            .on_action(cx.listener(Self::on_toggle_inline_code))
            .on_action(cx.listener(Self::on_insert_link))
            .on_action(cx.listener(Self::on_duplicate_line))
            .on_action(cx.listener(Self::on_delete_line))
            .on_action(cx.listener(Self::on_select_line))
            .on_action(cx.listener(Self::on_move_line_up))
            .on_action(cx.listener(Self::on_move_line_down))
            .on_action(cx.listener(Self::on_toggle_comment))
            .on_action(cx.listener(Self::on_select_next))
            .on_drop(cx.listener(Self::on_drop_paths))
            .on_action(cx.listener(Self::on_toggle_whitespace))
            .on_action(cx.listener(Self::on_use_lf))
            .on_action(cx.listener(Self::on_use_crlf))
            .on_action(cx.listener(Self::on_use_utf8))
            .on_action(cx.listener(Self::on_toggle_indent_guides))
            .on_action(cx.listener(Self::on_toggle_focus_mode))
            .on_action(cx.listener(Self::on_choose_editor_font))
            .on_action(cx.listener(Self::on_choose_theme))
            .child(self.render_title_bar(cx))
            .when(!self.focus_mode, |this| this.children(self.render_tabs(cx)))
            .child(self.render_document(cx))
    }
}

/// Files sent by a later `mdpad` launch: open them as tabs in the most
/// recently used window, or open a new window when no files were named.
pub fn open_from_another_launch(paths: Vec<PathBuf>, cx: &mut App) {
    let windows = cx
        .try_global::<OpenWorkspaces>()
        .map(|open| open.0.clone())
        .unwrap_or_default();
    let target = cx
        .window_stack()
        .unwrap_or_default()
        .into_iter()
        .find_map(|handle| windows.iter().find(|(open, _)| *open == handle).cloned())
        .or_else(|| {
            windows
                .iter()
                .rev()
                .find(|(_, workspace)| workspace.upgrade().is_some())
                .cloned()
        });
    match target {
        Some((handle, workspace)) if !paths.is_empty() => {
            _ = handle.update(cx, |_, window, cx| {
                _ = workspace.update(cx, |this, cx| {
                    for path in paths {
                        this.open_path(path, window, cx);
                    }
                });
                window.activate_window();
            });
        }
        _ => crate::open_window(paths, Vec::new(), cx),
    }
}

/// `settings` with the named theme chosen, and whether light/dark had to
/// switch so the theme shows in this window.
fn settings_with_theme(
    settings: &Settings,
    name: &SharedString,
    window: &Window,
    cx: &App,
) -> (Settings, bool) {
    let mut settings = settings.clone();
    let is_dark = themes::theme_names(ThemeMode::Dark, cx).contains(name);
    let switch_mode = themes::effective_mode(Some(window), cx).is_dark() != is_dark;
    if is_dark {
        settings.dark_theme = name.to_string();
    } else {
        settings.light_theme = name.to_string();
    }
    if switch_mode {
        settings.appearance = if is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
    }
    (settings, switch_mode)
}

/// Tab names. Files with the same name also show their folder.
fn tab_labels(documents: &[Entity<Document>], cx: &App) -> Vec<(String, Option<String>)> {
    let names: Vec<String> = documents
        .iter()
        .map(|doc| doc.read(cx).display_name())
        .collect();
    documents
        .iter()
        .zip(&names)
        .map(|(document, name)| {
            let shared = names.iter().filter(|other| *other == name).count() > 1;
            let folder = document
                .read(cx)
                .path()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .filter(|_| shared)
                .map(|folder| folder.to_string_lossy().to_string());
            (name.clone(), folder)
        })
        .collect()
}

/// Whether a linked file should open in a tab rather than another app:
/// known text extensions, or no extension and no NUL byte in its start.
/// Show a notification once the window has finished its current update.
/// Pushing one while the window is still being built would panic.
fn notify(window: &mut Window, note: impl Into<Notification>, cx: &mut App) {
    let note = note.into();
    window.defer(cx, move |window, cx| window.push_notification(note, cx));
}

fn is_text_file(path: &Path) -> bool {
    const TEXT: &[&str] = &[
        "md", "markdown", "mdown", "mkd", "mdx", "txt", "text", "rs", "toml", "json", "yaml",
        "yml", "py", "js", "ts", "tsx", "jsx", "sh", "c", "h", "cpp", "go", "java", "html", "css",
        "xml", "csv", "tsv", "ini", "cfg", "conf", "log", "lua", "rb", "sql",
    ];
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) => TEXT.contains(&ext.to_ascii_lowercase().as_str()),
        None => std::fs::read(path)
            .map(|bytes| !bytes.iter().take(4096).any(|byte| *byte == 0))
            .unwrap_or(false),
    }
}

fn view_label(view: ViewMode) -> &'static str {
    match view {
        ViewMode::Editor => "Edit",
        ViewMode::Split => "Split",
        ViewMode::Preview => "Preview",
    }
}

/// Where a markdown image comes from: the web, an inline `data:` URL, or a
/// file. Relative paths are taken from the document's folder.
fn resolve_image(uri: &SharedUri, base_dir: Option<&Path>) -> ImageSource {
    let url = uri.as_ref();
    if url.starts_with("http://") || url.starts_with("https://") {
        return ImageSource::from(uri.clone());
    }
    if url.starts_with("data:") {
        if let Some(image) = data_url_image(url) {
            return ImageSource::from(image);
        }
        return ImageSource::from(uri.clone());
    }
    let raw = url.strip_prefix("file://").unwrap_or(url);
    let raw = raw.replace("%20", " ");
    let path = if let Some(rest) = raw.strip_prefix("~/") {
        dirs::home_dir().unwrap_or_default().join(rest)
    } else {
        let path = PathBuf::from(&raw);
        match base_dir {
            Some(dir) if path.is_relative() => dir.join(path),
            _ => path,
        }
    };
    ImageSource::from(path)
}

fn data_url_image(url: &str) -> Option<std::sync::Arc<Image>> {
    let data_url = data_url::DataUrl::process(url).ok()?;
    let mime = data_url.mime_type();
    let format = ImageFormat::from_mime_type(&format!("{}/{}", mime.type_, mime.subtype))?;
    let (bytes, _) = data_url.decode_to_vec().ok()?;
    Some(std::sync::Arc::new(Image::from_bytes(format, bytes)))
}

/// A folder path with the home folder shown as `~`.
fn tilde_path(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
