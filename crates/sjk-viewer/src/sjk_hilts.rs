//! SJK hilts (`docs/unlockables.md`, "SJK hilts"; Sol, 22/12/2026): saber hilts and whole
//! swords that only SJK players see. The game itself knows nothing of them: a player keeps
//! the saber they chose in the game, which every other client draws, and wears an SJK hilt
//! over it (`cg_saberHilt`, on Collection > Shaders). It goes to the SJK hub with the look
//! (`hilt`), so every SJK client in the match draws it in that player's hands, on their
//! belt and in flight ([`GpuState::sync_sjk_hilts`]).
//!
//! A worn hilt is a saber name of its own, `single_1+hilt_anduril`: the player's saber with
//! the hilt's model in place of its own ([`crate::saber_hilts::HiltCatalog`]). Its blades,
//! their lengths and its sounds stay the saber's, and so do its rules, so a hilt is only a
//! look. Staffs keep their own hilt, which has two emitters.
//!
//! The model comes in a hub pack (`models/sjk/hilts/<name>/hilt.glb`), made as
//! [`crate::hilt_glb`] says. One with a steel blade is a sword: while its blade wears the
//! skin [`SjkHilt::steel_skin`], the steel is always there, carried as a sword is
//! ([`crate::sword_carry`]: put on the back rather than switched off), and the skin lays only
//! its light on it; any other blade comes out of the guard as light.

use super::*;
use crate::unlockables::Rarity;

/// Archived: the SJK hilt the local player wears, an id of [`CATALOGUE`]; empty for none.
/// It is worn (and sent to the hub) only while the own hub profile lists it.
pub(crate) const CVAR: &str = "cg_saberHilt";
/// Archived, on by default: SJK hilts are drawn on this PC, the player's own and other
/// players'. Off, everyone holds the saber they chose in the game.
pub(crate) const SHOW_CVAR: &str = "cg_sjkHilts";

/// Between a saber's name and the hilt worn over it; no `.sab` name holds one.
const OVER: char = '+';

/// One hilt of the catalogue.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct SjkHilt {
    /// Its unlock id at the hub (`hilt_anduril`).
    pub(crate) id: &'static str,
    /// Its name as players read it.
    pub(crate) name: &'static str,
    pub(crate) tier: Rarity,
    /// What it is, for its card.
    pub(crate) description: &'static str,
    /// How a player gets it.
    pub(crate) how_to_get: &'static str,
    /// Who made it.
    pub(crate) smith: &'static str,
    /// Its model in the game's files (a hub pack's).
    pub(crate) model: &'static str,
    /// The blade skin its steel blade is for, if the model has one.
    pub(crate) steel_skin: Option<&'static str>,
    /// How many edges that steel cuts with (`crate::sword_carry` turns them to the cut).
    pub(crate) edges: u8,
    /// Its name where nothing else says it is a hilt ("Anduril hilt"), as the hub's.
    pub(crate) full_name: &'static str,
}

