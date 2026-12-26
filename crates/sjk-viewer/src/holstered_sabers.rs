//! JoF EJK #42/#81/#95/#267/#300: stowed hilt policy, with shared catalog meshes.
//! JA+ meanings live in CONTRACTS; `cg_holsteredSaberSupport` overrides detection.
use crate::console::ViewerConsole;
use sjk_protocol::GameState;

#[path = "holstered_saber_pose.rs"]
pub(crate) mod pose;
#[path = "holstered_staff.rs"]
pub(crate) mod staff;

pub(crate) const CVAR: &str = "cg_drawholsteredsaber";
pub(crate) const SUPPORT_CVAR: &str = "cg_holsteredsabersupport";
pub(crate) const SWAP_CVAR: &str = "cg_holsteredstaffswap";

/// Server-specific evidence: JoF EJK f21eee8, CG_HolsteredSaberVisible and
/// CG_StaffHolsteredOnBack. JA+ repurposes EF_NOT_USED_3 as no owned saber;
/// plugin disable bits 29 (`JAPRO_PLUGIN_HOLSTEREDSABERS`) and 9
/// (`JAPRO_PLUGIN_HOLSTEREDSABER`) suppress all holsters and staff back reach. Bit 13
/// is JA+'s attacks out of aerials and cartwheels, a server move, not a holster switch.
struct Contract {
    matches: fn(&str) -> bool,
    absent_flag: u32,
    disable_all: i64,
    disable_back: i64,
    npc_classes: &'static [u8],
}
const CONTRACTS: &[Contract] = &[Contract {
    // JA+ proper only, as the flamethrower's contract: abyssmod's and UA Galaxy's
    // ownership flags are unverified.
    matches: crate::actor_world_submission::force_powers::flame::ja_plus_itself,
    absent_flag: 0x1000,
    disable_all: 1 << 29,
    disable_back: 1 << 9,
    // teams.h: Desann, Jedi, Kyle, Luke, Reborn, Tavion; EJK #267 visibility list.
    npc_classes: &[6, 18, 19, 22, 37, 47],
}];

/// The serverinfo part of the policy: which contract the gamename matches, read
/// again only after the configstring dispatch saw slot 0 change.
#[derive(Clone, Copy, Default)]
pub(crate) struct ServerCache {
    valid: bool,
    detected: Option<usize>,
    /// The server's rules give nobody a saber (`g_weaponDisable`, a duel's own in duels).
    no_sabers: bool,
}

impl ServerCache {
    /// Called by the configstring dispatch for `CS_SERVERINFO`.
    pub(crate) fn invalidate(&mut self) {
        self.valid = false;
    }

    fn read(&mut self, game: Option<&GameState>) -> (Option<usize>, bool) {
        let Some(game) = game else {
            return (None, false);
        };
        if !self.valid {
            let name = game
                .config_string(0)
                .and_then(|info| sjk_client::LegacyClientInfo::new(info).text("gamename"))
                .unwrap_or("");
            *self = Self {
                valid: true,
                detected: detect(name),
                no_sabers: sjk_client::serverinfo_disables_saber(game),
            };
        }
        (self.detected, self.no_sabers)
    }
}

/// The contract a gamename matches, by its table row.
fn detect(name: &str) -> Option<usize> {
    CONTRACTS.iter().position(|entry| (entry.matches)(name))
}

#[derive(Clone, Copy)]
pub(crate) struct Policy {
    pub(crate) enabled: bool,
    pub(crate) back: bool,
    /// Swords (`crate::sword_carry`) go on the back on any server, for they are SJK's own.
    pub(crate) swords: bool,
    /// Where the local player puts their own away, and each client slot's player theirs.
    pub(crate) rest: crate::sword_carry::Rest,
    rests: [crate::sword_carry::Rest; crate::looks::SLOTS],
    pub(crate) swap: f32,
    absent_flag: u32,
    npc_classes: &'static [u8],
}

