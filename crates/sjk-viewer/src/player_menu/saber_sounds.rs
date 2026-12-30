//! The SJK UI Saber page's sounds (`docs/unlockables.md`, "Saber sounds"): the saber
//! sounds the player is heard with, apart from the shader they wear. A whole set: follow the
//! shader (the default), the stock sounds, the sets made for SJK ([`crate::saber_mix::SETS`],
//! everyone's), then the sound set of every saber shader the player's hub profile lists, the
//! rarest tier first as the kybers are listed (the same holdings,
//! [`super::blade_skins::BladeChoice::owned`]). Or a mix of their own, each part from any of
//! those. The bench steps the whole sets, the sounds' page (`saber_mixer.rs`) shows it all.
//!
//! Follow, stock and a shader's are `cg_saberSounds`; an SJK set and a mix are `cg_saberMix`
//! over it. The last mix made stays offered (`cg_saberMixOwn`) while a whole set is heard.

use super::blade_skins::BladeChoice;
use crate::console::ViewerConsole;
use crate::saber_mix::{self, Loudness, Mix, Mixed, Part, Source};
use crate::saber_skins::LoadedSkins;
use crate::saber_sound_choice::{CVAR, SoundChoice};
use crate::unlockables::Unlockable;

/// A whole set of sounds the page offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Whole {
    /// Follow, stock or a shader's (`cg_saberSounds`).
    Choice(SoundChoice),
    /// One of [`saber_mix::SETS`], by id.
    Set(&'static str),
    /// The player's last own mix.
    Own,
}

/// What the page offers and which it shows chosen.
pub(super) struct SoundsChoice {
    /// The whole sets offered.
    offered: Vec<Whole>,
    /// What `cg_saberSounds` names, while it is offered; else Follow.
    under: SoundChoice,
    /// The own mix over it (`cg_saberMix`), the last one made, and how loud its parts are.
    pub(super) mix: Mix,
    own: Mix,
    pub(super) loudness: Loudness,
}

impl SoundsChoice {
    pub(super) fn new() -> Self {
        let mut choice = Self {
            offered: Vec::new(),
            under: SoundChoice::Follow,
            mix: Mix::default(),
            own: Mix::default(),
            loudness: Loudness::default(),
        };
        choice.offer(&[]);
        choice
    }

