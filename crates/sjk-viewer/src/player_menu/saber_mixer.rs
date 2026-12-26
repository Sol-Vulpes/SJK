//! The SJK UI's saber sounds page (`docs/unlockables.md`, "Saber sounds"; Sol, 22/12/2026),
//! opened from the bench's Sounds strip (`saber_bench.rs`): the whole sets on the left, and
//! on the right the four parts of the saber's sounds, each from any set, with its waveform,
//! its loudness and its pitch ([`crate::saber_mix`]).

use super::*;
use crate::saber_mix::{LOUDEST, LOUDNESS_STEP, PITCH_MAX, Part};

const LEFT: f32 = 96.0;
const RIGHT: f32 = 1_824.0;
const TOP: f32 = 222.0;

/// The list of whole sets: its width, its lines and how many show.
const LIST_WIDTH: f32 = 470.0;
const LINE: f32 = 74.0;
const LINES: usize = 9;
const LIST_TOP: f32 = TOP + 24.0;

/// The parts' rows, and where each piece of one stands.
const PARTS_X: f32 = 640.0;
const PART: f32 = 164.0;
const NAME_X: f32 = PARTS_X + 64.0;
const WAVE_X: f32 = 1_050.0;
const WAVE: [f32; 2] = [340.0, 92.0];
const SLIDER_X: f32 = 1_526.0;
const SLIDER_LABEL_X: f32 = 1_430.0;
const FOOT_Y: f32 = TOP + 4.0 * PART + 14.0;

const SET_SCROLL: u16 = 8_100;
pub(super) const SET_BASE: u16 = 8_110;
const PLAY: u16 = 8_070;
const PLAY_ALL: u16 = 8_075;
const TO_BENCH: u16 = 8_076;

/// Bars in a waveform.
const BARS: usize = 85;

/// What the page keeps between frames.
#[derive(Debug, Default)]
pub(crate) struct Mixer {
    /// The first set the list shows, and the one it last showed chosen.
    first: usize,
    followed: Option<usize>,
    waves: waves::Waves,
}

/// Which control of a part a row is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in super::super) enum Control {
    Source,
    Loudness,
    Pitch,
}

impl Control {
    pub(in super::super) const ALL: [Self; 3] = [Self::Source, Self::Loudness, Self::Pitch];
}

impl PlayerMenu {
    /// A round button that plays part `at`, centred on `[x, y]`.
    pub(super) fn sjk_play_button(&mut self, frame: &Frame, at: usize, [x, y]: [f32; 2]) {
        let s = frame.s;
        let token = PLAY + at as u16;
        let hovered = self.canvas.token_hovered(token);
        let rect = frame.rect(x - 23.0, y - 23.0, 46.0, 46.0);
        let list = self.canvas.draw_list_mut();
        let _ = list.push(DrawCommand::RoundedRect {
            rect,
            radius: 23.0 * s,
            color: color::alpha(color::gold(), if hovered { 0.3 } else { 0.1 }),
        });
        let _ = list.push(DrawCommand::Border {
            rect,
            radius: 23.0 * s,
            width: 1.6 * s,
            color: color::alpha(color::gold(), if hovered { 1.0 } else { 0.6 }),
        });
        // The triangle, in upright slices.
        for step in 0..14 {
            let along = step as f32 / 14.0;
            let half = 8.5 * (1.0 - along);
            let _ = list.push(DrawCommand::SolidRect {
                rect: frame.rect(x - 5.0 + along * 14.0, y - half, 1.1, half * 2.0),
                color: color::gold_bright(),
            });
        }
        self.canvas.hit_region(token, rect);
    }

