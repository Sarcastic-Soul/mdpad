//! One open file: its text, editor, markdown preview, and view mode.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui_kit::component::{
    input::{EditorState, InputEvent, TabSize},
    text::TextViewState,
};
use gpui_kit::*;

use crate::settings::{Settings, ViewMode};
use crate::textfile::{FileFormat, TextFile};

/// Wait this long after the last keystroke before re-rendering the preview.
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(120);

/// Wait this long after the last keystroke before writing a draft.
const DRAFT_DELAY: Duration = Duration::from_secs(2);

const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd", "mdx"];

/// What the preview pane shows for a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Markdown,
    /// Formatted JSON.
    Json,
    /// A table; the field separator (`,` for CSV, tab for TSV).
    Table(char),
}

impl PreviewKind {
    /// Name used in the command palette.
    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Json => "JSON",
            Self::Table(_) => "Table",
        }
    }

    /// Only markdown has a split view: the other previews have different
    /// lines from the file, so side by side adds little.
    pub fn has_split(self) -> bool {
        self == Self::Markdown
    }
}

/// Something about the document changed that the window shows (name, unsaved marker).
pub struct DocumentChanged;

/// What [`Document::check_disk`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskChange {
    /// Changed on disk with no unsaved edits here: the new text was loaded.
    Reloaded,
    /// Changed on disk while there are unsaved edits here; nothing was loaded.
    Conflict,
    Deleted,
}

