//! Strafe trails (Creo's request, #ideas 09/12/2026: "run forward, make a swing, then look
//! back and see my running path as a line in the air"), after jaPRO's and JoF EternalJK's
//! `strafeTrail` (`CG_AddStrafeTrails`, `CG_StrafeTrailLine`, `codemp/cgame/cg_snapshot.c`;
//! the command in `cg_consolecmds.c`).
//!
//! A trailed player leaves a thin line through the air where their origin went: one
//! segment from the last point to where they are now every [`STEP`], each kept for
//! [`LIFE_CVAR`] seconds, [`RADIUS_CVAR`] wide, in the slot's colour of EternalJK's table
//! ([`colour`]). A move of more than [`JUMP`] units in one step (a teleport, a respawn)
//! starts the line over instead of drawing across the map, as EternalJK does.
//!
//! Who is trailed: the player's own path with [`CVAR`] (archived, a Settings row), and any
//! slot with [`PLAYERS_CVAR`] (one bit a slot, not archived, as EternalJK's
//! `cg_strafeTrailPlayers`), which `strafetrail <slot>` toggles. A mind-tricked player
//! leaves none, and a server that forbids trails with bit 8 of its serverinfo
//! `restricts` (jaPRO's `RESTRICT_STRAFETRAIL`) shows none. The command and settings are
//! the core client's, not jaPRO tools', as the strafe helper's are: they draw on every
//! server, jaPRO's own movement is not involved ([mods.md](../../docs/mods.md)).
//!
//! Each segment is an effect particle (a streak, as a hook's rope is drawn,
//! `grapple_rope.rs`), so the line is depth tested in the world and ends on its own; when
//! the effect pool is full, no segment is added.

use crate::console::ViewerConsole;
use crate::effect_runtime::EffectLibrary;
use crate::particle_types::{Particle, PrimitiveShape};
use glam::Vec3;
use std::time::{Duration, Instant};

/// Archived, off by default: draw the player's own trail.
pub(crate) const CVAR: &str = "cg_strafeTrail";
/// Not archived, 0: the other slots trailed, one bit a slot (`-1` all).
pub(crate) const PLAYERS_CVAR: &str = "cg_strafeTrailPlayers";
/// Archived: how long each piece of a trail stays, in seconds (EternalJK's 5).
pub(crate) const LIFE_CVAR: &str = "cg_strafeTrailLife";
/// Archived: the line's width in units (EternalJK's 2).
pub(crate) const RADIUS_CVAR: &str = "cg_strafeTrailRadius";
/// The console command.
pub(crate) const COMMAND: &str = "strafetrail";
/// Its help.
pub(crate) const HELP: &str = "Draw a player's path as a line in the air: strafetrail (yours), \
     strafetrail <slot> (theirs), strafetrail -1 (everyone or nobody), strafetrail list";

/// jaPRO's `RESTRICT_STRAFETRAIL`, a bit of the serverinfo's `restricts`.
const RESTRICT_STRAFETRAIL: i32 = 1 << 8;
/// How often a trail gains a segment: EternalJK's `cg_strafeTrailFPS` 40.
const STEP: Duration = Duration::from_millis(25);
/// A step longer than this starts the trail over (EternalJK's 192).
const JUMP: f32 = 192.0;
/// The slots a trail can follow (one bit each in [`PLAYERS_CVAR`]).
const SLOTS: usize = 64;

/// The trail settings of this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Settings {
    /// The slots trailed ([`PLAYERS_CVAR`]).
    players: u64,
    /// The own trail ([`CVAR`]).
    own: bool,
    life: Duration,
    /// Half the line's width, as `CG_StrafeTrailLine` gives `RT_LINE` its radius.
    half_width: f32,
}

impl Settings {
    /// Read from the console; nothing is trailed on a server whose `restricts` (from
    /// `serverinfo`) forbids it.
    pub(crate) fn read(console: Option<&ViewerConsole>, serverinfo: Option<&[u8]>) -> Self {
        let Some(console) = console else {
            return Self::default();
        };
        let restricts = serverinfo
            .and_then(|info| sjk_client::LegacyClientInfo::new(info).integer("restricts"))
            .unwrap_or(0);
        if restricts & RESTRICT_STRAFETRAIL != 0 {
            return Self::default();
        }
        let life = console
            .float_cvar(LIFE_CVAR)
            .unwrap_or(5.0)
            .clamp(0.0, 3_600.0);
        Self {
            players: console.integer_cvar(PLAYERS_CVAR).unwrap_or(0) as u64,
            own: console.integer_cvar(CVAR).unwrap_or(0) != 0,
            life: Duration::from_secs_f64(life),
            half_width: 0.5
                * console
                    .float_cvar(RADIUS_CVAR)
                    .unwrap_or(2.0)
                    .clamp(0.1, 16.0) as f32,
        }
    }

