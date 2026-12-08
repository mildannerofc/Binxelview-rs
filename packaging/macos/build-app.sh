#!/usr/bin/env bash
# Builds Binxelview.app. Usage: packaging/macos/build-app.sh <version> <binary> <output-dir>
set -euo pipefail
VERSION="${1:?version}"; BIN="${2:?binary}"; OUT="${3:-dist}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$OUT/Binxelview.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/presets"
install -m755 "$BIN" "$APP/Contents/MacOS/binxelview"
install -m644 "$ROOT"/presets/*.bxp "$APP/Contents/Resources/presets/"
install -m644 "$ROOT/assets/icon.icns" "$APP/Contents/Resources/icon.icns"
sed "s/@VERSION@/$VERSION/g" "$ROOT/packaging/macos/Info.plist" > "$APP/Contents/Info.plist"
# ad-hoc signature (required for arm64 binaries to launch)
codesign --force --deep --sign - "$APP"
echo "$APP"
