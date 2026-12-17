# Features: GNOME Text Editor vs mdpad

Goal: mdpad replaces GNOME Text Editor (GTE) as the default text editor, plus
a great markdown preview. This lists what GTE does and whether mdpad builds it.

"gpui-kit has it" means the `gpui-kit` editor or a component already does most
of the work.

Status: **v1** = first usable version, **later** = after v1, **skip** = not
building.

## Files and documents

| GTE feature | mdpad | How / why |
|---|---|---|
| New, Open, Save, Save As | v1 | File dialog through gpui `prompt_for_paths` / `prompt_for_new_path` (uses the desktop portal on Linux). |
| Open from CLI (`mdpad a.txt b.md`) | v1 | Each file opens in a tab. |
| Tabs, several documents per window | v1 | gpui-kit `TabBar`. Ctrl+T new, Ctrl+W close, Ctrl+Tab / Ctrl+PgUp/PgDn switch, Alt+1..8 go to a tab, Alt+9 to the last. |
| New window (Ctrl+Shift+N) | v1 | gpui windows. |
| Recent files | v1 | Stored in config dir. Also listed in the command palette. |
| Unsaved changes marker and "save before closing?" prompt | v1 | gpui-kit dialog. |
| Reload when the file changes on disk | v1 | `notify`. Reload silently if no unsaved edits, otherwise ask. |
| Draft autosave and restore after crash or quit | v1 | Write unsaved buffers to `~/.local/share/mdpad/drafts/` every few seconds. Restore on start. |
| Restore last session (open tabs) | v1 | Same store as drafts. |
| Drag and drop files onto the window | v1 | gpui `on_drop` of external paths. |
| Default app for text files | v1 | `packaging/install.sh --default`: `.desktop` file for markdown, plain text and empty files (`application/x-zerosize`), then `xdg-mime default`. |
| Encodings other than UTF-8, line endings (LF/CRLF) | Done | `encoding_rs` + `chardetng` detect the encoding (byte order mark first, then UTF-8, then a guess). The file is saved back in its own encoding, byte order mark and line ending. The status bar shows them when they are not UTF-8 with LF. Palette: "File: Line Endings LF / CRLF", "File: Save as UTF-8". Text that the encoding cannot store is saved as UTF-8, with a warning. |
| Read-only files | later | Show a read-only badge. Saving as root: skip. |
| Print | skip | No print support in gpui. Use preview export to HTML/PDF later instead. |

## Editing

| GTE feature | mdpad | How / why |
|---|---|---|
| Syntax highlighting, many languages | v1 | gpui-kit tree-sitter, picked by file extension. |
| Pick language by hand | v1 | Command palette: "Language: ...". |
| Find and replace (regex, case, whole word) | v1 | gpui-kit editor `searchable(true)`. |
| Go to line (Ctrl+I in GTE) | v1 | Ctrl+G. Ctrl+I is italic in mdpad, Ctrl+L selects the line. |
| Undo / redo | v1 | gpui-kit has it. |
| Line numbers | v1 | gpui-kit has it. Toggle in palette. |
| Highlight current line | v1 | gpui-kit theme has `editor.active_line.background`. |
| Word wrap | v1 | gpui-kit soft wrap. Toggle in palette. |
| Tab width, spaces vs tabs, auto indent | v1 | gpui-kit `TabSize`. Setting plus palette toggle. |
| `.editorconfig` | later | `ec4rs` crate. |
| Right margin line | later | Draw a line at column N. |
| Overview map (minimap) | skip | Not in gpui-kit; low value for its cost. |
| Spell check | later | Hard: needs a spell engine and inline underline. `spellbook` (Hunspell dictionaries) is a candidate. |
| Vim mode | skip | Large; not the goal. |
| Change case, join lines, sort lines | later | Simple text transforms, as palette commands. |
| Multiple cursors | v1 | gpui-kit has it (GTE does not). |

## View

| GTE feature | mdpad | How / why |
|---|---|---|
| Zoom in/out/reset (Ctrl+= / Ctrl+- / Ctrl+0) | v1 | Scales editor and preview text. Remembered. |
| Color schemes | v1 | gpui-kit themes: Catppuccin, Gruvbox, Everforest, Tokyo Night, Solarized, Ayu, Flexoki and more, plus GitHub Light/Dark (added by us). |
| Follow system light/dark | v1 | Default. One chosen light theme and one dark theme; system picks which. |
| Custom font | v1 | Setting: editor font family and size. |
| Document statistics (lines, words, chars) | v1 | Status bar shows line:col; palette command shows full counts. |
| Keyboard shortcuts window | v1 | Command palette lists actions with their shortcuts. |
| Fullscreen (F11) | v1 | gpui `toggle_fullscreen`. |

## Markdown (beyond GTE)