    /// Whether slot `slot` is trailed, `own` saying it is the player's.
    fn trails(&self, slot: u16, own: bool) -> bool {
        if self.life.is_zero() {
            return false;
        }
        (own && self.own) || (usize::from(slot) < SLOTS && self.players & (1 << slot) != 0)
    }

    /// Whether any trail is on.
    pub(crate) fn any(&self) -> bool {
        !self.life.is_zero() && (self.own || self.players != 0)
    }
}

/// Where each slot's trail last got a segment, and when.
pub(crate) struct Trails {
    last: [Option<(Vec3, Instant)>; SLOTS],
}

impl Default for Trails {
    fn default() -> Self {
        Self {
            last: [None; SLOTS],
        }
    }
}

impl Trails {
    /// Follow slot `slot` at `origin` this frame (`shown`: drawn and not mind-tricked;
    /// `own`: the player's own): the segment to add, when one is due.
    pub(crate) fn follow(
        &mut self,
        settings: &Settings,
        slot: u16,
        own: bool,
        shown: bool,
        origin: Vec3,
        now: Instant,
    ) -> Option<(Vec3, Vec3)> {
        let last = self.last.get_mut(usize::from(slot))?;
        if !shown || !settings.trails(slot, own) {
            *last = None;
            return None;
        }
        let Some((from, at)) = *last else {
            *last = Some((origin, now));
            return None;
        };
        if now.saturating_duration_since(at) < STEP {
            return None;
        }
        let distance = from.distance(origin);
        if distance > JUMP {
            *last = Some((origin, now));
            return None;
        }
        if distance < 0.5 {
            // Standing still: nothing to draw, and the next step starts from here.
            *last = Some((from, now));
            return None;
        }
        *last = Some((origin, now));
        Some((from, origin))
    }
}

/// EternalJK's colour for a slot outside the teams (`GetTrailColorByClientNum`), its
/// bytes read as there: red the lowest.
pub(crate) fn colour(slot: u16) -> [f32; 3] {
    const TABLE: [u32; 20] = [
        0xFFFF00, 0xFF00FF, 0x66CCCC, 0x663366, 0xCC6633, 0x66FF00, 0xFFFFFF, 0x00CC33, 0x99FFFF,
        0xCC66FF, 0x330066, 0xFFFF00, 0xFFFF00, 0xFFFF00, 0xFFFF00, 0xFFFF00, 0xFFFF00, 0xFFFF00,
        0xFFFF00, 0xFFFF00,
    ];
    let value = TABLE.get(usize::from(slot)).copied().unwrap_or(0xFF9900);
    [0, 8, 16].map(|shift| ((value >> shift) & 0xFF) as f32 / 255.0)
}

/// Add the segment `from`..`to` of slot `slot`'s trail.
pub(crate) fn spawn(
    particles: &mut Vec<Particle>,
    effects: &mut EffectLibrary,
    settings: &Settings,
    slot: u16,
    (from, to): (Vec3, Vec3),
    now: Instant,
) {
    if particles.len() >= crate::particle_types::MAX_PARTICLES {
        return;
    }
    let constant = |value| {
        crate::effect_envelope::Envelope::from_values(
            value,
            value,
            0.0,
            sjk_effect::CurveFlags::default(),
        )
    };
    particles.push(Particle {
        motion: crate::particle_motion::Motion::new(from, Vec3::ZERO, Vec3::ZERO, 0.0, 0.0, now),
        spawned_at: now,
        delay: Duration::ZERO,
        lifetime: settings.life,
        size: constant(settings.half_width),
        length: None,
        streak: Some(to - from),
        trace_streak: false,
        sky_portal: false,
        normal: None,
        alpha: constant(1.0),
        use_alpha: true,
        set_shader_time: false,
        rgb: colour(slot).map(constant),
        seed: 0,
        // `cgs.media.whiteShader`.
        shader: effects.shader("white"),
        physics: crate::particle_physics::State::new(
            effects.code_primitive_definition(),
            0,
            0,
            0.0,
            sjk_effect::PrimitiveFlags::default(),
        ),
        shape: PrimitiveShape::Billboard,
    });
}

