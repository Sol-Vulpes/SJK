//! Colour moods (`r_colorMood`): the finished scene's colours turned towards a ready-made
//! look, under the HUD and menus. A mood is one row of [`MOODS`], numbers only; the
//! shader (`post_grade.wgsl`) knows none by name. It is part of the scene resolve, so it
//! reads no texture and adds no pass; without a mood it is compiled out.

/// The mood, 0 (off, the default) or a [`MOODS`] row counted from 1.
pub(crate) const MOOD_CVAR: &str = "r_colorMood";
/// How much of the mood shows, 0 to [`STRENGTH_MAX`] percent.
pub(crate) const STRENGTH_CVAR: &str = "r_colorMoodStrength";
/// The whole mood, the default strength.
pub(crate) const STRENGTH_MAX: i64 = 100;

/// One colour mood, on display values (0 black to 1 white), in the order applied.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mood {
    /// Its name in Settings.
    pub(crate) name: &'static str,
    /// White balance: what each channel is multiplied by, whites excepted and full colours
    /// for the most part.
    gain: [f32; 3],
    /// The colour black becomes.
    lift: [f32; 3],
    /// S-curve strength, easier on the dark half.
    contrast: f32,
    /// Added to dark tones, most at a third of white's brightness.
    shadow: [f32; 3],
    /// Added to bright tones, most at two thirds.
    light: [f32; 3],
    /// Every colour's distance from grey: 1 unchanged.
    saturation: f32,
    /// The same, for pale colours more than for full ones.
    vibrance: f32,
    /// 1 turns all but full colours grey.
    grey: f32,
    /// How much darker the corners are.
    vignette: f32,
}

/// The moods, in the order of [`MOOD_CVAR`]'s values. A saved value names its row, so new
/// ones go last.
pub(crate) const MOODS: [Mood; 10] = [
    // Teal shadows and warm lights, as films are graded.
    Mood {
        name: "Cinema",
        gain: [1.05, 1.01, 0.98],
        contrast: 0.42,
        lift: [0.0, 0.006, 0.012],
        saturation: 0.98,
        shadow: [-0.052, 0.016, 0.06],
        vibrance: 0.16,
        light: [0.074, 0.01, -0.044],
        vignette: 0.18,
        grey: 0.0,
    },
    // Richer colours and a little more contrast.
    Mood {
        name: "Vivid",
        gain: [1.06, 1.03, 1.06],
        contrast: 0.36,
        lift: [0.0, 0.0, 0.0],
        saturation: 1.08,
        shadow: [-0.006, -0.004, 0.02],
        vibrance: 0.36,
        light: [0.022, -0.004, 0.01],
        vignette: 0.0,
        grey: 0.0,
    },
    // The low sun before dusk.
    Mood {
        name: "Golden hour",
        gain: [1.11, 1.02, 0.92],
        contrast: 0.26,
        lift: [0.018, 0.009, 0.014],
        saturation: 0.99,
        shadow: [0.03, -0.012, 0.038],
        vibrance: 0.16,
        light: [0.066, 0.014, -0.016],
        vignette: 0.14,
        grey: 0.0,
    },
    // Cold and blue, a little paler.
    Mood {
        name: "Moonlight",
        gain: [0.89, 0.95, 1.17],
        contrast: 0.34,
        lift: [0.004, 0.01, 0.026],
        saturation: 0.84,
        shadow: [-0.026, 0.0, 0.056],
        vibrance: 0.16,
        light: [-0.014, -0.006, 0.058],
        vignette: 0.18,
        grey: 0.0,
    },
    // Soft lilac and pink.
    Mood {
        name: "Blossom",
        gain: [1.07, 0.99, 1.06],
        contrast: 0.24,
        lift: [0.034, 0.018, 0.04],
        saturation: 0.98,
        shadow: [0.024, -0.018, 0.054],
        vibrance: 0.22,
        light: [0.062, -0.018, 0.044],
        vignette: 0.08,
        grey: 0.0,
    },
    // Green-blue shadows under violet lights.
    Mood {
        name: "Aurora",
        gain: [0.96, 1.03, 1.05],
        contrast: 0.34,
        lift: [0.0, 0.012, 0.016],
        saturation: 1.04,
        shadow: [-0.052, 0.036, 0.05],
        vibrance: 0.3,
        light: [0.064, -0.04, 0.086],
        vignette: 0.14,
        grey: 0.0,
    },
    // Purple night and pink lights.
    Mood {
        name: "Neon",
        gain: [1.05, 0.96, 1.12],
        contrast: 0.42,
        lift: [0.012, 0.0, 0.028],
        saturation: 1.06,
        shadow: [-0.004, -0.022, 0.09],
        vibrance: 0.4,
        light: [0.066, -0.044, 0.062],
        vignette: 0.16,
        grey: 0.0,
    },
    // Dark reds and firelight.
    Mood {
        name: "Ember",
        gain: [1.14, 0.94, 0.87],
        contrast: 0.46,
        lift: [0.02, 0.004, 0.006],
        saturation: 0.92,
        shadow: [0.062, -0.02, -0.006],
        vibrance: 0.08,
        light: [0.058, -0.006, -0.03],
        vignette: 0.22,
        grey: 0.0,
    },
    // Faded blacks, pale and warm.
    Mood {
        name: "Old film",
        gain: [1.05, 1.01, 0.93],
        contrast: 0.34,
        lift: [0.06, 0.052, 0.062],
        saturation: 0.76,
        shadow: [-0.01, 0.01, 0.026],
        vibrance: 0.04,
        light: [0.046, 0.016, -0.028],
        vignette: 0.22,
        grey: 0.0,
    },
    // Black and white; blades and outlines keep their colours.
    Mood {
        name: "Noir",
        gain: [1.06, 1.06, 1.06],
        contrast: 0.52,
        lift: [0.006, 0.006, 0.008],
        saturation: 1.14,
        shadow: [0.0, 0.0, 0.0],
        vibrance: 0.0,
        light: [0.0, 0.0, 0.0],
        vignette: 0.26,
        grey: 1.0,
    },
];