/// Every SJK hilt this client knows, in the order Collection > Shaders lists them. The hub
/// keeps the same ids (`crate::unlocks::CATALOGUE` there, kind `hilt`).
pub(crate) const CATALOGUE: &[SjkHilt] = &[
    SjkHilt {
        id: "hilt_anduril",
        name: "Anduril",
        tier: Rarity::Secret,
        description: "A sword's hilt: a winged silver crossguard, a black leather grip and a flared pommel. With the Anduril blade it is the whole sword, in real steel. Any other blade comes out of its guard as light.",
        how_to_get: "Comes with a Solar copy of Slash's card, SJK Alpha 005.",
        smith: "SJK",
        model: "models/sjk/hilts/anduril/hilt.glb",
        steel_skin: Some("saber_anduril"),
        edges: 2,
        full_name: "Anduril hilt",
    },
    SjkHilt {
        id: "hilt_vibroblade",
        name: "Vibroblade",
        tier: Rarity::Secret,
        description: "A sword of the Old Republic: a bronze motor over an upturned guard, its coils alight behind the vents, a readout of its tremor and a blue leather grip. With the Vibroblade blade it is the whole sword, in real steel. Any other blade comes out of its housing as light.",
        how_to_get: crate::unlockables::PERSONAL_THANKS,
        smith: "SJK",
        model: "models/sjk/hilts/vibroblade/hilt.glb",
        steel_skin: Some("saber_vibroblade"),
        edges: 1,
        full_name: "Vibroblade hilt",
    },
    SjkHilt {
        id: "hilt_vibrosword",
        name: "Vibrosword",
        tier: Rarity::Secret,
        description: "The vibroblade's longer sister: a banded motor, a housing that runs up the back of the blade and a grip for two hands. With the Vibrosword blade it is the whole sword, in real steel. Any other blade comes out of its housing as light.",
        how_to_get: crate::unlockables::PERSONAL_THANKS,
        smith: "SJK",
        model: "models/sjk/hilts/vibrosword/hilt.glb",
        steel_skin: Some("saber_vibrosword"),
        edges: 1,
        full_name: "Vibrosword hilt",
    },
];

/// The hilt `id` names (spaces round it and case ignored), if this client knows it.
pub(crate) fn get(id: &str) -> Option<&'static SjkHilt> {
    let id = id.trim();
    CATALOGUE
        .iter()
        .find(|hilt| hilt.id.eq_ignore_ascii_case(id))
}

/// The hilt `setting` ([`CVAR`]) chooses, when the own profile lists it (`owned`).
pub(crate) fn own(setting: &str, owned: impl Fn(&str) -> bool) -> Option<&'static str> {
    get(setting).map(|hilt| hilt.id).filter(|id| owned(id))
}

/// The saber `name` with `hilt` worn over it.
pub(crate) fn over(name: &str, hilt: &SjkHilt) -> String {
    format!("{name}{OVER}{}", hilt.id)
}

/// The saber and the hilt of a name made by [`over`]; `None` for a saber's own name.
pub(crate) fn split(name: &str) -> Option<(&str, &'static SjkHilt)> {
    let (saber, hilt) = name.split_once(OVER)?;
    Some((saber, get(hilt)?))
}

/// The saber's own name, whatever is worn over it.
pub(crate) fn saber(name: &str) -> &str {
    split(name).map_or(name, |(saber, _)| saber)
}

/// Whether [`SHOW_CVAR`] is on.
pub(crate) fn shown(console: Option<&console::ViewerConsole>) -> bool {
    console
        .and_then(|console| console.bool_cvar(SHOW_CVAR))
        .unwrap_or(true)
}

/// What the players' sabers were last dressed from.
#[derive(Debug, Default)]
pub(crate) struct Dressed {
    looks: Option<u64>,
    shown: bool,
    skins: Option<u64>,
}

