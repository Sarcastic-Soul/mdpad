//! Actions and their default key bindings.

use gpui_kit::*;

actions!(
    mdpad,
    [
        CommandPalette,
        Open,
        Save,
        SaveAs,
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        NewWindow,
        CloseWindow,
        Quit,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ShowEditor,
        ShowSplit,
        ShowPreview,
        PreviewWidthReadable,
        PreviewWidthWide,
        PreviewWidthFull,
        ToggleSoftWrap,
        ToggleLineNumbers,
        ToggleFullscreen,
        FollowSystemAppearance,
        LightAppearance,
        DarkAppearance,
        ToggleBold,
        ToggleItalic,
        ToggleInlineCode,
        InsertLink,
        DuplicateLine,
        DeleteLine,
        SelectLine,
        MoveLineUp,
        MoveLineDown,
        ToggleComment,
        SelectNextOccurrence,
        GoToLine,
        JumpToHeading,
        QuickOpen,
        OpenRecent,
        ReopenClosedTab,
        SaveAll,
        Reload,
        ToggleFocusMode,
        ToggleWhitespace,
        ToggleIndentGuides,
        ChooseEditorFont,
        ChooseTheme,
        UseLfLineEndings,
        UseCrlfLineEndings,
        UseUtf8,
    ]
);

/// Use the named theme.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct SetTheme(pub SharedString);

/// Check or uncheck a task box clicked in the preview.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct ToggleTask {
    /// Byte range of `[ ]` / `[x]` in the source.
    pub marker: std::ops::Range<usize>,
    pub checked: bool,
}

/// Follow a link clicked in the preview.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct OpenLink(pub SharedString);

/// Switch to the tab at this index. `usize::MAX` means the last tab.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct ActivateTab(pub usize);

/// Tab menu actions, for the tab at this index.
#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct CloseTabAt(pub usize);

#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct CloseOtherTabs(pub usize);

#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct CloseTabsToRight(pub usize);

#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct CopyTabPath(pub usize);

#[derive(Action, Clone, PartialEq)]
#[action(namespace = mdpad, no_json)]
pub struct ShowTabInFiles(pub usize);

/// Editor context, so these win over the editor's own bindings for the same keys.
const EDITOR: Option<&str> = Some("Input");

pub fn bind_keys(cx: &mut App) {
    use gpui_kit::component::input::Redo;
    cx.bind_keys([
        KeyBinding::new("ctrl-b", ToggleBold, EDITOR),
        KeyBinding::new("ctrl-i", ToggleItalic, EDITOR),
        KeyBinding::new("ctrl-e", ToggleInlineCode, EDITOR),
        KeyBinding::new("ctrl-k", InsertLink, EDITOR),
        KeyBinding::new("ctrl-shift-d", DuplicateLine, EDITOR),
        KeyBinding::new("ctrl-shift-k", DeleteLine, EDITOR),
        KeyBinding::new("ctrl-l", SelectLine, EDITOR),
        KeyBinding::new("alt-up", MoveLineUp, EDITOR),
        KeyBinding::new("alt-down", MoveLineDown, EDITOR),
        KeyBinding::new("ctrl-/", ToggleComment, EDITOR),
        KeyBinding::new("ctrl-d", SelectNextOccurrence, EDITOR),
        KeyBinding::new("ctrl-shift-z", Redo, EDITOR),
        KeyBinding::new("ctrl-g", GoToLine, None),
        KeyBinding::new("ctrl-shift-o", JumpToHeading, None),
        KeyBinding::new("ctrl-p", QuickOpen, None),
        KeyBinding::new("ctrl-r", OpenRecent, None),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, None),
        KeyBinding::new("ctrl-alt-s", SaveAll, None),
        KeyBinding::new("ctrl-shift-enter", ToggleFocusMode, None),
        KeyBinding::new("ctrl-shift-p", CommandPalette, None),
        KeyBinding::new("ctrl-o", Open, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAs, None),
        KeyBinding::new("ctrl-t", NewTab, None),
        KeyBinding::new("ctrl-n", NewTab, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("ctrl-pageup", PreviousTab, None),
        KeyBinding::new("alt-1", ActivateTab(0), None),
        KeyBinding::new("alt-2", ActivateTab(1), None),
        KeyBinding::new("alt-3", ActivateTab(2), None),
        KeyBinding::new("alt-4", ActivateTab(3), None),
        KeyBinding::new("alt-5", ActivateTab(4), None),
        KeyBinding::new("alt-6", ActivateTab(5), None),
        KeyBinding::new("alt-7", ActivateTab(6), None),
        KeyBinding::new("alt-8", ActivateTab(7), None),
        KeyBinding::new("alt-9", ActivateTab(usize::MAX), None),
        KeyBinding::new("ctrl-shift-n", NewWindow, None),
        KeyBinding::new("ctrl-shift-w", CloseWindow, None),
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl-shift-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-1", ShowEditor, None),
        KeyBinding::new("ctrl-2", ShowSplit, None),
        KeyBinding::new("ctrl-3", ShowPreview, None),
        KeyBinding::new("alt-z", ToggleSoftWrap, None),
        KeyBinding::new("f11", ToggleFullscreen, None),
    ]);
}