impl Policy {
    /// 0 disables compatibility support, 1 detects it, 2 forces the named contract.
    /// The cvars are read each frame, the serverinfo through `server`.
    pub(crate) fn read(
        console: Option<&ViewerConsole>,
        server: &mut ServerCache,
        game: Option<&GameState>,
    ) -> Self {
        let integer = |name, fallback| {
            console
                .and_then(|c| c.integer_cvar(name))
                .unwrap_or(fallback)
        };
        let (detected, no_sabers) = server.read(game);
        let drawn = console.and_then(|c| c.bool_cvar(CVAR)).unwrap_or(true);
        let policy = Self::resolve(
            drawn,
            integer(SUPPORT_CVAR, 1),
            detected,
            integer("cp_plugindisable", 1536),
            console
                .and_then(|c| c.float_cvar(SWAP_CVAR))
                .unwrap_or(0.45) as f32,
        );
        Self {
            swords: drawn && !no_sabers,
            rest: console
                .and_then(|c| c.text_value(crate::sword_carry::CVAR))
                .map_or_else(Default::default, crate::sword_carry::Rest::parse),
            ..policy
        }
    }

    /// With each client slot's place for a sword, from the players' looks.
    pub(crate) fn with_rests(mut self, looks: &crate::looks::Looks) -> Self {
        self.rests = std::array::from_fn(|client| looks.sword_rest(client));
        self
    }

    /// Where the player whose body is entity `entity_id` (client + 1) puts a sword away.
    pub(crate) fn rest_of(&self, entity_id: u64, local: bool) -> crate::sword_carry::Rest {
        if local {
            return self.rest;
        }
        entity_id
            .checked_sub(1)
            .and_then(|client| self.rests.get(usize::try_from(client).ok()?).copied())
            .unwrap_or_default()
    }

    fn resolve(
        enabled: bool,
        support: i64,
        detected: Option<usize>,
        disabled: i64,
        swap: f32,
    ) -> Self {
        let index = match support {
            1 => detected,
            2.. => usize::try_from(support - 2).ok(),
            _ => None,
        };
        let contract = index.and_then(|index| CONTRACTS.get(index));
        Self {
            enabled: enabled && contract.is_some_and(|c| disabled & c.disable_all == 0),
            back: contract.is_some_and(|c| disabled & c.disable_back == 0),
            swords: enabled,
            rest: Default::default(),
            rests: [Default::default(); crate::looks::SLOTS],
            absent_flag: contract.map_or(0, |c| c.absent_flag),
            npc_classes: contract.map_or(&[], |c| c.npc_classes),
            swap: if swap.is_finite() {
                swap.clamp(0.0, 1.0)
            } else {
                0.45
            },
        }
    }

