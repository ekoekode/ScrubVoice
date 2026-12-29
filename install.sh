#!/usr/bin/env bash
set -euo pipefail

# One-line macOS installer for Clearer Voice (VST3 + CLAP).
# Usage: curl -fsSL https://raw.githubusercontent.com/ekoekode/ClearerVoice/main/install.sh | bash

REPO="ekoekode/ClearerVoice"
PKG_URL="https://github.com/$REPO/releases/latest/download/ClearerVoice-Installer-0.1.0.pkg"
TMP_PKG="/tmp/ClearerVoice-Installer.pkg"

echo "==> Downloading Clearer Voice macOS installer..."
curl -fL "$PKG_URL" -o "$TMP_PKG"

echo "==> Installing ClearerVoice.vst3 and ClearerVoice.clap..."
sudo installer -pkg "$TMP_PKG" -target /

rm -f "$TMP_PKG"
echo "==> Installed! Rescan VST3/CLAP plugins in your DAW (DaVinci Resolve, FilmCraft, Reaper, Logic)."
