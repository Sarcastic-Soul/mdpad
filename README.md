<p align="center">
  <img src="packaging/icons/mdpad-128.png" width="96" height="96" alt="mdpad icon">
</p>

<h1 align="center">mdpad</h1>

A small, fast, native text editor for Linux with a live markdown preview.
Written in Rust on [GPUI](https://www.gpui.rs/) and
[gpui-kit](https://github.com/longbridge/gpui-kit). Meant as a replacement for
GNOME Text Editor that also shows markdown the way GitHub or Zed would.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshot-dark.png">
  <img src="docs/images/screenshot-light.png" alt="mdpad with markdown source on the left and the live preview on the right: a checklist, a table, a Mermaid diagram and a code block">
</picture>

## Features

- **Markdown preview**: editor only, split, or preview only, chosen per tab.
  Tables, task lists, footnotes, images (local and remote), code blocks with
  syntax highlighting and a copy button, and Mermaid diagrams.
- **JSON and CSV preview**: `.json`, `.csv` and `.tsv` files open as the raw
  file; switch to Preview (Ctrl+3) to see JSON formatted (key order and
  numbers kept as written, errors shown with line and column) or CSV/TSV as a
  table with number columns right-aligned.
- **Plain text editor too**: syntax highlighting for common languages, find
  and replace (Ctrl+F), multiple cursors, word wrap, line numbers.
- **Markdown editing help**: lists continue on Enter, Ctrl+B / Ctrl+I / Ctrl+E
  for bold, italic and code, Ctrl+K for links, pasting a URL over selected text
  makes a link, clicking a task box in the preview checks it in the text.
- **Command palette** (Ctrl+Shift+P) with every command and its shortcut.
- **Themes**: follows the system light/dark setting by default. Catppuccin,
  Gruvbox, Everforest, Tokyo Night, Solarized, Ayu, Flexoki, GitHub and more,
  picked from "Appearance: Theme…" in the palette, with live preview.
- **Tabs**: drag to reorder, middle-click to close, right-click menu, reopen
  closed tab (Ctrl+Shift+T).
- **Your work is safe**: unsaved text is kept as drafts and comes back after a
  crash; files changed by other programs reload; last session's files reopen.
- **Any encoding**: UTF-8, UTF-16, windows-1252, Shift_JIS and others are
  detected and saved back the same way, and so are Windows (CRLF) line endings.
- **One window**: `mdpad file.md` opens the file as a tab in the running
  window.
- Zoom (Ctrl+= / Ctrl+- / Ctrl+0), focus mode (Ctrl+Shift+Enter), go to line
  (Ctrl+G), jump to heading (Ctrl+Shift+O), quick open (Ctrl+P), open recent
  (Ctrl+R).

The full list, with every shortcut, is in [docs/FEATURES.md](docs/FEATURES.md).

## Install

### Debian, Ubuntu and Linux Mint (.deb)

Download `mdpad_<version>_amd64.deb` from the
[releases page](https://github.com/Sarcastic-Soul/mdpad/releases), then:

```sh
sudo apt install ./mdpad_*_amd64.deb
```

mdpad then shows up in the app menu with its icon. To make it the default
app for text and markdown files:

```sh
xdg-mime default mdpad.desktop text/plain text/markdown application/x-zerosize
```

To remove it: `sudo apt remove mdpad`.

### Other distros (Linux x86_64)

Download `mdpad-<version>-linux-x86_64.tar.gz` from the
[releases page](https://github.com/Sarcastic-Soul/mdpad/releases), then:

```sh
tar xzf mdpad-*-linux-x86_64.tar.gz
cd mdpad-*-linux-x86_64
./install.sh            # installs to ~/.local/bin, no sudo
./install.sh --default  # also makes mdpad the default app for text and markdown
```

The release builds need glibc 2.35 or newer (Ubuntu 22.04, Debian 12,
Fedora 36 or later) and the `libxkbcommon-x11` and `libxcb` libraries, which
most desktops already have. It runs on X11 and on Wayland through XWayland.

To remove it: `./install.sh --uninstall`.

### From source

Needs Rust 1.100 or newer and these development packages (Debian and Ubuntu
names):

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libx11-xcb-dev libwayland-dev libfontconfig1-dev libfreetype-dev \
  libvulkan-dev libssl-dev clang
```

Then:

```sh
git clone https://github.com/Sarcastic-Soul/mdpad
cd mdpad
packaging/install.sh --default
```

A release build takes about 15 minutes and up to 1.7 GB of memory. On a
machine with little memory, use `JOBS=2 packaging/install.sh`.

To build the `.deb` yourself: `cargo build --release && packaging/build-deb.sh`.
The README screenshots come from `packaging/screenshots.sh`.

## Usage

```text
mdpad [OPTIONS] [FILE]...

  -n, --new-instance  Start a separate mdpad, even if one is running
  -h, --help          Show this help
```

Settings are in `~/.config/mdpad/settings.json`. Drafts, recent files and the
last session are in `~/.local/share/mdpad/`.

## Status

Early, but in daily use. Not done yet: math, spell check, printing, and
scrolling the preview along with the editor when you scroll with the mouse
(the preview follows the caret instead). See [docs/FEATURES.md](docs/FEATURES.md).

## License

[MIT](LICENSE). Bundled themes come from gpui-kit (Apache-2.0) and keep their
original authors, listed in each file under `themes/`.
