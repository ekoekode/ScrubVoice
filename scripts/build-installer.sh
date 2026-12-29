#!/usr/bin/env bash
set -euo pipefail

# Build an all-in-one double-clickable macOS .pkg installer for Clearer Voice:
#   - /Library/Audio/Plug-Ins/VST3/ClearerVoice.vst3  (DFN3 + DPDFNet ONNX)
#   - /Library/Audio/Plug-Ins/CLAP/ClearerVoice.clap  (DFN3 + DPDFNet ONNX)
#   - /Library/Application Support/ClearerVoice/models/dpdfnet.onnx (10 MB Apache-2.0)
# Re-running the installer cleanly overwrites/updates any previous version.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CACHE_DIR="$(cd "$REPO_DIR/../.." && pwd)/.cache"
BUNDLE_DIR="$CACHE_DIR/ClearerVoice-bundles"
STAGE_DIR="/tmp/clearer-voice-pkg-stage"
SCRIPTS_DIR="/tmp/clearer-voice-pkg-scripts"
VERSION="0.1.0"
PKG_TMP="/tmp/ClearerVoice-Installer-$VERSION.pkg"
PKG_OUT="$BUNDLE_DIR/ClearerVoice-Installer-$VERSION.pkg"
MODEL_URL="https://huggingface.co/Ceva-IP/DPDFNet/resolve/main/onnx/dpdfnet2_48khz_hr.onnx"
MODEL_CACHE="$CACHE_DIR/dpdfnet2_48khz_hr.onnx"

# Always build fresh signed bundles with both AI backends enabled
if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
  "$SCRIPT_DIR/bundle.sh"
fi

# Cache the 10 MB Apache-2.0 DPDFNet 48 kHz model
if [[ ! -f "$MODEL_CACHE" ]]; then
  echo "==> Downloading DPDFNet 48 kHz ONNX model (Apache-2.0, ~10 MB)..."
  mkdir -p "$CACHE_DIR"
  curl -fL "$MODEL_URL" -o "$MODEL_CACHE"
fi

echo "==> Staging all-in-one payload for macOS installer..."
rm -rf "$STAGE_DIR" "$SCRIPTS_DIR" "$PKG_TMP"
mkdir -p \
  "$STAGE_DIR/Library/Audio/Plug-Ins/VST3" \
  "$STAGE_DIR/Library/Audio/Plug-Ins/CLAP" \
  "$STAGE_DIR/Library/Application Support/ClearerVoice/models" \
  "$SCRIPTS_DIR"

cp -R "$BUNDLE_DIR/ClearerVoice.vst3" "$STAGE_DIR/Library/Audio/Plug-Ins/VST3/"
cp -R "$BUNDLE_DIR/ClearerVoice.clap" "$STAGE_DIR/Library/Audio/Plug-Ins/CLAP/"
cp "$MODEL_CACHE" "$STAGE_DIR/Library/Application Support/ClearerVoice/models/dpdfnet.onnx"

# Postinstall clears quarantine so DaVinci Resolve / DAWs detect updated bundles immediately
cat > "$SCRIPTS_DIR/postinstall" <<'EOF'
#!/bin/sh
xattr -dr com.apple.quarantine "/Library/Audio/Plug-Ins/VST3/ClearerVoice.vst3" 2>/dev/null || true
xattr -dr com.apple.quarantine "/Library/Audio/Plug-Ins/CLAP/ClearerVoice.clap" 2>/dev/null || true
exit 0
EOF
chmod +x "$SCRIPTS_DIR/postinstall"

echo "==> Building all-in-one package: $PKG_OUT"
rm -f "$PKG_OUT"
pkgbuild \
  --root "$STAGE_DIR" \
  --scripts "$SCRIPTS_DIR" \
  --identifier "com.personal.clearer-voice.installer" \
  --version "$VERSION" \
  --install-location "/" \
  "$PKG_TMP"
cp "$PKG_TMP" "$PKG_OUT"
rm -rf "$STAGE_DIR" "$SCRIPTS_DIR" "$PKG_TMP"

echo "==> All-in-one installer ready:"
ls -lh "$PKG_OUT"
