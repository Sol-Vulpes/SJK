//! Gusts of air that rig models' chains with `drag` feel (`rig_dynamics::Motion::blow`):
//! an effect's camera shake (explosions, impacts) blows out from where it went off, as
//! far as it shakes the camera, and a Force Push or Pull blows out from the caster
//! while its wave shows. Each gust rises over [`RISE`] and dies away over [`LIFE`], and
//! falls off to nothing at its edge; a caster's own wave does not blow it. Gusts run on
//! the presentation time, so in a paused or slowed demo they stand still or slow down too.

use glam::Vec3;
use std::time::Duration;

/// The most gusts kept at once; a new one beyond replaces the oldest.
const MAX_GUSTS: usize = 32;
/// How long a gust blows, milliseconds.
const LIFE: i64 = 600;
/// How long a gust takes to rise to its full speed, seconds.
const RISE: f32 = 0.08;
/// A camera shake's intensity (`CameraShake`, 1 to about 16) as the air's speed at its
/// middle, game units per second, and the fastest any gust blows.
const SPEED_PER_INTENSITY: f32 = 80.0;
const MAX_SPEED: f32 = 600.0;
/// A Force Push or Pull wave's speed at the caster and its reach, game units.
const FORCE_WAVE_SPEED: f32 = 350.0;
const FORCE_WAVE_REACH: f32 = 300.0;
/// Nearer a gust's middle than this, game units, the air has no way out to blow.
const CALM: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
struct Gust {
    origin: Vec3,
    speed: f32,
    reach: f32,
    /// The presentation time it starts at, milliseconds: ahead for a delayed shake.
    born: i64,
    /// The client number of a Force wave's caster, refreshed while it shows; `None` for a
    /// burst.
    source: Option<u32>,
}

/// The gusts blowing now, kept for the map's life without allocating.
#[derive(Debug)]
pub(crate) struct Gusts {
    gusts: Vec<Gust>,
    /// The presentation time of this frame, milliseconds ([`Self::advance`]).
    clock: i64,
}

impl Default for Gusts {
    fn default() -> Self {
        Self {
            gusts: Vec::with_capacity(MAX_GUSTS),
            clock: 0,
        }
    }
}

impl Gusts {
    /// Go to this frame's presentation time, dropping the gusts that have died away by it;
    /// time going back further than a gust blows (a demo seek, another map) drops them all.
    pub(crate) fn advance(&mut self, presentation_time: i64) {
        if presentation_time.saturating_add(LIFE) < self.clock {
            self.gusts.clear();
        }
        self.clock = presentation_time;
        self.expire();
    }

