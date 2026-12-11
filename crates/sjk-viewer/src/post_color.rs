//! Retained display/scene policy. Callbacks run on edits, not during HUD construction.
use sjk_shell::{CvarDefinition, CvarError, CvarFlags, CvarRegistry, CvarValue};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

#[path = "post_grade.rs"]
/// Colour moods (`r_colorMood`).
pub(crate) mod grade;

/// Scene grading and display gamma, independent of simulation and asset formats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Policy {
    /// Stock display exponent control, clamped to 0.5–3.0.
    pub(crate) gamma: f32,
    /// The curve over the scene before HUD composition (`r_toneCurve`): 0 none, 1 filmic,
    /// 2 soft.
    pub(crate) tonemap: u32,
    /// Add conservative scene brightness bloom, never to HUD elements.
    pub(crate) bloom: bool,
    /// Dynamic glow resources (`r_DynamicGlow` and the blur size and style).
    pub(crate) glow: super::glow::Policy,
    /// Contrast-adaptive sharpening of the scene (`r_sharpen`), 0 (off) to 1.
    pub(crate) sharpen: f32,
    /// Colour mood of the scene (`r_colorMood`), never of the HUD.
    pub(crate) look: grade::Look,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            gamma: 1.0,
            tonemap: 0,
            bloom: false,
            glow: super::glow::Policy::default(),
            sharpen: 0.0,
            look: grade::Look::default(),
        }
    }
}

/// The scene sharpening cvar, 0 (off, the stock image) to 100 %.
pub(crate) const SHARPEN_CVAR: &str = "r_sharpen";
/// The most [`SHARPEN_CVAR`] takes: RCAS's full strength.
pub(crate) const SHARPEN_MAX: i64 = 100;

/// Snapshot-safe policy shared with console-free world-install workers.
#[derive(Clone)]
pub(crate) struct Settings(Arc<[AtomicU32; 6]>, super::glow::Settings);

impl Default for Settings {
    fn default() -> Self {
        Self(
            Arc::new([
                AtomicU32::new(1.0_f32.to_bits()),
                AtomicU32::new(0),
                // Bloom, on like the registered `r_sceneBloom` default.
                AtomicU32::new(1),
                // Sharpening, off like the registered `r_sharpen` default.
                AtomicU32::new(0),
                // No colour mood, at its whole strength once there is one.
                AtomicU32::new(0),
                AtomicU32::new(grade::STRENGTH_MAX as u32),
            ]),
            super::glow::Settings::default(),
        )
    }
}