/// [`MOOD_CVAR`]'s values, for its Settings row.
pub(crate) const CHOICES: [&str; MOODS.len() + 1] =
    ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];

/// The mood in use and how much of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// 0 for none, else a [`MOODS`] row counted from 1.
    pub(crate) mood: u32,
    /// 0 to 1.
    pub(crate) strength: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            mood: 0,
            strength: 1.0,
        }
    }
}

impl Look {
    /// The look of the two cvars' values; a mood this client does not know is none.
    pub(crate) fn new(mood: u32, percent: u32) -> Self {
        Self {
            mood,
            strength: percent as f32 / STRENGTH_MAX as f32,
        }
    }

    fn mood(self) -> Option<&'static Mood> {
        MOODS.get((self.mood as usize).checked_sub(1)?)
    }

    /// Whether it changes the picture at all.
    pub(crate) fn on(self) -> bool {
        self.strength > 0.0 && self.mood().is_some()
    }

    /// The shader's `ColorMood`; zeros without a mood.
    pub(crate) fn uniform(self) -> [[f32; 4]; 5] {
        let Some(mood) = self.mood() else {
            return [[0.0; 4]; 5];
        };
        let with = |[r, g, b]: [f32; 3], w| [r, g, b, w];
        [
            with(mood.gain, mood.contrast),
            with(mood.lift, mood.saturation),
            with(mood.shadow, mood.vibrance),
            with(mood.light, mood.vignette),
            [self.strength.clamp(0.0, 1.0), mood.grey, 0.0, 0.0],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_has_a_choice_and_a_name_of_its_own() {
        for (index, choice) in CHOICES.iter().enumerate() {
            assert_eq!(*choice, index.to_string());
        }
        for (index, mood) in MOODS.iter().enumerate() {
            assert!(Look::new(index as u32 + 1, 100).on(), "{}", mood.name);
            assert!(MOODS[..index].iter().all(|other| other.name != mood.name));
        }
    }

    #[test]
    fn no_mood_an_unknown_one_or_no_strength_is_off() {
        assert!(!Look::default().on());
        assert!(!Look::new(MOODS.len() as u32 + 1, 100).on());
        assert!(!Look::new(1, 0).on());
        assert_eq!(Look::default().uniform(), [[0.0; 4]; 5]);
        assert_eq!(Look::new(1, 50).uniform()[4][0], 0.5);
    }

    /// A mood recolours the game, it must not hide it: no mood darkens a dark wall by more
    /// than a fifth, corners aside.
    #[test]
    fn no_mood_hides_the_dark() {
        let luma = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        for mood in &MOODS {
            for dark in [0.08_f32, 0.15, 0.25] {
                // `mood_grade` of a grey, whose brightness saturation leaves alone.
                let toned: [f32; 3] = std::array::from_fn(|i| {
                    let c = mood.lift[i] + dark * mood.gain[i] * (1.0 - mood.lift[i]);
                    c + (c * c * (3.0 - 2.0 * c) - c) * 0.4 * mood.contrast
                });
                let tone = luma(toned);
                let graded: [f32; 3] = std::array::from_fn(|i| {
                    toned[i]
                        + 6.75
                            * tone
                            * (1.0 - tone)
                            * ((1.0 - tone) * mood.shadow[i] + tone * mood.light[i])
                });
                assert!(luma(graded) > dark * 0.8, "{} at {dark}", mood.name);
            }
        }
    }
}
