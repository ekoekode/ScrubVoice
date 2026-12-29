use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

use crate::profiles::VoiceProfile;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendMode {
    #[default]
    #[name = "Auto (Fast Live / HQ Render)"]
    Auto,
    #[name = "Fast (DFN3-LL)"]
    FastDfn3,
    #[name = "HQ (DPDFNet / ONNX)"]
    HqOnnx,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InvertScope {
    #[default]
    #[name = "Full Chain"]
    FullChain,
    #[name = "Background"]
    Background,
    #[name = "Reverb"]
    Reverb,
    #[name = "Voice"]
    Voice,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlatformTarget {
    #[default]
    #[name = "Raw"]
    Raw,
    #[name = "YouTube (-14)"]
    YouTube,
    #[name = "Podcast (-16)"]
    Podcast,
    #[name = "Broadcast (-24)"]
    Broadcast,
}

impl PlatformTarget {
    pub fn target_lufs(self) -> Option<f32> {
        match self {
            PlatformTarget::Raw => None,
            PlatformTarget::YouTube => Some(-14.0),
            PlatformTarget::Podcast => Some(-16.0),
            PlatformTarget::Broadcast => Some(-24.0),
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReverbDecay {
    #[name = "Fast"]
    Fast,
    #[default]
    #[name = "Medium"]
    Medium,
    #[name = "Slow"]
    Slow,
}

impl ReverbDecay {
    pub fn release_ms(self) -> f32 {
        match self {
            ReverbDecay::Fast => 85.0,
            ReverbDecay::Medium => 160.0,
            ReverbDecay::Slow => 280.0,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureLimit {
    #[name = "10s"]
    Sec10,
    #[default]
    #[name = "30s"]
    Sec30,
    #[name = "60s"]
    Sec60,
}

impl CaptureLimit {
    pub fn seconds(self) -> f32 {
        match self {
            CaptureLimit::Sec10 => 10.0,
            CaptureLimit::Sec30 => 30.0,
            CaptureLimit::Sec60 => 60.0,
        }
    }
}

#[derive(Params)]
pub struct ClearerVoiceParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    // --- Hero Trio ---
    #[id = "background"]
    pub background: FloatParam,

    #[id = "background_bypass"]
    pub background_bypass: BoolParam,

    #[id = "reverb"]
    pub reverb: FloatParam,

    #[id = "reverb_bypass"]
    pub reverb_bypass: BoolParam,

    #[id = "voice"]
    pub voice: FloatParam,

    #[id = "voice_bypass"]
    pub voice_bypass: BoolParam,

    // --- Secondary Row ---
    #[id = "warmth"]
    pub warmth: FloatParam,

    #[id = "breath"]
    pub breath: FloatParam,

    #[id = "mix"]
    pub mix: FloatParam,

    // --- Modes & Profiles ---
    #[id = "voice_profile"]
    pub voice_profile: EnumParam<VoiceProfile>,

    #[id = "backend_mode"]
    pub backend_mode: EnumParam<BackendMode>,

    #[id = "platform_target"]
    pub platform_target: EnumParam<PlatformTarget>,

    // --- Invert / Delta ---
    #[id = "invert"]
    pub invert: BoolParam,

    #[id = "invert_scope"]
    pub invert_scope: EnumParam<InvertScope>,

    // --- Utility ---
    #[id = "match_loudness"]
    pub match_loudness: BoolParam,

    #[id = "bypass"]
    pub bypass: BoolParam,

    #[id = "input_gain_db"]
    pub input_gain_db: FloatParam,

    #[id = "output_gain_db"]
    pub output_gain_db: FloatParam,

    // --- Capture-on-Play Analyze ---
    #[id = "analyze_capture"]
    pub analyze_capture: BoolParam,

    #[id = "capture_limit"]
    pub capture_limit: EnumParam<CaptureLimit>,

    // --- Advanced Drawer Trims ---
    #[id = "demud_trim"]
    pub demud_trim: FloatParam,

    #[id = "presence_trim"]
    pub presence_trim: FloatParam,

    #[id = "deess_trim"]
    pub deess_trim: FloatParam,

    #[id = "level_density"]
    pub level_density: FloatParam,

    #[id = "reverb_decay"]
    pub reverb_decay: EnumParam<ReverbDecay>,

    #[id = "plosive_guard"]
    pub plosive_guard: BoolParam,

    #[id = "solo_deess"]
    pub solo_deess: BoolParam,

    #[id = "solo_demud"]
    pub solo_demud: BoolParam,
}

impl Default for ClearerVoiceParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(620, 460),

            background: FloatParam::new("Clean (AI)", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(15.0)),

            background_bypass: BoolParam::new("Clean (AI) Bypass", false),

            reverb: FloatParam::new("Reverb", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(15.0)),

            reverb_bypass: BoolParam::new("Reverb Bypass", true),

            voice: FloatParam::new("Polish", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(15.0)),

            voice_bypass: BoolParam::new("Polish Bypass", true),

            warmth: FloatParam::new("Warmth / Body", 0.0, FloatRange::SymmetricalSkewed { min: -1.0, max: 1.0, factor: 1.0, center: 0.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(15.0)),

            breath: FloatParam::new("Breath / Mouth", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(15.0)),

            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage())
                .with_smoother(SmoothingStyle::Linear(10.0)),

            voice_profile: EnumParam::new("Voice Profile", VoiceProfile::Natural),
            backend_mode: EnumParam::new("Quality Mode", BackendMode::Auto),
            platform_target: EnumParam::new("Platform Target", PlatformTarget::Raw),

            invert: BoolParam::new("Invert Effect", false),
            invert_scope: EnumParam::new("Invert Scope", InvertScope::FullChain),

            match_loudness: BoolParam::new("Match Loudness", false),
            bypass: BoolParam::new("Bypass", false),

            input_gain_db: FloatParam::new(
                "Input Gain",
                0.0,
                FloatRange::Linear { min: -18.0, max: 18.0 },
            )
            .with_unit(" dB")
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            output_gain_db: FloatParam::new(
                "Output Gain",
                0.0,
                FloatRange::Linear { min: -18.0, max: 18.0 },
            )
            .with_unit(" dB")
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            analyze_capture: BoolParam::new("Analyze Capture", false),
            capture_limit: EnumParam::new("Capture Limit", CaptureLimit::Sec30),

            demud_trim: FloatParam::new("De-Mud Trim", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            presence_trim: FloatParam::new("Presence Trim", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            deess_trim: FloatParam::new("De-Ess Trim", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            level_density: FloatParam::new("Level / Density", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            reverb_decay: EnumParam::new("Reverb Decay", ReverbDecay::Medium),
            plosive_guard: BoolParam::new("Plosive Guard", false),
            solo_deess: BoolParam::new("Solo De-Ess Band", false),
            solo_demud: BoolParam::new("Solo De-Mud Band", false),
        }
    }
}