    /// The page.
    pub(super) fn sjk_mixer(&mut self, frame: &Frame) {
        self.sjk_set_list(frame);
        let s = frame.s;
        let worn = self.blade_choice.worn();
        self.read_waves();
        for (at, part) in Part::ALL.into_iter().enumerate() {
            let y = TOP - 12.0 + at as f32 * PART;
            if at > 0 {
                let _ = self.canvas.draw_list_mut().push(DrawCommand::SolidRect {
                    rect: frame.rect(PARTS_X, y - 9.0, RIGHT - PARTS_X, 1.0),
                    color: color::alpha(color::holo(), 0.18),
                });
            }
            self.sjk_play_button(frame, at, [PARTS_X + 26.0, y + 72.0]);
            text(
                &mut self.canvas,
                TextFamily::Display,
                format_args!("{}", part.label()),
                frame.rect(NAME_X, y + 18.0, 300.0, 34.0),
                27.0 * s,
                color::text(),
                FontWeight::Semibold,
                TextAlign::Start,
            );
            let row = |menu: &Self, control| menu.saber_row(SaberRow::Mix(at as u8, control));
            if let Some(index) = row(self, Control::Source) {
                let control = [NAME_X, y + 62.0, 320.0, CONTROL];
                let label = self.sound_choice.part_label(at, worn);
                kit::cycler(
                    &mut self.canvas,
                    frame,
                    control,
                    format_args!("{label}"),
                    None,
                    self.selected == index,
                );
                self.sjk_targets(frame, index, control, control);
            }
            let piece = self.sound_choice.mix.0[at];
            let loudness = self.sound_choice.loudness.0[at];
            self.sjk_wave(frame, at, [WAVE_X, y + 30.0], piece.pitch, loudness);
            for (control, label, top, ratio, standard, value) in [
                (
                    Control::Loudness,
                    "Loudness",
                    y + 52.0,
                    f32::from(loudness) / f32::from(LOUDEST),
                    100.0 / f32::from(LOUDEST),
                    format!("{loudness} %"),
                ),
                (
                    Control::Pitch,
                    "Pitch",
                    y + 100.0,
                    f32::from(piece.pitch + PITCH_MAX) / f32::from(2 * PITCH_MAX),
                    0.5,
                    match piece.pitch {
                        0 => "0".to_owned(),
                        pitch => format!("{pitch:+}"),
                    },
                ),
            ] {
                let Some(index) = row(self, control) else {
                    continue;
                };
                self.sjk_mix_slider(frame, index, label, top, [ratio, standard], &value);
            }
        }
        let row = self.saber_row(SaberRow::PlayAll);
        kit::button(
            &mut self.canvas,
            frame,
            [PARTS_X, FOOT_Y, 190.0, 48.0],
            "Play it all",
            true,
            true,
            row == Some(self.selected),
            PLAY_ALL,
        );
        text(
            &mut self.canvas,
            TextFamily::Body,
            format_args!("Loudness is for your ears only. Every SJK player hears the rest."),
            frame.rect(PARTS_X + 214.0, FOOT_Y + 11.0, 700.0, 26.0),
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        kit::button(
            &mut self.canvas,
            frame,
            [RIGHT - 190.0, FOOT_Y, 190.0, 48.0],
            "Back to the saber",
            false,
            true,
            false,
            TO_BENCH,
        );
    }

    /// Row `index`'s slider: its name, its track with a mark where it stands untouched, and
    /// its value.
    fn sjk_mix_slider(
        &mut self,
        frame: &Frame,
        index: usize,
        label: &str,
        middle: f32,
        [ratio, standard]: [f32; 2],
        value: &str,
    ) {
        let s = frame.s;
        let focused = self.selected == index;
        let area = [
            SLIDER_LABEL_X - 16.0,
            middle - 22.0,
            RIGHT - SLIDER_LABEL_X + 16.0,
            44.0,
        ];
        if focused {
            crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, area);
        }
        for (words, x, width, align) in [
            (label, SLIDER_LABEL_X, 90.0, TextAlign::Start),
            (
                value,
                SLIDER_X + TRACK_WIDTH + 8.0,
                RIGHT - SLIDER_X - TRACK_WIDTH - 14.0,
                TextAlign::End,
            ),
        ] {
            text(
                &mut self.canvas,
                TextFamily::Body,
                format_args!("{words}"),
                frame.rect(x, middle - 12.0, width, 24.0),
                16.0 * s,
                color::alpha(color::text(), if focused { 1.0 } else { 0.82 }),
                FontWeight::Regular,
                align,
            );
        }
        kit::slider_mark(
            &mut self.canvas,
            frame,
            SLIDER_X,
            middle,
            TRACK_WIDTH,
            standard,
        );
        kit::slider(
            &mut self.canvas,
            frame,
            SLIDER_X,
            middle,
            TRACK_WIDTH,
            ratio,
            focused,
        );
        let track = [SLIDER_X - 10.0, middle - 18.0, TRACK_WIDTH + 20.0, 36.0];
        self.sjk_targets(frame, index, track, area);
    }

