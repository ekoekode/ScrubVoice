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
            visuals.panel_fill = Color32::from_rgb(20, 21, 24);
            visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 32, 37);
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(40, 43, 50);
            visuals.selection.bg_fill = Color32::from_rgb(245, 196, 81);
            egui_ctx.set_visuals(visuals);

            let cyan = Color32::from_rgb(245, 196, 81);   // Sponge Gold (hero Clean dial)
            let mint = Color32::from_rgb(79, 209, 197);   // Soapy Seafoam (Polish)
            let amber = Color32::from_rgb(255, 159, 92);  // Warm Tangerine (Room / Warmth)
            let coral = Color32::from_rgb(240, 108, 96);  // Coral (Invert)
            let subtle = Color32::from_rgb(142, 147, 158);

            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&egui_ctx.style()).inner_margin(egui::Margin::same(12)))
                .show(egui_ctx, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // ── TOP BAR (minimal, 3 balanced zones) ─────────────────────
                    ui.horizontal(|ui| {
                        // Crisp vector sponge icon (egui default font lacks color emoji)
                        let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::new(20.0, 20.0), egui::Sense::hover());
                        if ui.is_rect_visible(icon_rect) {
                            let p = ui.painter();
                            p.rect_filled(icon_rect, 5.0, cyan);
                            p.circle_filled(icon_rect.center() + egui::vec2(-4.0, -3.5), 1.8, Color32::from_rgb(198, 146, 36));
                            p.circle_filled(icon_rect.center() + egui::vec2(4.0, -2.0), 1.4, Color32::from_rgb(198, 146, 36));
                            p.circle_filled(icon_rect.center() + egui::vec2(-1.5, 4.0), 1.6, Color32::from_rgb(198, 146, 36));
                            p.circle_filled(icon_rect.center() + egui::vec2(4.5, 4.2), 1.2, Color32::from_rgb(198, 146, 36));
                        }
                        ui.label(
                            egui::RichText::new("ScrubVoice")
                                .size(15.5)
                                .strong()
                                .color(Color32::from_rgb(244, 242, 236)),
                        );

                        ui.add_space(16.0);

                        // Segmented AI Engine switcher
                        let mode = params.backend_mode.value();
                        egui::Frame::new()
                            .fill(Color32::from_rgb(29, 32, 39))
                            .corner_radius(7.0)
                            .inner_margin(egui::Margin::symmetric(3, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if ui
                                        .selectable_label(mode == BackendMode::Auto, "Auto")
                                        .on_hover_text("Fast (DFN3-LL) live, HQ (DPDFNet) on offline render")
                                        .clicked()
                                    {
                                        setter.set_parameter(&params.backend_mode, BackendMode::Auto);
                                    }
                                    if ui
                                        .selectable_label(mode == BackendMode::FastDfn3, "Fast")
                                        .on_hover_text("DeepFilterNet 3 Low-Latency")
                                        .clicked()
                                    {
                                        setter.set_parameter(&params.backend_mode, BackendMode::FastDfn3);
                                    }
                                    if ui
                                        .selectable_label(mode == BackendMode::HqOnnx, "HQ")
                                        .on_hover_text("DPDFNet 48 kHz ONNX")
                                        .clicked()
                                    {
                                        setter.set_parameter(&params.backend_mode, BackendMode::HqOnnx);
                                    }
                                });
                            });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;

                            let bypassed = params.bypass.value();
                            if ui
                                .selectable_label(bypassed, egui::RichText::new("Bypass").size(12.0))
                                .clicked()
                            {
                                setter.set_parameter(&params.bypass, !bypassed);
                            }

                            if let Ok(mut st) = ui_state.lock() {
                                let label = if st.active_slot_b { "B" } else { "A" };
                                if ui
                                    .button(egui::RichText::new(label).size(12.0))
                                    .on_hover_text("Compare A / B snapshot")
                                    .clicked()
                                {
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

                            let inv = params.invert.value();
                            if ui
                                .selectable_label(
                                    inv,
                                    egui::RichText::new("Invert")
                                        .size(12.0)
                                        .color(if inv { coral } else { subtle }),
                                )
                                .on_hover_text("Hear only what is being removed (dry − wet)")
                                .clicked()
                            {
                                setter.set_parameter(&params.invert, !inv);
                            }
                        });
                    });

                    ui.add_space(16.0);

                    // ── HERO CENTER STAGE (fixed grid columns — zero overflow!) ─
                    let total_w = ui.available_width();
                    let col_w = ((total_w - 92.0) / 3.0).max(100.0);
                    ui.horizontal_top(|ui| {
                        knobs::level_meter(ui, "IN", meters.in_peak.load(Ordering::Relaxed), 132.0);
                        ui.add_space(8.0);

                        // Polish (optional DSP — left column)
                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(col_w, 148.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.add_space(18.0);
                                let v_off = params.voice_bypass.value();
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.voice,
                                    "Polish",
                                    mint,
                                    64.0,
                                    meters.voice_reduction.load(Ordering::Relaxed),
                                    v_off,
                                )
                                .on_hover_text("Optional EQ, de-esser & gated leveler");
                                if ui
                                    .selectable_label(!v_off, egui::RichText::new(if v_off { "Off" } else { "On" }).size(11.0))
                                    .clicked()
                                {
                                    setter.set_parameter(&params.voice_bypass, !v_off);
                                }
                            },
                        );

                        // Hero Clean Dial (center column)
                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(col_w, 148.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                let c_off = params.background_bypass.value();
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.background,
                                    "Clean",
                                    cyan,
                                    100.0,
                                    meters.bg_reduction.load(Ordering::Relaxed),
                                    c_off,
                                )
                                .on_hover_text("AI noise removal strength (0–30 dB natural cap)");
                                if ui
                                    .selectable_label(!c_off, egui::RichText::new(if c_off { "Off" } else { "On" }).size(11.0))
                                    .clicked()
                                {
                                    setter.set_parameter(&params.background_bypass, !c_off);
                                }
                            },
                        );

                        // Mix (right column)
                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(col_w, 148.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.add_space(18.0);
                                knobs::rotary_knob(
                                    ui,
                                    setter,
                                    &params.mix,
                                    "Mix",
                                    Color32::from_rgb(176, 184, 198),
                                    64.0,
                                    0.0,
                                    false,
                                )
                                .on_hover_text("Blend between dry and processed audio");
                            },
                        );

                        ui.add_space(8.0);
                        knobs::level_meter(ui, "OUT", meters.out_peak.load(Ordering::Relaxed), 132.0);
                    });

                    // Compact Invert Scope pill row appears ONLY when Invert is active
                    if params.invert.value() {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Listen:").size(11.5).color(coral));
                            let cur_s = params.invert_scope.value();
                            for (sc, label) in [
                                (InvertScope::FullChain, "All"),
                                (InvertScope::Background, "Noise"),
                                (InvertScope::Reverb, "Room"),
                                (InvertScope::Voice, "Polish"),
                            ] {
                                if ui.selectable_label(cur_s == sc, label).clicked() {
                                    setter.set_parameter(&params.invert_scope, sc);
                                }
                            }
                        });
                    }

                    ui.add_space(22.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // ── SLIM BOTTOM DOCK (progressive disclosure) ───────────────
                    let mut open = meters.show_advanced.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        // Voice profile picker
                        let current_profile = params.voice_profile.value();
                        egui::ComboBox::from_id_salt("profile_select")
                            .selected_text(format!("{current_profile:?}"))
                            .width(126.0)
                            .show_ui(ui, |ui| {
                                for prof in VoiceProfile::ALL {
                                    if ui
                                        .selectable_label(current_profile == prof, format!("{prof:?}"))
                                        .clicked()
                                    {
                                        setter.set_parameter(&params.voice_profile, prof);
                                    }
                                }
                            });

                        ui.add_space(12.0);

                        // Capture-on-Play pill
                        let analyze = params.analyze_capture.value();
                        let rec = capture.is_recording.load(Ordering::Relaxed);
                        let cap_s = capture.captured_seconds();
                        let max_s = capture.max_seconds().max(1.0);
                        let lbl = if rec {
                            egui::RichText::new("● Capturing").color(coral).strong().size(12.0)
                        } else if analyze {
                            egui::RichText::new("Armed").color(amber).size(12.0)
                        } else {
                            egui::RichText::new("Capture").size(12.0)
                        };
                        if ui
                            .selectable_label(analyze, lbl)
                            .on_hover_text("Capture incoming audio while playing (for speaker export)")
                            .clicked()
                        {
                            setter.set_parameter(&params.analyze_capture, !analyze);
                        }

                        if analyze || cap_s > 0.05 {
                            ui.add(
                                egui::ProgressBar::new((cap_s / max_s).clamp(0.0, 1.0))
                                    .desired_width(110.0)
                                    .text(format!("{cap_s:.1}s")),
                            );
                        }
                        if cap_s > 0.05 {
                            if ui.small_button("Export").on_hover_text("Save WAV capture").clicked() {
                                capture.separate_requested.store(true, Ordering::Release);
                            }
                            if ui.small_button("×").on_hover_text("Clear capture").clicked() {
                                capture.clear_requested.store(true, Ordering::Release);
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(if open { "Less -" } else { "More +" })
                                .clicked()
                            {
                                open = !open;
                                meters.show_advanced.store(open, Ordering::Relaxed);
                            }
                        });
                    });

                    // ── EXPANDABLE STUDIO DRAWER (every pro tool, 1 click away) ─
                    if open {
                        ui.add_space(12.0);
                        egui::Frame::new()
                            .fill(Color32::from_rgb(28, 30, 37))
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(44, 48, 57)))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    knobs::rotary_knob(ui, setter, &params.warmth, "Warmth", amber, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.breath, "Breath", cyan, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.reverb, "Room", amber, 36.0, 0.0, params.reverb_bypass.value());
                                    knobs::rotary_knob(ui, setter, &params.demud_trim, "De-Mud", mint, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.presence_trim, "Pres", mint, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.deess_trim, "De-Ess", mint, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.level_density, "Level", amber, 36.0, 0.0, false);
                                    knobs::rotary_knob(ui, setter, &params.output_gain_db, "Out", subtle, 36.0, 0.0, false);
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let cur_t = params.platform_target.value();
                                    for (t, lbl) in [
                                        (PlatformTarget::Raw, "Raw"),
                                        (PlatformTarget::YouTube, "-14"),
                                        (PlatformTarget::Podcast, "-16"),
                                        (PlatformTarget::Broadcast, "-24"),
                                    ] {
                                        if ui.selectable_label(cur_t == t, lbl).on_hover_text("Target LUFS").clicked() {
                                            setter.set_parameter(&params.platform_target, t);
                                        }
                                    }
                                    ui.add_space(10.0);
                                    let m = params.match_loudness.value();
                                    if ui.selectable_label(m, "Match").clicked() {
                                        setter.set_parameter(&params.match_loudness, !m);
                                    }
                                    let pg = params.plosive_guard.value();
                                    if ui.selectable_label(pg, "Plosives").clicked() {
                                        setter.set_parameter(&params.plosive_guard, !pg);
                                    }
                                    let rb = params.reverb_bypass.value();
                                    if ui.selectable_label(!rb, "Room DSP").clicked() {
                                        setter.set_parameter(&params.reverb_bypass, !rb);
                                    }
                                    let d = params.reverb_decay.value();
                                    for (v, lbl) in [
                                        (ReverbDecay::Fast, "F"),
                                        (ReverbDecay::Medium, "M"),
                                        (ReverbDecay::Slow, "S"),
                                    ] {
                                        if ui.selectable_label(d == v, lbl).on_hover_text("Room decay").clicked() {
                                            setter.set_parameter(&params.reverb_decay, v);
                                        }
                                    }
                                    let lim = params.capture_limit.value();
                                    for (c, lbl) in [
                                        (CaptureLimit::Sec10, "10s"),
                                        (CaptureLimit::Sec30, "30s"),
                                        (CaptureLimit::Sec60, "60s"),
                                    ] {
                                        if ui.selectable_label(lim == c, lbl).on_hover_text("Capture max").clicked() {
                                            setter.set_parameter(&params.capture_limit, c);
                                        }
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let lat = meters.latency_samples.load(Ordering::Relaxed);
                                        let sr = meters.sample_rate.load(Ordering::Relaxed).max(1.0);
                                        ui.label(
                                            egui::RichText::new(format!("{:.0} ms", (lat / sr) * 1000.0))
                                                .monospace()
                                                .size(11.0)
                                                .color(subtle),
                                        );
                                    });
                                });
                            });
                    }
                    });
                });
        },
    )
}
