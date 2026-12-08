//! Closing tabs and windows. Unsaved changes ask Save / Don't Save / Cancel.

use gpui_kit::component::dialog::DialogFooter;

use super::*;
use crate::state::AppState;

/// What happens after the tabs are closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterClose {
    /// Keep the window (it still closes when no tabs are left).
    KeepWindow,
    CloseWindow,
}

/// Every open window, so Quit can ask each one to close.
#[derive(Default)]
pub(super) struct OpenWorkspaces(pub Vec<(AnyWindowHandle, WeakEntity<Workspace>)>);

impl Global for OpenWorkspaces {}

impl Workspace {
    /// Close these documents, asking first if any has unsaved changes.
    pub(super) fn close_documents(
        &mut self,
        documents: Vec<Entity<Document>>,
        after: AfterClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unsaved: Vec<Entity<Document>> = documents
            .iter()
            .filter(|document| document.read(cx).is_dirty())
            .cloned()
            .collect();
        if unsaved.is_empty() {
            self.finish_close(&documents, after, window, cx);
            return;
        }
        if window.has_active_dialog(cx) {
            return;
        }
        if let [only] = unsaved.as_slice()
            && let Some(index) = self.documents.iter().position(|document| document == only)
        {
            self.activate(index, window, cx);
        }

        let names: Vec<String> = unsaved
            .iter()
            .map(|document| document.read(cx).display_name())
            .collect();
        let (title, message) = match names.as_slice() {
            [name] => (
                format!("Save changes to “{name}”?"),
                "Your changes will be lost if you don't save them.".to_string(),
            ),
            names => (
                format!("Save changes to {} files?", names.len()),
                format!(
                    "{}.\nYour changes will be lost if you don't save them.",
                    names.join(", ")
                ),
            ),
        };
        let save_label = if unsaved.len() == 1 {
            "Save"
        } else {
            "Save All"
        };
        let workspace = cx.weak_entity();

        window.open_dialog(cx, move |dialog, _, cx| {
            let discard = {
                let workspace = workspace.clone();
                let documents = documents.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    _ = workspace.update(cx, |this, cx| {
                        this.finish_close(&documents, after, window, cx);
                    });
                }
            };
            let save = {
                let workspace = workspace.clone();
                let documents = documents.clone();
                let unsaved = unsaved.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    _ = workspace.update(cx, |this, cx| {
                        this.save_then_close(unsaved.clone(), documents.clone(), after, window, cx);
                    });
                }
            };
            dialog
                .title(title.clone())
                .w(px(460.))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(message.clone()),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("close-cancel")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("close-discard")
                                .label("Don't Save")
                                .danger()
                                .on_click(discard),
                        )
                        .child(
                            Button::new("close-save")
                                .label(save_label)
                                .primary()
                                .on_click(save),
                        ),
                )
        });
    }

    /// Save each unsaved document (asking for a name for untitled ones), then
    /// close. Stops without closing if a save fails or is cancelled.
    fn save_then_close(
        &mut self,
        unsaved: Vec<Entity<Document>>,
        documents: Vec<Entity<Document>>,
        after: AfterClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            for document in unsaved {
                let (path, prompt) = this.update_in(cx, |this, window, cx| {
                    if let Some(index) = this.documents.iter().position(|doc| *doc == document) {
                        this.activate(index, window, cx);
                    }
                    match document.read(cx).path() {
                        Some(path) => (Some(path.to_path_buf()), None),
                        None => (None, Some(this.prompt_save_path(&document, cx))),
                    }
                })?;
                let path = match (path, prompt) {
                    (Some(path), _) => path,
                    (None, Some(prompt)) => match prompt.await {
                        Ok(Ok(Some(path))) => path,
                        _ => return anyhow::Ok(()),
                    },
                    (None, None) => return Ok(()),
                };
                let saved = this.update_in(cx, |this, window, cx| {
                    this.save_document_to(&document, path, window, cx)
                })?;
                if !saved {
                    return Ok(());
                }
            }
            this.update_in(cx, |this, window, cx| {
                this.finish_close(&documents, after, window, cx);
            })?;
            Ok(())
        })
        .detach();
    }

    /// Remove the documents. Closing the last tab closes the window.
    pub(super) fn finish_close(
        &mut self,
        documents: &[Entity<Document>],
        after: AfterClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.documents.get(self.active).cloned();
        let active_index = self.active;
        for document in documents {
            self.remember_position(document, cx);
            document.update(cx, |document, _| document.discard_draft());
            if let Some(path) = document.read(cx).path() {
                self.closed.retain(|closed| closed != path);
                self.closed.push(path.to_path_buf());
            }
            self.documents.retain(|open| open != document);
        }
        if self.documents.is_empty() || after == AfterClose::CloseWindow {
            self.save_session(window, cx);
            self.close_confirmed = true;
            window.remove_window();
            return;
        }
        let next = active
            .and_then(|active| {
                self.documents
                    .iter()
                    .position(|document| *document == active)
            })
            // The active tab was closed: show the one that took its place.
            .unwrap_or(active_index.min(self.documents.len() - 1));
        self.activate(next, window, cx);
    }

    /// Remember the open files and the window size for next time.
    fn save_session(&self, window: &Window, cx: &mut App) {
        let session: Vec<PathBuf> = self
            .documents
            .iter()
            .filter_map(|document| document.read(cx).path().map(Path::to_path_buf))
            .filter(|path| path.exists())
            .collect();
        let active = self
            .documents
            .get(self.active)
            .and_then(|document| document.read(cx).path().map(Path::to_path_buf))
            .and_then(|active| session.iter().position(|path| *path == active))
            .unwrap_or(0);
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
        };
        let size = crate::state::WindowSize {
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            maximized,
        };
        AppState::update(cx, |state| {
            state.session = session;
            state.session_active = active;
            state.window = Some(size);
        });
    }

    /// Save where the caret is, to put it back when the file is opened again.
    pub(super) fn remember_position(&self, document: &Entity<Document>, cx: &mut App) {
        let document = document.read(cx);
        let Some(path) = document.path().map(Path::to_path_buf) else {
            return;
        };
        let position = document.editor.read(cx).cursor_position();
        AppState::update(cx, |state| {
            state.set_position(&path, position.line, position.character);
        });
    }

    pub(super) fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.documents.get(index).cloned() {
            self.close_documents(vec![document], AfterClose::KeepWindow, window, cx);
        }
    }

    pub(super) fn on_close_tab(
        &mut self,
        _: &CloseTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_tab(self.active, window, cx);
    }

    pub(super) fn on_close_tab_at(
        &mut self,
        action: &CloseTabAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_tab(action.0, window, cx);
    }

    pub(super) fn on_close_other_tabs(
        &mut self,
        action: &CloseOtherTabs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let others = self
            .documents
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != action.0)
            .map(|(_, document)| document.clone())
            .collect();
        self.close_documents(others, AfterClose::KeepWindow, window, cx);
    }

    pub(super) fn on_close_tabs_to_right(
        &mut self,
        action: &CloseTabsToRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let right = self.documents.iter().skip(action.0 + 1).cloned().collect();
        self.close_documents(right, AfterClose::KeepWindow, window, cx);
    }

    pub(super) fn on_reopen_closed_tab(
        &mut self,
        _: &ReopenClosedTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        while let Some(path) = self.closed.pop() {
            if path.exists() {
                self.open_path(path, window, cx);
                return;
            }
        }
    }

    /// Asked by the window manager's close button, Ctrl+Shift+W and Quit.
    /// Returns whether the window may close now.
    pub(super) fn should_close_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.close_confirmed {
            return true;
        }
        let any_unsaved = self
            .documents
            .iter()
            .any(|document| document.read(cx).is_dirty());
        if !any_unsaved {
            for document in self.documents.clone() {
                self.remember_position(&document, cx);
            }
            self.save_session(window, cx);
            self.close_confirmed = true;
            return true;
        }
        self.close_documents(self.documents.clone(), AfterClose::CloseWindow, window, cx);
        false
    }

    pub(super) fn on_close_window(
        &mut self,
        _: &CloseWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.should_close_window(window, cx) {
            window.remove_window();
        }
    }

    /// Close every window; each one asks about its own unsaved changes. The
    /// app exits when the last window closes.
    pub(super) fn on_quit(&mut self, _: &Quit, _: &mut Window, cx: &mut Context<Self>) {
        let windows = cx
            .try_global::<OpenWorkspaces>()
            .map(|open| open.0.clone())
            .unwrap_or_default();
        cx.defer(move |cx| {
            for (handle, workspace) in windows {
                _ = handle.update(cx, |_, window, cx| {
                    _ = workspace.update(cx, |this, cx| {
                        this.on_close_window(&CloseWindow, window, cx)
                    });
                });
            }
        });
    }
}
