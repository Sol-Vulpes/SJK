//! A player's own mix of saber sounds (Sol, 22/12/2026; `docs/unlockables.md`, "Saber
//! sounds"): each of the four parts of a saber's sounds ([`Part`]) from another set, with
//! its own pitch, over the whole set chosen (`cg_saberSounds`, [`crate::saber_sound_choice`]).
//!
//! `cg_saberMix` (archived) holds it, and a look's `saber_mix` carries it to the other SJK
//! players through the hub: `on:set_choir@2;hum:saber_sun;swing:stock@-3`. A part left out,
//! or one naming a set this client does not know, plays as the whole set does.
//!
//! How loud each part is ([`Loudness`], `s_saberMixLoudness`) is for the player's own ears:
//! it never leaves this PC, since a saber nobody can hear is an advantage in a duel.
//!
//! The adapter and the mixer know only sets of files. A mix is one more set after the blade
//! skins' ([`Mixes`]), and a part whose pitch or loudness is changed is a file of its own
//! ([`Tuning::path`]) that the decode worker makes from the original.

use crate::blade_skin_file::Sounds;
use crate::saber_skins::{LoadedSkins, SkinIndex};
use sjk_client::SaberSoundParts;
use sjk_vfs::VirtualFileSystem;

/// Archived: the own mix.
pub(crate) const CVAR: &str = "cg_saberMix";
/// Archived: the last mix the player made, offered while they hear a whole set.
pub(crate) const OWN_CVAR: &str = "cg_saberMixOwn";
/// Archived: the four parts' loudness in per cent, in [`Part::ALL`]'s order, on this PC only.
pub(crate) const LOUDNESS_CVAR: &str = "s_saberMixLoudness";

/// How far a part's pitch goes either way, in semitones.
pub(crate) const PITCH_MAX: i8 = 5;
/// The loudest a part goes, in per cent, and the step of its slider.
pub(crate) const LOUDEST: u8 = 130;
pub(crate) const LOUDNESS_STEP: u8 = 5;

/// A set of saber sounds made for SJK, free for everyone: six files in the hub's
/// `sjk_sounds` pack, under `sound/sjk/sabers/<folder>/`.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Set {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) note: &'static str,
    folder: &'static str,
}

macro_rules! sets {
    ($($folder:literal, $name:literal, $note:literal;)*) => {
        &[$(Set {
            id: concat!("set_", $folder),
            name: $name,
            note: $note,
            folder: concat!("sound/sjk/sabers/", $folder, "/"),
        }),*]
    };
}

/// Every set, in the order the sounds page lists them.
pub(crate) const SETS: &[Set] = sets! {
    "unstable", "Unstable", "A cracked crystal that tears and spits";
    "choir", "Crystal choir", "Glass voices on an open chord";
    "colossus", "Colossus", "As low as a saber goes";
    "whisper", "Whisper", "Breath and a thread of tone";
    "steel", "Cold steel", "A true sword: the draw, the air, the ring";
    "turbine", "Turbine", "An engine that wants to go";
    "song", "Songblade", "Every cut is a note";
    "arcade", "Arcade", "Four voices and a coin slot";
};

/// The set called `id`, in any letter case.
pub(crate) fn set(id: &str) -> Option<&'static Set> {
    SETS.iter().find(|set| set.id.eq_ignore_ascii_case(id))
}

/// The game's own saber sounds, for a part of them changed in pitch or loudness (a hilt's
/// own then give way to these).
const STOCK: [[&str; 3]; 4] = [
    ["sound/weapons/saber/saberon.wav"; 3],
    ["sound/weapons/saber/saberhum1.wav"; 3],
    [
        "sound/weapons/saber/saberhup1.mp3",
        "sound/weapons/saber/saberhup2.mp3",
        "sound/weapons/saber/saberhup3.mp3",
    ],
    ["sound/weapons/saber/saberoff.wav"; 3],
];

/// A part of a saber's sounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    On,
    Hum,
    Swing,
    Off,
}

