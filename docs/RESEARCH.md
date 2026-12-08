# Existing projects (checked 2026-12-08)

Goal: a fast, low-memory editor for markdown files with a high-quality preview
(GFM tables, images, code highlighting, Mermaid, math). Before building one,
check whether one already exists.

Short answer: **a few already exist, and two of them come close.** Try them
before building anything (see "What to do first" in PLAN.md).

## Close matches

| Project | Stack | Stars | Last push | Edit + preview | Mermaid | Math | Notes |
|---|---|---|---|---|---|---|---|
| [Ferrite](https://github.com/OlaProeis/Ferrite) | Rust + egui | 1939 | 2026-11-29 | Yes: raw, split, WYSIWYG | Yes, native | ? | Most mature. Linux and Windows first, macOS experimental. On Flathub. v0.3.1 (2026-11-11). Custom editor engine with virtual scrolling. Also does JSON/YAML/TOML, PDF/HTML export, code-block running, YouTube embeds, so it is broader than "minimal". |
| [md-viewer](https://github.com/aydiler/md-viewer) | Rust + egui | 168 | 2026-12-08 | Viewer first, has Edit mode (Ctrl+E) | Yes, via `merman` | Yes, typst + mitex | Very focused on reading quality. Editing is basic. On AUR. |
| [Marco](https://github.com/Ranrar/Marco) | Rust + GTK4 + GtkSourceView5 + WebKitGTK preview | 179 | 2026-08-29 | Yes: split, scroll sync | Yes | Yes, KaTeX | Same design as the "lightest web option" in PLAN.md. Linux and Windows. `.deb` builds. Own parser `marco-core`. WebKit preview means more RAM than the egui apps. |
| [Scribe](https://github.com/gnacho/scribe) | Rust + GTK4 + libadwaita | 64 | 2026-12-07 | One surface, renders in place (Typora style) | No | No | Author says "a few dozen MB of RAM". No WebKit. On Flathub. AGPL-3.0. |

## Other matches (smaller or less fitting)

- [MarkForge](https://github.com/rescenedev/markforge): Rust + GPUI, split editor and preview. macOS only, 3 stars, no license.
- [Velotype](https://users.rust-lang.org/t/velotype-a-native-rust-markdown-editor-built-for-wysiwyg-writing/140046): Rust + GPUI, editable blocks, no separate preview.
- [Writ](https://docs.rs/crate/writ/latest): a Typora-style markdown editor component for GPUI (a library, not an app).
- [rustdown](https://github.com/teh-hippo/rustdown): Rust, 0 stars.
- Tauri apps: [Inkwell](https://github.com/Amoner/inkwell) (Tauri 2 + CodeMirror 6), [Paperling](https://github.com/Razee4315/Paperling) (Tauri + React), [MDit](https://github.com/OmarSharaf/MDit). All small projects, and all use a webview.
- [Apostrophe](https://gitlab.gnome.org/World/apostrophe): GNOME, Python, WebKit preview, no Mermaid ([open issue](https://gitlab.gnome.org/World/apostrophe/-/issues/301)).

## Building blocks found (useful if building)

| Crate | What | Stars | Notes |
|---|---|---|---|
| [merman](https://github.com/Latias94/merman) | Mermaid.js, headless, in Rust | 714 | Used by md-viewer. Aims to match Mermaid.js output. |
| [mermaid-rs-renderer](https://github.com/1jehuang/mermaid-rs-renderer) | Native Mermaid to SVG | 1841 | Claims 500-1000x faster than mermaid-cli. Used by `mdr`. |
| [gpui-kit](https://github.com/longbridge/gpui-kit) (was `gpui-component`) | GPUI widgets: code editor input, markdown view | 22100 | Active. |
| typst + mitex | LaTeX math to vector output | n/a | Used by md-viewer for math. |

The big change since earlier advice: **Mermaid no longer needs a browser.**
`merman` and `mermaid-rs-renderer` render it natively to SVG, so a fully native
Rust app (no webview) is now realistic.

## Hands-on test (2026-12-08)

Opened `test.md` in both on Ubuntu 26.04 (Wayland).

| | Ferrite 0.3.1 (Flatpak) | md-viewer 0.3.22 (release binary) |
|---|---|---|
| Render quality | Worse | **Better** (user's pick) |
| RAM after open (RSS) | ~145 MB | ~175 MB |
| Problems seen | Flatpak sandbox can't read `~/Code` without `--filesystem`; clipboard failed (no Wayland data-control, X11 fallback timed out) | None yet |

## Caveats

- Stars, dates and feature lists come from GitHub and READMEs, not from running
  the apps. RAM claims are the authors' own.
- "?" means the README did not say.