    /// Part `at`'s waveform from `[x, y]`: as long as its pitch makes it, as tall as it is
    /// loud.
    fn sjk_wave(&mut self, frame: &Frame, at: usize, [x, y]: [f32; 2], pitch: i8, loudness: u8) {
        let [width, height] = WAVE;
        let middle = y + height * 0.5;
        let wave = self.bench.mixer.waves.of(at);
        let quicker = 2f32.powf(f32::from(pitch) / 12.0);
        let gain = f32::from(loudness) / 100.0;
        let step = width / BARS as f32;
        for bar in 0..BARS {
            // At five semitones down the sound just fills the box.
            let from = bar as f32 / BARS as f32 * quicker * 1.335;
            let peak = wave
                .filter(|_| from < 1.0)
                .and_then(|wave| wave.get((from * wave.len() as f32) as usize))
                .map_or(0.0, |peak| (peak * gain).min(1.0));
            let tall = (peak * height).max(1.5);
            let lit = peak > 0.0;
            let _ = self.canvas.draw_list_mut().push(DrawCommand::SolidRect {
                rect: frame.rect(
                    x + bar as f32 * step,
                    middle - tall * 0.5,
                    step * 0.62,
                    tall,
                ),
                color: color::alpha(
                    if lit { color::gold() } else { color::holo() },
                    if lit { 0.45 + 0.55 * peak } else { 0.3 },
                ),
            });
        }
    }

    /// Ask for the waveforms of the parts as they are now.
    fn read_waves(&mut self) {
        let worn = self.blade_choice.worn().map(|skin| skin.id);
        let skins = self.blade_choice.skins();
        let files = self.sound_choice.files(worn, skins);
        let Some(vfs) = &self.icon_vfs else {
            return;
        };
        self.bench
            .mixer
            .waves
            .want(files, || vfs.with_lower(skins.packs()).ok());
    }