    /// Offer every whole set, with the shaders `owned`.
    fn offer(&mut self, owned: &[&'static Unlockable]) {
        self.offered.clear();
        self.offered.extend(
            [SoundChoice::Follow, SoundChoice::Stock]
                .map(Whole::Choice)
                .into_iter()
                .chain((!self.own.is_empty()).then_some(Whole::Own))
                .chain(saber_mix::SETS.iter().map(|set| Whole::Set(set.id)))
                .chain(
                    owned
                        .iter()
                        .map(|skin| Whole::Choice(SoundChoice::Shader(skin.id))),
                ),
        );
    }

    /// Take the shaders `blade` offers (the owned ones) and the settings.
    pub(super) fn read(&mut self, console: &ViewerConsole, blade: &BladeChoice) {
        let text = |cvar| console.text_value(cvar).unwrap_or_default();
        self.mix = Mix::parse(text(saber_mix::CVAR));
        self.own = Mix::parse(text(saber_mix::OWN_CVAR));
        if own_mix(self.mix) {
            self.own = self.mix;
        }
        self.loudness = Loudness::parse(text(saber_mix::LOUDNESS_CVAR));
        self.offer(blade.owned());
        let setting = SoundChoice::parse(text(CVAR));
        self.under = if self.offered.contains(&Whole::Choice(setting)) {
            setting
        } else {
            SoundChoice::Follow
        };
    }

    /// How many whole sets there are.
    pub(super) fn count(&self) -> usize {
        self.offered.len()
    }

    /// The whole set heard; `None` for a mix not kept yet.
    pub(super) fn whole(&self) -> Option<usize> {
        let heard = if self.mix.is_empty() {
            Whole::Choice(self.under)
        } else {
            match self.mix.0[0].source {
                Source::Set(id) if !own_mix(self.mix) => Whole::Set(id),
                _ => Whole::Own,
            }
        };
        self.offered.iter().position(|whole| *whole == heard)
    }

    /// Hear whole set `index` and write it, unless it is the one heard (so a shader's sounds
    /// chosen before the hub answered are kept).
    pub(super) fn pick(&mut self, console: &mut ViewerConsole, index: usize) {
        let Some(whole) = self.offered.get(index).copied() else {
            return;
        };
        if self.whole() == Some(index) {
            return;
        }
        let mix = match whole {
            Whole::Choice(choice) => {
                if choice != self.under {
                    console.set_cvar(CVAR, choice.wire());
                    self.under = choice;
                }
                Mix::default()
            }
            Whole::Set(id) => Mix::whole(Source::Set(id)),
            Whole::Own => self.own,
        };
        self.write(console, mix);
    }

    /// Hear `mix`, keeping it when it is one of the player's own.
    fn write(&mut self, console: &mut ViewerConsole, mix: Mix) {
        self.mix = mix;
        console.set_cvar(saber_mix::CVAR, &mix.wire());
        if own_mix(mix) {
            if self.own.is_empty() {
                self.offered.insert(2, Whole::Own);
            }
            self.own = mix;
            console.set_cvar(saber_mix::OWN_CVAR, &mix.wire());
        }
    }

    /// Move the whole set `direction` along, wrapping, and write it.
    pub(super) fn step(&mut self, console: &mut ViewerConsole, direction: isize) {
        let at = self.whole().unwrap_or(0);
        let next = super::controller::wrap(at, direction, self.count());
        self.pick(console, next);
    }

    /// The sources part `at` may come from: as the whole set under the mix, then every other
    /// one, none twice.
    fn sources(&self) -> Vec<Source> {
        let named = self.offered.iter().filter_map(|whole| match *whole {
            Whole::Choice(choice) if choice == self.under => None,
            Whole::Choice(SoundChoice::Follow) | Whole::Own => None,
            Whole::Choice(SoundChoice::Stock) => Some(Source::Stock),
            Whole::Choice(SoundChoice::Shader(id)) => Some(Source::Skin(id)),
            Whole::Set(id) => Some(Source::Set(id)),
        });
        std::iter::once(Source::Whole).chain(named).collect()
    }

    /// Move part `at`'s source `direction` along, wrapping, and write it.
    pub(super) fn step_part(&mut self, console: &mut ViewerConsole, at: usize, direction: isize) {
        let sources = self.sources();
        let mut mix = self.mix;
        let now = sources
            .iter()
            .position(|source| *source == mix.0[at].source)
            .unwrap_or(0);
        mix.0[at].source = sources[super::controller::wrap(now, direction, sources.len())];
        self.write(console, mix);
    }

    pub(super) fn set_pitch(&mut self, console: &mut ViewerConsole, at: usize, pitch: i8) {
        let mut mix = self.mix;
        mix.0[at].pitch = pitch;
        if mix != self.mix {
            self.write(console, mix);
        }
    }

    pub(super) fn set_loudness(&mut self, console: &mut ViewerConsole, at: usize, loudness: u8) {
        if self.loudness.0[at] != loudness {
            self.loudness.0[at] = loudness;
            console.set_cvar(saber_mix::LOUDNESS_CVAR, &self.loudness.wire());
        }
    }

    /// The blade skin whose sounds the whole set under the mix plays for a player wearing
    /// `blade` (`None` the stock sounds).
    pub(super) fn heard(&self, blade: Option<&'static str>) -> Option<&'static str> {
        self.under.sound_skin(blade)
    }

    /// Part `at`'s source by name, for a player wearing `blade`.
    pub(super) fn part_label(&self, at: usize, blade: Option<&'static Unlockable>) -> &'static str {
        match self.mix.0[at].source {
            Source::Whole => match (self.under, blade) {
                (SoundChoice::Follow, Some(blade)) => blade.name,
                (SoundChoice::Follow, None) => SoundChoice::Stock.label(),
                (choice, _) => choice.label(),
            },
            source => source.label(),
        }
    }

    /// Whole set `index`'s name and a line about it, for a player wearing `blade`.
    pub(super) fn words(
        &self,
        index: usize,
        blade: Option<&'static Unlockable>,
    ) -> (String, &'static str) {
        match self.offered[index] {
            Whole::Choice(SoundChoice::Follow) => (
                format!(
                    "Follow kyber ({})",
                    blade.map_or("stock", |blade| blade.name)
                ),
                "Whatever your blade sounds like",
            ),
            Whole::Choice(choice @ SoundChoice::Stock) => (
                choice.label().to_owned(),
                "The hilt's own, as the game has them",
            ),
            Whole::Choice(choice) => (choice.label().to_owned(), "From a kyber you own"),
            Whole::Own => ("Your own mix".to_owned(), "The last one you made here"),
            Whole::Set(id) => saber_mix::set(id)
                .map_or((id.to_owned(), ""), |set| (set.name.to_owned(), set.note)),
        }
    }

    /// The name of what is heard, for a player wearing `blade`.
    pub(super) fn label(&self, blade: Option<&'static Unlockable>) -> String {
        self.whole()
            .map_or_else(|| "Your own mix".to_owned(), |at| self.words(at, blade).0)
    }

    /// The files of each part for a player wearing `blade`, in their own pitch and loudness.
    pub(super) fn files(
        &self,
        blade: Option<&'static str>,
        skins: &LoadedSkins,
    ) -> [[String; 3]; 4] {
        let mut mix = self.mix;
        for piece in &mut mix.0 {
            piece.pitch = 0;
        }
        let whole = self.heard(blade).and_then(|id| skins.get(id));
        let mixed = Mixed::new(
            mix,
            Loudness::default(),
            whole.map(|skin| &skin.def.sounds),
            skins,
        );
        Part::ALL.map(|part| mixed.files(part).map(str::to_owned))
    }

    /// Play what is heard with `blade` worn: `part` alone, or the whole saber.
    pub(super) fn preview(&self, blade: Option<&'static str>, part: Option<Part>) {
        crate::saber_sound_choice::post_preview(crate::saber_sound_choice::Preview {
            whole: self.heard(blade),
            mix: self.mix,
            loudness: self.loudness,
            part,
        });
    }
}

/// Whether `mix` is one a player made, and not a whole SJK set.
fn own_mix(mix: Mix) -> bool {
    !mix.is_empty()
        && !matches!(mix.0[0].source, Source::Set(_) if mix == Mix::whole(mix.0[0].source))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlock(id: &str) -> sjk_identity::Unlock {
        sjk_identity::Unlock {
            holo: 0,
            solar: 0,
            id: id.to_owned(),
            granted: 1_791_336_225,
            note: String::new(),
            count: 1,
            medal: None,
            card: None,
        }
    }

    /// Follow and Stock, the SJK sets, then the owned shaders' sounds as the kybers list them;
    /// picking and stepping write `cg_saberSounds`, a shader not owned (any more) shows
    /// Follow, and what Preview plays follows the blade only while following.
    #[test]
    fn follow_stock_and_the_owned_shaders_are_offered_and_picking_writes_the_setting() {
        let directory = tempfile::tempdir().unwrap();
        let mut console = ViewerConsole::new(directory.path().join("config.cfg")).unwrap();
        let mut blade = BladeChoice::new();
        blade.preview = Some(vec![unlock("saber_void"), unlock("saber_sun")]);
        blade.read(&console);
        let mut sounds = SoundsChoice::new();
        sounds.read(&console, &blade);
        let sets = saber_mix::SETS.len();
        assert_eq!(sounds.count(), 4 + sets);
        assert_eq!(sounds.whole(), Some(0));
        assert_eq!(sounds.heard(Some("saber_sun")), Some("saber_sun"));
        sounds.pick(&mut console, 1);
        assert_eq!(console.text_value(CVAR), Some("stock"));
        assert_eq!(sounds.heard(Some("saber_sun")), None);
        // The first shader's, after the SJK sets.
        sounds.pick(&mut console, 2 + sets);
        let shader = sounds.under;
        assert!(matches!(shader, SoundChoice::Shader(_)));
        assert_eq!(console.text_value(CVAR), Some(shader.wire()));
        assert_eq!(sounds.heard(None), shader.sound_skin(None));
        sounds.read(&console, &blade);
        assert_eq!(sounds.under, shader, "read back from the setting");
        sounds.pick(&mut console, 0);
        assert_eq!(console.text_value(CVAR), Some(""), "back to follow");
        sounds.step(&mut console, 1);
        assert_eq!(console.text_value(CVAR), Some("stock"));
        sounds.step(&mut console, -1);
        // A shader's sounds no longer owned: Follow shows, the setting kept.
        console.set_cvar(CVAR, "saber_storm");
        sounds.read(&console, &blade);
        assert_eq!(sounds.whole(), Some(0));
        sounds.pick(&mut console, 0);
        assert_eq!(console.text_value(CVAR), Some("saber_storm"));
    }

    /// An SJK set is a mix of that set whole; a part changed makes the mix the player's own,
    /// which stays offered while a whole set is heard, and a next time the game starts.
    #[test]
    fn a_mix_of_ones_own_is_kept_while_a_whole_set_is_heard() {
        let directory = tempfile::tempdir().unwrap();
        let mut console = ViewerConsole::new(directory.path().join("config.cfg")).unwrap();
        let blade = BladeChoice::new();
        let mut sounds = SoundsChoice::new();
        sounds.read(&console, &blade);
        sounds.pick(&mut console, 2);
        let first = saber_mix::SETS[0].id;
        assert_eq!(sounds.offered[2], Whole::Set(first));
        assert_eq!(sounds.whole(), Some(2));
        assert_eq!(sounds.part_label(1, None), saber_mix::SETS[0].name);
        // The hum a step on: the next set's.
        sounds.step_part(&mut console, 1, 1);
        sounds.set_pitch(&mut console, 3, -2);
        assert_eq!(sounds.label(None), "Your own mix");
        assert_eq!(sounds.part_label(1, None), saber_mix::SETS[1].name);
        assert_eq!(sounds.part_label(0, None), saber_mix::SETS[0].name);
        let made = sounds.mix;
        assert_eq!(sounds.offered[2], Whole::Own);
        assert_eq!(sounds.whole(), Some(2));
        sounds.pick(&mut console, 1);
        assert_eq!(console.text_value(saber_mix::CVAR), Some(""));
        let mut later = SoundsChoice::new();
        later.read(&console, &blade);
        assert_eq!(later.whole(), Some(1), "the stock sounds");
        later.pick(&mut console, 2);
        assert_eq!(later.mix, made);
        // The loudness is its own setting and makes no mix.
        later.pick(&mut console, 0);
        later.set_loudness(&mut console, 0, 60);
        assert!(later.mix.is_empty());
        assert_eq!(
            console.text_value(saber_mix::LOUDNESS_CVAR),
            Some("60 100 100 100")
        );
    }
}
