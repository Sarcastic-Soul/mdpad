#!/usr/bin/env bash
# Install mdpad for the current user (no sudo):
#   ~/.local/bin/mdpad
#   ~/.local/share/applications/mdpad.desktop
#   ~/.local/share/icons/hicolor/*/apps/mdpad.{png,svg}
#
# Works from a release download (the binary sits next to this script) or
# from a source checkout (builds the binary first).
#
# Usage:
#   install.sh             install
#   install.sh --default   also make mdpad the default app for markdown,
#                          plain text and empty files
#   install.sh --uninstall remove it again
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor"
ICON_SIZES=(16 24 32 48 64 128 256 512)
MIME_TYPES=(text/markdown text/x-markdown text/plain application/x-zerosize)

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$BIN_DIR/mdpad" "$APP_DIR/mdpad.desktop" "$ICON_DIR/scalable/apps/mdpad.svg"
    for size in "${ICON_SIZES[@]}"; do
        rm -f "$ICON_DIR/${size}x${size}/apps/mdpad.png"
    done
    update-desktop-database "$APP_DIR" 2>/dev/null || true
    echo "mdpad removed. Default apps set with --default may need resetting in Settings."
    exit 0
fi

if [[ -x "$HERE/mdpad" && -f "$HERE/mdpad.desktop" ]]; then
    # Release download.
    BIN="$HERE/mdpad"
    DESKTOP="$HERE/mdpad.desktop"
    ICONS="$HERE/icons"
else
    # Source checkout. -j 4 keeps memory use within reach of a 7 GB machine;
    # set JOBS=2 if it runs out.
    cd "$HERE/.."
    cargo build --release -j "${JOBS:-4}"
    BIN="$PWD/target/release/mdpad"
    DESKTOP="$PWD/packaging/mdpad.desktop"
    ICONS="$PWD/packaging/icons"
fi

mkdir -p "$BIN_DIR" "$APP_DIR"
install -m 755 "$BIN" "$BIN_DIR/mdpad"
install -m 644 "$DESKTOP" "$APP_DIR/mdpad.desktop"
install -Dm644 "$ICONS/mdpad.svg" "$ICON_DIR/scalable/apps/mdpad.svg"
for size in "${ICON_SIZES[@]}"; do
    install -Dm644 "$ICONS/mdpad-$size.png" "$ICON_DIR/${size}x${size}/apps/mdpad.png"
done
gtk-update-icon-cache -q "$ICON_DIR" 2>/dev/null || true
update-desktop-database "$APP_DIR" 2>/dev/null || true
echo "Installed $BIN_DIR/mdpad and $APP_DIR/mdpad.desktop"

if [[ "${1:-}" == "--default" ]]; then
    for type in "${MIME_TYPES[@]}"; do
        xdg-mime default mdpad.desktop "$type"
    done
    echo "mdpad is now the default app for: ${MIME_TYPES[*]}"
fi

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: $BIN_DIR is not in PATH; add it to run mdpad from a terminal." ;;
esac