impl Settings {
    /// Subscribe before loading archived config. No frame-time name lookup or formatting.
    pub(crate) fn bind(cvars: &mut CvarRegistry) -> Result<Self, CvarError> {
        cvars.register(CvarDefinition::new(
            "r_toneCurve",
            0_i64,
            CvarFlags::ARCHIVE,
            "Optional LDR scene curve (0 off, 1 filmic, 2 soft: half as strong, white stays white); \
             applies immediately",
        ))?;
        // SJK's default look adds the conservative scene bloom (Sol's choice); r_sceneBloom 0
        // keeps authored glow alone.
        cvars.register(CvarDefinition::new(
            "r_sceneBloom",
            1_i64,
            CvarFlags::ARCHIVE,
            "Scene bloom (0 off, 1 on); applies immediately, never blooms HUD",
        ))?;
        // Off by default: the stock image (AGENTS.md, defaults are stock JKA).
        cvars.register(CvarDefinition::new(
            SHARPEN_CVAR,
            0_i64,
            CvarFlags::ARCHIVE,
            "Scene sharpening against blur, 0 off to 100 (RCAS); the HUD and menus are not              sharpened; applies immediately",
        ))?;
        cvars.register(CvarDefinition::new(
            grade::MOOD_CVAR,
            0_i64,
            CvarFlags::ARCHIVE,
            "Colour mood of the scene, never the HUD: 0 off, 1 Cinema, 2 Vivid, 3 Golden hour, \
             4 Moonlight, 5 Blossom, 6 Aurora, 7 Neon, 8 Ember, 9 Old film, 10 Noir; applies \
             immediately",
        ))?;
        cvars.register(CvarDefinition::new(
            grade::STRENGTH_CVAR,
            grade::STRENGTH_MAX,
            CvarFlags::ARCHIVE,
            "How much of the colour mood shows (r_colorMood), 0 to 100; applies immediately",
        ))?;
        let settings = Self(Self::default().0, super::glow::Settings::bind(cvars)?);
        let gamma = settings.clone();
        cvars.on_change("r_gamma", move |change| {
            if let CvarValue::Float(value) = change.current {
                gamma.0[0].store(clamp_gamma(value).to_bits(), Ordering::Relaxed);
            }
        })?;
        let tone = settings.clone();
        cvars.on_change("r_toneCurve", move |change| {
            if let CvarValue::Integer(value) = change.current {
                tone.0[1].store(tone_curve(value), Ordering::Relaxed);
            }
        })?;
        let bloom = settings.clone();
        cvars.on_change("r_sceneBloom", move |change| {
            if let CvarValue::Integer(value) = change.current {
                bloom.0[2].store(u32::from(value != 0), Ordering::Relaxed);
            }
        })?;
        let sharpen = settings.clone();
        cvars.on_change(SHARPEN_CVAR, move |change| {
            if let CvarValue::Integer(value) = change.current {
                sharpen.0[3].store(clamp_sharpen(value), Ordering::Relaxed);
            }
        })?;
        let mood = settings.clone();
        cvars.on_change(grade::MOOD_CVAR, move |change| {
            if let CvarValue::Integer(value) = change.current {
                mood.0[4].store(color_mood(value), Ordering::Relaxed);
            }
        })?;
        let strength = settings.clone();
        cvars.on_change(grade::STRENGTH_CVAR, move |change| {
            if let CvarValue::Integer(value) = change.current {
                strength.0[5].store(clamp_strength(value), Ordering::Relaxed);
            }
        })?;
        // Seed the retained scalars from the registered defaults. `on_change` only fires on an
        // edit, so without this a cvar whose default is on would never reach the renderer until
        // the player toggled it — the runtime state and the cvar default are separate sources of
        // truth and this is the only place they are reconciled.
        let seeds: [(&str, usize, fn(i64) -> u32); 5] = [
            ("r_toneCurve", 1, tone_curve),
            ("r_sceneBloom", 2, |value| u32::from(value != 0)),
            (SHARPEN_CVAR, 3, clamp_sharpen),
            (grade::MOOD_CVAR, 4, color_mood),
            (grade::STRENGTH_CVAR, 5, clamp_strength),
        ];
        for (name, slot, retained) in seeds {
            if let Some(&CvarValue::Integer(value)) = cvars.get(name).map(|cvar| &cvar.value) {
                settings.0[slot].store(retained(value), Ordering::Relaxed);
            }
        }
        if let Some(&CvarValue::Float(value)) = cvars.get("r_gamma").map(|cvar| &cvar.value) {
            settings.0[0].store(clamp_gamma(value).to_bits(), Ordering::Relaxed);
        }
        Ok(settings)
    }

    /// Read retained scalars without allocation or locking.
    pub(crate) fn policy(&self) -> Policy {
        Policy {
            gamma: f32::from_bits(self.0[0].load(Ordering::Relaxed)),
            tonemap: self.0[1].load(Ordering::Relaxed),
            bloom: self.0[2].load(Ordering::Relaxed) != 0,
            glow: self.1.policy(),
            sharpen: self.0[3].load(Ordering::Relaxed) as f32 / SHARPEN_MAX as f32,
            look: grade::Look::new(
                self.0[4].load(Ordering::Relaxed),
                self.0[5].load(Ordering::Relaxed),
            ),
        }
    }

    /// Dynamic glow settings, including the per-frame ones.
    pub(crate) fn glow(&self) -> &super::glow::Settings {
        &self.1
    }
}

/// `r_toneCurve`: 2 is the soft curve, any other number but 0 the filmic one, as before
/// there were two.
fn tone_curve(value: i64) -> u32 {
    match value {
        0 => 0,
        2 => 2,
        _ => 1,
    }
}