impl Part {
    pub(crate) const ALL: [Self; 4] = [Self::On, Self::Hum, Self::Swing, Self::Off];

    fn word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Hum => "hum",
            Self::Swing => "swing",
            Self::Off => "off",
        }
    }

    /// Its name on the sounds page.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::On => "Draw",
            Self::Hum => "Hum",
            Self::Swing => "Swings",
            Self::Off => "Put away",
        }
    }

    /// The files `sounds` names for it, the swings' three or the same one three times.
    fn of(self, sounds: &Sounds) -> [&str; 3] {
        match self {
            Self::On => [&sounds.on; 3],
            Self::Hum => [&sounds.hum; 3],
            Self::Swing => sounds.swings.each_ref().map(String::as_str),
            Self::Off => [&sounds.off; 3],
        }
    }

    /// Its files in `set`.
    fn in_set(self, set: &Set) -> [String; 3] {
        std::array::from_fn(|at| match self {
            Self::Swing => format!("{}swing{}.wav", set.folder, at + 1),
            _ => format!("{}{}.wav", set.folder, self.word()),
        })
    }
}

/// Where a part comes from.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Source {
    /// As the whole set chosen plays it.
    #[default]
    Whole,
    /// The hilt's own, the game's.
    Stock,
    /// One of [`SETS`], by id.
    Set(&'static str),
    /// A blade skin's, by id.
    Skin(&'static str),
}

impl Source {
    fn parse(word: &str) -> Self {
        if word.eq_ignore_ascii_case(crate::saber_sound_choice::STOCK) {
            return Self::Stock;
        }
        set(word).map_or_else(
            || crate::unlockables::blade_skin(word).map_or(Self::Whole, |skin| Self::Skin(skin.id)),
            |set| Self::Set(set.id),
        )
    }

    fn word(self) -> &'static str {
        match self {
            Self::Whole => "",
            Self::Stock => crate::saber_sound_choice::STOCK,
            Self::Set(id) | Self::Skin(id) => id,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Whole => "As the whole set",
            Self::Stock => "Stock sounds",
            Self::Set(id) => set(id).map_or(id, |set| set.name),
            Self::Skin(id) => crate::unlockables::blade_skin(id).map_or(id, |skin| skin.name),
        }
    }
}

/// One part of a mix.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Piece {
    pub(crate) source: Source,
    /// Semitones, within [`PITCH_MAX`].
    pub(crate) pitch: i8,
}

/// A player's mix, a piece for each of [`Part::ALL`]; the default changes nothing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Mix(pub(crate) [Piece; 4]);

impl Mix {
    /// Every part from `source`, in its own pitch.
    pub(crate) fn whole(source: Source) -> Self {
        Self([Piece { source, pitch: 0 }; 4])
    }

    pub(crate) fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// The mix `text` writes (`cg_saberMix`, a look's `saber_mix`).
    pub(crate) fn parse(text: &str) -> Self {
        let mut mix = Self::default();
        for entry in text.split(';') {
            let Some((word, rest)) = entry.trim().split_once(':') else {
                continue;
            };
            let Some(at) = Part::ALL
                .iter()
                .position(|part| part.word().eq_ignore_ascii_case(word))
            else {
                continue;
            };
            let (source, pitch) = rest.split_once('@').unwrap_or((rest, "0"));
            mix.0[at] = Piece {
                source: Source::parse(source.trim()),
                pitch: pitch
                    .trim()
                    .parse()
                    .unwrap_or(0i8)
                    .clamp(-PITCH_MAX, PITCH_MAX),
            };
        }
        mix
    }

    /// As [`Self::parse`] reads it; empty for a mix that changes nothing.
    pub(crate) fn wire(self) -> String {
        let mut text = String::new();
        for (part, piece) in Part::ALL.into_iter().zip(self.0) {
            if piece == Piece::default() {
                continue;
            }
            if !text.is_empty() {
                text.push(';');
            }
            text.push_str(part.word());
            text.push(':');
            text.push_str(piece.source.word());
            if piece.pitch != 0 {
                text.push_str(&format!("@{}", piece.pitch));
            }
        }
        text
    }

