//! How wet each player is, with `r_wetPlayers` on (off by default): rain soaks a player
//! standing under open sky, water at the chest soaks one at once, and a player out of both
//! dries slowly. The level goes to the
//! shader in three bits of the model instance's `view_flags` ([`flag`]), which darkens a
//! wet model's lit stages and lays a film of shine on them (`model_wet` in
//! `stage_runtime.wgsl`), and to a rig model's chains, which hang heavier and blow less
//! (`rig_dynamics::Motion::soak`). It all runs on the presentation time, so a paused demo
//! holds it. A level belongs to a player, not to a number: it goes with the player who
//! leaves ([`Wetness::forget_left`]) and with the map.

use glam::Vec3;

/// The first of the three `view_flags` bits holding the level, 0 (dry) to 7 (soaked);
/// bit 28 is the toon flag.
pub(crate) const SHIFT: u32 = 29;
const LEVELS: f32 = 7.0;
/// Rain soaks a player through in this long, water at once; out of both, a soaked player
/// dries in this long.
const SOAK_SECONDS: f32 = 6.0;
const SWIM_SOAK_SECONDS: f32 = 0.4;
const DRY_SECONDS: f32 = 45.0;
/// How often each player's shelter is traced again, and who owns each number is read,
/// milliseconds.
const CHECK_EVERY: i64 = 200;
/// The time going back by more than this, milliseconds, is another timeline (a demo seek):
/// everyone starts dry.
const REWOUND: i64 = 1000;
/// Where over the origin a player is tested: the head for the rain, the chest for water.
const HEAD: f32 = 36.0;
const CHEST: f32 = 16.0;
/// `CONTENTS_WATER`.
const CONTENTS_WATER: u32 = 4;
const SLOTS: usize = 64;

/// What wets a player now.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Soaking {
    #[default]
    Dry,
    Rain,
    Water,
}

#[derive(Debug)]
pub(crate) struct Wetness {
    levels: [f32; SLOTS],
    soaking: [Soaking; SLOTS],
    /// When each was last tested, presentation time in milliseconds, as the two below.
    checked: [Option<i64>; SLOTS],
    last: Option<i64>,
    /// When the names were last read ([`Self::forget_left`]).
    named: Option<i64>,
    /// The name of the player who has each number; `None` for nobody, or an NPC.
    names: [Option<Box<[u8]>>; SLOTS],
}

impl Default for Wetness {
    fn default() -> Self {
        Self {
            levels: [0.0; SLOTS],
            soaking: [Soaking::Dry; SLOTS],
            checked: [None; SLOTS],
            last: None,
            named: None,
            names: [const { None }; SLOTS],
        }
    }
}

impl Wetness {
    /// Client `number`'s level, 0 (dry) to 1 (soaked).
    pub(crate) fn level(&self, number: u16) -> f32 {
        self.levels.get(usize::from(number)).copied().unwrap_or(0.0)
    }

    /// Client `number`'s level in the `view_flags` bits.
    pub(crate) fn flag(&self, number: u16) -> u32 {
        ((self.level(number) * LEVELS).round() as u32).min(7) << SHIFT
    }

