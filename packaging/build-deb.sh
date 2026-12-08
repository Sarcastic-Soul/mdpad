#!/usr/bin/env bash
# Build a Debian package (.deb) from a release binary.
#
# Usage: packaging/build-deb.sh [BINARY] [OUT_DIR]
#   BINARY   defaults to target/release/mdpad
#   OUT_DIR  defaults to target/deb
#
# The version comes from Cargo.toml. Installs to /usr: the binary, the
# .desktop file, icons in the hicolor theme, AppStream data and the license.
# dpkg triggers refresh the icon cache and the desktop database on install.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
BINARY="${1:-$REPO/target/release/mdpad}"
OUT_DIR="${2:-$REPO/target/deb}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/Cargo.toml" | head -1)"
ARCH="$(dpkg --print-architecture)"
NAME="mdpad_${VERSION}_${ARCH}"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ROOT="$STAGE/$NAME"

install -Dm755 "$BINARY" "$ROOT/usr/bin/mdpad"
install -Dm644 "$REPO/packaging/mdpad.desktop" "$ROOT/usr/share/applications/mdpad.desktop"
install -Dm644 "$REPO/packaging/io.github.sarcastic_soul.mdpad.metainfo.xml" \
    "$ROOT/usr/share/metainfo/io.github.sarcastic_soul.mdpad.metainfo.xml"
install -Dm644 "$REPO/packaging/icons/mdpad.svg" \
    "$ROOT/usr/share/icons/hicolor/scalable/apps/mdpad.svg"
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "$REPO/packaging/icons/mdpad-$size.png" \
        "$ROOT/usr/share/icons/hicolor/${size}x${size}/apps/mdpad.png"
done

DOC="$ROOT/usr/share/doc/mdpad"
mkdir -p "$DOC"
{
    echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
    echo "Upstream-Name: mdpad"
    echo "Source: https://github.com/Sarcastic-Soul/mdpad"
    echo
    echo "Files: *"
    echo "Copyright: 2026 Sarcastic-Soul"
    echo "License: MIT"
    sed 's/^/ /; s/^ $/ ./' "$REPO/LICENSE"
} >"$DOC/copyright"
chmod 644 "$DOC/copyright"

SIZE_KB="$(du -sk "$ROOT/usr" | cut -f1)"
mkdir -p "$ROOT/DEBIAN"
cat >"$ROOT/DEBIAN/control" <<EOF
Package: mdpad
Version: $VERSION
Section: editors
Priority: optional
Architecture: $ARCH
Maintainer: Sarcastic-Soul <Sarcastic-Soul@users.noreply.github.com>
Installed-Size: $SIZE_KB
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libvulkan1, mesa-vulkan-drivers | vulkan-icd
Recommends: xdg-utils
Homepage: https://github.com/Sarcastic-Soul/mdpad
Description: small, fast text editor with a live markdown preview
 mdpad is a native text editor for plain text and markdown. Markdown files
 can show the editor, a live preview, or both side by side, with tables,
 task lists, images, highlighted code and Mermaid diagrams. It has a command
 palette, themes that follow the system light or dark setting, tabs, drafts
 kept after a crash, and support for any text encoding.
EOF

mkdir -p "$OUT_DIR"
dpkg-deb --root-owner-group -Zxz --build "$ROOT" "$OUT_DIR/$NAME.deb" >/dev/null
echo "$OUT_DIR/$NAME.deb"
