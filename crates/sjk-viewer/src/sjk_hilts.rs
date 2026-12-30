//! Swords (`docs/unlockables.md`, "Swords"; Sol, 22/12/2026): whole swords that only SJK
//! players see. A sword is one thing (Sol, 23/12/2026): the blade skin it is unlocked and worn
//! as brings its hilt, and neither goes with anything else. A lightsaber has a hilt and a
//! kyber; a sword has neither to choose.
//!
//! The game itself knows nothing of them: a player keeps the saber they chose in the game,
//! which every other client draws, and every SJK client draws the sword of the skin they wear
//! over it, in their hands, on their back and in flight ([`GpuState::sync_sjk_hilts`]). Each of
//! two sabers goes by its own skin.
//!
//! A worn sword is a saber name of its own, `single_1+hilt_anduril`: the player's saber with
//! the sword's model in place of its own ([`crate::saber_hilts::HiltCatalog`]). Its blades,
//! their lengths and its sounds stay the saber's, and so do its rules, so a sword is only a
//! look. Staffs keep their own hilt, which has two emitters.
//!
//! The model comes in a hub pack (`models/sjk/hilts/<name>/hilt.glb`), made as
//! [`crate::hilt_glb`] says: its hilt and its steel, which is carried as a sword is
//! ([`crate::sword_carry`]: put on the back rather than switched off). The skin lays its light
//! on the steel.

use super::*;
/// Archived, on by default: swords are drawn on this PC, the player's own and other
/// players'. Off, everyone holds the saber they chose in the game.
pub(crate) const SHOW_CVAR: &str = "cg_sjkHilts";

/// Between a saber's name and the hilt worn over it; no `.sab` name holds one.
const OVER: char = '+';

/// One sword's hilt and steel.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct SjkHilt {
    /// Its id (`hilt_anduril`), in a dressed saber's name.
    pub(crate) id: &'static str,
    /// Its model in the game's files (a hub pack's).
    pub(crate) model: &'static str,
    /// The blade skin that is this sword.
    pub(crate) skin: &'static str,
    /// How many edges its steel cuts with (`crate::sword_carry` turns them to the cut).
    pub(crate) edges: u8,
}

/// Every sword this client knows.
pub(crate) const CATALOGUE: &[SjkHilt] = &[
    SjkHilt {
        id: "hilt_anduril",
        model: "models/sjk/hilts/anduril/hilt.glb",
        skin: "saber_anduril",
        edges: 2,
    },
    SjkHilt {
        id: "hilt_vibroblade",
        model: "models/sjk/hilts/vibroblade/hilt.glb",
        skin: "saber_vibroblade",
        edges: 1,
    },
    SjkHilt {
        id: "hilt_vibrosword",
        model: "models/sjk/hilts/vibrosword/hilt.glb",
        skin: "saber_vibrosword",
        edges: 1,
    },
];

/// The hilt called `id`, if this client knows it.
pub(crate) fn get(id: &str) -> Option<&'static SjkHilt> {
    CATALOGUE
        .iter()
        .find(|hilt| hilt.id.eq_ignore_ascii_case(id))
}

/// The sword blade skin `skin` is; `None` for a kyber.
pub(crate) fn sword(skin: &str) -> Option<&'static SjkHilt> {
    CATALOGUE.iter().find(|hilt| hilt.skin == skin)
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
    /// The swords the player in `client` is drawn with, one a saber: none while they are off,
    /// for a muted player, or for one drawn plain (Tactical Max).
    fn swords_worn(&self, client: u16) -> [Option<&'static SjkHilt>; 2] {
        if !shown(self.console.as_ref()) || self.muted_players.drawn_plain(client) {
            return [None; 2];
        }
        self.looks.swords(usize::from(client))
    }

    /// Put the swords `client` wears over their sabers' names, or take them off.
    pub(crate) fn dress_sabers(&self, client: u16, names: &mut [Option<String>; 2]) {
        let Some(catalog) = &self.saber_hilts else {
            return;
        };
        for (name, sword) in names.iter_mut().zip(self.swords_worn(client)) {
            let Some(name) = name else {
                continue;
            };
            let own = saber(name);
            let wanted = match sword {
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

    /// Once a frame, after the looks: every player's sabers follow the swords their look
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
            // A body keeps the sword its player died with.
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

    /// The swords in the hands of the model on the menus' stage, by the skins its blades wear
    /// there: one looked at in the Collection too.
    pub(crate) fn stage_swords(&self) -> [Option<&'static str>; 2] {
        if !shown(self.console.as_ref()) {
            return [None; 2];
        }
        self.stage_skins().map(|skin| {
            let id = self.blade_skins.ids().nth(skin?.index as usize)?;
            sword(id).map(|sword| sword.id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skin_is_a_sword_or_a_kyber() {
        assert_eq!(get("HILT_anduril").map(|h| h.id), Some("hilt_anduril"));
        assert_eq!(get("saber_anduril"), None);
        assert_eq!(sword("saber_anduril").map(|h| h.id), Some("hilt_anduril"));
        assert_eq!(sword("saber_sun"), None);
        assert_eq!(sword(""), None);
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

    /// Every sword has an id of its own kind, a model where the hub's pack puts it, and a
    /// blade skin this client knows.
    #[test]
    fn the_catalogue_is_sound() {
        for hilt in CATALOGUE {
            assert!(hilt.id.starts_with("hilt_"), "{}", hilt.id);
            assert!(crate::unlockables::find(hilt.id).is_none(), "{}", hilt.id);
            assert!(crate::finishers::get(hilt.id).is_none(), "{}", hilt.id);
            assert!(hilt.model.starts_with("models/sjk/hilts/"), "{}", hilt.id);
            assert!(hilt.model.ends_with(".glb"), "{}", hilt.id);
            assert!(crate::unlockables::blade_skin(hilt.skin).is_some());
        }
    }
}