    /// A burst out from `origin` with a camera shake's `intensity` and `radius`, `delay`
    /// from now.
    pub(crate) fn burst(&mut self, origin: Vec3, intensity: f32, radius: f32, delay: Duration) {
        let speed = (intensity * SPEED_PER_INTENSITY).min(MAX_SPEED);
        if radius > CALM && speed > 0.0 {
            self.add(Gust {
                origin,
                speed,
                reach: radius,
                born: self
                    .clock
                    .saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX)),
                source: None,
            });
        }
    }

    /// Client `source`'s Force Push or Pull wave showing at `origin` this frame: one gust per
    /// caster, following it, started when its wave starts.
    pub(crate) fn wave(&mut self, source: u32, origin: Vec3) {
        let clock = self.clock;
        if let Some(gust) = self
            .gusts
            .iter_mut()
            .find(|gust| gust.source == Some(source) && clock.saturating_sub(gust.born) < LIFE)
        {
            gust.origin = origin;
            return;
        }
        self.add(Gust {
            origin,
            speed: FORCE_WAVE_SPEED,
            reach: FORCE_WAVE_REACH,
            born: clock,
            source: Some(source),
        });
    }

    fn add(&mut self, gust: Gust) {
        self.expire();
        if self.gusts.len() < MAX_GUSTS {
            self.gusts.push(gust);
        } else if let Some(oldest) = self.gusts.iter_mut().min_by_key(|gust| gust.born) {
            *oldest = gust;
        }
    }

    /// Drop the gusts that have died away.
    fn expire(&mut self) {
        let clock = self.clock;
        self.gusts
            .retain(|gust| clock.saturating_sub(gust.born) < LIFE);
    }

    /// How the air moves at `point` (world) this frame round client `own`, game units per
    /// second: each gust but its own out from its middle, falling off to its edge, rising and
    /// dying away with its age.
    pub(crate) fn at(&self, point: Vec3, own: Option<u32>) -> Vec3 {
        self.gusts
            .iter()
            .filter(|gust| gust.source.is_none() || gust.source != own)
            .filter_map(|gust| {
                let away = point - gust.origin;
                let distance = away.length();
                if distance < CALM || distance >= gust.reach {
                    return None;
                }
                // Not yet begun, a delayed shake's is nothing.
                let age = self.clock.saturating_sub(gust.born).clamp(0, LIFE) as f32 / 1000.0;
                let strength = (age / RISE).min(1.0) * (1.0 - age / (LIFE as f32 / 1000.0));
                Some(away / distance * gust.speed * (1.0 - distance / gust.reach) * strength)
            })
            .sum::<Vec3>()
            .clamp_length_max(MAX_SPEED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_blows_out_from_its_middle_rising_then_dying_away() {
        // The air along +X `millis` after a burst, asked by a client of its own.
        let at = |units: f32, millis: i64| {
            let mut gusts = Gusts::default();
            gusts.advance(5_000);
            gusts.burst(Vec3::ZERO, 4.0, 400.0, Duration::ZERO);
            gusts.advance(5_000 + millis);
            gusts.at(Vec3::new(units, 0.0, 0.0), Some(3))
        };
        // Out along +X, weaker further out, nothing at its edge or at its middle.
        let near = at(100.0, 100);
        assert!(near.x > 100.0 && near.y == 0.0, "{near:?}");
        assert!(at(300.0, 100).x < near.x);
        assert_eq!(at(400.0, 100), Vec3::ZERO);
        assert_eq!(at(5.0, 100), Vec3::ZERO);
        // Rising, then dying away, then gone.
        assert!(at(100.0, 20).x < near.x);
        assert!(at(100.0, 500).x < near.x);
        assert_eq!(at(100.0, 700), Vec3::ZERO);
    }

    #[test]
    fn gusts_follow_the_presentation_time() {
        let point = Vec3::new(100.0, 0.0, 0.0);
        let mut gusts = Gusts::default();
        gusts.advance(5_000);
        gusts.burst(Vec3::ZERO, 4.0, 400.0, Duration::from_millis(200));
        // A delayed shake's starts when the shake does.
        gusts.advance(5_150);
        assert_eq!(gusts.at(point, None), Vec3::ZERO);
        gusts.advance(5_300);
        let blowing = gusts.at(point, None);
        assert!(blowing.x > 0.0, "{blowing:?}");
        // A paused demo holds it as it is.
        gusts.advance(5_300);
        assert_eq!(gusts.at(point, None), blowing);
        // Past its life it is dropped; so is one ahead of a time that goes back.
        gusts.advance(5_800);
        assert!(gusts.gusts.is_empty());
        gusts.wave(7, Vec3::ZERO);
        gusts.advance(1_000);
        assert!(gusts.gusts.is_empty());
    }

    #[test]
    fn a_caster_is_not_blown_by_its_own_wave() {
        // Felt at the shoulders, 24 units over the origin the wave starts at.
        let shoulders = Vec3::new(0.0, 0.0, 24.0);
        let mut gusts = Gusts::default();
        gusts.wave(7, Vec3::ZERO);
        gusts.advance(100);
        assert_eq!(gusts.at(shoulders, Some(7)), Vec3::ZERO);
        assert!(gusts.at(shoulders, Some(8)).z > 100.0);
        // Another's wave and a burst still blow it.
        gusts.wave(8, Vec3::new(-60.0, 0.0, 0.0));
        gusts.advance(200);
        assert!(gusts.at(shoulders, Some(7)).x > 0.0);
    }

    #[test]
    fn a_force_wave_is_one_gust_per_caster_following_it() {
        let mut gusts = Gusts::default();
        for frame in 0..30i64 {
            gusts.advance(frame * 8);
            gusts.wave(7, Vec3::new(frame as f32, 0.0, 0.0));
        }
        assert_eq!(gusts.gusts.len(), 1);
        assert_eq!(gusts.gusts[0].origin.x, 29.0);
        gusts.wave(8, Vec3::ZERO);
        assert_eq!(gusts.gusts.len(), 2);
        // Beyond the most kept, the oldest goes.
        for _ in 0..MAX_GUSTS {
            gusts.burst(Vec3::ZERO, 1.0, 100.0, Duration::ZERO);
        }
        assert_eq!(gusts.gusts.len(), MAX_GUSTS);
        assert!(gusts.gusts.iter().all(|gust| gust.source != Some(7)));
    }
}
