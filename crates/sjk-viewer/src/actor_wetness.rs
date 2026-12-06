//! How wet each player is: rain soaks a player standing under open sky, water at the
//! chest soaks one at once, and a player out of both dries slowly. The level goes to the
//! shader in three bits of the model instance's `view_flags` ([`flag`]), which darkens a
//! wet model's lit stages and lays a film of shine on them (`model_wet` in
//! `stage_runtime.wgsl`), and to a rig model's chains, which hang heavier and blow less
//! (`rig_dynamics::Motion::soak`).

use glam::Vec3;
use std::time::{Duration, Instant};

/// The first of the three `view_flags` bits holding the level, 0 (dry) to 7 (soaked);
/// bit 28 is the toon flag.
pub(crate) const SHIFT: u32 = 29;
const LEVELS: f32 = 7.0;
/// Rain soaks a player through in this long, water at once; out of both, a soaked player
/// dries in this long.
const SOAK_SECONDS: f32 = 6.0;
const SWIM_SOAK_SECONDS: f32 = 0.4;
const DRY_SECONDS: f32 = 45.0;
/// How often each player's shelter is traced again.
const CHECK_EVERY: Duration = Duration::from_millis(200);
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
    checked: [Option<Instant>; SLOTS],
    last: Option<Instant>,
}

impl Default for Wetness {
    fn default() -> Self {
        Self {
            levels: [0.0; SLOTS],
            soaking: [Soaking::Dry; SLOTS],
            checked: [None; SLOTS],
            last: None,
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

    /// Advance to `now`: each client in `present` (number and origin) whose check is due
    /// is told what wets it by `probe`; each soaks or dries by what last wet it. A client
    /// not present keeps its level, so a player out of view is still wet when seen again.
    pub(crate) fn advance(
        &mut self,
        now: Instant,
        present: impl Iterator<Item = (u16, Vec3)>,
        mut probe: impl FnMut(u16, Vec3) -> Soaking,
    ) {
        let step = self
            .last
            .map_or(0.0, |last| {
                now.saturating_duration_since(last).as_secs_f32()
            })
            .min(0.25);
        self.last = Some(now);
        for (number, origin) in present {
            let slot = usize::from(number);
            if slot >= SLOTS {
                continue;
            }
            if self.checked[slot]
                .is_none_or(|checked| now.saturating_duration_since(checked) >= CHECK_EVERY)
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
    /// This frame's wetness for every player in `world` at `presentation_time`.
    pub(crate) fn update_wetness(&mut self, presentation_time: i64) {
        let now = Instant::now();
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
        let (bsp, scratch) = (&self.bsp, &mut self.trace_scratch);
        self.wetness.advance(now, present, |number, origin| {
            soaking(bsp, scratch, raining, number, origin)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(wetness: &mut Wetness, start: Instant, seconds: f32, soaking: Soaking) {
        for frame in 0..=(seconds * 60.0) as u64 {
            let now = start + Duration::from_micros(frame * 16_667);
            wetness.advance(now, std::iter::once((3, Vec3::ZERO)), |_, _| soaking);
        }
    }

    #[test]
    fn rain_soaks_a_player_through_and_dry_air_dries_it_slowly() {
        let start = Instant::now();
        let mut wetness = Wetness::default();
        run(&mut wetness, start, 3.0, Soaking::Rain);
        let half = wetness.level(3);
        assert!((0.4..0.6).contains(&half), "{half}");
        assert_eq!(wetness.flag(3), ((half * 7.0).round() as u32) << SHIFT);
        run(
            &mut wetness,
            start + Duration::from_secs(4),
            4.0,
            Soaking::Rain,
        );
        assert_eq!(wetness.level(3), 1.0);
        assert_eq!(wetness.flag(3), 7 << SHIFT);
        // Ten seconds out of the rain dry a fifth or so.
        run(
            &mut wetness,
            start + Duration::from_secs(9),
            10.0,
            Soaking::Dry,
        );
        let drying = wetness.level(3);
        assert!((0.7..0.85).contains(&drying), "{drying}");
        assert_eq!(wetness.level(4), 0.0);
        assert_eq!(wetness.flag(4), 0);
    }

    #[test]
    fn water_soaks_at_once_and_a_long_frame_counts_short() {
        let start = Instant::now();
        let mut wetness = Wetness::default();
        run(&mut wetness, start, 0.5, Soaking::Water);
        assert_eq!(wetness.level(3), 1.0);
        let mut slow = Wetness::default();
        slow.advance(start, std::iter::once((3, Vec3::ZERO)), |_, _| {
            Soaking::Rain
        });
        slow.advance(
            start + Duration::from_secs(5),
            std::iter::once((3, Vec3::ZERO)),
            |_, _| Soaking::Rain,
        );
        assert!(slow.level(3) < 0.05, "{}", slow.level(3));
    }

    #[test]
    fn the_level_fits_three_bits_over_the_toon_flag() {
        assert_eq!(SHIFT, 29);
        assert_eq!(crate::toon_choice::FLAG, 1 << 28);
        assert_eq!(7u32 << SHIFT >> SHIFT, 7);
    }
}