impl crate::GpuState {
    /// `strafetrail [list | <slot> | -1]`: alone, the player's own trail on or off; a slot
    /// toggles that player's; -1 every player's, or none when some are on; `list` the
    /// players and whose trail is drawn.
    pub(crate) fn strafe_trail_command(&mut self, args: &[String]) -> Result<Vec<String>, String> {
        let names: Vec<(u16, String)> = self
            .live_session
            .as_ref()
            .map(|session| {
                (0..SLOTS as u16)
                    .filter_map(|slot| {
                        crate::player_identity::shown_name(session.game_state(), usize::from(slot))
                            .map(|name| (slot, name))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let console = self.console.as_mut().ok_or("Console unavailable")?;
        let players = console.integer_cvar(PLAYERS_CVAR).unwrap_or(0) as u64;
        let usage = || format!("usage: {COMMAND} [list | <slot> | -1]");
        match args {
            [] => {
                let on = console.integer_cvar(CVAR).unwrap_or(0) == 0;
                console.set_cvar(CVAR, if on { "1" } else { "0" });
                Ok(vec![
                    if on {
                        "Strafe trail ON: your path stays in the air (cg_strafeTrailLife seconds)."
                    } else {
                        "Strafe trail OFF."
                    }
                    .to_owned(),
                ])
            }
            [word] if word.eq_ignore_ascii_case("list") => {
                let mut lines: Vec<String> = names
                    .iter()
                    .map(|(slot, name)| {
                        let mark = if players & (1 << slot) != 0 { "X" } else { " " };
                        format!("{slot:2}: [{mark}] {name}")
                    })
                    .collect();
                if lines.is_empty() {
                    lines.push("Join a server to list its players.".to_owned());
                }
                Ok(lines)
            }
            [word] => {
                let slot: i64 = word.parse().map_err(|_| usage())?;
                if slot == -1 {
                    let all = players == 0;
                    console.set_cvar(PLAYERS_CVAR, if all { "-1" } else { "0" });
                    return Ok(vec![
                        if all {
                            "Strafe trails added for everyone."
                        } else {
                            "All strafe trails stopped."
                        }
                        .to_owned(),
                    ]);
                }
                let slot = u16::try_from(slot)
                    .ok()
                    .filter(|slot| usize::from(*slot) < SLOTS)
                    .ok_or_else(usage)?;
                let players = players ^ (1 << slot);
                console.set_cvar(PLAYERS_CVAR, &(players as i64).to_string());
                let name = names
                    .iter()
                    .find(|(known, _)| *known == slot)
                    .map_or_else(|| format!("slot {slot}"), |(_, name)| name.clone());
                Ok(vec![if players & (1 << slot) != 0 {
                    format!("Strafe trail added: {name}")
                } else {
                    format!("Strafe trail stopped: {name}")
                }])
            }
            _ => Err(usage()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(own: bool, players: u64) -> Settings {
        Settings {
            players,
            own,
            life: Duration::from_secs(5),
            half_width: 1.0,
        }
    }

    #[test]
    fn a_segment_comes_each_step_from_the_last_point() {
        let mut trails = Trails::default();
        let on = settings(true, 0);
        let start = Instant::now();
        let a = Vec3::ZERO;
        let b = Vec3::new(10.0, 0.0, 0.0);
        assert_eq!(trails.follow(&on, 3, true, true, a, start), None);
        // Too soon.
        assert_eq!(trails.follow(&on, 3, true, true, b, start + STEP / 2), None);
        assert_eq!(
            trails.follow(&on, 3, true, true, b, start + STEP),
            Some((a, b))
        );
        // Standing still adds nothing.
        assert_eq!(trails.follow(&on, 3, true, true, b, start + STEP * 2), None);
        // A teleport starts over.
        let far = Vec3::new(1_000.0, 0.0, 0.0);
        assert_eq!(
            trails.follow(&on, 3, true, true, far, start + STEP * 3),
            None
        );
        let near = far + Vec3::Z * 8.0;
        assert_eq!(
            trails.follow(&on, 3, true, true, near, start + STEP * 4),
            Some((far, near))
        );
    }

    #[test]
    fn only_trailed_and_shown_slots_get_segments() {
        let mut trails = Trails::default();
        let start = Instant::now();
        // A fresh trail each time: two frames, one step apart.
        let step = |_: &mut Trails, settings: &Settings, own, shown| {
            let mut trails = Trails::default();
            trails.follow(settings, 5, own, shown, Vec3::ZERO, start);
            trails.follow(settings, 5, own, shown, Vec3::X * 10.0, start + STEP)
        };
        assert!(step(&mut trails, &settings(false, 0), true, true).is_none());
        assert!(step(&mut trails, &settings(true, 0), false, true).is_none());
        assert!(step(&mut trails, &settings(false, 1 << 5), false, false).is_none());
        assert!(step(&mut trails, &settings(false, 1 << 5), false, true).is_some());
        assert!(step(&mut trails, &settings(false, u64::MAX), false, true).is_some());
        let mut off = settings(true, u64::MAX);
        off.life = Duration::ZERO;
        assert!(!off.any());
        assert!(step(&mut trails, &off, true, true).is_none());
    }

    #[test]
    fn colours_follow_eternaljk_table() {
        // 0xFFFF00 with red the lowest byte: cyan.
        assert_eq!(colour(0), [0.0, 1.0, 1.0]);
        assert_eq!(colour(6), [1.0, 1.0, 1.0]);
        assert_eq!(colour(40), [0.0, 0x99 as f32 / 255.0, 1.0]);
    }
}