pub struct Document {
    path: Option<PathBuf>,
    /// Text as last loaded or saved, to tell whether there are unsaved edits.
    saved_text: String,
    /// Encoding and line ending to save in, and the ones last loaded or saved.
    format: FileFormat,
    saved_format: FileFormat,
    dirty: bool,
    pub editor: Entity<EditorState>,
    pub preview: Entity<TextViewState>,
    view: ViewMode,
    preview_task: Option<Task<()>>,
    /// Word count of the text, kept up to date for markdown files.
    words: usize,
    /// Caret line the preview last followed.
    followed_line: Option<u32>,
    /// Modification time of the file when we last read or wrote it.
    disk_mtime: Option<SystemTime>,
    /// Id of this tab's draft (see [`crate::drafts`]).
    draft_id: String,
    draft_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DocumentChanged> for Document {}

impl Document {
    pub fn new(
        path: Option<PathBuf>,
        text: String,
        format: FileFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = Settings::global(cx).clone();
        let language = language_for(path.as_deref());
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(language)
                .line_number(settings.line_numbers)
                .soft_wrap(settings.soft_wrap)
                .tab_size(TabSize {
                    tab_size: 4,
                    ..Default::default()
                })
                .searchable(true)
                .indent_guides(settings.indent_guides)
                .default_value(text.clone());
            editor.set_show_whitespaces(settings.show_whitespace, window, cx);
            editor
        });
        let preview = cx.new(|cx| TextViewState::markdown("", cx));
        let _subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::on_editor_event),
            // The preview follows the caret in split view.
            cx.observe(&editor, |this, _, cx| this.follow_caret(cx)),
        ];
        let words = crate::editing::word_count(&text);
        let disk_mtime = path_mtime(path.as_deref());

        let mut document = Self {
            path,
            saved_text: text,
            format,
            saved_format: format,
            dirty: false,
            editor,
            preview,
            view: ViewMode::Editor,
            preview_task: None,
            words,
            followed_line: None,
            disk_mtime,
            draft_id: crate::drafts::new_id(),
            draft_task: None,
            _subscriptions,
        };
        document.view = document.initial_view(cx);
        document.sync_preview(cx);
        document
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn format(&self) -> FileFormat {
        self.format
    }

    /// Save in a different encoding or line ending from now on. Counts as an
    /// unsaved change until saved.
    pub fn set_format(&mut self, format: FileFormat, cx: &mut Context<Self>) {
        self.format = format;
        self.update_dirty(cx);
        self.schedule_draft(cx);
        cx.notify();
    }

    /// Recompute the unsaved marker; tell the window when it changes.
    fn update_dirty(&mut self, cx: &mut Context<Self>) {
        let dirty = self.format != self.saved_format
            || self.editor.read(cx).value() != self.saved_text.as_str();
        if dirty != self.dirty {
            self.dirty = dirty;
            cx.emit(DocumentChanged);
        }
    }

    /// An empty, never-saved document that can be replaced by an opened file.
    pub fn is_blank(&self, cx: &App) -> bool {
        self.path.is_none() && !self.dirty && self.editor.read(cx).value().is_empty()
    }

    pub fn is_markdown(&self) -> bool {
        self.preview_kind() == Some(PreviewKind::Markdown)
    }

    /// The kind of preview this file has, from its extension; `None` for
    /// files that are editor only.
    pub fn preview_kind(&self) -> Option<PreviewKind> {
        let Some(path) = &self.path else {
            return Some(PreviewKind::Markdown);
        };
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            ext if MARKDOWN_EXTENSIONS.contains(&ext) => Some(PreviewKind::Markdown),
            "json" => Some(PreviewKind::Json),
            "csv" => Some(PreviewKind::Table(',')),
            "tsv" => Some(PreviewKind::Table('\t')),
            _ => None,
        }
    }

    /// Markdown opens in the last view used; other files open as the raw file.
    fn initial_view(&self, cx: &App) -> ViewMode {
        if self.is_markdown() {
            Settings::global(cx).markdown_view
        } else {
            ViewMode::Editor
        }
    }

    /// The view mode actually shown: files without a preview are always
    /// editor only, and so are files without a split view that were left in
    /// split (a markdown file saved under a new extension).
    pub fn view(&self) -> ViewMode {
        match self.preview_kind() {
            None => ViewMode::Editor,
            Some(kind) if self.view == ViewMode::Split && !kind.has_split() => ViewMode::Editor,
            Some(_) => self.view,
        }
    }

    /// Change the view. Asking a file without a split view for one does nothing.
    pub fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        let no_split = self.preview_kind().is_some_and(|kind| !kind.has_split());
        if view == ViewMode::Split && no_split {
            return;
        }
        if self.view != view {
            self.view = view;
            if view != ViewMode::Editor {
                self.sync_preview(cx);
            }
            cx.notify();
        }
    }

    pub fn words(&self) -> usize {
        self.words
    }

    /// In split view, scroll the preview to the caret's line when it moves.
    fn follow_caret(&mut self, cx: &mut Context<Self>) {
        if self.view() != ViewMode::Split {
            self.followed_line = None;
            return;
        }
        let line = self.editor.read(cx).cursor_position().line;
        if self.followed_line != Some(line) {
            self.followed_line = Some(line);
            self.reveal_line(line, cx);
        }
    }

    /// Scroll the preview so the 0-based source line is in view.
    ///
    /// The line is found in the markdown source and mapped to the rendered
    /// text, which has no markers, fences or table pipes, so its line count is
    /// different. A line that renders nothing (blank, fence, table divider)
    /// maps to the next rendered text after it.
    pub fn reveal_line(&self, line: u32, cx: &mut Context<Self>) {
        self.preview.update(cx, |preview, cx| {
            let text = preview.rendered_text();
            let source = text.source();
            let start = crate::editing::line_offset(source, line);
            let offset = text
                .range_for_source(start..source.len())
                .map_or(text.len(), |range| range.start);
            _ = preview.reveal_range(offset..offset, cx);
        });
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }

    fn on_editor_event(
        &mut self,
        _: &Entity<EditorState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.update_dirty(cx);
        self.schedule_draft(cx);
        if self.is_markdown() {
            self.words = crate::editing::word_count(&self.editor.read(cx).value());
        }
        if self.view() != ViewMode::Editor {
            self.schedule_preview(cx);
        }
        cx.notify();
    }

    /// Re-render the preview shortly after typing stops.
    fn schedule_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREVIEW_DEBOUNCE).await;
            _ = this.update(cx, |this, cx| this.sync_preview(cx));
        }));
    }

    pub fn sync_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_task = None;
        let Some(kind) = self.preview_kind() else {
            return;
        };
        let text = self.editor.read(cx).value();
        let generated = match kind {
            PreviewKind::Markdown => None,
            PreviewKind::Json => Some(crate::json::preview_markdown(&text)),
            PreviewKind::Table(separator) => Some(crate::csv::preview_markdown(&text, separator)),
        };
        if let Some(markdown) = generated {
            self.preview
                .update(cx, |preview, cx| preview.set_text(&markdown, cx));
            return;
        }
        self.preview
            .update(cx, |preview, cx| preview.set_text(&text, cx));
        // A changed block count makes the preview list jump to the top; bring
        // back the part being edited.
        if self.view() == ViewMode::Split {
            let line = self.editor.read(cx).cursor_position().line;
            self.reveal_line(line, cx);
        }
    }

    /// Keep unsaved text in a draft file a moment after typing stops, and
    /// drop the draft once there is nothing unsaved.
    fn schedule_draft(&mut self, cx: &mut Context<Self>) {
        if !self.dirty {
            self.draft_task = None;
            crate::drafts::remove(&self.draft_id);
            return;
        }
        self.draft_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DRAFT_DELAY).await;
            let Ok((id, path, text)) = this.update(cx, |this, cx| {
                (
                    this.draft_id.clone(),
                    this.path.clone(),
                    this.editor.read(cx).value().to_string(),
                )
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move { crate::drafts::save(&id, path, text) })
                .await;
        }));
    }

    /// Forget this tab's draft (after it is saved, or closed on purpose).
    pub fn discard_draft(&mut self) {
        self.draft_task = None;
        crate::drafts::remove(&self.draft_id);
    }

    /// Take over a draft left by an earlier run: its text replaces the
    /// editor's, marked unsaved.
    pub fn restore_draft(
        &mut self,
        draft: crate::drafts::Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.draft_id = draft.id;
        self.editor
            .update(cx, |editor, cx| editor.set_value(draft.text, window, cx));
        self.dirty = self.format != self.saved_format
            || self.editor.read(cx).value() != self.saved_text.as_str();
        self.words = crate::editing::word_count(&self.editor.read(cx).value());
        self.sync_preview(cx);
        cx.emit(DocumentChanged);
        cx.notify();
    }

    /// Look for changes to the file made by other programs.
    pub fn check_disk(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<DiskChange> {
        let path = self.path.clone()?;
        let mtime = path_mtime(Some(&path));
        if mtime == self.disk_mtime {
            return None;
        }
        let was_there = self.disk_mtime.is_some();
        self.disk_mtime = mtime;
        if mtime.is_none() {
            if !was_there {
                return None;
            }
            // Keep the text, and ask before closing, since the file is gone.
            self.dirty = true;
            cx.emit(DocumentChanged);
            return Some(DiskChange::Deleted);
        }
        if self.dirty {
            return Some(DiskChange::Conflict);
        }
        let Ok(file) = crate::textfile::read(&path) else {
            return None;
        };
        if file.text == self.saved_text && file.format == self.saved_format {
            return None;
        }
        self.replace_text_keeping_caret(file, window, cx);
        Some(DiskChange::Reloaded)
    }

    /// Load the file again, dropping unsaved edits.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let file = crate::textfile::read(&path)?;
        self.disk_mtime = path_mtime(Some(&path));
        self.replace_text_keeping_caret(file, window, cx);
        self.discard_draft();
        Ok(())
    }

    fn replace_text_keeping_caret(
        &mut self,
        TextFile { text, format }: TextFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.format = format;
        self.saved_format = format;
        self.saved_text = text.clone();
        self.dirty = false;
        self.words = crate::editing::word_count(&text);
        self.editor.update(cx, |editor, cx| {
            let position = editor.cursor_position();
            let scroll = editor.scroll_offset();
            editor.set_value(text, window, cx);
            editor.set_cursor_position(position, window, cx);
            editor.set_scroll_offset(scroll, cx);
        });
        if self.view() != ViewMode::Editor {
            self.sync_preview(cx);
        }
        cx.emit(DocumentChanged);
        cx.notify();
    }

    /// Replace the contents with a file read from disk.
    pub fn load(
        &mut self,
        path: PathBuf,
        TextFile { text, format }: TextFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = language_for(Some(&path));
        self.format = format;
        self.saved_format = format;
        self.disk_mtime = path_mtime(Some(&path));
        self.path = Some(path);
        self.words = crate::editing::word_count(&text);
        self.saved_text = text.clone();
        self.dirty = false;
        self.view = self.initial_view(cx);
        self.editor.update(cx, |editor, cx| {
            editor.set_highlighter(language, cx);
            editor.set_value(text, window, cx);
        });
        self.sync_preview(cx);
        cx.emit(DocumentChanged);
        cx.notify();
    }

    /// Save to `path`, which becomes the document's file. Returns a note for
    /// the user when the text could not be stored in the file's encoding and
    /// was saved as UTF-8 instead.
    pub fn write_to(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Option<String>> {
        self.clean_before_save(&path, window, cx);
        let text = self.editor.read(cx).value().to_string();
        let mut note = None;
        let bytes = match crate::textfile::encode(&text, &self.format) {
            Some(bytes) => bytes,
            None => {
                note = Some(format!(
                    "Some characters cannot be stored in {}, so the file was saved as UTF-8.",
                    self.format.encoding.name()
                ));
                self.format = FileFormat {
                    line_ending: self.format.line_ending,
                    ..FileFormat::default()
                };
                crate::textfile::encode(&text, &self.format).expect("UTF-8 stores any text")
            }
        };
        write_atomic(&path, &bytes)?;
        let language_changed = language_for(self.path.as_deref()) != language_for(Some(&path));
        self.path = Some(path.clone());
        self.disk_mtime = path_mtime(Some(&path));
        self.saved_text = text;
        self.saved_format = self.format;
        self.dirty = false;
        self.discard_draft();
        if language_changed {
            let language = language_for(Some(&path));
            self.editor
                .update(cx, |editor, cx| editor.set_highlighter(language, cx));
        }
        if self.view() != ViewMode::Editor {
            self.sync_preview(cx);
        }
        cx.emit(DocumentChanged);
        cx.notify();
        Ok(note)
    }
}

