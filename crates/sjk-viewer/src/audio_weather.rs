//! The rain and wind loops (`s_weatherSounds`, [`crate::weather::sound`]): played in both
//! ears with the frame's loops, at the levels the weather hears this frame.

use super::*;
use crate::weather::lightning::{Cue, GUSTS, THUNDER_CLOSE, THUNDER_DISTANT};
use crate::weather::sound::{
    CUE_VOLUME, Levels, RAIN_LOOP, RAIN_RECORDINGS, RAIN_VOLUME, WIND_LOOP, WIND_VOLUME,
};

/// The loops' sources: no entity's, so nothing mutes or moves them.
const RAIN_SOURCE: SourceId = SourceId(0x6300_0000);
const WIND_SOURCE: SourceId = SourceId(0x6300_0001);
/// Thunder and single gusts: one source, each sound on channel 0 (never replaced).
const CUE_SOURCE: SourceId = SourceId(0x6300_0002);
/// Longer than any of the game's thunders and gusts play.
const CUE_LONGEST: std::time::Duration = std::time::Duration::from_secs(12);

impl GameAudio {
    /// The game's rain recordings the map's or the server's own ambience may loop
    /// ([`RAIN_RECORDINGS`]), while the weather is off (`r_weather 0`): they are left out
    /// of the frame's loops, as the rain they go with is not drawn. None with it on.
    pub(super) fn hushed_rain(&self) -> [Option<SoundHandle>; RAIN_RECORDINGS.len()] {
        if self.weather_off {
            RAIN_RECORDINGS.map(|path| self.find_handle(path))
        } else {
            [None; RAIN_RECORDINGS.len()]
        }
    }

    /// The rain and wind heard this frame; their loops are registered the first time
    /// they are heard in this audio generation, from `vfs`.
    pub(crate) fn set_weather(&mut self, vfs: Option<&VirtualFileSystem>, levels: Levels) {
        self.weather_levels = levels;
        let heard = levels.rain > 0.0 || levels.wind > 0.0;
        if self.weather_sounds
            && heard
            && self.weather_registered != Some(self.generation())
            && let Some(vfs) = vfs
        {
            self.register_effect_paths(
                vfs,
                [RAIN_LOOP, WIND_LOOP]
                    .into_iter()
                    .chain(THUNDER_CLOSE)
                    .chain(THUNDER_DISTANT)
                    .chain(GUSTS),
            );
            self.weather_registered = Some(self.generation());
        }
    }

    /// Play the weather's thunder and gusts (`cues`), in both ears, while
    /// `s_weatherSounds` is on; they are dropped otherwise.
    pub(crate) fn play_weather_cues(&mut self, cues: impl Iterator<Item = Cue>) {
        for cue in cues {
            if !self.weather_sounds || cue.volume <= 0.0 {
                continue;
            }
            let Some(handle) = self.find_handle(cue.path) else {
                continue;
            };
            self.weather_cue_at = Some(std::time::Instant::now());
            self.output.send(AudioCommand::Play(
                handle,
                PlayRequest {
                    origin: None,
                    source: CUE_SOURCE,
                    channel: ChannelId(0),
                    volume: cue.volume * CUE_VOLUME,
                    attenuation: sjk_audio::Attenuation::None,
                },
            ));
        }
    }

    /// `s_weatherSounds` is now `on`: turned off, the thunder and gusts still sounding stop
    /// at once (the loops leave the next frame's set on their own).
    pub(crate) fn set_weather_sounds(&mut self, on: bool) {
        if self.weather_sounds
            && !on
            && self
                .weather_cue_at
                .take()
                .is_some_and(|at| at.elapsed() < CUE_LONGEST)
        {
            // Each stop ends one voice of the source (or, with none, a free or the oldest
            // voice: hence only after a recent cue): a thunder and a gust can overlap.
            for _ in 0..2 {
                self.output
                    .send(AudioCommand::StopChannel(CUE_SOURCE, ChannelId(0)));
            }
        }
        self.weather_sounds = on;
    }

    /// The rain and wind loops in this frame's set, while `s_weatherSounds` is on.
    pub(super) fn send_weather_loops(&mut self) {
        if !self.weather_sounds {
            return;
        }
        let Levels { rain, wind } = self.weather_levels;
        for (path, level, source) in [
            (RAIN_LOOP, rain * RAIN_VOLUME, RAIN_SOURCE),
            (WIND_LOOP, wind * WIND_VOLUME, WIND_SOURCE),
        ] {
            if level <= 0.0 {
                continue;
            }
            let Some(handle) = self.find_handle(path) else {
                continue;
            };
            self.output.send(AudioCommand::SetLoop(
                handle,
                PlayRequest {
                    origin: None,
                    source,
                    channel: ChannelId(0),
                    volume: level,
                    attenuation: sjk_audio::Attenuation::None,
                },
                [0.0; 3],
            ));
        }
    }
}
