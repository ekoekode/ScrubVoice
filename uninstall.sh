#!/usr/bin/env bash
set -euo pipefail

echo "==> Uninstalling ScrubVoice (and legacy ClearerVoice)..."
sudo rm -rf \
  "/Library/Audio/Plug-Ins/VST3/ScrubVoice.vst3" \
  "/Library/Audio/Plug-Ins/CLAP/ScrubVoice.clap" \
  "/Library/Audio/Plug-Ins/VST3/ClearerVoice.vst3" \
  "/Library/Audio/Plug-Ins/CLAP/ClearerVoice.clap" \
  "/Library/Application Support/ScrubVoice" \
  "/Library/Application Support/ClearerVoice"
rm -rf \
  "$HOME/Library/Audio/Plug-Ins/VST3/ScrubVoice.vst3" \
  "$HOME/Library/Audio/Plug-Ins/CLAP/ScrubVoice.clap" \
  "$HOME/Library/Audio/Plug-Ins/VST3/ClearerVoice.vst3" \
  "$HOME/Library/Audio/Plug-Ins/CLAP/ClearerVoice.clap" \
  "$HOME/Library/Application Support/ScrubVoice" \
  "$HOME/Library/Application Support/ClearerVoice"
echo "==> Uninstalled cleanly."