    /// Whose the numbers are by `name` (a client's name, `None` for a free one), read again
    /// when due at `now`: a number whose player left, or that another took, is dry.
    pub(crate) fn forget_left<'a>(&mut self, now: i64, name: impl Fn(usize) -> Option<&'a [u8]>) {
        if self
            .named
            .is_some_and(|named| (named..named.saturating_add(CHECK_EVERY)).contains(&now))
        {
            return;
        }
        self.named = Some(now);
        for (slot, known) in self.names.iter_mut().enumerate() {
            let name = name(slot);
            if known.as_deref() != name {
                *known = name.map(Box::from);
                self.levels[slot] = 0.0;
                self.checked[slot] = None;
            }
        }
    }

    /// Advance to `now` (presentation time, milliseconds): each client in `present` (number
    /// and origin) whose check is due is told what wets it by `probe`; each soaks or dries
    /// by what last wet it. A player not present keeps the level, so one out of view is
    /// still wet when seen again; a number without a player's name (an NPC's) is dry then.
    pub(crate) fn advance(
        &mut self,
        now: i64,
        present: impl Iterator<Item = (u16, Vec3)>,
        mut probe: impl FnMut(u16, Vec3) -> Soaking,
    ) {
        if self
            .last
            .is_some_and(|last| now.saturating_add(REWOUND) < last)
        {
            *self = Self::default();
        }
        let step = self
            .last
            .map_or(0, |last| now.saturating_sub(last).clamp(0, 250)) as f32
            / 1000.0;
        self.last = Some(now);
        let mut seen = 0u64;
        for (number, origin) in present {
            let slot = usize::from(number);
            if slot >= SLOTS {
                continue;
            }
            seen |= 1 << slot;
            if self.checked[slot]
                .is_none_or(|checked| !(checked..checked + CHECK_EVERY).contains(&now))
            {
                self.checked[slot] = Some(now);
                self.soaking[slot] = probe(number, origin);
            }
            let level = &mut self.levels[slot];
            *level = match self.soaking[slot] {
                Soaking::Water => *level + step / SWIM_SOAK_SECONDS,
                Soaking::Rain => *level + step / SOAK_SECONDS,
                Soaking::Dry => *level - step / DRY_SECONDS,
            }
            .clamp(0.0, 1.0);
        }
        for (slot, level) in self.levels.iter_mut().enumerate() {
            if seen & (1 << slot) == 0 && self.names[slot].is_none() {
                *level = 0.0;
                self.checked[slot] = None;
            }
        }
    }
}

/// What wets a player standing at `origin`: water at its chest, else rain on its head when
/// `raining` and the sky is open over it.
pub(crate) fn soaking(
    bsp: &sjk_bsp::Bsp,
    scratch: &mut sjk_bsp::TraceScratch,
    raining: bool,
    number: u16,
    origin: Vec3,
) -> Soaking {
    let chest = origin + Vec3::Z * CHEST;
    if bsp.point_contents(chest.to_array(), u32::MAX) & CONTENTS_WATER != 0 {
        return Soaking::Water;
    }
    if raining
        && crate::movement_collision::rain_exposed(
            bsp,
            scratch,
            &[],
            number,
            origin + Vec3::Z * HEAD,
        )
    {
        return Soaking::Rain;
    }
    Soaking::Dry
}

