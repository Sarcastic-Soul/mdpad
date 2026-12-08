#!/usr/bin/env bash
# Take the README screenshots (light and dark) of docs/screenshot.md.
#
# Runs mdpad in a virtual X server (Xvfb) with software Vulkan (Mesa
# lavapipe) and a throwaway home folder, so your own settings, session and
# paths stay out of the picture. Needs Xvfb, xwd, ffmpeg and
# mesa-vulkan-drivers, and a release build (cargo build --release).
#
# Usage: packaging/screenshots.sh
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
MDPAD="$REPO/target/release/mdpad"
OUT="$REPO/docs/images"
# The window opens at its default size (1100x760), centered on the screen.
SCREEN_W=1440
SCREEN_H=900
CROP="1100:760:170:70"

shoot() {
    local appearance=$1 out=$2
    local home
    home=$(mktemp -d)
    mkdir -p "$home/.config/mdpad" "$home/run" "$home/Notes"
    chmod 700 "$home/run"
    printf '{"appearance":"%s","restore_session":false}\n' "$appearance" \
        >"$home/.config/mdpad/settings.json"
    cp "$REPO/docs/screenshot.md" "$home/Notes/trip-planner.md"

    Xvfb :77 -screen 0 "${SCREEN_W}x${SCREEN_H}x24" >/dev/null 2>&1 &
    local xvfb=$!
    sleep 1
    env -u WAYLAND_DISPLAY DISPLAY=:77 HOME="$home" \
        XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share" \
        XDG_RUNTIME_DIR="$home/run" \
        VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
        "$MDPAD" -n "$home/Notes/trip-planner.md" >"$home/log" 2>&1 &
    local app=$!
    sleep 6
    DISPLAY=:77 xwd -root -silent >"$home/shot.xwd"
    ffmpeg -hide_banner -loglevel error -y -i "$home/shot.xwd" \
        -vf "crop=$CROP" -frames:v 1 "$out"
    kill "$app" "$xvfb" 2>/dev/null || true
    wait "$app" "$xvfb" 2>/dev/null || true
    rm -rf "$home"
    echo "Wrote $out"
}

mkdir -p "$OUT"
shoot light "$OUT/screenshot-light.png"
shoot dark "$OUT/screenshot-dark.png"