    /// The whole sets, each with a line about it, the chosen one gold.
    fn sjk_set_list(&mut self, frame: &Frame) {
        let s = frame.s;
        let count = self.sound_choice.count();
        let chosen = self.sound_choice.whole();
        let area = [
            LEFT - 12.0,
            TOP - 18.0,
            LIST_WIDTH + 24.0,
            LINES as f32 * LINE + 44.0,
        ];
        let window = frame.rect(area[0], area[1], area[2], area[3]);
        let row = self.saber_row(SaberRow::Sounds);
        let focused = row == Some(self.selected);
        if let Some(row) = row {
            self.canvas.hit_region(row as u16, window);
        }
        self.canvas.scroll_region(SET_SCROLL, window);
        kit::heading(&mut self.canvas, frame, LEFT, TOP, LIST_WIDTH, "Whole sets");
        let mixer = &mut self.bench.mixer;
        if mixer.followed != chosen {
            mixer.followed = chosen;
            if let Some(at) = chosen {
                mixer.first = mixer.first.clamp((at + 1).saturating_sub(LINES), at);
            }
        }
        mixer.first = mixer.first.min(count.saturating_sub(LINES));
        let first = mixer.first;
        if focused && !chosen.is_some_and(|at| (first..first + LINES).contains(&at)) {
            // The one Left and Right start from is out of sight: the heading is lit for it.
            let heading = [area[0], TOP - 18.0, area[2], 36.0];
            crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, heading);
        }
        for at in (first..count).take(LINES) {
            let y = LIST_TOP + (at - first) as f32 * LINE;
            let token = SET_BASE + at as u16;
            let picked = chosen == Some(at);
            let hovered = self.canvas.token_hovered(token);
            let rect = frame.rect(LEFT, y, LIST_WIDTH, LINE - 6.0);
            if picked && focused {
                let line = [LEFT, y, LIST_WIDTH, LINE - 6.0];
                crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, line);
            } else if picked || hovered {
                let _ = self.canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                    rect,
                    radius: 10.0 * s,
                    color: color::alpha(
                        if picked { color::gold() } else { color::holo() },
                        if picked { 0.15 } else { 0.1 },
                    ),
                });
            }
            let (name, note) = self.sound_choice.words(at, self.blade_choice.worn());
            for (words, family, top, size, colour) in [
                (
                    name.as_str(),
                    TextFamily::Display,
                    8.0,
                    23.0,
                    if picked {
                        color::gold_bright()
                    } else {
                        color::text()
                    },
                ),
                (note, TextFamily::Body, 37.0, 15.0, color::muted()),
            ] {
                text(
                    &mut self.canvas,
                    family,
                    format_args!("{words}"),
                    frame.rect(LEFT + 18.0, y + top, LIST_WIDTH - 48.0, 26.0),
                    size * s,
                    colour,
                    FontWeight::Regular,
                    TextAlign::Start,
                );
            }
            if picked {
                kit::changed_dot(
                    &mut self.canvas,
                    frame,
                    LEFT + LIST_WIDTH - 22.0,
                    y + (LINE - 6.0) * 0.5,
                );
            }
            self.canvas.hit_region(token, rect);
        }
        if count > LINES {
            self.canvas.sjk_scrollbar(
                SET_SCROLL,
                frame.rect(
                    LEFT + LIST_WIDTH + 5.0,
                    LIST_TOP,
                    3.0,
                    LINES as f32 * LINE - 6.0,
                ),
                first,
                LINES,
                count,
            );
        }
    }

    /// The list's scrollbar dragged.
    pub(super) fn scroll_sets(&mut self, token: u16, first: usize) {
        if token == SET_SCROLL {
            self.bench.mixer.first = first;
        }
    }

    /// A step of part `at`'s `control`, written at once.
    pub(in super::super) fn step_mix(
        &mut self,
        console: &mut ViewerConsole,
        at: usize,
        control: Control,
        direction: isize,
    ) {
        let step = direction as i32;
        match control {
            Control::Source => {
                self.sound_choice.step_part(console, at, direction);
                self.preview_sounds(Some(Part::ALL[at]));
            }
            Control::Loudness => {
                let now = i32::from(self.sound_choice.loudness.0[at]);
                self.set_mix(console, at, control, now + step * i32::from(LOUDNESS_STEP));
            }
            Control::Pitch => {
                let now = i32::from(self.sound_choice.mix.0[at].pitch);
                self.set_mix(console, at, control, now + step);
            }
        }
    }

    fn set_mix(&mut self, console: &mut ViewerConsole, at: usize, control: Control, value: i32) {
        match control {
            Control::Source => {}
            Control::Loudness => {
                let loud = value.clamp(0, i32::from(LOUDEST)) as u8;
                self.sound_choice.set_loudness(console, at, loud);
            }
            Control::Pitch => {
                let pitch = value.clamp(-i32::from(PITCH_MAX), i32::from(PITCH_MAX)) as i8;
                self.sound_choice.set_pitch(console, at, pitch);
            }
        }
    }

    /// Part `at`'s slider set where the pointer is along it.
    pub(in super::super) fn set_mix_ratio(
        &mut self,
        console: &mut ViewerConsole,
        at: usize,
        control: Control,
        ratio: f32,
    ) {
        let value = match control {
            Control::Source => return,
            Control::Loudness => {
                let steps = (ratio * f32::from(LOUDEST) / f32::from(LOUDNESS_STEP)).round();
                steps as i32 * i32::from(LOUDNESS_STEP)
            }
            Control::Pitch => {
                (ratio * f32::from(2 * PITCH_MAX)).round() as i32 - i32::from(PITCH_MAX)
            }
        };
        self.set_mix(console, at, control, value);
    }

    /// Enter on part `at`'s `control`: hear it, or put a slider back where it stands untouched.
    pub(in super::super) fn activate_mix(
        &mut self,
        console: &mut ViewerConsole,
        at: usize,
        control: Control,
    ) {
        match control {
            Control::Source => self.preview_sounds(Some(Part::ALL[at])),
            Control::Loudness => self.set_mix(console, at, control, 100),
            Control::Pitch => self.set_mix(console, at, control, 0),
        }
    }

    /// The page's own pointer targets, and the play buttons the bench shows too.
    pub(super) fn mixer_pointer(
        &mut self,
        kind: sjk_ui::UiEventKind,
        token: u16,
        wheel: f32,
        console: &mut ViewerConsole,
    ) -> Option<PlayerMenuResult> {
        use sjk_ui::UiEventKind;
        let activate = kind == UiEventKind::Activate;
        let set = token
            .checked_sub(SET_BASE)
            .map(usize::from)
            .filter(|at| *at < self.sound_choice.count());
        if let Some(at) = token
            .checked_sub(PLAY)
            .map(usize::from)
            .filter(|at| *at < Part::ALL.len())
        {
            if activate {
                self.preview_sounds(Some(Part::ALL[at]));
            }
            return Some(PlayerMenuResult::None);
        }
        if !self.bench.mixing {
            return None;
        }
        let list = self.saber_row(SaberRow::Sounds);
        if kind == UiEventKind::Wheel && (set.is_some() || token == SET_SCROLL) {
            let first = &mut self.bench.mixer.first;
            *first = if wheel > 0.0 {
                first.saturating_sub(1)
            } else {
                *first + 1
            };
        } else if let Some(at) = set {
            self.selected = list?;
            if activate {
                self.sound_choice.pick(console, at);
                self.preview_sounds(None);
            }
        } else if token == PLAY_ALL {
            self.selected = self.saber_row(SaberRow::PlayAll)?;
            if activate {
                self.preview_sounds(None);
            }
        } else if token == TO_BENCH {
            if activate {
                self.close_mixer();
            }
        } else if activate
            && [list, self.saber_row(SaberRow::PlayAll)].contains(&Some(usize::from(token)))
        {
            self.selected = usize::from(token);
        } else {
            return None;
        }
        Some(PlayerMenuResult::None)
    }
}