impl GpuState {
    /// The SJK hilt the player in `client` is drawn with: none while hilts are off, for a
    /// muted player, or for one drawn plain (Tactical Max).
    fn hilt_worn(&self, client: u16) -> Option<&'static SjkHilt> {
        if !shown(self.console.as_ref()) || self.muted_players.drawn_plain(client) {
            return None;
        }
        self.looks.hilt(usize::from(client))
    }

    /// Put the hilt `client` wears over their sabers' names, or take it off.
    pub(crate) fn dress_sabers(&self, client: u16, names: &mut [Option<String>; 2]) {
        let Some(catalog) = &self.saber_hilts else {
            return;
        };
        let hilt = self.hilt_worn(client);
        for name in names.iter_mut().flatten() {
            let own = saber(name);
            let wanted = match hilt {
                Some(hilt) if !own.eq_ignore_ascii_case("none") && catalog.takes_hilt(own) => {
                    over(own, hilt)
                }
                _ => own.to_owned(),
            };
            if *name != wanted {
                *name = wanted;
            }
        }
    }

    /// Once a frame, after the looks: every player's sabers follow the hilt their look
    /// wears. Costs three comparisons while nothing changed.
    pub(crate) fn sync_sjk_hilts(&mut self) {
        let skins = self.blade_skins.generation();
        if self.dressed_hilts.skins != Some(skins)
            && let Some(catalog) = &mut self.saber_hilts
        {
            self.dressed_hilts.skins = Some(skins);
            let loaded = &self.blade_skins;
            catalog.follow_skins(|id| loaded.index_of(id));
        }
        let (looks, shown) = (self.looks.revision(), shown(self.console.as_ref()));
        if self.saber_hilts.is_none()
            || (self.dressed_hilts.looks == Some(looks) && self.dressed_hilts.shown == shown)
        {
            return;
        }
        self.dressed_hilts.looks = Some(looks);
        self.dressed_hilts.shown = shown;
        for index in 0..self.actor_meshes.len() {
            let mesh = &self.actor_meshes[index];
            // A body keeps the hilt its player died with.
            if mesh.corpse_pool || mesh.body_identity.is_some() {
                continue;
            }
            let Some(client) = mesh
                .entity_id
                .and_then(|id| id.get().checked_sub(1))
                .and_then(|id| u16::try_from(id).ok())
                .filter(|client| usize::from(*client) < crate::saber_skins::MAX_CLIENTS)
            else {
                continue;
            };
            let mut names = mesh.saber_names.clone();
            self.dress_sabers(client, &mut names);
            if names == self.actor_meshes[index].saber_names {
                continue;
            }
            for name in names.iter().flatten() {
                self.want_hilt(name);
            }
            self.actor_meshes[index].saber_names = names;
            self.actor_meshes[index].holsters.invalidate();
        }
    }

    /// The hilt the player's own model on the menus' stage wears.
    pub(crate) fn stage_hilt(&self) -> Option<&'static SjkHilt> {
        if !shown(self.console.as_ref()) {
            return None;
        }
        get(self.looks.own().hilt?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hilts_are_found_by_id_and_worn_only_when_held() {
        assert_eq!(get(" HILT_anduril ").map(|h| h.id), Some("hilt_anduril"));
        assert_eq!(get("saber_anduril"), None);
        assert_eq!(get(""), None);
        assert_eq!(own("hilt_anduril", |_| true), Some("hilt_anduril"));
        assert_eq!(own("hilt_anduril", |_| false), None);
        assert_eq!(own("", |_| true), None);
    }

    #[test]
    fn a_hilt_goes_over_a_saber_and_comes_off_again() {
        let hilt = get("hilt_anduril").unwrap();
        let name = over("single_1", hilt);
        assert_eq!(name, "single_1+hilt_anduril");
        assert_eq!(split(&name), Some(("single_1", hilt)));
        assert_eq!(saber(&name), "single_1");
        assert_eq!(saber("single_1"), "single_1");
        assert_eq!(split("single_1+hilt_from_later"), None);
    }

    /// Every hilt has an id of its own kind, a model where the hub's pack puts it, and a
    /// blade this client knows for its steel.
    #[test]
    fn the_catalogue_is_sound() {
        for hilt in CATALOGUE {
            assert!(hilt.id.starts_with("hilt_"), "{}", hilt.id);
            assert!(crate::unlockables::find(hilt.id).is_none(), "{}", hilt.id);
            assert!(crate::finishers::get(hilt.id).is_none(), "{}", hilt.id);
            assert!(hilt.model.starts_with("models/sjk/hilts/"), "{}", hilt.id);
            assert!(hilt.model.ends_with(".glb"), "{}", hilt.id);
            if let Some(skin) = hilt.steel_skin {
                assert!(crate::unlockables::blade_skin(skin).is_some(), "{skin}");
            }
        }
    }
}