    /// The local player's own mix from `setting`: a blade skin's part only while their
    /// profile lists it (`owned`), else as the whole set.
    pub(crate) fn own(setting: &str, owned: impl Fn(&str) -> bool) -> Self {
        let mut mix = Self::parse(setting);
        for piece in &mut mix.0 {
            if matches!(piece.source, Source::Skin(id) if !owned(id)) {
                piece.source = Source::Whole;
            }
        }
        mix
    }
}

/// How loud each of [`Part::ALL`] is, in per cent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Loudness(pub(crate) [u8; 4]);

impl Default for Loudness {
    fn default() -> Self {
        Self([100; 4])
    }
}

impl Loudness {
    pub(crate) fn parse(text: &str) -> Self {
        let mut loudness = Self::default();
        for (part, word) in loudness.0.iter_mut().zip(text.split_whitespace()) {
            *part = word.parse::<u8>().map_or(100, |part| part.min(LOUDEST));
        }
        loudness
    }

    pub(crate) fn wire(self) -> String {
        self.0.map(|part| part.to_string()).join(" ")
    }
}

/// A sound file changed: its pitch in semitones and its loudness in per cent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Tuning {
    pub(crate) pitch: i8,
    pub(crate) loudness: u8,
}

/// The folder of the files [`Tuning::path`] names, which no pack holds.
const TUNED: &str = "sjk_tuned/";

impl Tuning {
    fn changes(self) -> bool {
        self.pitch != 0 || self.loudness != 100
    }

    /// The path `file` changed so goes by.
    pub(crate) fn path(self, file: &str) -> String {
        format!("{TUNED}{}_{}/{file}", self.pitch, self.loudness)
    }

    /// The change `path` names and the file it is of; `None` for a file as it is.
    pub(crate) fn of_path(path: &str) -> Option<(Self, &str)> {
        let (tuning, file) = path.strip_prefix(TUNED)?.split_once('/')?;
        let (pitch, loudness) = tuning.split_once('_')?;
        Some((
            Self {
                pitch: pitch.parse().ok()?,
                loudness: loudness.parse().ok()?,
            },
            file,
        ))
    }

    /// `samples` played at this pitch (faster or slower, as a tape is) and this loud.
    pub(crate) fn apply(self, samples: &[f32]) -> Vec<f32> {
        let gain = f32::from(self.loudness) / 100.0;
        if self.pitch == 0 {
            return samples.iter().map(|sample| sample * gain).collect();
        }
        let step = 2f64.powf(f64::from(self.pitch) / 12.0);
        let count = (samples.len() as f64 / step) as usize;
        (0..count)
            .map(|at| {
                let place = at as f64 * step;
                let (from, part) = (place as usize, place.fract() as f32);
                let here = samples[from.min(samples.len() - 1)];
                // Round to the start, so that a hum's loop stays closed.
                let next = samples[(from + 1) % samples.len()];
                (here + (next - here) * part) * gain
            })
            .collect()
    }
}

/// The files a player is heard with, each part's own.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Mixed {
    /// By [`Part::ALL`]; empty for the hilt's own.
    files: [[String; 3]; 4],
    /// Whether the part is heard in place of the hilt's own.
    replace: [bool; 4],
}