impl Document {
    /// Apply the save cleanup settings to the editor text, as one undoable
    /// edit, keeping the caret where it was.
    fn clean_before_save(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let settings = Settings::global(cx);
        let is_markdown = MARKDOWN_EXTENSIONS.contains(&language_for(Some(path)).as_str());
        let trim = settings.trim_trailing_whitespace && !is_markdown;
        let final_newline = settings.ensure_final_newline;
        let text = self.editor.read(cx).value().to_string();
        let cleaned = crate::editing::clean_for_save(&text, trim, final_newline);
        if cleaned == text {
            return;
        }
        self.editor.update(cx, |editor, cx| {
            let position = editor.cursor_position();
            let scroll = editor.scroll_offset();
            editor.set_selected_range(0..text.len(), cx);
            editor.replace(cleaned, window, cx);
            editor.set_cursor_position(position, window, cx);
            editor.set_scroll_offset(scroll, cx);
        });
    }
}

fn path_mtime(path: Option<&Path>) -> Option<SystemTime> {
    std::fs::metadata(path?)
        .and_then(|meta| meta.modified())
        .ok()
}

/// The syntect language token for a file: its extension, or plain text.
pub fn language_for(path: Option<&Path>) -> String {
    match path {
        None => "md".into(),
        Some(path) => path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "text".into()),
    }
}

