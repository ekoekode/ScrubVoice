pub mod knobs;

use atomic_float::AtomicF32;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, egui::Color32};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::engine::capture::CaptureShared;
use crate::params::{
    BackendMode, CaptureLimit, ClearerVoiceParams, InvertScope, PlatformTarget, ReverbDecay,
};
use crate::profiles::VoiceProfile;

#[derive(Default)]
pub struct Meters {
    pub in_peak: AtomicF32,
    pub out_peak: AtomicF32,
    pub bg_reduction: AtomicF32,
    pub reverb_reduction: AtomicF32,
    pub voice_reduction: AtomicF32,
    pub latency_samples: AtomicF32,
    pub sample_rate: AtomicF32,
    pub show_advanced: AtomicBool,
}

#[derive(Clone, Copy)]
struct Snapshot {
    background: f32,
    reverb: f32,
    voice: f32,
    warmth: f32,
    breath: f32,
    mix: f32,
}

struct EditorUiState {
    active_slot_b: bool,
    slot_a: Snapshot,
    slot_b: Snapshot,
}

impl EditorUiState {
    fn from_params(p: &ClearerVoiceParams) -> Self {
        let snap = Snapshot {
            background: p.background.value(),
            reverb: p.reverb.value(),
            voice: p.voice.value(),
            warmth: p.warmth.value(),
            breath: p.breath.value(),
            mix: p.mix.value(),
        };
        Self {
            active_slot_b: false,
            slot_a: snap,
            slot_b: snap,
        }
    }
}

