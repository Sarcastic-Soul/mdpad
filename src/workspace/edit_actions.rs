//! Editor shortcuts: markdown lists, emphasis, links, line operations.

use super::*;

impl Workspace {
    // MARK: Editing

    /// Whether keyboard focus is in the active document's text (not the find bar).
    pub(super) fn editor_focused(&self, window: &Window, cx: &App) -> bool {
        self.active_document()
            .read(cx)
            .editor
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    /// Text, selection, and whether it is a single selection, of the active editor.
    fn editor_snapshot(&self, cx: &App) -> (String, std::ops::Range<usize>, bool) {
        let editor = self.active_document().read(cx).editor.read(cx);
        (
            editor.value().to_string(),
            editor.selected_range(),
            editor.selections().len() == 1,
        )
    }

    fn apply_edit(&self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.active_document().read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.set_selected_range(edit.range, cx);
            editor.replace(edit.text, window, cx);
            editor.set_selected_range(edit.select, cx);
        });
    }

    /// Runs before the editor sees Enter: continues markdown lists and quotes.
    pub(super) fn on_enter_capture(
        &mut self,
        action: &Enter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action.secondary
            || action.shift
            || !self.active_document().read(cx).is_markdown()
            || !self.editor_focused(window, cx)
        {
            return;
        }
        let (text, selection, single) = self.editor_snapshot(cx);
        if !single || !selection.is_empty() {
            return;
        }
        if let Some(edit) = editing::markdown_enter(&text, selection.start) {
            cx.stop_propagation();
            self.apply_edit(edit, window, cx);
        }
    }

    /// Runs before the editor sees Paste: a web address pasted over selected
    /// markdown text becomes a link.
    pub(super) fn on_paste_capture(
        &mut self,
        _: &Paste,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active_document().read(cx).is_markdown() || !self.editor_focused(window, cx) {
            return;
        }
        let Some(url) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let (text, selection, single) = self.editor_snapshot(cx);
        if !single
            || selection.is_empty()
            || !editing::is_url(&url)
            || text[selection.clone()].contains('\n')
        {
            return;
        }
        cx.stop_propagation();
        self.apply_edit(editing::make_link(&text, selection, Some(&url)), window, cx);
    }

    /// Run a text edit on the active editor, if it has focus.
    fn edit_with(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        make: impl FnOnce(&str, std::ops::Range<usize>, &App) -> Option<Edit>,
    ) {
        if !self.editor_focused(window, cx) {
            cx.propagate();
            return;
        }
        let (text, selection, _) = self.editor_snapshot(cx);
        if let Some(edit) = make(&text, selection, cx) {
            self.apply_edit(edit, window, cx);
        }
    }

    pub(super) fn on_toggle_bold(
        &mut self,
        _: &ToggleBold,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::toggle_wrap(text, sel, "**"))
        });
    }

    pub(super) fn on_toggle_italic(
        &mut self,
        _: &ToggleItalic,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::toggle_wrap(text, sel, "*"))
        });
    }

    pub(super) fn on_toggle_inline_code(
        &mut self,
        _: &ToggleInlineCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::toggle_wrap(text, sel, "`"))
        });
    }

    pub(super) fn on_insert_link(
        &mut self,
        _: &InsertLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .filter(|text| editing::is_url(text));
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::make_link(text, sel, url.as_deref()))
        });
    }

    pub(super) fn on_duplicate_line(
        &mut self,
        _: &DuplicateLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::duplicate_lines(text, sel))
        });
    }

    pub(super) fn on_delete_line(
        &mut self,
        _: &DeleteLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::delete_lines(text, sel))
        });
    }

    /// Select the caret's line; again to add the next line.
    pub(super) fn on_select_line(
        &mut self,
        _: &SelectLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor_focused(window, cx) {
            cx.propagate();
            return;
        }
        let (text, selection, _) = self.editor_snapshot(cx);
        let range = editing::select_lines(&text, selection);
        let editor = self.active_document().read(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_selected_range(range, cx));
    }

    pub(super) fn on_move_line_up(
        &mut self,
        _: &MoveLineUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            editing::move_lines(text, sel, true)
        });
    }

    pub(super) fn on_move_line_down(
        &mut self,
        _: &MoveLineDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_with(window, cx, |text, sel, _| {
            editing::move_lines(text, sel, false)
        });
    }

    pub(super) fn on_toggle_comment(
        &mut self,
        _: &ToggleComment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let style = editing::comment_style(&language_for(self.active_document().read(cx).path()));
        self.edit_with(window, cx, |text, sel, _| {
            Some(editing::toggle_comment(text, sel, style))
        });
    }

    /// Ctrl+D: select the word at the caret, then add the next copy of the selection.
    pub(super) fn on_select_next(
        &mut self,
        _: &SelectNextOccurrence,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor_focused(window, cx) {
            cx.propagate();
            return;
        }
        let editor = self.active_document().read(cx).editor.clone();
        let (text, active, taken) = {
            let editor = editor.read(cx);
            let taken: Vec<_> = editor
                .selections()
                .into_iter()
                .map(|(range, _)| range)
                .collect();
            (editor.value().to_string(), editor.selected_range(), taken)
        };
        if active.is_empty() {
            if let Some(word) = editing::word_at(&text, active.start) {
                editor.update(cx, |editor, cx| editor.set_selected_range(word, cx));
            }
            return;
        }
        let needle = text[active.clone()].to_string();
        let from = taken
            .iter()
            .map(|range| range.end)
            .max()
            .unwrap_or(active.end);
        if let Some(next) = editing::next_occurrence(&text, &needle, from, &taken) {
            editor.update(cx, |editor, cx| editor.add_selection(next, cx));
        }
    }
}
