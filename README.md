# Clearer Voice

Rust VST3 / CLAP speech clarity plugin built with `nih-plug` and `nih_plug_egui`.

## Quick Install (macOS)
Paste this one-liner in Terminal to install `ClearerVoice.vst3` and `ClearerVoice.clap`:

```bash
curl -fsSL https://raw.githubusercontent.com/ekoekode/ClearerVoice/main/install.sh | bash
```

**Direct prebuilt installer download (28 MB):** [ClearerVoice-Installer-0.1.0.pkg](https://github.com/ekoekode/ClearerVoice/releases/download/v0.1.0/ClearerVoice-Installer-0.1.0.pkg)

**Homepage:** https://ekoekode.github.io/ClearerVoice/

## Implemented (v0.1 Scaffold)
- **3 Hero Knobs:** `Background`, `Reverb`, `Voice`
- **Secondary Row:** `Warmth / Body`, `Breath / Mouth`, `Mix`
- **Voice Profiles (6):** `Natural / Podcast`, `Deep / Baritone`, `Bright / Soprano`, `Broadcast / Radio`, `Lavalier Rescue`, `Live / Sermon`
- **Neural Backend Switch (`EnhancerBackend` trait):** `Fast (DFN3)` (feature-gated via `--features dfn3`) and `HQ (DPDFNet / ONNX)` slot
- **Exact `Invert` / Delta Mode:** sample-exact latency-aligned dry buffer (`dry_aligned - wet`) with per-stage delta selector (`Full`, `Background`, `Reverb`, `Voice`)
- **Capture-on-Play `Analyze` Buffer:** records only while DAW transport is playing, pauses on stop/seek, and appends up to the configured cap (`10s` / `30s` / `60s`) for speaker isolation
- **DSP Chain:** Plosive Catcher → De-Reverb tail suppressor → HPF → Dynamic De-Mud → Warmth shelf → Presence tilt → Dynamic De-Esser → Breath expander → RMS Leveler + Peak Limiter
- **UI:** Custom rotary knobs, meters, Platform Target chips (`YouTube -14`, `Podcast -16`, `Broadcast -24`, `Raw`), Match Loudness A/B, A/B snapshots, and collapsible Advanced Drawer

## Build & Test
Keep build artifacts out of the repo by setting `CARGO_TARGET_DIR`:

```bash
CARGO_TARGET_DIR="../../.cache/ClearerVoice-target" cargo test
CARGO_TARGET_DIR="../../.cache/ClearerVoice-target" cargo build --release
```

To enable DeepFilterNet 3 (`tract`) neural inference once integrating Phase 2:

```bash
CARGO_TARGET_DIR="../../.cache/ClearerVoice-target" cargo build --release --features dfn3
```
