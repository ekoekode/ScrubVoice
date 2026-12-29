use nih_plug::prelude::Enum;

/// DSP voicing curves tuned for common speaking voices and mic setups.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceProfile {
    #[default]
    #[name = "Natural / Podcast"]
    Natural,
    #[name = "Deep / Baritone"]
    DeepBaritone,
    #[name = "Bright / Soprano"]
    BrightSoprano,
    #[name = "Broadcast / Radio"]
    BroadcastRadio,
    #[name = "Lavalier Rescue"]
    LavalierRescue,
    #[name = "Live / Sermon"]
    LiveSermon,
}

#[derive(Debug, Clone, Copy)]
pub struct ProfileCurve {
    pub hpf_hz: f32,
    pub demud_hz: f32,
    pub demud_q: f32,
    pub demud_max_cut_db: f32,
    pub presence_hz: f32,
    pub presence_q: f32,
    pub presence_max_boost_db: f32,
    pub deess_hz: f32,
    pub deess_max_cut_db: f32,
    pub warmth_hz: f32,
    pub warmth_max_db: f32,
    pub leveler_max_ratio: f32,
    pub leveler_threshold_db: f32,
    pub target_makeup_db: f32,
}

impl VoiceProfile {
    pub const ALL: [VoiceProfile; 6] = [
        VoiceProfile::Natural,
        VoiceProfile::DeepBaritone,
        VoiceProfile::BrightSoprano,
        VoiceProfile::BroadcastRadio,
        VoiceProfile::LavalierRescue,
        VoiceProfile::LiveSermon,
    ];

    pub fn curve(self) -> ProfileCurve {
        match self {
            VoiceProfile::Natural => ProfileCurve {
                hpf_hz: 85.0,
                demud_hz: 310.0,
                demud_q: 1.4,
                demud_max_cut_db: 5.5,
                presence_hz: 3200.0,
                presence_q: 0.9,
                presence_max_boost_db: 4.0,
                deess_hz: 6600.0,
                deess_max_cut_db: 7.0,
                warmth_hz: 180.0,
                warmth_max_db: 4.5,
                leveler_max_ratio: 3.5,
                leveler_threshold_db: -20.0,
                target_makeup_db: 2.5,
            },
            VoiceProfile::DeepBaritone => ProfileCurve {
                hpf_hz: 75.0,
                demud_hz: 240.0,
                demud_q: 1.2,
                demud_max_cut_db: 7.5,
                presence_hz: 3500.0,
                presence_q: 0.85,
                presence_max_boost_db: 4.8,
                deess_hz: 5800.0,
                deess_max_cut_db: 6.0,
                warmth_hz: 150.0,
                warmth_max_db: 4.0,
                leveler_max_ratio: 3.8,
                leveler_threshold_db: -21.0,
                target_makeup_db: 2.8,
            },
            VoiceProfile::BrightSoprano => ProfileCurve {
                hpf_hz: 110.0,
                demud_hz: 380.0,
                demud_q: 1.5,
                demud_max_cut_db: 4.5,
                presence_hz: 2900.0,
                presence_q: 1.0,
                presence_max_boost_db: 2.8,
                deess_hz: 7400.0,
                deess_max_cut_db: 9.5,
                warmth_hz: 220.0,
                warmth_max_db: 5.5,
                leveler_max_ratio: 3.2,
                leveler_threshold_db: -20.0,
                target_makeup_db: 2.2,
            },
            VoiceProfile::BroadcastRadio => ProfileCurve {
                hpf_hz: 80.0,
                demud_hz: 280.0,
                demud_q: 1.3,
                demud_max_cut_db: 6.5,
                presence_hz: 3400.0,
                presence_q: 0.8,
                presence_max_boost_db: 5.5,
                deess_hz: 6400.0,
                deess_max_cut_db: 8.5,
                warmth_hz: 140.0,
                warmth_max_db: 6.0,
                leveler_max_ratio: 5.5,
                leveler_threshold_db: -24.0,
                target_makeup_db: 4.5,
            },
            VoiceProfile::LavalierRescue => ProfileCurve {
                hpf_hz: 95.0,
                demud_hz: 360.0,
                demud_q: 1.1,
                demud_max_cut_db: 9.0,
                presence_hz: 3800.0,
                presence_q: 0.9,
                presence_max_boost_db: 6.0,
                deess_hz: 6800.0,
                deess_max_cut_db: 7.5,
                warmth_hz: 200.0,
                warmth_max_db: 4.0,
                leveler_max_ratio: 4.2,
                leveler_threshold_db: -22.0,
                target_makeup_db: 3.2,
            },
            VoiceProfile::LiveSermon => ProfileCurve {
                hpf_hz: 90.0,
                demud_hz: 320.0,
                demud_q: 1.35,
                demud_max_cut_db: 6.0,
                presence_hz: 3100.0,
                presence_q: 0.9,
                presence_max_boost_db: 4.2,
                deess_hz: 6500.0,
                deess_max_cut_db: 8.0,
                warmth_hz: 185.0,
                warmth_max_db: 4.0,
                leveler_max_ratio: 6.0,
                leveler_threshold_db: -26.0,
                target_makeup_db: 5.0,
            },
        }
    }
}
