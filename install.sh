#!/usr/bin/env bash
set -euo pipefail

# One-line macOS installer for 🧽 ScrubVoice (VST3 + CLAP + both AI models).
# Also removes any old ClearerVoice install automatically.
REPO="ekoekode/ScrubVoice"
PKG_URL="https://github.com/$REPO/releases/latest/download/ScrubVoice-Installer-0.1.0.pkg"
TMP_PKG="/tmp/ScrubVoice-Installer.pkg"

echo "==> Removing any previous ScrubVoice / ClearerVoice install..."
sudo rm -rf \
  "/Library/Audio/Plug-Ins/VST3/ScrubVoice.vst3" \
  "/Library/Audio/Plug-Ins/CLAP/ScrubVoice.clap" \
  "/Library/Audio/Plug-Ins/VST3/ClearerVoice.vst3" \
  "/Library/Audio/Plug-Ins/CLAP/ClearerVoice.clap" \
  "/Library/Application Support/ScrubVoice" \
  "/Library/Application Support/ClearerVoice"

echo "==> Downloading ScrubVoice macOS installer..."
curl -fL "$PKG_URL" -o "$TMP_PKG"

echo "==> Installing ScrubVoice..."
sudo installer -pkg "$TMP_PKG" -target /
rm -f "$TMP_PKG"
echo "==> Done! Restart your DAW and look for 🧽 ScrubVoice."
