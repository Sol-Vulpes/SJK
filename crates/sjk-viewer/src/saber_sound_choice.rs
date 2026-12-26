//! The saber sounds a player hears for their sabers, chosen apart from the saber shader
//! they wear (`docs/unlockables.md`, "Saber sounds"; Nib's idea, 18/10/2026): follow
//! the shader (the default, the sounds came with the blade before), the stock sounds,
//! or the sound set of any saber shader the player owns.
//!
//! `cg_saberSounds` (archived) holds the choice: empty to follow, `stock`, or a blade
//! skin's unlock id. The own choice is gated like the blade ([`SoundChoice::own`]: a
//! shader not owned follows the blade), travels in the look (`saber_sounds`) through
//! the SJK hub, and other SJK players hear it ([`SoundChoice::sound_skin`]). A look
//! without the field (an older client or hub) follows the blade, as before.
//!
//! Over it a player may make a mix of their own ([`crate::saber_mix`]).
//!
//! The Saber page and the sounds page preview what they show: [`post_preview`] leaves it in
//! a mailbox and the frames play it ([`GpuState::play_sound_previews`]), as the interface
//! cues are.

use crate::saber_mix::{Loudness, Mix, Mixed, Part};
#[cfg(not(test))]
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Archived: the saber sounds chosen apart from the blade.
pub(crate) const CVAR: &str = "cg_saberSounds";

/// The value of [`CVAR`] (and of a look's `saber_sounds`) for the stock sounds.
pub(crate) const STOCK: &str = "stock";

/// Which saber sounds a player hears for their sabers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum SoundChoice {
    /// The sounds of the shader worn (none for the stock blade): what every look meant
    /// before the choice, and what an older client's look still means.
    #[default]
    Follow,
    /// The stock saber sounds, whatever the blade.
    Stock,
    /// The sound set of this blade skin (a catalogue id), whatever the blade.
    Shader(&'static str),
}

impl SoundChoice {
    /// The choice `value` names (`cg_saberSounds`, a look's `saber_sounds`): empty or
    /// an id this client does not know (a newer client's shader) follows the blade.
    pub(crate) fn parse(value: &str) -> Self {
        let value = value.trim();
        if value.eq_ignore_ascii_case(STOCK) {
            return Self::Stock;
        }
        crate::unlockables::blade_skin(value).map_or(Self::Follow, |skin| Self::Shader(skin.id))
    }

    /// The local player's own choice from `setting`: a shader's sounds only while their
    /// profile lists it (`owned`), as for the blade; one not owned follows the blade.
    pub(crate) fn own(setting: &str, owned: impl Fn(&str) -> bool) -> Self {
        match Self::parse(setting) {
            Self::Shader(id) if !owned(id) => Self::Follow,
            choice => choice,
        }
    }

    /// The wire and setting form: empty, [`STOCK`] or the unlock id.
    pub(crate) fn wire(self) -> &'static str {
        match self {
            Self::Follow => "",
            Self::Stock => STOCK,
            Self::Shader(id) => id,
        }
    }

    /// The blade skin whose sounds play for a player wearing `blade` (`None` the stock
    /// blade) with this choice; `None` for the stock sounds. Whether that skin's pack
    /// is loaded is the caller's to check (a set not loaded plays the stock sounds).
    pub(crate) fn sound_skin(self, blade: Option<&'static str>) -> Option<&'static str> {
        match self {
            Self::Follow => blade,
            Self::Stock => None,
            Self::Shader(id) => Some(id),
        }
    }

    /// The choice's name, as the Saber tab shows it.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Follow => "Follow the kyber",
            Self::Stock => "Stock sounds",
            Self::Shader(id) => crate::unlockables::blade_skin(id).map_or(id, |skin| skin.name),
        }
    }
}

/// What a preview plays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Preview {
    /// The blade skin whose sounds are the whole set, `None` the stock ones.
    pub(crate) whole: Option<&'static str>,
    pub(crate) mix: Mix,
    pub(crate) loudness: Loudness,
    /// One part alone, or all four as a fight has them.
    pub(crate) part: Option<Part>,
}

#[cfg(not(test))]
static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);

#[cfg(test)]
thread_local! {
    /// Each test thread's own mailbox, as tests run side by side.
    static PREVIEW: std::cell::Cell<Option<Preview>> = const { std::cell::Cell::new(None) };
}

/// Ask the next frame to play `preview` once, on the interface's source.
pub(crate) fn post_preview(preview: Preview) {
    #[cfg(not(test))]
    if let Ok(mut posted) = PREVIEW.lock() {
        *posted = Some(preview);
    }
    #[cfg(test)]
    PREVIEW.with(|posted| posted.set(Some(preview)));
}

/// The preview posted since the last call, if any.
pub(crate) fn take_preview() -> Option<Preview> {
    #[cfg(not(test))]
    return PREVIEW.lock().ok().and_then(|mut preview| preview.take());
    #[cfg(test)]
    PREVIEW.with(std::cell::Cell::take)
}

/// A preview's sounds still to come: when, on which of the interface's channels, and the file.
#[derive(Default)]
pub(crate) struct Playing(Vec<(Instant, usize, String)>);

impl Playing {
    /// The channel a hum plays on; putting the saber away cuts it.
    const HUM: usize = 1;

