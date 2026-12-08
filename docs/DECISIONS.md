# Decisions and measurements

## 2026-12-08: Phase 1, gpui-kit test

Setup: Ubuntu 26.04, Wayland, Rust 1.100.1 (1.99.1 fails: `gpui-pre-macros`
0.3.16 uses `trim_prefix`, stable only from 1.100). `gpui-kit` commit
`0d366d8`, which pins `gpui-pre` 0.3.16. Spike clone is in
`spikes/gpui-kit/`. Its `examples/fixtures/test.md` was replaced with our
`test.md` (original saved at `/tmp/gpui-kit-orig-test.md`).

### Build

| | Value |
|---|---|
| First release build, `-j 4`, both examples | 25 min 46 s, peak 1.7 GB RAM |
| Rebuild of one example after a change | 4 min 26 s |
| `target/` size | 3.3 GB |
| Binary size | ~100 MB each (examples bundle every widget, many grammars, and a shared "story" crate) |

### Memory and CPU (same `test.md`, measured from `/proc/<pid>/smaps_rollup`)

| App | PSS | Anon (heap) | File-backed | Idle CPU |
|---|---|---|---|---|
| `example-markdown` (editor + preview) | 150 MB | 45 MB | 105 MB | 0% |
| GNOME Text Editor 50.1 | 106 MB | 45 MB | 61 MB | |

Heap use is the same as GNOME Text Editor. The extra ~45 MB is file-backed,
mostly from the 100 MB example binary. A slim app with only the editor, the
preview, and a few grammars should get much closer.

Window shows ~430 ms after launch (rough, includes theme loading).

### What gpui-kit's markdown example does

- Already a split editor + live preview.
- No Mermaid: blocks show as plain code (log: `language "mermaid" is not
  registered`). We add `merman`.
- Math goes through MathJax from a Node `node_modules` folder. We use
  `typst` + `mitex` instead.
- Opens files only through a dialog. Our app adds a CLI argument.

### Open

- Render quality compared with Zed: user to judge side by side.
- Decision: restyle gpui-kit's renderer, or write our own.

## 2026-12-08: First release build of mdpad

| | Value |
|---|---|
| Release build, `-j 2`, thin LTO | 16 min 11 s, peak 1.6 GB RAM |
| Binary size (stripped) | 70 MB |
| Memory with `docs/sample.md` open (PSS) | 133 MB: 63 MB heap, 70 MB file-backed |
| GNOME Text Editor 50.1, same file (PSS, from phase 1) | 106 MB |

Fat LTO ran out of memory on this 7 GB machine, so the release profile uses
thin LTO. The binary built here needs glibc 2.43; release binaries are built
on GitHub Actions with Ubuntu 22.04 (glibc 2.35) so they run on older distros.
