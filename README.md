# 🧽 ScrubVoice

Open-source Rust VST3 / CLAP speech clarity plugin built with `nih-plug` and `egui`. Pairs **DeepFilterNet 3 Low-Latency** (`Fast` / live playback) with **DPDFNet 48 kHz ONNX** (`HQ` / offline render) inside one compact, distraction-free plugin.

## Quick Install / Reinstall (macOS)
Paste in Terminal (cleanly removes any old `ClearerVoice` / `ScrubVoice` install and installs both AI models):

```bash
curl -fsSL https://raw.githubusercontent.com/ekoekode/ScrubVoice/main/install.sh | bash
```

**Direct prebuilt installer:** [ScrubVoice-Installer-0.1.0.pkg](https://github.com/ekoekode/ScrubVoice/releases/download/v0.1.0/ScrubVoice-Installer-0.1.0.pkg)

**Homepage:** https://ekoekode.github.io/ScrubVoice/

## Controls
- **`Auto` | `Fast` | `HQ`** — `Auto` runs fast **DFN3-LL** during playback and **DPDFNet 48 kHz** on offline render.
- **`Clean` (AI — ON at `50%`)** — natural neural noise removal (`0–30 dB` cap).
- **`Polish` (DSP — OFF by default)** — optional HPF, de-mud, presence, de-esser, and gated leveler.
- **`Mix`** — dry/wet blend.
- **`Invert`** — hear only what's being removed (`dry − wet`).
- **`Capture`** — Capture-on-Play audio buffer (`10s / 30s / 60s`) with WAV export.
- **`More ▾`** — `Warmth`, `Breath`, `Room`, `De-Mud`, `Presence`, `De-Ess`, `Level`, `Out`, LUFS targets, `Match`, `Plosives`.

## Build From Source
```bash
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/scrub-voice-target \
  cargo test --lib --features "dfn3 dpdfnet"
./scripts/build-installer.sh
```
