#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Installs the applet into the user's home (no root required).
set -euo pipefail

APP_ID="dev.sieben.CosmicAppletAiUsage"
BIN_NAME="cosmic-applet-ai-usage"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

BIN_DIR="$PREFIX/bin"
DESKTOP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"

if [[ ! -x "$ROOT/target/release/$BIN_NAME" ]]; then
    echo "error: $ROOT/target/release/$BIN_NAME not found. Run 'cargo build --release' first." >&2
    exit 1
fi

mkdir -p "$BIN_DIR" "$DESKTOP_DIR" "$ICON_DIR"

install -m755 "$ROOT/target/release/$BIN_NAME" "$BIN_DIR/$BIN_NAME"

# cosmic-panel runs with a minimal PATH (/usr/local/bin:/usr/local/sbin:/usr/bin
# :/usr/sbin) that excludes ~/.local/bin, so a bare Exec name silently fails to
# launch. Burn the absolute path into the installed entry.
install -m644 "$ROOT/data/$APP_ID.desktop" "$DESKTOP_DIR/$APP_ID.desktop"
sed -i "s|^Exec=.*|Exec=$BIN_DIR/$BIN_NAME|" "$DESKTOP_DIR/$APP_ID.desktop"
install -m644 "$ROOT/resources/ai-usage-symbolic.svg" \
                                                "$ICON_DIR/$APP_ID-symbolic.svg"

# COSMIC Settings reads the desktop-entry cache; refresh it if the tool exists.
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

cat <<EOF
Installed:
  $BIN_DIR/$BIN_NAME
  $DESKTOP_DIR/$APP_ID.desktop
  $ICON_DIR/$APP_ID-symbolic.svg

Next: add it to the panel via
  Settings -> Desktop -> Panel -> Configure panel applets -> Add applet -> "AI Usage"

If it does not appear in that list yet, or to load a rebuilt binary, remove
the applet from the panel and add it again, or log out and back in.
(COSMIC 1.12 has no cosmic-panel systemd user unit to restart.)
EOF