impl Mixed {
    /// What `mix`, this loud, plays over the whole set `whole` (`None` the stock sounds).
    pub(crate) fn new(
        mix: Mix,
        loudness: Loudness,
        whole: Option<&Sounds>,
        skins: &LoadedSkins,
    ) -> Self {
        let mut mixed = Self {
            files: Default::default(),
            replace: [false; 4],
        };
        for (at, part) in Part::ALL.into_iter().enumerate() {
            let Piece { source, pitch } = mix.0[at];
            let of_skin = |sounds: &Sounds| (part.of(sounds).map(str::to_owned), sounds.replace);
            let (files, replace) = match source {
                Source::Whole => whole.map(of_skin),
                Source::Stock => None,
                Source::Set(id) => set(id).map(|set| (part.in_set(set), true)),
                Source::Skin(id) => skins.get(id).map(|skin| of_skin(&skin.def.sounds)),
            }
            .unwrap_or_default();
            let tuning = Tuning {
                pitch,
                loudness: loudness.0[at],
            };
            (mixed.files[at], mixed.replace[at]) = if !tuning.changes() {
                (files, replace)
            } else {
                let files = if files[0].is_empty() {
                    STOCK[at].map(str::to_owned)
                } else {
                    files
                };
                (files.map(|file| tuning.path(&file)), true)
            };
        }
        mixed
    }

    /// The files of `part`, the game's own where the hilt's would play.
    pub(crate) fn files(&self, part: Part) -> [&str; 3] {
        let at = part as usize;
        if self.files[at][0].is_empty() {
            STOCK[at]
        } else {
            self.files[at].each_ref().map(String::as_str)
        }
    }

    fn set(&self) -> sjk_client::SaberSoundSet<'_> {
        let [on, hum, swings, off] = self.files.each_ref();
        let [replace_on, replace_hum, replace_swings, replace_off] = self.replace;
        sjk_client::SaberSoundSet {
            on: &on[0],
            off: &off[0],
            hum: &hum[0],
            swings: swings.each_ref().map(String::as_str),
            replace: SaberSoundParts {
                on: replace_on,
                off: replace_off,
                hum: replace_hum,
                swings: replace_swings,
            },
        }
    }
}

/// Sound `file`'s path and bytes, by its other extension when it has that one, as the game
/// finds a sound.
pub(crate) fn read_sound(vfs: &VirtualFileSystem, file: &str) -> Option<(String, Vec<u8>)> {
    if let Some(asset) = vfs.read(file).ok()? {
        return Some((file.to_owned(), asset.bytes));
    }
    let other = match file.strip_suffix(".wav") {
        Some(stem) => format!("{stem}.mp3"),
        None => format!("{}.wav", file.strip_suffix(".mp3").unwrap_or(file)),
    };
    let bytes = vfs.read(&other).ok()??.bytes;
    Some((other, bytes))
}

/// `vfs` with every changed file `sets` name in it, holding its original's bytes: the decode
/// worker changes them ([`Tuning::apply`]).
pub(crate) fn with_tuned<'a>(
    vfs: &VirtualFileSystem,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<VirtualFileSystem, sjk_vfs::VfsError> {
    let mut tuned = VirtualFileSystem::new();
    let entries: Vec<_> = paths
        .into_iter()
        .filter_map(|path| {
            let (_, file) = Tuning::of_path(path)?;
            let (found, bytes) = read_sound(vfs, file)?;
            let folder = &path[..path.len() - file.len()];
            Some((format!("{folder}{found}"), bytes))
        })
        .collect::<std::collections::HashMap<_, _>>()
        .into_iter()
        .collect();
    tuned.mount_memory("tuned saber sounds", entries)?;
    vfs.with_lower(&tuned)
}

/// The most mixes heard in one game: past it a new one plays as its whole set.
const MOST: usize = 256;

/// What a mix is made of: the whole set's blade skin, the mix and how loud.
type Recipe = (Option<SkinIndex>, Mix, Loudness);

/// The mixes heard, numbered after the loaded blade skins' sets.
#[derive(Debug, Default)]
pub(crate) struct Mixes {
    /// The loaded skins' generation the numbers and files are of.
    generation: Option<u64>,
    first: usize,
    made: Vec<(Recipe, Mixed)>,
}

impl Mixes {
    /// Take the loaded skins: new ones number the mixes anew.
    pub(crate) fn follow(&mut self, skins: &LoadedSkins) {
        if self.generation != Some(skins.generation()) {
            self.generation = Some(skins.generation());
            self.first = skins.sound_sets().len();
            self.made.clear();
        }
    }