pub fn create(
    params: Arc<ClearerVoiceParams>,
    meters: Arc<Meters>,
    capture: Arc<CaptureShared>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    let ui_state = std::sync::Mutex::new(EditorUiState::from_params(&params));

    create_egui_editor(
        egui_state,
        (),
        |_, _| {},
        move |egui_ctx, setter, _state| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = Color32::from_rgb(24, 26, 31);
            egui_ctx.set_visuals(visuals);

            let bg_color = Color32::from_rgb(62, 198, 224);
            let rev_color = Color32::from_rgb(240, 169, 78);
            let voice_color = Color32::from_rgb(89, 209, 158);
            let invert_color = Color32::from_rgb(232, 99, 90);

            egui::CentralPanel::default().show(egui_ctx, |ui| {
                // --- Top Header Bar ---
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("CLEARER VOICE")
                            .size(16.0)
                            .strong()
                            .color(Color32::from_rgb(238, 241, 246)),
                    );
                    ui.add_space(10.0);

                    // Voice Profile selector
                    let current_profile = params.voice_profile.value();
                    egui::ComboBox::from_id_salt("profile_select")
                        .selected_text(format!("{current_profile:?}"))
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            for prof in VoiceProfile::ALL {
                                if ui
                                    .selectable_label(current_profile == prof, format!("{prof:?}"))
                                    .clicked()
                                {
                                    setter.begin_set_parameter(&params.voice_profile);
                                    setter.set_parameter(&params.voice_profile, prof);
                                    setter.end_set_parameter(&params.voice_profile);
                                }
                            }
                        });

                    // Fast (DFN3) vs HQ (ONNX)
                    let mode = params.backend_mode.value();
                    let fast_btn = ui.selectable_label(mode == BackendMode::FastDfn3, "Fast");
                    let hq_btn = ui.selectable_label(mode == BackendMode::HqOnnx, "HQ");
                    if fast_btn.clicked() {
                        setter.begin_set_parameter(&params.backend_mode);
                        setter.set_parameter(&params.backend_mode, BackendMode::FastDfn3);
                        setter.end_set_parameter(&params.backend_mode);
                    }
                    if hq_btn.clicked() {
                        setter.begin_set_parameter(&params.backend_mode);
                        setter.set_parameter(&params.backend_mode, BackendMode::HqOnnx);
                        setter.end_set_parameter(&params.backend_mode);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Bypass
                        let bypassed = params.bypass.value();
                        if ui
                            .selectable_label(bypassed, egui::RichText::new("Bypass").small())
                            .clicked()
                        {
                            setter.begin_set_parameter(&params.bypass);
                            setter.set_parameter(&params.bypass, !bypassed);
                            setter.end_set_parameter(&params.bypass);
                        }

                        // Match Loudness
                        let matched = params.match_loudness.value();
                        if ui
                            .selectable_label(matched, egui::RichText::new("Match").small())
                            .clicked()
                        {
                            setter.begin_set_parameter(&params.match_loudness);
                            setter.set_parameter(&params.match_loudness, !matched);
                            setter.end_set_parameter(&params.match_loudness);
                        }

                        // A/B snapshot toggle
                        if let Ok(mut st) = ui_state.lock() {
                            let label = if st.active_slot_b { "Slot B" } else { "Slot A" };
                            if ui.button(label).clicked() {
                                let cur = Snapshot {
                                    background: params.background.value(),
                                    reverb: params.reverb.value(),
                                    voice: params.voice.value(),
                                    warmth: params.warmth.value(),
                                    breath: params.breath.value(),
                                    mix: params.mix.value(),
                                };
                                if st.active_slot_b {
                                    st.slot_b = cur;
                                    st.active_slot_b = false;
                                } else {
                                    st.slot_a = cur;
                                    st.active_slot_b = true;
                                }
                                let load = if st.active_slot_b { st.slot_b } else { st.slot_a };
                                setter.set_parameter(&params.background, load.background);
                                setter.set_parameter(&params.reverb, load.reverb);
                                setter.set_parameter(&params.voice, load.voice);
                                setter.set_parameter(&params.warmth, load.warmth);
                                setter.set_parameter(&params.breath, load.breath);
                                setter.set_parameter(&params.mix, load.mix);
                            }
                        }

                        // Invert Effect toggle
                        let inv = params.invert.value();
                        let inv_text = egui::RichText::new("INVERT")
                            .strong()
                            .color(if inv { invert_color } else { Color32::from_gray(205) });
                        if ui.selectable_label(inv, inv_text).clicked() {
                            setter.begin_set_parameter(&params.invert);
                            setter.set_parameter(&params.invert, !inv);
                            setter.end_set_parameter(&params.invert);
                        }
                    });
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(10.0);

                // --- Main Hero Section + Meters ---
                ui.horizontal(|ui| {
                    knobs::level_meter(ui, "IN", meters.in_peak.load(Ordering::Relaxed), 118.0);
                    ui.add_space(18.0);

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            // Background
                            ui.vertical(|ui| {
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.background,
                                    "Background",
                                    bg_color,
                                    82.0,
                                    meters.bg_reduction.load(Ordering::Relaxed),
                                    params.background_bypass.value(),
                                );
                                ui.horizontal(|ui| {
                                    let b = params.background_bypass.value();
                                    if ui.small_button(if b { "Off" } else { "On" }).clicked() {
                                        setter.set_parameter(&params.background_bypass, !b);
                                    }
                                });
                            });
                            ui.add_space(26.0);

                            // Reverb
                            ui.vertical(|ui| {
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.reverb,
                                    "Reverb",
                                    rev_color,
                                    82.0,
                                    meters.reverb_reduction.load(Ordering::Relaxed),
                                    params.reverb_bypass.value(),
                                );
                                ui.horizontal(|ui| {
                                    let b = params.reverb_bypass.value();
                                    if ui.small_button(if b { "Off" } else { "On" }).clicked() {
                                        setter.set_parameter(&params.reverb_bypass, !b);
                                    }
                                });
                            });
                            ui.add_space(26.0);

                            // Voice
                            ui.vertical(|ui| {
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.voice,
                                    "Voice",
                                    voice_color,
                                    82.0,
                                    meters.voice_reduction.load(Ordering::Relaxed),
                                    params.voice_bypass.value(),
                                );
                                ui.horizontal(|ui| {
                                    let b = params.voice_bypass.value();
                                    if ui.small_button(if b { "Off" } else { "On" }).clicked() {
                                        setter.set_parameter(&params.voice_bypass, !b);
                                    }
                                });
                            });
                            ui.add_space(28.0);

                            // Secondary compact knobs stacked nicely
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    knobs::rotary_knob(
                                        ui,
                                        setter,
                                        &params.warmth,
                                        "Warmth",
                                        rev_color,
                                        52.0,
                                        0.0,
                                        false,
                                    );
                                    ui.add_space(8.0);
                                    knobs::rotary_knob(
                                        ui,
                                        setter,
                                        &params.breath,
                                        "Breath",
                                        bg_color,
                                        52.0,
                                        0.0,
                                        false,
                                    );
                                    ui.add_space(8.0);
                                    knobs::rotary_knob(
                                        ui,
                                        setter,
                                        &params.mix,
                                        "Mix",
                                        Color32::from_rgb(176, 186, 204),
                                        52.0,
                                        0.0,
                                        false,
                                    );
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Target:").small().weak());
                                    let cur_t = params.platform_target.value();
                                    for (t, label) in [
                                        (PlatformTarget::Raw, "Raw"),
                                        (PlatformTarget::YouTube, "YT -14"),
                                        (PlatformTarget::Podcast, "Pod -16"),
                                        (PlatformTarget::Broadcast, "TV -24"),
                                    ] {
                                        if ui.selectable_label(cur_t == t, label).clicked() {
                                            setter.set_parameter(&params.platform_target, t);
                                        }
                                    }
                                });
                                if params.invert.value() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Invert Scope:")
                                                .small()
                                                .color(invert_color),
                                        );
                                        let cur_s = params.invert_scope.value();
                                        for (sc, label) in [
                                            (InvertScope::FullChain, "Full"),
                                            (InvertScope::Background, "BG"),
                                            (InvertScope::Reverb, "Rev"),
                                            (InvertScope::Voice, "Voice"),
                                        ] {
                                            if ui.selectable_label(cur_s == sc, label).clicked() {
                                                setter.set_parameter(&params.invert_scope, sc);
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        knobs::level_meter(ui, "OUT", meters.out_peak.load(Ordering::Relaxed), 118.0);
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Capture-on-Play Analyze Bar (Speaker Isolation) ---
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let analyze = params.analyze_capture.value();
                        let rec = capture.is_recording.load(Ordering::Relaxed);
                        let btn_text = if rec {
                            egui::RichText::new("● CAPTURING").color(invert_color).strong()
                        } else if analyze {
                            egui::RichText::new("Analyze (Armed)").color(rev_color).strong()
                        } else {
                            egui::RichText::new("Analyze")
                        };
                        if ui.selectable_label(analyze, btn_text).clicked() {
                            setter.begin_set_parameter(&params.analyze_capture);
                            setter.set_parameter(&params.analyze_capture, !analyze);
                            setter.end_set_parameter(&params.analyze_capture);
                        }

                        // Max capture limit selector
                        let lim = params.capture_limit.value();
                        for (c, lbl) in [
                            (CaptureLimit::Sec10, "10s"),
                            (CaptureLimit::Sec30, "30s"),
                            (CaptureLimit::Sec60, "60s"),
                        ] {
                            if ui.selectable_label(lim == c, lbl).clicked() {
                                setter.set_parameter(&params.capture_limit, c);
                            }
                        }

                        let cap_s = capture.captured_seconds();
                        let max_s = capture.max_seconds().max(1.0);
                        let progress = (cap_s / max_s).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(progress)
                                .desired_width(180.0)
                                .text(format!("{cap_s:.1}s / {max_s:.0}s")),
                        );

                        if ui.button("Clear").clicked() {
                            capture.clear_requested.store(true, Ordering::Release);
                        }
                        if ui.button("Separate").clicked() {
                            capture.separate_requested.store(true, Ordering::Release);
                        }
                    });
                });

                ui.add_space(8.0);

                // --- Collapsible Advanced Drawer ---
                let mut open = meters.show_advanced.load(Ordering::Relaxed);
                ui.horizontal(|ui| {
                    if ui
                        .button(if open {
                            "▾ Hide Advanced"
                        } else {
                            "▸ Advanced Controls"
                        })
                        .clicked()
                    {
                        open = !open;
                        meters.show_advanced.store(open, Ordering::Relaxed);
                    }
                    let lat = meters.latency_samples.load(Ordering::Relaxed);
                    let sr = meters.sample_rate.load(Ordering::Relaxed).max(1.0);
                    let lat_ms = (lat / sr) * 1000.0;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Latency: {lat:.0} smp ({lat_ms:.1} ms)"
                            ))
                            .small()
                            .weak(),
                        );
                    });
                });

                if open {
                    ui.add_space(6.0);
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.demud_trim,
                                "De-Mud",
                                voice_color,
                                46.0,
                                0.0,
                                false,
                            );
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.presence_trim,
                                "Presence",
                                voice_color,
                                46.0,
                                0.0,
                                false,
                            );
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.deess_trim,
                                "De-Ess",
                                voice_color,
                                46.0,
                                0.0,
                                false,
                            );
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.level_density,
                                "Level",
                                rev_color,
                                46.0,
                                0.0,
                                false,
                            );
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.input_gain_db,
                                "In Gain",
                                Color32::from_gray(180),
                                46.0,
                                0.0,
                                false,
                            );
                            knobs::rotary_knob(
                                ui,
                                setter,
                                &params.output_gain_db,
                                "Out Gain",
                                Color32::from_gray(180),
                                46.0,
                                0.0,
                                false,
                            );

                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("Reverb Decay").small().weak());
                                let d = params.reverb_decay.value();
                                ui.horizontal(|ui| {
                                    for (v, lbl) in [
                                        (ReverbDecay::Fast, "F"),
                                        (ReverbDecay::Medium, "M"),
                                        (ReverbDecay::Slow, "S"),
                                    ] {
                                        if ui.selectable_label(d == v, lbl).clicked() {
                                            setter.set_parameter(&params.reverb_decay, v);
                                        }
                                    }
                                });
                                let pg = params.plosive_guard.value();
                                if ui.selectable_label(pg, "Plosive Guard").clicked() {
                                    setter.set_parameter(&params.plosive_guard, !pg);
                                }
                                ui.horizontal(|ui| {
                                    let sd = params.solo_demud.value();
                                    let se = params.solo_deess.value();
                                    if ui.selectable_label(sd, "Solo Mud").clicked() {
                                        setter.set_parameter(&params.solo_demud, !sd);
                                    }
                                    if ui.selectable_label(se, "Solo S").clicked() {
                                        setter.set_parameter(&params.solo_deess, !se);
                                    }
                                });
                            });
                        });
                    });
                }
            });
        },
    )
}