    pub(crate) fn visible(self, body: Body) -> bool {
        self.enabled && body.owned && !body.dead && !body.mounted && !body.hidden
            && body.flags & (self.absent_flag | 0x100) == 0 // EF_NODRAW
            && (!body.cloaked || (body.sight && !body.viewed_player))
            && (!body.viewed_player || body.third_person)
    }
    /// Whether a player's swords are drawn on their back beside another weapon, or while put
    /// away. The rules of [`Self::visible`] that hold on every server; the view is the
    /// caller's to mark.
    pub(crate) fn swords_visible(self, body: Body) -> bool {
        self.swords && body.owned && !body.hidden
            && body.flags & (self.absent_flag | 0x100) == 0 // EF_NODRAW
            && (!body.cloaked || (body.sight && !body.viewed_player))
    }
    pub(crate) fn allows_subject(self, entity_type: u8, npc_class: u8) -> bool {
        entity_type == 1 || (entity_type == 13 && self.npc_classes.contains(&npc_class))
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Body {
    pub(crate) owned: bool,
    pub(crate) dead: bool,
    pub(crate) mounted: bool,
    pub(crate) hidden: bool,
    pub(crate) flags: u32,
    pub(crate) cloaked: bool,
    pub(crate) sight: bool,
    pub(crate) viewed_player: bool,
    pub(crate) third_person: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_archived_menu_switch_reaches_the_frame_policy() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/parity-reports");
        std::fs::create_dir_all(&root).unwrap();
        let profile = tempfile::Builder::new()
            .prefix("holsters-")
            .tempdir_in(root)
            .unwrap();
        let path = profile.path().join("config.cfg");
        let mut console = ViewerConsole::new(path.clone()).unwrap();
        console.try_set_cvar(SUPPORT_CVAR, "2").unwrap();
        let mut server = ServerCache::default();
        assert!(Policy::read(Some(&console), &mut server, None).enabled);
        console.try_set_cvar(CVAR, "0").unwrap();
        assert!(!Policy::read(Some(&console), &mut server, None).enabled);
        console.flush_config();
        let console = ViewerConsole::new(path).unwrap();
        assert!(!Policy::read(Some(&console), &mut server, None).enabled);
    }
    #[test]
    fn contract_detection_overrides_and_plugin_bits() {
        assert!(!Policy::resolve(true, 1, detect("basejka"), 0, 0.45).enabled);
        assert!(Policy::resolve(true, 1, detect("JA+ Mod"), 0, 0.45).enabled);
        assert!(Policy::resolve(true, 2, detect("basejka"), 0, 0.45).enabled);
        assert!(!Policy::resolve(true, 3, None, 0, 0.45).enabled);
        assert!(!Policy::resolve(true, 0, detect("JA+ Mod"), 0, 0.45).enabled);
        assert!(!Policy::resolve(true, 2, None, 1 << 29, 0.45).enabled);
        // Bit 13 (attacks out of cartwheels) leaves the holsters alone.
        assert!(Policy::resolve(true, 2, None, 1 << 13, 0.45).enabled);
        assert!(!Policy::resolve(true, 2, None, 512, 0.45).back);
        assert!(!Policy::resolve(false, 2, None, 0, 0.45).enabled);
    }
    #[test]
    fn the_server_part_is_cached_until_serverinfo_changes() {
        let mut game = GameState::empty_local(0);
        game.replace_config_string(0, br"\gamename\JA+ Mod".to_vec())
            .unwrap();
        let mut server = ServerCache::default();
        assert_eq!(server.read(Some(&game)).0, Some(0));
        game.replace_config_string(0, br"\gamename\basejka".to_vec())
            .unwrap();
        assert_eq!(server.read(Some(&game)).0, Some(0), "cached");
        server.invalidate();
        assert_eq!(server.read(Some(&game)).0, None);
        assert_eq!(server.read(None).0, None);
    }
    /// A sword goes on the back on any server, unless hilts are not to be drawn there, the
    /// server gives nobody a saber, or its bearer is out of sight.
    #[test]
    fn swords_go_on_the_back_where_sabers_exist() {
        let mut game = GameState::empty_local(0);
        let policy = |game: &GameState| Policy::read(None, &mut ServerCache::default(), Some(game));
        game.replace_config_string(0, br"\gamename\basejka\g_weaponDisable\0".to_vec())
            .unwrap();
        let p = policy(&game);
        assert!(!p.enabled && p.swords);
        let b = Body {
            owned: true,
            ..Body::default()
        };
        assert!(p.swords_visible(b));
        assert!(p.swords_visible(Body {
            dead: true,
            mounted: true,
            viewed_player: true,
            ..b
        }));
        for hidden in [
            Body { owned: false, ..b },
            Body { hidden: true, ..b },
            Body { cloaked: true, ..b },
            Body { flags: 0x100, ..b },
        ] {
            assert!(!p.swords_visible(hidden));
        }
        // The saber's bit, in a game of FFA and in a duel, which has a rule of its own.
        game.replace_config_string(0, br"\g_gametype\0\g_weaponDisable\8".to_vec())
            .unwrap();
        assert!(!policy(&game).swords);
        game.replace_config_string(0, br"\g_gametype\3\g_weaponDisable\8".to_vec())
            .unwrap();
        assert!(policy(&game).swords);
        assert!(!Policy::resolve(false, 2, None, 0, 0.45).swords);
    }
    #[test]
    fn visibility_never_reveals_hidden_or_first_person_hilts() {
        let p = Policy::resolve(true, 2, None, 0, 0.45);
        let b = Body {
            owned: true,
            ..Body::default()
        };
        assert!(p.visible(b));
        for hidden in [
            Body { owned: false, ..b },
            Body { dead: true, ..b },
            Body { mounted: true, ..b },
            Body { hidden: true, ..b },
            Body { flags: 0x1000, ..b },
            Body { flags: 0x100, ..b },
            Body { cloaked: true, ..b },
            Body {
                viewed_player: true,
                ..b
            },
        ] {
            assert!(!p.visible(hidden));
        }
        assert!(p.visible(Body {
            cloaked: true,
            sight: true,
            ..b
        }));
        assert!(!p.visible(Body {
            cloaked: true,
            sight: true,
            viewed_player: true,
            third_person: true,
            ..b
        }));
        assert!(p.visible(Body {
            viewed_player: true,
            third_person: true,
            ..b
        }));
    }
}