    /// The number of the set a player is heard with whose whole set is `whole`'s.
    pub(crate) fn number(
        &mut self,
        skins: &LoadedSkins,
        whole: Option<SkinIndex>,
        mix: Mix,
        loudness: Loudness,
    ) -> Option<SkinIndex> {
        if mix.is_empty() && loudness == Loudness::default() {
            return whole;
        }
        let recipe = (whole, mix, loudness);
        let at = match self.made.iter().position(|(made, _)| *made == recipe) {
            Some(at) => at,
            None if self.made.len() >= MOST => return whole,
            None => {
                let sounds = whole.and_then(|index| skins.sounds(index));
                self.made
                    .push((recipe, Mixed::new(mix, loudness, sounds, skins)));
                self.made.len() - 1
            }
        };
        SkinIndex::try_from(self.first + at).ok()
    }

    fn get(&self, number: SkinIndex) -> Option<&Mixed> {
        let at = usize::from(number).checked_sub(self.first)?;
        self.made.get(at).map(|(_, mixed)| mixed)
    }

    /// The swing set `number`, a skin's or a mix's, plays for a stock swing's `variant`, and
    /// whether in its place.
    pub(crate) fn swing<'a>(
        &'a self,
        skins: &'a LoadedSkins,
        number: SkinIndex,
        variant: usize,
    ) -> Option<(&'a str, bool)> {
        match self.get(number) {
            Some(mixed) => Some((
                mixed.files[Part::Swing as usize][variant % 3].as_str(),
                mixed.replace[Part::Swing as usize],
            ))
            .filter(|(file, _)| !file.is_empty()),
            None => skins.swing(number, variant).map(|file| {
                let alone = skins.sounds(number).is_some_and(|sounds| sounds.replace);
                (file, alone)
            }),
        }
    }

    /// How many mixes there are, and their sets from number `from` of them.
    pub(crate) fn sets(&self, from: usize) -> Vec<sjk_client::SaberSoundSet<'_>> {
        self.made[from.min(self.made.len())..]
            .iter()
            .map(|(_, mixed)| mixed.set())
            .collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.made.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mix_reads_back_as_it_was_written() {
        for text in [
            "",
            "on:set_choir@2;hum:saber_sun;swing:stock@-3",
            "hum:@-5",
            "on:set_steel;hum:set_steel;swing:set_steel;off:set_steel",
        ] {
            assert_eq!(Mix::parse(text).wire(), text);
        }
        assert!(Mix::parse("nonsense;on;:;what:set_choir").is_empty());
        let mix = Mix::parse("ON: SET_CHOIR @ 99 ;hum:saber_from_a_newer_client@1");
        assert_eq!(mix.wire(), "on:set_choir@5;hum:@1");
        // The longest a mix can be fits the hub's field.
        let longest = SETS
            .iter()
            .map(|set| set.id)
            .chain(crate::unlockables::blade_skins().map(|skin| skin.id));
        let id = longest.max_by_key(|id| id.len()).unwrap();
        let text = ["on", "hum", "swing", "off"]
            .map(|part| format!("{part}:{id}@-5"))
            .join(";");
        assert!(text.len() <= 200, "{} {text}", text.len());
        assert_eq!(Mix::parse(&text).wire(), text);
    }

    #[test]
    fn a_shader_not_owned_leaves_its_part_to_the_whole_set() {
        let mix = Mix::own("on:saber_sun@1;off:set_choir", |_| false);
        assert_eq!(mix.wire(), "on:@1;off:set_choir");
        let mix = Mix::own("on:saber_sun@1", |id| id == "saber_sun");
        assert_eq!(mix.wire(), "on:saber_sun@1");
    }

    #[test]
    fn loudness_reads_back_and_never_passes_its_top() {
        assert_eq!(Loudness::parse(""), Loudness::default());
        assert_eq!(Loudness::parse("50 200 x"), Loudness([50, 130, 100, 100]));
        let loudness = Loudness([0, 5, 130, 100]);
        assert_eq!(Loudness::parse(&loudness.wire()), loudness);
    }

    #[test]
    fn a_part_can_come_from_anywhere_and_only_a_changed_one_is_a_file_of_its_own() {
        let skins = crate::saber_skins::tests::loaded_sample(1);
        let whole = skins.sounds(0).unwrap();
        let mixed = Mixed::new(
            Mix::parse("on:set_choir;hum:@-2;swing:stock"),
            Loudness([100, 100, 100, 40]),
            Some(whole),
            &skins,
        );
        let set = mixed.set();
        assert_eq!(set.on, "sound/sjk/sabers/choir/on.wav");
        assert_eq!(
            Tuning::of_path(set.hum),
            Some((
                Tuning {
                    pitch: -2,
                    loudness: 100
                },
                whole.hum.as_str()
            ))
        );
        assert_eq!(set.swings, [""; 3], "the hilt's own");
        assert!(set.off.ends_with(&whole.off));
        assert_eq!(
            set.replace,
            SaberSoundParts {
                on: true,
                off: true,
                hum: true,
                swings: false
            }
        );
        assert_eq!(mixed.files(Part::Swing), STOCK[2]);
        assert_eq!(Tuning::of_path("sound/weapons/saber/saberon.wav"), None);
    }

    #[test]
    fn a_higher_pitch_is_shorter_and_an_octave_up_twice_the_tone() {
        let tone: Vec<f32> = (0..4_410)
            .map(|at| (at as f32 * std::f32::consts::TAU / 100.0).sin())
            .collect();
        let crossings = |samples: &[f32]| {
            samples
                .windows(2)
                .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
                .count() as f32
                / samples.len() as f32
        };
        let tuning = |pitch, loudness| Tuning { pitch, loudness };
        let up = tuning(12, 50).apply(&tone);
        assert_eq!(up.len(), 2_205);
        assert!((crossings(&up) / crossings(&tone) - 2.0).abs() < 0.1);
        let peak = up
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!((peak - 0.5).abs() < 0.01, "{peak}");
        assert!(tuning(-5, 100).apply(&tone).len() > tone.len());
        assert!(tuning(3, 100).apply(&[]).is_empty());
    }

    #[test]
    fn mixes_are_numbered_after_the_skins_and_made_once() {
        let skins = crate::saber_skins::tests::loaded_sample(1);
        let count = skins.sound_sets().len();
        let mut mixes = Mixes::default();
        mixes.follow(&skins);
        let plain = Loudness::default();
        assert_eq!(
            mixes.number(&skins, Some(0), Mix::default(), plain),
            Some(0)
        );
        assert_eq!(mixes.len(), 0);
        let mix = Mix::whole(Source::Set("set_song"));
        let number = mixes.number(&skins, None, mix, plain).unwrap();
        assert_eq!(usize::from(number), count);
        assert_eq!(mixes.number(&skins, None, mix, plain), Some(number));
        assert_eq!(mixes.sets(0).len(), 1);
        assert!(mixes.sets(1).is_empty());
        assert_eq!(
            mixes.swing(&skins, number, 4),
            Some(("sound/sjk/sabers/song/swing2.wav", true))
        );
        assert_eq!(
            mixes.swing(&skins, 0, 4).map(|(file, _)| file),
            skins.swing(0, 4)
        );
    }

    #[test]
    fn a_changed_file_is_read_from_its_original() {
        let mut vfs = VirtualFileSystem::new();
        vfs.mount_memory("test", [("sound/a.wav", b"a".to_vec())])
            .unwrap();
        let tuning = Tuning {
            pitch: 1,
            loudness: 90,
        };
        let (there, missing) = (tuning.path("sound/a.wav"), tuning.path("sound/b.wav"));
        let tuned = with_tuned(&vfs, [there.as_str(), missing.as_str(), "sound/a.wav"]).unwrap();
        assert_eq!(&tuned.read(&there).unwrap().unwrap().bytes[..], b"a");
        assert!(tuned.read(&missing).unwrap().is_none());
    }
}