impl crate::GpuState {
    /// This frame's wetness for every player at `presentation_time`; everyone is dry with
    /// `r_wetPlayers` off.
    pub(crate) fn update_wetness(&mut self, presentation_time: i64) {
        if !self.context.weather.wet_players() {
            if self.wetness.last.is_some() {
                self.wetness = Wetness::default();
            }
            return;
        }
        let raining = self.weather.saber_rain(&self.context.weather);
        let world = self
            .demo_session
            .as_ref()
            .map_or(&self.live_world, crate::demo_playback::Session::world);
        let present = world
            .entities()
            .filter(|entity| matches!(entity.kind, sjk_runtime::EntityKind::Actor))
            .filter_map(|entity| {
                let number = u16::try_from(entity.id.get().checked_sub(1)?).ok()?;
                let origin = Vec3::from_array(entity.sample(presentation_time).translation);
                Some((number, origin))
            });
        let game_state = match (&self.demo_session, &self.live_session) {
            (Some(session), _) => Some(session.game_state()),
            (None, Some(session)) => Some(session.game_state()),
            (None, None) => None,
        };
        self.wetness.forget_left(presentation_time, |client| {
            let info = crate::player_info::player_info(game_state?, client)?;
            (!info.is_empty()).then(|| sjk_protocol::info_value(info, b"n").unwrap_or_default())
        });
        let (bsp, scratch) = (&self.bsp, &mut self.trace_scratch);
        self.wetness
            .advance(presentation_time, present, |number, origin| {
                soaking(bsp, scratch, raining, number, origin)
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `wetness` at 60 frames a second from `start` (milliseconds) with client 3 in
    /// `soaking`.
    fn run(wetness: &mut Wetness, start: i64, seconds: f32, soaking: Soaking) {
        for frame in 0..=(seconds * 60.0) as i64 {
            let now = start + frame * 1000 / 60;
            wetness.forget_left(now, |slot| (slot == 3).then_some(b"Sol".as_slice()));
            wetness.advance(now, std::iter::once((3, Vec3::ZERO)), |_, _| soaking);
        }
    }

    /// A client 3 named Sol soaked by two seconds in water, at 2000.
    fn soaked() -> Wetness {
        let mut wetness = Wetness::default();
        run(&mut wetness, 0, 2.0, Soaking::Water);
        assert_eq!(wetness.level(3), 1.0);
        wetness
    }

    #[test]
    fn rain_soaks_a_player_through_and_dry_air_dries_it_slowly() {
        let mut wetness = Wetness::default();
        run(&mut wetness, 0, 3.0, Soaking::Rain);
        let half = wetness.level(3);
        assert!((0.4..0.6).contains(&half), "{half}");
        assert_eq!(wetness.flag(3), ((half * 7.0).round() as u32) << SHIFT);
        run(&mut wetness, 4_000, 4.0, Soaking::Rain);
        assert_eq!(wetness.level(3), 1.0);
        assert_eq!(wetness.flag(3), 7 << SHIFT);
        // Ten seconds out of the rain dry a fifth or so.
        run(&mut wetness, 9_000, 10.0, Soaking::Dry);
        let drying = wetness.level(3);
        assert!((0.7..0.85).contains(&drying), "{drying}");
        assert_eq!(wetness.level(4), 0.0);
        assert_eq!(wetness.flag(4), 0);
    }

    #[test]
    fn water_soaks_at_once_and_a_long_frame_counts_short() {
        let mut wetness = Wetness::default();
        run(&mut wetness, 0, 0.5, Soaking::Water);
        assert_eq!(wetness.level(3), 1.0);
        let mut slow = Wetness::default();
        for now in [0, 5_000] {
            slow.advance(now, std::iter::once((3, Vec3::ZERO)), |_, _| Soaking::Rain);
        }
        assert!(slow.level(3) < 0.05, "{}", slow.level(3));
    }

    #[test]
    fn a_paused_demo_holds_the_level_and_a_seek_back_dries_everyone() {
        let mut wetness = soaked();
        run(&mut wetness, 3_000, 1.0, Soaking::Dry);
        let held = wetness.level(3);
        for _ in 0..600 {
            wetness.advance(4_000, std::iter::once((3, Vec3::ZERO)), |_, _| Soaking::Dry);
        }
        assert_eq!(wetness.level(3), held);
        wetness.advance(500, std::iter::empty(), |_, _| Soaking::Dry);
        assert_eq!(wetness.level(3), 0.0);
    }

    #[test]
    fn the_level_goes_with_the_player_not_the_number() {
        let sol = |slot: usize| (slot == 3).then_some(b"Sol".as_slice());
        let nobody = |_: usize| None;
        let other = |slot: usize| (slot == 3).then_some(b"Foshin".as_slice());
        // Out of view, still here: still wet.
        let mut wetness = soaked();
        wetness.forget_left(3_000, sol);
        wetness.advance(3_000, std::iter::empty(), |_, _| Soaking::Dry);
        assert_eq!(wetness.level(3), 1.0);
        // Gone: dry.
        wetness.forget_left(3_500, nobody);
        assert_eq!(wetness.level(3), 0.0);
        // Another player on the same number: dry.
        let mut wetness = soaked();
        wetness.forget_left(3_000, other);
        assert_eq!(wetness.level(3), 0.0);
        // A number without a name (an NPC's) is dry once it is gone.
        let mut npc = Wetness::default();
        for now in [0, 200, 400, 600] {
            npc.advance(now, std::iter::once((40, Vec3::ZERO)), |_, _| {
                Soaking::Water
            });
        }
        assert!(npc.level(40) > 0.9, "{}", npc.level(40));
        npc.advance(800, std::iter::empty(), |_, _| Soaking::Dry);
        assert_eq!(npc.level(40), 0.0);
    }

    #[test]
    fn the_level_fits_three_bits_over_the_toon_flag() {
        assert_eq!(SHIFT, 29);
        assert_eq!(crate::toon_choice::FLAG, 1 << 28);
        assert_eq!(7u32 << SHIFT >> SHIFT, 7);
    }
}