/// `r_colorMood`: a number no mood has is none.
fn color_mood(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

/// `r_colorMoodStrength` in percent, 0 to [`grade::STRENGTH_MAX`].
fn clamp_strength(value: i64) -> u32 {
    value.clamp(0, grade::STRENGTH_MAX) as u32
}

/// `r_sharpen` in percent, 0 to [`SHARPEN_MAX`].
fn clamp_sharpen(value: i64) -> u32 {
    value.clamp(0, SHARPEN_MAX) as u32
}

/// OpenJK tr_image.cpp:1438–1464; non-finite input cannot poison the shader.
pub(crate) fn clamp_gamma(value: f64) -> f32 {
    if value.is_nan() {
        1.0
    } else {
        value.clamp(0.5, 3.0) as f32
    }
}

impl crate::GpuState {
    /// Apply edited policy; resources change only on enable/disable, never on steady frames.
    pub(crate) fn sync_post_color(&mut self) {
        let policy = self.context.post_color.policy();
        if self.post_aa.as_ref().is_some_and(|aa| aa.policy == policy) {
            return;
        }
        // Gamma, the sharpening amount and the colour mood are small uploads; only turning
        // one on or off (a display pass, the sharpening taps, the grade) rebuilds the
        // resolve.
        if let Some(aa) = &mut self.post_aa
            && aa.policy.tonemap == policy.tonemap
            && aa.policy.bloom == policy.bloom
            && aa.policy.glow == policy.glow
            && (aa.policy.gamma == 1.0) == (policy.gamma == 1.0)
            && (aa.policy.sharpen > 0.0) == (policy.sharpen > 0.0)
            && aa.policy.look.on() == policy.look.on()
        {
            aa.set_controls(&self.queue, policy);
            return;
        }
        self.post_aa = super::Runtime::configured(
            &self.device,
            &self.queue,
            self.configuration.format,
            self.context.ui_direct,
            [self.configuration.width, self.configuration.height],
            self.context.aa,
            policy,
            self.context.hdr,
            Some(self.scene_size()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharpening_is_off_by_default_and_follows_its_slider_live() {
        let mut cvars = CvarRegistry::new();
        cvars
            .register(CvarDefinition::new(
                "r_gamma",
                1.0_f64,
                CvarFlags::ARCHIVE,
                "test gamma",
            ))
            .expect("r_gamma");
        let settings = Settings::bind(&mut cvars).expect("the settings bind");
        let sharpen = cvars.get(SHARPEN_CVAR).expect("registered");
        assert_eq!(sharpen.value, CvarValue::Integer(0));
        assert!(sharpen.flags.contains(CvarFlags::ARCHIVE));
        assert_eq!(settings.policy().sharpen, 0.0);
        for (text, amount) in [("50", 0.5), ("100", 1.0), ("250", 1.0), ("-5", 0.0)] {
            cvars.set_text(SHARPEN_CVAR, text).expect("set");
            assert_eq!(settings.policy().sharpen, amount, "r_sharpen {text}");
        }
    }

    #[test]
    fn the_colour_mood_and_the_tone_curve_are_off_by_default_and_follow_their_rows_live() {
        let mut cvars = CvarRegistry::new();
        cvars
            .register(CvarDefinition::new(
                "r_gamma",
                1.0_f64,
                CvarFlags::ARCHIVE,
                "test gamma",
            ))
            .expect("r_gamma");
        let settings = Settings::bind(&mut cvars).expect("the settings bind");
        assert!(!settings.policy().look.on());
        assert_eq!(settings.policy().tonemap, 0);
        cvars.set_text(grade::MOOD_CVAR, "5").expect("set");
        assert_eq!(settings.policy().look, grade::Look::new(5, 100));
        cvars.set_text(grade::STRENGTH_CVAR, "40").expect("set");
        assert_eq!(settings.policy().look, grade::Look::new(5, 40));
        for (text, on) in [("99", false), ("-1", false), ("10", true), ("0", false)] {
            cvars.set_text(grade::MOOD_CVAR, text).expect("set");
            assert_eq!(settings.policy().look.on(), on, "r_colorMood {text}");
        }
        for (text, curve) in [("1", 1), ("2", 2), ("7", 1), ("0", 0)] {
            cvars.set_text("r_toneCurve", text).expect("set");
            assert_eq!(settings.policy().tonemap, curve, "r_toneCurve {text}");
        }
    }
}