pub fn language_label(path: Option<&Path>) -> String {
    match language_for(path).as_str() {
        "md" | "markdown" | "mdown" | "mkd" | "mdx" => "Markdown".into(),
        "text" | "txt" => "Plain Text".into(),
        other => other.to_uppercase(),
    }
}

/// Write through a temporary file in the same folder, then rename over the
/// target, so a crash mid-save never leaves a half-written file. A symlink is
/// followed, so the link stays a link and its target gets the new text.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = match dir {
        Some(dir) => dir.join(format!(".{name}.mdpad-tmp")),
        None => PathBuf::from(format!(".{name}.mdpad-tmp")),
    };
    std::fs::write(&tmp, bytes)?;
    if let Ok(metadata) = std::fs::metadata(&path) {
        let _ = std::fs::set_permissions(&tmp, metadata.permissions());
    }
    std::fs::rename(&tmp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn write_atomic_keeps_symlinks() {
        let dir = std::env::temp_dir().join(format!("mdpad-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("target.md");
        let link = dir.join("link.md");
        std::fs::write(&target, "old").unwrap();
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).unwrap();

        write_atomic(&link, b"new").unwrap();

        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[::core::prelude::v1::test]
    fn language_for_uses_extension() {
        assert_eq!(language_for(Some(Path::new("a/B.RS"))), "rs");
        assert_eq!(language_for(Some(Path::new("Makefile"))), "text");
        assert_eq!(language_for(None), "md");
    }
}