| Feature | mdpad | How |
|---|---|---|
| Live preview, split / editor only / preview only | v1 | gpui-kit `TextView`. |
| Mermaid diagrams | v1 | `merman` to SVG, shown as an image. |
| Code blocks with highlighting and copy button | v1 | gpui-kit has it. |
| Tables, task lists, footnotes, images | v1 | gpui-kit has it. |
| Math | later | `typst` + `mitex`, loaded only when used. |
| Scroll sync between editor and preview | later | Map source lines to preview blocks. |

## Command palette (Ctrl+Shift+P)

Every action above is a palette command with its shortcut shown. gpui-kit has
a `Command` component for this.

## Small improvements (December 2026)

Things other editors do that mdpad was missing. All are built; the ones
marked "test by hand" have no automated test because they need a window.

### Editing

| Feature | Keys | Status |
|---|---|---|
| Continue `-`, `1.`, `- [ ]` and `>` lines on Enter; Enter on an empty item ends the list | Enter | Done, tested |
| Bold / italic / inline code around the selection (again to remove) | Ctrl+B / Ctrl+I / Ctrl+E | Done, tested |
| Insert link (uses a URL on the clipboard) | Ctrl+K | Done, tested |
| Paste a URL over selected text to make a link | Ctrl+V | Done, test by hand |
| Auto-close brackets and quotes | | Built into the editor |
| Duplicate / delete / move line | Ctrl+Shift+D / Ctrl+Shift+K / Alt+Up, Alt+Down | Done, tested |
| Toggle comment by file type (`//`, `#`, `<!-- -->`, ...) | Ctrl+/ | Done, tested |
| Redo | Ctrl+Shift+Z (and Ctrl+Y) | Done |
| Select next copy of the word or selection | Ctrl+D | Done, tested |
| Final newline on save (on by default), trim trailing spaces (off; never in markdown, where two spaces are a line break) | | Done, tested |

### Navigation and tabs

| Feature | Keys | Status |
|---|---|---|
| Save / Don't Save / Cancel dialog on close (untitled files ask for a name) | | Done |
| Go to line, or line:column | Ctrl+G | Done |
| Select line; again to add the next line | Ctrl+L | Done |
| Jump to heading | Ctrl+Shift+O | Done |
| Quick open a file in the same folder (4 levels deep) | Ctrl+P | Done |
| Open recent | Ctrl+R | Done |
| Reopen closed tab | Ctrl+Shift+T | Done |
| Save all | Ctrl+Alt+S | Done |
| Caret position remembered per file | | Done |
| Tabs: middle-click closes, drag to reorder, right-click menu (Close, Close Others, Close to the Right, Copy Path, Show in Files) | | Done |
| Same-named files show their folder on the tab | | Done |

### Preview

| Feature | Status |
|---|---|
| Click a task box to check or uncheck it in the text | Done |
| Preview width: Readable (860 px), Wide (1400 px) or Full, from the Preview menu or the palette. Remembered. | Done, test by hand |
| Links to other files open in a tab; `#heading` links jump; web links open the browser | Done |
| Preview keeps its place while typing (it follows the caret in split view) | Done |
| Scroll sync | Partial: the preview follows the caret line. Scrolling the editor with the mouse does not move the preview yet; gpui-kit has no editor scroll event. |
| Word count and reading time in the title bar (markdown files) | Done |
| JSON files: Edit / Preview switch, formatted preview, parse errors with line and column | Done |
| CSV and TSV files: Edit / Preview switch, preview as a table (first 2000 rows), number columns right-aligned | Done |

### Safety and system

| Feature | Status |
|---|---|
| Reload when the file changes on disk (no unsaved edits); warning when there are; warning when the file is deleted | Done (checks every 1.5 s while the window is active) |
| File: Reload from Disk | Done |
| Unsaved text kept as drafts in `~/.local/share/mdpad/drafts/`; recovered after a crash | Done |
| Reopen last session's files when started with no files | Done (`restore_session` setting) |
| Refuse files over 64 MB and binary files, with a message. Other encodings open (see "Files and documents") | Done |
| Single instance: `mdpad file.md` opens a tab in the running window (`-n` starts a separate one) | Done, tested |
| Window size and maximized state remembered | Done |
| `.desktop` file, install script, default app for markdown and text | Done: `packaging/install.sh [--default]` |

### View

| Feature | Keys | Status |
|---|---|---|
| Theme picker ("Appearance: Theme…") with live preview while moving through themes; Esc restores | | Done |
| Show whitespace, indent guides | palette | Done |
| Editor font picker with live preview (monospaced fonts first) | palette | Done |
| Focus mode: no tabs or status text, centered text | Ctrl+Shift+Enter | Done |

### Later

- Math via typst + mitex.
- Release build and memory measurement.
- Real two-way scroll sync, if gpui-kit adds an editor scroll event.
