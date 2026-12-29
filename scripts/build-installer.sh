#!/usr/bin/env bash
set -euo pipefail

# Build a double-clickable macOS .pkg installer for Clearer Voice (VST3 + CLAP).
# Installs bundles into /Library/Audio/Plug-Ins/{VST3,CLAP}/ so every DAW picks them up.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CACHE_DIR="$(cd "$REPO_DIR/../.." && pwd)/.cache"
BUNDLE_DIR="$CACHE_DIR/ClearerVoice-bundles"
STAGE_DIR="/tmp/clearer-voice-pkg-stage"
VERSION="0.1.0"
PKG_TMP="/tmp/ClearerVoice-Installer-$VERSION.pkg"
PKG_OUT="$BUNDLE_DIR/ClearerVoice-Installer-$VERSION.pkg"

# Ensure fresh signed bundles exist
if [[ ! -d "$BUNDLE_DIR/ClearerVoice.vst3" || ! -d "$BUNDLE_DIR/ClearerVoice.clap" ]]; then
  "$SCRIPT_DIR/bundle.sh"
fi

echo "==> Staging payload for macOS installer..."
rm -rf "$STAGE_DIR" "$PKG_TMP"
mkdir -p "$STAGE_DIR/Library/Audio/Plug-Ins/VST3" "$STAGE_DIR/Library/Audio/Plug-Ins/CLAP"
cp -R "$BUNDLE_DIR/ClearerVoice.vst3" "$STAGE_DIR/Library/Audio/Plug-Ins/VST3/"
cp -R "$BUNDLE_DIR/ClearerVoice.clap" "$STAGE_DIR/Library/Audio/Plug-Ins/CLAP/"

echo "==> Building package: $PKG_OUT"
rm -f "$PKG_OUT"
pkgbuild \
  --root "$STAGE_DIR" \
  --identifier "com.personal.clearer-voice.installer" \
  --version "$VERSION" \
  --install-location "/" \
  "$PKG_TMP"
cp "$PKG_TMP" "$PKG_OUT"
rm -f "$PKG_TMP"

rm -rf "$STAGE_DIR"
echo "==> Installer ready:"
ls -lh "$PKG_OUT"