/// The parts' waveforms, read and measured on a thread of their own.
mod waves {
    use crate::saber_mix::Part;
    use sjk_vfs::VirtualFileSystem;
    use std::collections::HashMap;
    use std::sync::mpsc::{Receiver, channel};

    /// Peaks kept of one file; a part of three files (the swings) shows them in a row.
    const PEAKS: usize = 96;

    type Wave = Vec<f32>;

    #[derive(Debug, Default)]
    pub(super) struct Waves {
        /// By file; `None` while it is read, empty for one that cannot be.
        known: HashMap<String, Option<Wave>>,
        coming: Option<Receiver<(String, Wave)>>,
        files: [[String; 3]; 4],
        shown: [Option<Wave>; 4],
    }

    impl Waves {
        /// Show `files`' waveforms, reading those not known yet from the `vfs` it gives.
        pub(super) fn want(
            &mut self,
            files: [[String; 3]; 4],
            vfs: impl FnOnce() -> Option<VirtualFileSystem>,
        ) {
            let mut changed = self.files != files;
            self.files = files;
            if let Some(coming) = &self.coming {
                while let Ok((file, wave)) = coming.try_recv() {
                    self.known.insert(file, Some(wave));
                    changed = true;
                }
            }
            if !changed {
                return;
            }
            let unknown: Vec<String> = self
                .files
                .iter()
                .flatten()
                .filter(|file| !self.known.contains_key(*file))
                .cloned()
                .collect();
            // One thread at a time: the next change after it asks for what is missing.
            let busy = self.known.values().any(Option::is_none);
            if !unknown.is_empty()
                && !busy
                && let Some(vfs) = vfs()
            {
                for file in &unknown {
                    self.known.insert(file.clone(), None);
                }
                let (sender, receiver) = channel();
                self.coming = Some(receiver);
                let spawned = std::thread::Builder::new()
                    .name("sjk-saber-waves".into())
                    .spawn(move || {
                        for file in unknown {
                            let wave = read(&vfs, &file);
                            if sender.send((file, wave)).is_err() {
                                return;
                            }
                        }
                    });
                if let Err(error) = spawned {
                    crate::log::progress(format_args!("saber waveforms: {error}"));
                }
            } else if !unknown.is_empty() {
                // Ask again once the thread is done.
                self.files = Default::default();
            }
            self.shown = std::array::from_fn(|at| self.wave(at));
        }

