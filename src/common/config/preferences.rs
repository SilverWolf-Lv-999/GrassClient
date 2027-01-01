use crate::common::ai::AiSettings;
use crate::common::value::{BooleanValue, NumberValue, Settings};

#[allow(non_snake_case)]
pub struct Preferences {
    pub ai: AiSettings,
    pub theme: Settings,
    pub profiles: Settings,
    pub keepBackground: BooleanValue,
    pub forceAdmin: BooleanValue,
    pub tiltEnabled: BooleanValue,
    pub glowEnabled: BooleanValue,
    pub tiltStrength: NumberValue,
    pub glowStrength: NumberValue,
    pub opacity: NumberValue,
}

impl Default for Preferences {
    fn default() -> Self {
        let ai = AiSettings::default();
        let mut theme = Settings::default();
        let mut profiles = Settings::default();
        Self {
            keepBackground: profiles.register(
                "KeepBackground",
                "Keep Running in Background",
                BooleanValue::new(true),
            ),
            forceAdmin: profiles.register("ForceAdmin", "Force Admin", BooleanValue::new(false)),
            tiltEnabled: theme.register("PanelTilt", "Panel tilt", BooleanValue::new(true)),
            tiltStrength: theme.register(
                "TiltStrength",
                "Tilt strength",
                NumberValue::new(85., 0.0..=150., 1., "%"),
            ),
            glowEnabled: theme.register("EdgeGlow", "Edge glow", BooleanValue::new(true)),
            glowStrength: theme.register(
                "GlowStrength",
                "Glow strength",
                NumberValue::new(32., 0.0..=100., 1., "%"),
            ),
            opacity: theme.register(
                "PanelOpacity",
                "Panel opacity",
                NumberValue::new(91., 60.0..=100., 1., "%"),
            ),
            ai,
            theme,
            profiles,
        }
    }
}
