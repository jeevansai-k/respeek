#!/usr/bin/env bash
# Install a local Respeek build for the current user: program files, desktop entry and icons.
#
#   ./scripts/install-local.sh [path/to/respeek]     (default: target/release/respeek)
#
# The program is copied out of the checkout on purpose. A menu entry that points into `target/`
# stops working, with no error message, as soon as `cargo clean` or a disk cleaner removes the
# build output.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_ID="io.respeek.Respeek"
BIN="${1:-$ROOT/target/release/respeek}"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
PREFIX="${RESPEEK_PREFIX:-$HOME/.local/lib/respeek}"
ICONS="$ROOT/src-tauri/icons"

die() { echo "install-local: $*" >&2; exit 1; }

# Check everything before touching the installed copy.
BUILD_HINT="Build it first: npm ci && ./scripts/build-magpie.sh && npm run tauri -- build --no-bundle"
[[ -x "$BIN" ]] || die "no Respeek program at $BIN. $BUILD_HINT"
SRC="$(cd "$(dirname "$BIN")" && pwd)"
MAGPIE="$SRC/respeek-magpie"
HWDB="$SRC/resources/hw.db"
[[ -x "$MAGPIE" ]] || die "the Magpie collector is missing at $MAGPIE. $BUILD_HINT"
[[ "$SRC" != "$PREFIX" ]] || die "$BIN is already the installed copy"

install -Dm755 "$BIN"    "$PREFIX/respeek"
install -Dm755 "$MAGPIE" "$PREFIX/respeek-magpie"
if [[ -f "$HWDB" ]]; then
  install -Dm644 "$HWDB" "$PREFIX/resources/hw.db"
else
  echo "install-local: warning: no $HWDB, so some devices will show ids instead of names" >&2
fi

install -Dm644 "$ROOT/branding/respeek.svg" "$DATA/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 "$ICONS/32x32.png"        "$DATA/icons/hicolor/32x32/apps/$APP_ID.png"
install -Dm644 "$ICONS/64x64.png"        "$DATA/icons/hicolor/64x64/apps/$APP_ID.png"
install -Dm644 "$ICONS/128x128.png"      "$DATA/icons/hicolor/128x128/apps/$APP_ID.png"
install -Dm644 "$ICONS/128x128@2x.png"   "$DATA/icons/hicolor/256x256/apps/$APP_ID.png"
install -Dm644 "$ICONS/icon.png"         "$DATA/icons/hicolor/512x512/apps/$APP_ID.png"

mkdir -p "$DATA/applications"
cat > "$DATA/applications/$APP_ID.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Respeek
Comment=A fluid system monitor
Exec="$PREFIX/respeek"
Icon=$APP_ID
StartupWMClass=$APP_ID
Categories=System;Monitor;
Keywords=system;monitor;task;manager;cpu;memory;process;
Terminal=false
StartupNotify=true
DESKTOP

gtk-update-icon-cache -q -t "$DATA/icons/hicolor" 2>/dev/null || true
update-desktop-database -q "$DATA/applications" 2>/dev/null || true
echo "Installed Respeek → $PREFIX/respeek"
echo "Menu entry        → $DATA/applications/$APP_ID.desktop"