        fn wave(&self, at: usize) -> Option<Wave> {
            let known = |file: &String| self.known.get(file)?.as_ref();
            let files = &self.files[at];
            if Part::ALL[at] != Part::Swing {
                return known(&files[0]).cloned();
            }
            let mut row = Vec::with_capacity(PEAKS);
            for file in files {
                row.extend(
                    known(file)?
                        .chunks(3)
                        .map(|peaks| peaks.iter().copied().fold(0.0, f32::max)),
                );
            }
            Some(row)
        }

        pub(super) fn of(&self, at: usize) -> Option<&Wave> {
            self.shown[at].as_ref()
        }
    }

    /// `file`'s peaks, its loudest at 0.9; empty for one that cannot be read.
    fn read(vfs: &VirtualFileSystem, file: &str) -> Wave {
        let Some((path, bytes)) = crate::saber_mix::read_sound(vfs, file) else {
            return Vec::new();
        };
        let extension = path.rsplit('.').next().unwrap_or("wav");
        sjk_audio::decode_mono(&bytes, extension, 22_050)
            .map(|samples| peaks(&samples))
            .unwrap_or_default()
    }

    fn peaks(samples: &[f32]) -> Wave {
        if samples.is_empty() {
            return Vec::new();
        }
        let size = samples.len().div_ceil(PEAKS);
        let mut peaks: Wave = samples
            .chunks(size)
            .map(|part| {
                part.iter()
                    .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
            })
            .collect();
        let loudest = peaks.iter().copied().fold(1e-3, f32::max);
        for peak in &mut peaks {
            *peak *= 0.9 / loudest;
        }
        peaks
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_waveform_follows_its_sound_and_never_leaves_its_box() {
            let samples: Vec<f32> = (0..9_600).map(|at| at as f32 / 48_000.0).collect();
            let peaks = peaks(&samples);
            assert_eq!(peaks.len(), PEAKS);
            assert!(peaks.windows(2).all(|pair| pair[0] < pair[1]));
            assert!((peaks[PEAKS - 1] - 0.9).abs() < 1e-3);
            assert!(super::peaks(&[]).is_empty());
        }
    }
}

const _: () = assert!(
    LIST_TOP + LINES as f32 * LINE < BOTTOM
        && FOOT_Y + 48.0 < BOTTOM
        && NAME_X + 320.0 < WAVE_X
        && WAVE_X + WAVE[0] < SLIDER_LABEL_X
        && SLIDER_X + TRACK_WIDTH + 60.0 < RIGHT
);
