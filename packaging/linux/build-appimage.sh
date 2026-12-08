#!/usr/bin/env bash
# Builds an AppImage from target/release/binxelview.
# Usage: packaging/linux/build-appimage.sh <version> <arch: x86_64|aarch64> <output-dir>
set -euo pipefail
VERSION="${1:?version}"
ARCH="${2:?arch}"
OUT="${3:-dist}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APPDIR="$ROOT/target/AppDir"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/binxelview/presets" \
         "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/512x512/apps" "$OUT"
install -m755 "$ROOT/target/release/binxelview" "$APPDIR/usr/bin/binxelview"
install -m644 "$ROOT"/presets/*.bxp "$APPDIR/usr/share/binxelview/presets/"
install -m644 "$ROOT/packaging/linux/binxelview.desktop" "$APPDIR/usr/share/applications/binxelview.desktop"
install -m644 "$ROOT/packaging/linux/binxelview.desktop" "$APPDIR/binxelview.desktop"
install -m644 "$ROOT/assets/binxelview.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/binxelview.png"
install -m644 "$ROOT/assets/binxelview.png" "$APPDIR/binxelview.png"
ln -sf usr/bin/binxelview "$APPDIR/AppRun"

TOOL="$ROOT/target/appimagetool-$ARCH.AppImage"
if [ ! -x "$TOOL" ]; then
  curl -fsSL -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
  chmod +x "$TOOL"
fi
# --appimage-extract-and-run: runners have no FUSE
ARCH="$ARCH" "$TOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$OUT/Binxelview-$VERSION-$ARCH.AppImage"
