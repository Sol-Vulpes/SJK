//! Gusts of air that rig models' chains with `drag` feel (`rig_dynamics::Motion::blow`):
//! an effect's camera shake (explosions, impacts) blows out from where it went off, as
//! far as it shakes the camera, and a Force Push or Pull blows out from the caster
//! while its wave shows. Each gust rises over [`RISE`] and dies away over [`LIFE`], and
//! falls off to nothing at its edge; a player inside [`OWN_REACH`] of a gust's middle
//! (the caster itself) is not blown by it.

use glam::Vec3;
use std::time::{Duration, Instant};

/// The most gusts kept at once; a new one beyond replaces the oldest.
const MAX_GUSTS: usize = 32;
/// How long a gust blows.
const LIFE: Duration = Duration::from_millis(600);
/// How long a gust takes to rise to its full speed, seconds.
const RISE: f32 = 0.08;
/// A camera shake's intensity (`CameraShake`, 1 to about 16) as the air's speed at its
/// middle, game units per second, and the fastest any gust blows.
const SPEED_PER_INTENSITY: f32 = 80.0;
const MAX_SPEED: f32 = 600.0;
/// A Force Push or Pull wave's speed at the caster and its reach, game units.
const FORCE_WAVE_SPEED: f32 = 350.0;
const FORCE_WAVE_REACH: f32 = 300.0;
/// Nearer a gust's middle than this, a player is its source and is not blown.
const OWN_REACH: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
struct Gust {
    origin: Vec3,
    speed: f32,
    reach: f32,
    born: Instant,
    /// The caster of a Force wave, refreshed while it shows; `None` for a burst.
    source: Option<u32>,
}

/// The gusts blowing now, kept for the map's life without allocating.
#[derive(Debug)]
pub(crate) struct Gusts {
    gusts: Vec<Gust>,
}

impl Default for Gusts {
    fn default() -> Self {
        Self {
            gusts: Vec::with_capacity(MAX_GUSTS),
        }
    }
}

impl Gusts {
    /// A burst out from `origin` with a camera shake's `intensity` and `radius`.
    pub(crate) fn burst(&mut self, origin: Vec3, intensity: f32, radius: f32, now: Instant) {
        let speed = (intensity * SPEED_PER_INTENSITY).min(MAX_SPEED);
        if radius > OWN_REACH && speed > 0.0 {
            self.add(Gust {
                origin,
                speed,
                reach: radius,
                born: now,
                source: None,
            });
        }
    }

    /// Client `source`'s Force Push or Pull wave showing at `origin` this frame: one gust per
    /// caster, following it, started when its wave starts.
    pub(crate) fn wave(&mut self, source: u32, origin: Vec3, now: Instant) {
        if let Some(gust) = self.gusts.iter_mut().find(|gust| {
            gust.source == Some(source) && now.saturating_duration_since(gust.born) < LIFE
        }) {
            gust.origin = origin;
            return;
        }
        self.add(Gust {
            origin,
            speed: FORCE_WAVE_SPEED,
            reach: FORCE_WAVE_REACH,
            born: now,
            source: Some(source),
        });
    }

    fn add(&mut self, gust: Gust) {
        self.expire(gust.born);
        if self.gusts.len() < MAX_GUSTS {
            self.gusts.push(gust);
        } else if let Some(oldest) = self.gusts.iter_mut().min_by_key(|gust| gust.born) {
            *oldest = gust;
        }
    }

    /// Drop the gusts that have died away by `now`.
    pub(crate) fn expire(&mut self, now: Instant) {
        self.gusts
            .retain(|gust| now.saturating_duration_since(gust.born) < LIFE);
    }

    /// How the air moves at `point` (world) at `now`, game units per second: each gust out
    /// from its middle, falling off to its edge, rising and dying away with its age.
    pub(crate) fn at(&self, point: Vec3, now: Instant) -> Vec3 {
        let life = LIFE.as_secs_f32();
        self.gusts
            .iter()
            .filter_map(|gust| {
                let away = point - gust.origin;
                let distance = away.length();
                if distance < OWN_REACH || distance >= gust.reach {
                    return None;
                }
                let age = now.saturating_duration_since(gust.born).as_secs_f32();
                let strength = (age / RISE).min(1.0) * (1.0 - age / life).max(0.0);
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
        let start = Instant::now();
        let mut gusts = Gusts::default();
        gusts.burst(Vec3::ZERO, 4.0, 400.0, start);
        let at = |units: f32, millis: u64| {
            gusts.at(
                Vec3::new(units, 0.0, 0.0),
                start + Duration::from_millis(millis),
            )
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
        gusts.expire(start + LIFE);
        assert!(gusts.gusts.is_empty());
    }

    #[test]
    fn a_force_wave_is_one_gust_per_caster_following_it() {
        let start = Instant::now();
        let mut gusts = Gusts::default();
        for frame in 0..30u64 {
            let origin = Vec3::new(frame as f32, 0.0, 0.0);
            gusts.wave(7, origin, start + Duration::from_millis(frame * 8));
        }
        assert_eq!(gusts.gusts.len(), 1);
        assert_eq!(gusts.gusts[0].origin.x, 29.0);
        gusts.wave(8, Vec3::ZERO, start);
        assert_eq!(gusts.gusts.len(), 2);
        // Beyond the most kept, the oldest goes.
        for index in 0..MAX_GUSTS {
            gusts.burst(
                Vec3::ZERO,
                1.0,
                100.0,
                start + Duration::from_millis(index as u64),
            );
        }
        assert_eq!(gusts.gusts.len(), MAX_GUSTS);
    }
}
