#!/usr/bin/env bash
set -euo pipefail

# Build release binary with DeepFilterNet 3 enabled and package macOS .vst3 / .clap bundles.
# Keeps all build artifacts outside the clean git repo under ../../.cache/.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CACHE_DIR="$(cd "$REPO_DIR/../.." && pwd)/.cache"
TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/clearer-voice-target}"
OUT_DIR="$CACHE_DIR/ClearerVoice-bundles"

FEATURES="${FEATURES:-dfn3 dpdfnet}"
PROFILE="release"
LIB_NAME="libclearer_voice.dylib"
PLUGIN_NAME="ClearerVoice"

echo "==> Building $PLUGIN_NAME ($PROFILE, features: $FEATURES)..."
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$TARGET_DIR" \
  cargo build --manifest-path "$REPO_DIR/Cargo.toml" \
  --$PROFILE --features "$FEATURES"

DYLIB="$TARGET_DIR/$PROFILE/$LIB_NAME"
if [[ ! -f "$DYLIB" ]]; then
  echo "ERROR: Expected built dylib at $DYLIB" >&2
  exit 1
fi

ORT_DYLIB="$(ls "$TARGET_DIR/$PROFILE"/libonnxruntime*.dylib 2>/dev/null | head -n 1 || true)"

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

# --- VST3 Bundle ---
VST3_BUNDLE="$OUT_DIR/$PLUGIN_NAME.vst3"
mkdir -p "$VST3_BUNDLE/Contents/MacOS"
cp "$DYLIB" "$VST3_BUNDLE/Contents/MacOS/$PLUGIN_NAME"
cat > "$VST3_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleExecutable</key><string>$PLUGIN_NAME</string>
  <key>CFBundleIdentifier</key><string>com.personal.clearer-voice.vst3</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Clearer Voice</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
</dict>
</plist>
EOF

# --- CLAP Bundle ---
CLAP_BUNDLE="$OUT_DIR/$PLUGIN_NAME.clap"
mkdir -p "$CLAP_BUNDLE/Contents/MacOS"
cp "$DYLIB" "$CLAP_BUNDLE/Contents/MacOS/$PLUGIN_NAME"
if [[ -n "${ORT_DYLIB:-}" && -f "$ORT_DYLIB" ]]; then
  cp "$ORT_DYLIB" "$VST3_BUNDLE/Contents/MacOS/"
  cp "$ORT_DYLIB" "$CLAP_BUNDLE/Contents/MacOS/"
fi
cat > "$CLAP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>English</string>
  <key>CFBundleExecutable</key><string>$PLUGIN_NAME</string>
  <key>CFBundleIdentifier</key><string>com.personal.clearer-voice.clap</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Clearer Voice</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
</dict>
</plist>
EOF

if command -v codesign >/dev/null 2>&1; then
  echo "==> Ad-hoc signing bundles..."
  codesign --force --deep --sign - "$VST3_BUNDLE"
  codesign --force --deep --sign - "$CLAP_BUNDLE"
fi

echo "==> Done! Bundles created at:"
ls -lh "$OUT_DIR"
