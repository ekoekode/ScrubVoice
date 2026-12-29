#!/usr/bin/env bash
set -euo pipefail

# Download Ceva-IP/DPDFNet 48 kHz HR ONNX model (Apache-2.0, ~10 MB) for the HQ/Reverb AI slot.
MODEL_DIR="$HOME/Library/Application Support/ClearerVoice/models"
OUT_PATH="$MODEL_DIR/dpdfnet.onnx"
URL="https://huggingface.co/Ceva-IP/DPDFNet/resolve/main/onnx/dpdfnet2_48khz_hr.onnx"

mkdir -p "$MODEL_DIR"
echo "==> Downloading dpdfnet2_48khz_hr.onnx (Apache-2.0, ~10 MB)..."
curl -fL "$URL" -o "$OUT_PATH"
echo "==> Installed at: $OUT_PATH"
ls -lh "$OUT_PATH"