    /// `mixed`'s sounds from `now` on: `part` alone, or the saber drawn, humming, swung three
    /// times and put away.
    fn begin(&mut self, mixed: &Mixed, part: Option<Part>, now: Instant) {
        let swing = |at: usize| (420 * at as u64, 2 + at, mixed.files(Part::Swing)[at]);
        let one = |part: Part, at, channel| (at, channel, mixed.files(part)[0]);
        let cues = match part {
            Some(Part::Swing) => [0, 1, 2].map(swing).to_vec(),
            Some(part @ Part::On) => vec![one(part, 0, 0)],
            Some(part) => vec![one(part, 0, Self::HUM)],
            None => {
                let mut cues = vec![one(Part::On, 0, 0), one(Part::Hum, 150, Self::HUM)];
                cues.extend(
                    [0, 1, 2]
                        .map(swing)
                        .map(|(at, on, file)| (at + 1_300, on, file)),
                );
                cues.push(one(Part::Off, 2_900, Self::HUM));
                cues
            }
        };
        self.0 = cues
            .into_iter()
            .map(|(at, channel, file)| (now + Duration::from_millis(at), channel, file.to_owned()))
            .collect();
    }

    /// The sounds due by `now`.
    fn due(&mut self, now: Instant) -> Vec<(usize, String)> {
        let mut due = Vec::new();
        self.0.retain(|(at, channel, file)| {
            if *at <= now {
                due.push((*channel, file.clone()));
            }
            *at > now
        });
        due
    }
}

impl crate::GpuState {
    /// Play what the Saber pages asked to hear and what is left of the last they did, read
    /// from the packs below the game data.
    pub(crate) fn play_sound_previews(&mut self, game_audio: &mut Option<crate::GameAudio>) {
        let now = Instant::now();
        if let Some(preview) = take_preview() {
            let whole = preview.whole.and_then(|id| self.blade_skins.get(id));
            let mixed = Mixed::new(
                preview.mix,
                preview.loudness,
                whole.map(|skin| &skin.def.sounds),
                &self.blade_skins,
            );
            self.sound_preview.begin(&mixed, preview.part, now);
        }
        let due = self.sound_preview.due(now);
        let (false, Some(audio), Some(vfs)) = (due.is_empty(), game_audio.as_mut(), &self.vfs)
        else {
            return;
        };
        let vfs = vfs.with_lower(self.blade_skins.packs()).and_then(|vfs| {
            crate::saber_mix::with_tuned(&vfs, due.iter().map(|(_, file)| file.as_str()))
        });
        if let Ok(vfs) = vfs {
            for (channel, file) in &due {
                audio.play_preview(&vfs, *channel, file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which sound set plays for a wearer: the blade's while following, none for stock,
    /// the chosen shader's whatever the blade; an older client's look (no field) and an
    /// unknown id follow the blade.
    #[test]
    fn the_sound_set_follows_the_blade_unless_chosen() {
        let sun = Some("saber_sun");
        assert_eq!(SoundChoice::parse("").sound_skin(sun), sun);
        assert_eq!(SoundChoice::parse("").sound_skin(None), None);
        assert_eq!(SoundChoice::parse("stock").sound_skin(sun), None);
        assert_eq!(SoundChoice::parse("STOCK").sound_skin(sun), None);
        assert_eq!(
            SoundChoice::parse("saber_void").sound_skin(sun),
            Some("saber_void")
        );
        assert_eq!(
            SoundChoice::parse("Saber_Void").sound_skin(None),
            Some("saber_void"),
            "a kyber's sounds on the stock blade, by the catalogue's id"
        );
        assert_eq!(
            SoundChoice::parse("saber_from_a_newer_client").sound_skin(sun),
            sun
        );
        for choice in [
            SoundChoice::Follow,
            SoundChoice::Stock,
            SoundChoice::Shader("saber_void"),
        ] {
            assert_eq!(SoundChoice::parse(choice.wire()), choice, "{choice:?}");
        }
    }

    /// The own choice of a shader's sounds holds only while the profile lists it; stock
    /// and following need nothing.
    #[test]
    fn the_own_choice_of_a_shaders_sounds_needs_it_owned() {
        let owns_void = |id: &str| id == "saber_void";
        assert_eq!(
            SoundChoice::own("saber_void", owns_void),
            SoundChoice::Shader("saber_void")
        );
        assert_eq!(
            SoundChoice::own("saber_sun", owns_void),
            SoundChoice::Follow
        );
        assert_eq!(SoundChoice::own("stock", |_| false), SoundChoice::Stock);
        assert_eq!(SoundChoice::own("", |_| true), SoundChoice::Follow);
    }

    #[test]
    fn a_preview_is_taken_once() {
        let of = |whole| Preview {
            whole,
            mix: Mix::default(),
            loudness: Loudness::default(),
            part: None,
        };
        post_preview(of(Some("saber_sun")));
        post_preview(of(None));
        assert_eq!(take_preview(), Some(of(None)), "the latest wins");
        assert_eq!(take_preview(), None);
    }

    #[test]
    fn a_whole_preview_plays_every_part_in_a_fights_order() {
        let skins = crate::saber_skins::LoadedSkins::default();
        let mix = Mix::parse("on:set_song;swing:set_song");
        let mixed = Mixed::new(mix, Loudness::default(), None, &skins);
        let start = Instant::now();
        let mut playing = Playing::default();
        playing.begin(&mixed, None, start);
        assert_eq!(
            playing.due(start),
            [(0, "sound/sjk/sabers/song/on.wav".to_owned())]
        );
        assert!(playing.due(start).is_empty(), "once");
        let rest = playing.due(start + Duration::from_secs(5));
        let files: Vec<_> = rest.iter().map(|(_, file)| file.as_str()).collect();
        assert_eq!(
            files,
            [
                "sound/weapons/saber/saberhum1.wav",
                "sound/sjk/sabers/song/swing1.wav",
                "sound/sjk/sabers/song/swing2.wav",
                "sound/sjk/sabers/song/swing3.wav",
                "sound/weapons/saber/saberoff.wav",
            ]
        );
        playing.begin(&mixed, Some(Part::Off), start);
        assert_eq!(playing.due(start).len(), 1);
    }
}
