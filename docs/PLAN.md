# Plan: small, fast text editor with great markdown preview

Working name: `mdpad`.

## Goal

A small native text editor that opens fast, uses little memory, and shows a
markdown preview as good as Zed's. Zed is the design reference (look, spacing,
Mermaid handling), not a code source. We write our own code, so the license is
our choice (MIT or Apache-2.0).

Must render: GFM (tables, task lists, footnotes, strikethrough), images (local
and remote), code blocks with syntax highlighting, Mermaid, math.

Not in scope for v1: tabs (use more windows), file tree, git, LSP, plugins,
export, sync.

## Targets

Measure with `smem -k -P mdpad` (PSS) on the same test file (`test.md`).

| | Target | For reference |
|---|---|---|
| Idle RAM, 1,000-line file | under 80 MB | GNOME Text Editor 50-80 MB, Ferrite ~145 MB RSS, md-viewer ~175 MB RSS |
| Cold start | under 300 ms | |
| Keystroke to updated preview | under 16 ms normal, under 50 ms for 10,000 lines | |
| Idle CPU | 0% | |
| Release binary | about 20-30 MB | |

## Architecture

```
┌──────────────────────── mdpad window (gpui) ─────────────────────────┐
│ ┌────── Editor pane ───────┐ │ ┌──────── Preview pane ─────────────┐ │
│ │ gpui-kit code editor     │ │ │ our renderer                      │ │
│ │ tree-sitter highlighting │ │ │ pulldown-cmark -> block list ->   │ │
│ │                          │ │ │ gpui elements                     │ │
│ └──────────────────────────┘ │ └───────────────────────────────────┘ │
│ status bar: path · saved/unsaved · line:col · mode                    │
└───────────────────────────────────────────────────────────────────────┘
```

How data moves:

1. The editor changes one shared `Document` (path, text, unsaved flag,
   version number).
2. 100 ms after typing stops, the text is parsed on a background thread with
   `pulldown-cmark` into a list of blocks. Each block keeps its source range
   (for scroll sync) and a hash of its source.
3. The preview re-renders only blocks whose hash changed. Only blocks on
   screen are laid out (virtual list).
4. Mermaid and math blocks render on a background thread. Results are cached
   by source hash. A placeholder shows until they are ready.
5. A file watcher (`notify`) reloads the file when it changes on disk. If
   there are unsaved edits, it asks first.
6. When nothing changes, nothing redraws.

Code layout:

```
mdpad/
  src/main.rs          start app, open file from CLI
  src/app.rs           window, panes, modes, keyboard shortcuts
  src/document.rs      text, path, load/save, unsaved flag, file watcher
  src/editor_pane.rs   wraps the gpui-kit editor
  src/preview/
    parse.rs           pulldown-cmark -> blocks with source ranges and hashes
    render.rs          blocks -> gpui elements
    code.rs            highlighted code blocks + copy button
    table.rs           tables with column alignment and wrapping
    mermaid.rs         merman -> SVG, Preview/Code toggle, zoom, cache
    math.rs            typst + mitex, loaded only when a file has math
    image.rs           local and remote images, disk cache
  src/theme.rs         colors, fonts, spacing (light and dark)
  src/config.rs        ~/.config/mdpad/config.toml
```

## Tech stack

| Part | Crate | License |
|---|---|---|
| UI framework | `gpui` (the version `gpui-kit` uses: `gpui-pre` 0.3.16 today) | Apache-2.0 |
| Editor widget | `gpui-kit` code editor (tree-sitter, handles 200K lines) | Apache-2.0 |
| Markdown parsing | `pulldown-cmark` | MIT |
| Code highlighting | tree-sitter, shared with the editor | MIT |
| Mermaid | `merman` (same as Zed and md-viewer) | MIT/Apache |
| Math | `typst` + `mitex`, loaded lazily | Apache-2.0 |
| Images | `gpui` `img()` + `image` | MIT/Apache |
| File watching | `notify` | CC0/MIT |
| Config | `serde` + `toml` | MIT/Apache |

## What the app does (v1)

- Open: `mdpad file.md`, file dialog, recent files. Any text file opens;
  markdown files get the preview.
- Edit: syntax highlighting, undo/redo, find/replace, multiple cursors, save,
  optional autosave.
- Modes: edit only, split, preview only. One key to switch.
- Live preview while typing, with two-way scroll sync.
- Preview renders: headings, lists, task lists, tables with alignment, quotes,
  footnotes, code with copy button, images, links (open in browser), simple
  HTML, Mermaid (Preview/Code toggle, zoom), math.
- Things Zed does not do: math, click a task checkbox to toggle it in the
  source, centered reading column with adjustable width.
- Light and dark themes.

## Phases

### Phase 1: test the stack (3-4 days)

- Build `gpui-kit`'s `example-markdown` and `example-editor`. Open `test.md`.
- Compare its markdown view side by side with Zed's preview. Decide:
  restyle `gpui-kit`'s renderer, or write our own (`src/preview/`).
- Render the two Mermaid diagrams in `test.md` with `merman` inside a gpui
  window.
- Measure an empty `gpui` window and the editor example: RAM, start time,
  idle CPU.
- Write the decision and numbers in `DECISIONS.md`.

### Phase 2: preview (1-2 weeks)

- Parse to blocks, render each block type, virtual list.
- Mermaid and code blocks.
- Light and dark themes styled after Zed.

### Phase 3: editor and split view (1 week)

- Editor pane, modes, save/load, file watcher.
- Live preview with block-level updates.
- Scroll sync.

### Phase 4: extras and speed (1-2 weeks)

- Math (lazy `typst` load).
- Clickable task checkboxes, reading-width setting, recent files, config file.
- Profile with a 10,000-line file. Fix anything over the targets.
- Package: `.deb` and AppImage. Release profile: `lto = "fat"`,
  `codegen-units = 1`, `strip = true`, `panic = "abort"`.

## Total time

About 4-6 weeks of focused work for one person comfortable with Rust. Add
50-100% if new to GPUI.

## Risks

| Risk | Plan |
|---|---|
| `gpui` API changes between versions | Pin the version `gpui-kit` uses. Upgrade on purpose. |
| `gpui-kit` editor misses something needed | Check in Phase 1. It is open source, so patch it if needed. |
| `merman` draws a diagram type wrong | Show the source with a "can't render" note. Report upstream. |
| `typst` makes RAM too high | Load it only when a file has math. Drop math from v1 if still too heavy. |
| Selecting text across preview blocks is hard in gpui | Not needed in v1. Select in the editor. |
