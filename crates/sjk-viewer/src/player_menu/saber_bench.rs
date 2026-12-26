//! The SJK UI's Saber page (`docs/sjk-ui.md`, Character; Sol, 22/12/2026): the bench. The
//! player's saber lies across the screen on its own, large, turned by a drag, with a callout
//! on each of its parts ([`Part`]). Under it one strip holds what the chosen part can be: the
//! hilts, the kybers and the blade's colour, or the sounds. A sword is one thing (Sol,
//! 23/12/2026): held in place of the saber it has neither hilt nor kyber to choose, and where
//! it is put away instead.
//!
//! From the sounds a page of their own opens, the mixer (`saber_mixer.rs`).

use super::super::blade_skins::BladeChoice;
use super::*;
use crate::saber_mix::Part as SoundPart;
use crate::sword_carry::Rest;

/// Where the saber lies (frame pixels), and how long it is at most.
const SABER_AREA: Area = [230.0, 296.0, 1_460.0, 268.0];
const SABER_LENGTH: f32 = 1_330.0;
/// Both, for the stage that draws it.
pub(crate) const BENCH_SABER: (Area, f32) = (SABER_AREA, SABER_LENGTH);
/// Opened from a game, its picture's: as high as makes the saber fill the width.
const PREVIEW_AREA: Area = [230.0, 160.0, 1_460.0, 540.0];

const LEFT: f32 = 96.0;
const RIGHT: f32 = 1_824.0;
/// The rule between the saber and the strip, and the strip's heading line and body.
const RULE_Y: f32 = 664.0;
const HEAD_Y: f32 = 696.0;
const STRIP_Y: f32 = HEAD_Y - 16.0;
const STRIP: f32 = BOTTOM - STRIP_Y;
const BODY_Y: f32 = 722.0;

/// The callouts: their size, the line of those above the saber and of those below.
const CALLOUT: [f32; 2] = [300.0, 58.0];
const ABOVE_Y: f32 = 214.0;
const BELOW_Y: f32 = 584.0;
/// How far from the middle each of Dual's sabers lies.
const DUAL_OFF: f32 = 80.0;

/// Tokens: the callouts, the drag over the saber, the swords' tiles, the places for a
/// sword, and the strip's buttons.
pub(super) const PART_BASE: u16 = 8_000;
pub(super) const TURN: u16 = 8_005;
const DRAW_IT: u16 = 8_006;
pub(super) const SWORD_BASE: u16 = 8_010;
pub(super) const REST_BASE: u16 = 8_060;
pub(super) const OPEN_MIXER: u16 = 8_066;

/// A kyber's tile and the strip's grid of them.
const KYBER: [f32; 2] = [176.0, 92.0];
const KYBER_GAP: [f32; 2] = [14.0, 30.0];
const KYBER_COLUMNS: usize = 6;
const KYBER_LINES: usize = 2;
/// The colour's column, right of the kybers.
const COLOUR_X: f32 = 1_290.0;

/// A sword's tile.
const SWORD_TILE: [f32; 2] = [250.0, 74.0];
const SWORD_TILE_GAP: f32 = 12.0;

/// Radians a window pixel of drag turns the saber, how far its tip may come round, and how
/// fast it rolls on its own.
const PER_PIXEL: f32 = 0.006;
const FURTHEST: f32 = 0.6;
const REST_YAW: f32 = -0.12;
const IDLE_ROLL: f32 = 0.3;
/// Seconds the blade is away when the player asks to see it drawn.
const AWAY: f64 = 0.45;

/// What of the saber the strip holds.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in super::super) enum Part {
    #[default]
    Hilt,
    Kyber,
    Sounds,
    Carried,
}

impl Part {
    pub(in super::super) const ALL: [Self; 4] =
        [Self::Hilt, Self::Kyber, Self::Sounds, Self::Carried];

    fn label(self, sword: bool) -> &'static str {
        match self {
            Self::Hilt if sword => "Sword",
            Self::Hilt => "Hilt",
            Self::Kyber => "Kyber",
            Self::Sounds => "Sounds",
            Self::Carried => "Carried",
        }
    }

    /// Its callout's left edge, whether it stands above the saber, and where on the saber its
    /// line ends, for a hilt at the left end or (a staff) in the middle. Of Dual's two sabers
    /// those above point at the upper one, those below at the lower.
    fn callout(self, style: SaberStyle) -> (f32, bool, [f32; 2]) {
        let staff = style == SaberStyle::Staff;
        let [x, y, width, height] = SABER_AREA;
        let middle = y + height * 0.5;
        let (from, to) = (x + (width - SABER_LENGTH) * 0.5, SABER_LENGTH);
        let hilt = if staff { 0.5 } else { 0.1 };
        let (left, above, along, off) = match self {
            Self::Hilt if staff => (810.0, true, hilt, -20.0),
            Self::Hilt => (330.0, true, hilt, -20.0),
            Self::Kyber => (1_180.0, true, 0.7, -12.0),
            Self::Sounds => (640.0, false, 0.36, 12.0),
            Self::Carried => (1_240.0, false, 0.8, 12.0),
        };
        let apart = if style == SaberStyle::Dual {
            DUAL_OFF.copysign(off)
        } else {
            0.0
        };
        (left, above, [from + to * along, middle + off + apart])
    }
}

/// What the bench keeps between frames.
#[derive(Debug)]
pub(crate) struct Bench {
    pub(super) part: Part,
    /// The sounds' own page is open over it.
    pub(super) mixing: bool,
    pub(super) mixer: super::mixer::Mixer,
    turn: crate::console::collection_panel::SaberTurn,
    at: Option<f64>,
    held: bool,
    /// The saber is put away until then (menu clock), to be drawn, and still has to be heard.
    away: f64,
    drawing: bool,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            part: Part::default(),
            mixing: false,
            mixer: Default::default(),
            turn: crate::console::collection_panel::SaberTurn {
                yaw: REST_YAW,
                roll: 0.0,
            },
            at: None,
            held: false,
            away: f64::NEG_INFINITY,
            drawing: false,
        }
    }
}

impl Bench {
    /// Roll the saber on over the time since the last frame, its tip easing back once let go.
    fn advance(&mut self, now: f64) {
        let elapsed = self.at.map_or(0.0, |at| (now - at).clamp(0.0, 0.25)) as f32;
        self.at = Some(now);
        if !self.held {
            self.turn.roll = (self.turn.roll + IDLE_ROLL * elapsed) % std::f32::consts::TAU;
            self.turn.yaw += (REST_YAW - self.turn.yaw) * (1.0 - (-1.6 * elapsed).exp());
        }
    }

    fn drag(&mut self, by: sjk_ui::Vec2) {
        self.held = true;
        self.turn.yaw = (self.turn.yaw + by.x * PER_PIXEL).clamp(-FURTHEST, FURTHEST);
        self.turn.roll += by.y * PER_PIXEL;
    }
}

/// Opened from a game, the saber alone in the page's own preview.
pub(super) fn preview() -> ModelPreview {
    ModelPreview {
        area: PreviewArea::Sjk(PREVIEW_AREA),
        stance: "BOTH_STAND2",
        sabers: true,
        pose: None,
        shell: None,
        effect: None,
        showcase: true,
        room: 1.0,
        angle: None,
    }
}

/// How the stage shows the saber on the bench.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BenchSaber {
    pub(crate) turn: crate::console::collection_panel::SaberTurn,
    /// Its blade is out; for a moment it is not, to be drawn again.
    pub(crate) lit: bool,
}

impl PlayerMenu {
    /// Whether the sounds' page shows.
    pub(crate) fn is_mixing(&self) -> bool {
        self.on_bench() && self.bench.mixing
    }

    /// The swords in the hands now (a staff stays a staff, and one saber has no second).
    fn swords_held(&self) -> [Option<&'static crate::unlockables::Unlockable>; 2] {
        let [first, second] = self.blade_choice.swords_worn();
        match self.saber.style() {
            SaberStyle::Staff => [None; 2],
            SaberStyle::Dual => [first, second],
            _ => [first, None],
        }
    }

    /// Whether swords are all that is held: there is no hilt and no kyber to choose.
    pub(in super::super) fn only_swords(&self) -> bool {
        let [first, second] = self.swords_held();
        first.is_some() && (second.is_some() || self.saber.style() != SaberStyle::Dual)
    }

    /// Whether what is held has part `part`.
    fn has_part(&self, part: Part) -> bool {
        match part {
            Part::Hilt | Part::Sounds => true,
            Part::Kyber => !self.only_swords(),
            Part::Carried => self.swords_held().iter().any(Option::is_some),
        }
    }

    #[cfg(test)]
    pub(in super::super) fn show_bench(&mut self, part: usize) {
        match Part::ALL.get(part) {
            Some(part) => self.open_part(*part),
            None => self.open_mixer(),
        }
    }

    fn on_bench(&self) -> bool {
        self.is_sjk() && self.page == ProfilePage::Saber
    }

    /// The saber this page shows on its own, in place of the model holding it.
    pub(crate) fn bench_saber(&self) -> Option<BenchSaber> {
        (self.on_bench() && !self.bench.mixing).then(|| BenchSaber {
            turn: self.bench.turn,
            lit: crate::menu::art::motion::seconds() >= self.bench.away,
        })
    }

    /// The colours the Kyber strip shows are the second saber's.
    pub(in super::super) fn second_colours(&self) -> bool {
        self.saber.style() == SaberStyle::Dual && self.blade_choice.second_target()
    }

    /// The part of the saber the strip holds, or whether the mixer is open in its place.
    pub(in super::super) fn bench_part(&self) -> Option<Part> {
        (!self.bench.mixing).then(|| self.open_part_held())
    }

    /// The part chosen, or the hilt when what is held now has no such part.
    fn open_part_held(&self) -> Part {
        Some(self.bench.part)
            .filter(|part| self.has_part(*part))
            .unwrap_or_default()
    }

    pub(in super::super) fn step_part(&mut self, direction: isize) {
        let mut at = self.open_part_held() as usize;
        loop {
            at = super::super::controller::wrap(at, direction, Part::ALL.len());
            if self.has_part(Part::ALL[at]) {
                break;
            }
        }
        self.open_part(Part::ALL[at]);
    }

    fn open_part(&mut self, part: Part) {
        self.numeric = None;
        self.search_editing = false;
        self.bench.part = part;
        self.selected = self.saber_row(SaberRow::Part).unwrap_or(0);
    }

    /// Down into the strip.
    pub(in super::super) fn enter_strip(&mut self) {
        self.selected = self.saber_row(SaberRow::Part).map_or(0, |row| row + 1);
    }

    pub(in super::super) fn open_mixer(&mut self) {
        self.bench.mixing = true;
        self.selected = 0;
    }

    /// Back from the sounds' page to the bench; false when it was not open.
    pub(in super::super) fn close_mixer(&mut self) -> bool {
        if !std::mem::take(&mut self.bench.mixing) {
            return false;
        }
        self.bench.part = Part::Sounds;
        self.selected = self.saber_row(SaberRow::OpenMixer).unwrap_or(0);
        true
    }

    /// Put the saber away and draw it again, heard as it will be.
    pub(in super::super) fn draw_saber(&mut self) {
        self.bench.away = crate::menu::art::motion::seconds() + AWAY;
        self.bench.drawing = true;
    }

    /// What may be held: the saber (`None`), then the swords the player has.
    fn sword_choices(&self) -> Vec<Option<&'static crate::unlockables::Unlockable>> {
        std::iter::once(None)
            .chain(self.blade_choice.swords().map(Some))
            .collect()
    }

    pub(in super::super) fn offers_swords(&self) -> bool {
        self.saber.style() != SaberStyle::Staff && self.blade_choice.swords().next().is_some()
    }

    /// Which of [`Self::sword_choices`] is held.
    fn sword_chosen(&self) -> usize {
        let held = self.swords_held()[0].map(|sword| sword.id);
        self.sword_choices()
            .iter()
            .position(|choice| choice.map(|sword| sword.id) == held)
            .unwrap_or(0)
    }

    pub(in super::super) fn step_sword(&mut self, console: &mut ViewerConsole, direction: isize) {
        let choices = self.sword_choices();
        let next = super::super::controller::wrap(self.sword_chosen(), direction, choices.len());
        self.blade_choice.take_sword(console, choices[next]);
    }

    pub(in super::super) fn step_rest(&mut self, console: &mut ViewerConsole, direction: isize) {
        let rest = self.blade_choice.rest();
        let at = Rest::ALL.iter().position(|each| *each == rest).unwrap_or(0);
        let next = super::super::controller::wrap(at, direction, Rest::ALL.len());
        self.blade_choice.carry(console, Rest::ALL[next]);
    }

    /// The bench's own pointer targets; `None` for any other.
    pub(super) fn bench_pointer(
        &mut self,
        kind: sjk_ui::UiEventKind,
        token: u16,
        console: &mut ViewerConsole,
    ) -> Option<PlayerMenuResult> {
        use sjk_ui::UiEventKind;
        let activate = kind == UiEventKind::Activate;
        let hover = matches!(kind, UiEventKind::HoverEnter | UiEventKind::Hover);
        let row = |menu: &Self, row| menu.saber_row(row);
        let at = |base: u16, count: usize| {
            token
                .checked_sub(base)
                .map(usize::from)
                .filter(|at| *at < count)
        };
        if let Some(part) = at(PART_BASE, Part::ALL.len()) {
            if activate {
                self.open_part(Part::ALL[part]);
            } else if hover {
                self.selected = row(self, SaberRow::Part)?;
            }
        } else if token == DRAW_IT {
            if activate {
                self.draw_saber();
            }
            self.selected = row(self, SaberRow::Draw)?;
        } else if token == OPEN_MIXER {
            self.selected = row(self, SaberRow::OpenMixer)?;
            if activate {
                self.open_mixer();
            }
        } else if let Some(choice) = at(SWORD_BASE, self.sword_choices().len()) {
            self.selected = row(self, SaberRow::Sword)?;
            if activate {
                let choice = self.sword_choices()[choice];
                self.blade_choice.take_sword(console, choice);
            }
        } else if let Some(rest) = at(REST_BASE, Rest::ALL.len()) {
            self.selected = row(self, SaberRow::Rest)?;
            if activate {
                self.blade_choice.carry(console, Rest::ALL[rest]);
            }
        } else if (activate || hover)
            && [
                SaberRow::Part,
                SaberRow::Sword,
                SaberRow::Rest,
                SaberRow::Draw,
                SaberRow::OpenMixer,
            ]
            .into_iter()
            .any(|each| row(self, each) == Some(usize::from(token)))
        {
            // Beside the row's own targets: it only chooses the row.
            self.selected = usize::from(token);
        } else {
            return None;
        }
        Some(PlayerMenuResult::None)
    }

    /// A drag over the saber turns it; true when it was one.
    pub(in super::super) fn bench_drag(
        &mut self,
        kind: sjk_ui::UiEventKind,
        token: u16,
        by: Option<sjk_ui::Vec2>,
    ) -> bool {
        if token != TURN || !self.on_bench() {
            return false;
        }
        match (kind, by) {
            (sjk_ui::UiEventKind::Drag, Some(by)) => self.bench.drag(by),
            _ => self.bench.held = kind == sjk_ui::UiEventKind::Press,
        }
        true
    }

    /// The page: the saber with its callouts, and the strip of the part chosen.
    pub(super) fn sjk_saber(&mut self, frame: &Frame) {
        let now = crate::menu::art::motion::seconds();
        self.bench.advance(now);
        if self.bench.drawing && now >= self.bench.away {
            self.bench.drawing = false;
            self.preview_sounds(Some(SoundPart::On));
        }
        if self.bench.mixing {
            self.sjk_mixer(frame);
            return;
        }
        let [x, y, width, height] = SABER_AREA;
        // First, so every control over the saber keeps the pointer.
        self.canvas
            .hit_region(TURN, frame.rect(x, y, width, height));
        if self.return_target == ReturnTarget::InGame && self.preview_ready {
            let [x, y, width, height] = PREVIEW_AREA;
            let _ = self.canvas.draw_list_mut().push(DrawCommand::TexturedQuad {
                rect: frame.rect(x, y, width, height),
                texture: crate::ui_renderer::PREVIEW_TEXTURE,
                color: Color::new(1.0, 1.0, 1.0, 1.0),
            });
        }
        let style = self.saber.style();
        if let Some(row) = self.saber_row(SaberRow::Style) {
            let current = STYLES.iter().position(|each| *each == style).unwrap_or(0);
            let labels = STYLES.map(SaberStyle::label);
            let width = kit::segments_width(&labels);
            let middle = ABOVE_Y + CALLOUT[1] * 0.5;
            // The map's sky may be behind them.
            let _ = self.canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(RIGHT - width, middle - 19.0, width, 38.0),
                radius: 19.0 * frame.s,
                color: color::alpha(color::space(), 0.6),
            });
            kit::segments(
                &mut self.canvas,
                frame,
                RIGHT,
                middle,
                &labels,
                current,
                self.selected == row,
                STYLE_BASE,
            );
        }
        for part in Part::ALL {
            if self.has_part(part) {
                self.sjk_callout(frame, part);
            }
        }
        let row = self.saber_row(SaberRow::Draw);
        kit::button(
            &mut self.canvas,
            frame,
            [RIGHT - 170.0, BELOW_Y + 6.0, 170.0, 46.0],
            "Draw it again",
            true,
            true,
            row == Some(self.selected),
            DRAW_IT,
        );
        text(
            &mut self.canvas,
            TextFamily::Body,
            format_args!("Drag the saber to turn it"),
            frame.rect(960.0, BELOW_Y + 18.0, 260.0, 24.0),
            15.0 * frame.s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Center,
        );
        let _ = self.canvas.draw_list_mut().push(DrawCommand::SolidRect {
            rect: frame.rect(LEFT, RULE_Y, RIGHT - LEFT, 1.0),
            color: color::alpha(color::holo(), 0.22),
        });
        match self.open_part_held() {
            Part::Hilt => self.sjk_hilt_strip(frame),
            Part::Kyber => self.sjk_kyber_strip(frame),
            Part::Sounds => self.sjk_sounds_strip(frame),
            Part::Carried => self.sjk_carried_strip(frame),
        }
    }

    /// What `part` is now, in a few words.
    fn part_value(&self, part: Part) -> String {
        match part {
            Part::Hilt => {
                let catalog = catalog_of(&self.loader);
                let [first, second] = self.swords_held();
                let hilt = |sword: Option<&'static crate::unlockables::Unlockable>, second| {
                    sword.map_or_else(
                        || self.saber.hilt_label(catalog, second),
                        |sword| sword.shown_name(),
                    )
                };
                let (first, second) = (hilt(first, false), hilt(second, true));
                if self.saber.style() == SaberStyle::Dual && first != second {
                    format!("{first}, {second}")
                } else {
                    first.to_owned()
                }
            }
            Part::Kyber => self.blade_choice.worn().map_or_else(
                || {
                    crate::menu::classic::view::Sentence(blade_word(self.saber.color(false)))
                        .to_string()
                },
                |skin| skin.shown_name().to_owned(),
            ),
            Part::Sounds => self.sound_choice.label(self.blade_choice.worn()),
            Part::Carried => self.blade_choice.rest().label().to_owned(),
        }
    }

    /// `part`'s callout: its name and what it is, on a thin line to the saber; the one the
    /// strip holds is gold.
    fn sjk_callout(&mut self, frame: &Frame, part: Part) {
        let s = frame.s;
        let (x, above, [end_x, end_y]) = part.callout(self.saber.style());
        let y = if above { ABOVE_Y } else { BELOW_Y };
        let [width, height] = CALLOUT;
        let token = PART_BASE + part as u16;
        let open = self.open_part_held() == part;
        let focused = open && self.saber_row(SaberRow::Part) == Some(self.selected);
        let hovered = self.canvas.token_hovered(token);
        let line = color::alpha(
            if open { color::gold() } else { color::holo() },
            if open { 0.9 } else { 0.45 },
        );
        // Down (or up) from the callout, then along to the part.
        let (from, to) = if above {
            (y + height, end_y)
        } else {
            (end_y, y)
        };
        let stem = end_x.clamp(x + 16.0, x + width - 16.0);
        // The point keeps a dark ring, so it shows on a bright blade.
        let ring = color::alpha(color::space(), 0.8);
        for (rect, color) in [
            (
                frame.rect(stem - 0.75, from, 1.5, (to - from).max(0.0)),
                line,
            ),
            (frame.rect(end_x - 7.0, end_y - 7.0, 14.0, 14.0), ring),
            (frame.rect(end_x - 4.0, end_y - 4.0, 8.0, 8.0), line),
        ] {
            let _ = self.canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect,
                radius: rect.width * 0.5,
                color,
            });
        }
        let _ = self.canvas.draw_list_mut().push(DrawCommand::RoundedRect {
            rect: frame.rect(x, y, width, height),
            radius: 10.0 * s,
            color: color::alpha(color::space(), 0.6),
        });
        if focused {
            crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, [x, y, width, height]);
        } else if hovered || open {
            let _ = self.canvas.draw_list_mut().push(DrawCommand::RoundedRect {
                rect: frame.rect(x, y, width, height),
                radius: 10.0 * s,
                color: color::alpha(
                    if open { color::gold() } else { color::holo() },
                    if open { 0.12 } else { 0.1 },
                ),
            });
        }
        let label = part.label(self.only_swords());
        text(
            &mut self.canvas,
            TextFamily::Body,
            format_args!("{label}"),
            frame.rect(x + 18.0, y + 6.0, width - 36.0, 20.0),
            15.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
        let value = self.part_value(part);
        text(
            &mut self.canvas,
            TextFamily::Display,
            format_args!("{value}"),
            frame.rect(x + 18.0, y + 25.0, width - 36.0, 28.0),
            23.0 * s,
            if open {
                color::gold_bright()
            } else {
                color::text()
            },
            FontWeight::Semibold,
            TextAlign::Start,
        );
        self.canvas
            .hit_region(token, frame.rect(x, y, width, height));
    }

    fn sjk_strip_heading(&mut self, frame: &Frame, x: f32, width: f32, label: &str) {
        kit::heading(&mut self.canvas, frame, x, HEAD_Y, width, label);
    }

    /// The saber or a sword, as tiles for a player who has one; then the game's hilts in
    /// columns, or what the sword is.
    fn sjk_hilt_strip(&mut self, frame: &Frame) {
        let mut x = LEFT;
        if let Some(row) = self.saber_row(SaberRow::Sword) {
            let width = SWORD_TILE[0] * 2.0 + SWORD_TILE_GAP;
            let area = [x - 12.0, STRIP_Y, width + 24.0, STRIP];
            if self.selected == row {
                crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, area);
            }
            self.canvas
                .hit_region(row as u16, frame.rect(area[0], area[1], area[2], area[3]));
            self.sjk_strip_heading(frame, x, width, "Saber or sword");
            // Three lines of two; past them the chosen one's line is kept in view.
            let (choices, chosen) = (self.sword_choices(), self.sword_chosen());
            let first = (chosen / 2).saturating_sub(2) * 2;
            for (at, choice) in choices.iter().enumerate().skip(first).take(6) {
                let place = at - first;
                let tile = [
                    x + (place % 2) as f32 * (SWORD_TILE[0] + SWORD_TILE_GAP),
                    BODY_Y + (place / 2) as f32 * (SWORD_TILE[1] + 6.0),
                    SWORD_TILE[0],
                    SWORD_TILE[1],
                ];
                let (name, note, tint) = match choice {
                    Some(sword) => (sword.shown_name(), "A steel sword", sword.tier.colour()),
                    None => ("Lightsaber", "A hilt and a kyber", color::text()),
                };
                self.sjk_choice_tile(
                    frame,
                    tile,
                    SWORD_BASE + at as u16,
                    at == chosen,
                    [name, note],
                    tint,
                );
            }
            x += width + 40.0;
        }
        if self.only_swords()
            && let Some(sword) = self.swords_held()[0]
        {
            self.sjk_strip_heading(frame, x, RIGHT - x, sword.shown_name());
            let y = self.sjk_words(frame, [x, BODY_Y + 4.0], sword.description);
            self.sjk_words(
                frame,
                [x, y + 14.0],
                "Players without SJK see the lightsaber you had.",
            );
            return;
        }
        let area = [x - 12.0, STRIP_Y, RIGHT - x + 12.0, STRIP];
        if self.saber.style() == SaberStyle::Dual {
            let half = (area[2] - GUTTER) * 0.5;
            for (second, x, heading, search) in [
                (false, area[0], "Right hand", None),
                (
                    true,
                    area[0] + half + GUTTER,
                    "Left hand",
                    Some(DUAL_SEARCH_WIDTH),
                ),
            ] {
                let area = [x, area[1], half, area[3]];
                self.sjk_hilt_list(frame, second, area, 2, heading, search);
            }
        } else {
            let columns = if x > LEFT { 3 } else { 4 };
            self.sjk_hilt_list(
                frame,
                false,
                area,
                columns,
                "From the game",
                Some(SEARCH_WIDTH),
            );
        }
    }

    /// A choice as a tile: its name in `tint` and a line about it, gold when chosen.
    fn sjk_choice_tile(
        &mut self,
        frame: &Frame,
        [x, y, width, height]: Area,
        token: u16,
        chosen: bool,
        [name, note]: [&str; 2],
        tint: Color,
    ) {
        let s = frame.s;
        let hovered = self.canvas.token_hovered(token);
        let rect = frame.rect(x, y, width, height);
        let list = self.canvas.draw_list_mut();
        let _ = list.push(DrawCommand::RoundedRect {
            rect,
            radius: 10.0 * s,
            color: if chosen {
                color::alpha(color::gold(), 0.14)
            } else {
                color::alpha(color::glass(), if hovered { 0.95 } else { 0.7 })
            },
        });
        let _ = list.push(DrawCommand::Border {
            rect,
            radius: 10.0 * s,
            width: if chosen { 2.0 } else { 1.2 } * s,
            color: if chosen {
                color::gold_bright()
            } else {
                color::alpha(color::holo(), if hovered { 0.7 } else { 0.28 })
            },
        });
        for (words, family, top, size, colour) in [
            (name, TextFamily::Display, 12.0, 23.0, tint),
            (note, TextFamily::Body, 41.0, 15.0, color::muted()),
        ] {
            text(
                &mut self.canvas,
                family,
                format_args!("{words}"),
                frame.rect(x + 18.0, y + top, width - 36.0, 26.0),
                size * s,
                colour,
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        self.canvas.hit_region(token, rect);
    }

    /// The kybers as tiles, and right of them the colour of the blade they go on.
    fn sjk_kyber_strip(&mut self, frame: &Frame) {
        let Some(row) = self.saber_row(SaberRow::Skin) else {
            return;
        };
        let s = frame.s;
        let width = KYBER_COLUMNS as f32 * (KYBER[0] + KYBER_GAP[0]) - KYBER_GAP[0];
        let area = [LEFT - 12.0, STRIP_Y, width + 24.0, STRIP];
        if self.selected == row {
            crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, area);
        }
        let window = frame.rect(area[0], area[1], area[2], area[3]);
        self.canvas.hit_region(row as u16, window);
        self.canvas.scroll_region(SKIN_SCROLL, window);
        let two = self.two_blades();
        if !two {
            self.blade_choice.set_target(false);
        }
        let second = two && self.blade_choice.second_target();
        let heading_width = if two { width - 80.0 } else { width };
        self.sjk_strip_heading(frame, LEFT, heading_width, "Kyber");
        if two {
            self.sjk_blade_target(frame, LEFT + width, HEAD_Y - 12.0, second);
        }
        let colours = self.second_colours();
        let colour = saber_color(self.saber.color(colours), self.saber.custom_rgb(colours));
        let (count, chosen) = (self.blade_choice.count(), self.blade_choice.chosen());
        let first = kyber_first(&self.blade_choice);
        self.blade_first = first;
        let seconds = crate::menu::art::motion::seconds() as f32;
        for choice in (first..count).take(KYBER_COLUMNS * KYBER_LINES) {
            let place = choice - first;
            let x = LEFT + (place % KYBER_COLUMNS) as f32 * (KYBER[0] + KYBER_GAP[0]);
            let y = BODY_Y + (place / KYBER_COLUMNS) as f32 * (KYBER[1] + KYBER_GAP[1]);
            self.sjk_kyber_tile(frame, choice, [x, y], choice == chosen, colour, seconds);
        }
        let lines = count.div_ceil(KYBER_COLUMNS);
        if lines > KYBER_LINES {
            self.canvas.sjk_scrollbar(
                SKIN_SCROLL,
                frame.rect(
                    LEFT + width + 14.0,
                    BODY_Y,
                    3.0,
                    KYBER_LINES as f32 * (KYBER[1] + KYBER_GAP[1]) - KYBER_GAP[1],
                ),
                first / KYBER_COLUMNS,
                KYBER_LINES,
                lines,
            );
        }
        if let Some(hint) = self.blade_choice.hint() {
            let x = LEFT + KYBER[0] + KYBER_GAP[0] + 10.0;
            text(
                &mut self.canvas,
                TextFamily::Body,
                format_args!("{hint}"),
                frame.rect(x, BODY_Y + KYBER[1] * 0.5 - 13.0, 700.0, 26.0),
                18.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
        // The colour.
        let label = match (self.saber.style(), colours) {
            (SaberStyle::Dual, false) => "Right blade's colour",
            (SaberStyle::Dual, true) => "Left blade's colour",
            _ => "Blade colour",
        };
        self.sjk_strip_heading(frame, COLOUR_X, RIGHT - COLOUR_X, label);
        let rows = self.saber_rows();
        let mut top = BODY_Y - 2.0;
        for (index, row) in rows.iter().enumerate() {
            if row.is_blade() || row.channel().is_some() {
                self.sjk_colour_row(frame, index, *row, [COLOUR_X, top, RIGHT - COLOUR_X, ROW]);
                top += ROW;
            }
        }
        let note = "Your own colour shows on a stock blade, and tints a kyber that takes one.";
        for (line, words) in wrap(note, 60).enumerate() {
            text(
                &mut self.canvas,
                TextFamily::Body,
                format_args!("{words}"),
                frame.rect(
                    COLOUR_X,
                    top + 4.0 + line as f32 * 20.0,
                    RIGHT - COLOUR_X,
                    20.0,
                ),
                15.0 * s,
                color::muted(),
                FontWeight::Regular,
                TextAlign::Start,
            );
        }
    }

    /// Kyber choice `choice` (0 the stock blade) at `[x, y]`, its name under it.
    fn sjk_kyber_tile(
        &mut self,
        frame: &Frame,
        choice: usize,
        [x, y]: [f32; 2],
        chosen: bool,
        colour: Color,
        seconds: f32,
    ) {
        use crate::console::collection_panel::swatch;
        let s = frame.s;
        let [width, height] = KYBER;
        let rect = [x, y, width, height];
        let token = SKIN_BASE + choice as u16;
        let hovered = self.canvas.token_hovered(token);
        let skin = self.blade_choice.get(choice).flatten();
        match skin {
            None => swatch::small_stock(self.canvas.draw_list_mut(), frame, rect, colour),
            Some(skin) => {
                if hovered || chosen {
                    crate::blade_pictures::focus(skin.id);
                }
                let look = self.blade_choice.look(skin.id);
                let list = self.canvas.draw_list_mut();
                let turn = swatch::chroma_turn(look, swatch::rgb_bytes(colour));
                let _ = swatch::small_blade(list, frame, rect, look, seconds, turn);
                let _ = list.push(DrawCommand::Border {
                    rect: frame.rect(x, y, width, height),
                    radius: 7.0 * s,
                    width: 1.4 * s,
                    color: color::alpha(skin.tier.colour(), 0.85),
                });
                crate::rarity_fx::draw(
                    list,
                    crate::rarity_fx::Item::of(skin.tier, true, crate::rarity_fx::Size::Small),
                    frame.rect(x, y, width, height),
                    7.0 * s,
                    s,
                    seconds,
                );
                if skin.chroma {
                    let mark = [x + width - CHROMA_MARK - 6.0, y + 6.0];
                    swatch::chroma_mark(list, frame, mark[0], mark[1], CHROMA_MARK, 1.0);
                }
            }
        }
        if chosen || hovered {
            let _ = self.canvas.draw_list_mut().push(DrawCommand::Border {
                rect: frame.rect(x - 3.0, y - 3.0, width + 6.0, height + 6.0),
                radius: 9.0 * s,
                width: if chosen { 2.5 * s } else { 1.5 * s },
                color: if chosen {
                    color::gold_bright()
                } else {
                    Color::new(1.0, 1.0, 1.0, 0.6)
                },
            });
        }
        text(
            &mut self.canvas,
            TextFamily::Body,
            format_args!("{}", skin.map_or("Stock blade", |skin| skin.shown_name())),
            frame.rect(x, y + height + 4.0, width, 22.0),
            15.0 * s,
            if chosen {
                color::gold_bright()
            } else {
                color::alpha(color::text(), 0.85)
            },
            FontWeight::Regular,
            TextAlign::Center,
        );
        self.canvas
            .hit_region(token, frame.rect(x, y, width, height));
    }

    /// The sounds: the whole set, each part of it to hear, and the way to the mixer.
    fn sjk_sounds_strip(&mut self, frame: &Frame) {
        let s = frame.s;
        self.sjk_strip_heading(frame, LEFT, RIGHT - LEFT, "Sounds");
        if let Some(index) = self.saber_row(SaberRow::Sounds) {
            self.sjk_sound_choice(frame, index, [LEFT, BODY_Y, 800.0, ROW]);
        }
        for (at, part) in SoundPart::ALL.into_iter().enumerate() {
            let x = LEFT + at as f32 * 306.0;
            let y = BODY_Y + ROW + 26.0;
            self.sjk_play_button(frame, at, [x + 24.0, y + 26.0]);
            let source = self.sound_choice.part_label(at, self.blade_choice.worn());
            for (words, family, top, size, colour) in [
                (part.label(), TextFamily::Body, 0.0, 16.0, color::muted()),
                (source, TextFamily::Display, 22.0, 22.0, color::text()),
            ] {
                text(
                    &mut self.canvas,
                    family,
                    format_args!("{words}"),
                    frame.rect(x + 60.0, y + top, 232.0, 28.0),
                    size * s,
                    colour,
                    FontWeight::Regular,
                    TextAlign::Start,
                );
            }
        }
        let row = self.saber_row(SaberRow::OpenMixer);
        kit::button(
            &mut self.canvas,
            frame,
            [LEFT, BODY_Y + ROW + 118.0, 270.0, 46.0],
            "Open the sounds page",
            false,
            true,
            row == Some(self.selected),
            OPEN_MIXER,
        );
        text(
            &mut self.canvas,
            TextFamily::Body,
            format_args!("Take a whole set, or mix your own from any of them"),
            frame.rect(LEFT + 292.0, BODY_Y + ROW + 128.0, 700.0, 26.0),
            17.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }

    /// Where a sword goes when it is put away.
    fn sjk_carried_strip(&mut self, frame: &Frame) {
        let Some(row) = self.saber_row(SaberRow::Rest) else {
            return;
        };
        let tile = [396.0, 76.0];
        let width = tile[0] * 2.0 + 14.0;
        let area = [LEFT - 12.0, STRIP_Y, width + 24.0, 220.0];
        if self.selected == row {
            crate::menu::sjk::lit::focus_band(&mut self.canvas, frame, area);
        }
        self.canvas
            .hit_region(row as u16, frame.rect(area[0], area[1], area[2], area[3]));
        self.sjk_strip_heading(frame, LEFT, width, "Where your sword goes");
        let chosen = self.blade_choice.rest();
        for (at, rest) in Rest::ALL.into_iter().enumerate() {
            self.sjk_choice_tile(
                frame,
                [
                    LEFT + (at % 2) as f32 * (tile[0] + 14.0),
                    BODY_Y + (at / 2) as f32 * (tile[1] + 10.0),
                    tile[0],
                    tile[1],
                ],
                REST_BASE + at as u16,
                rest == chosen,
                [rest.label(), rest.note()],
                color::text(),
            );
        }
        let x = LEFT + width + 60.0;
        self.sjk_words(
            frame,
            [x, BODY_Y + 4.0],
            "A steel sword is never switched off: put it away and it goes here, draw it and its light comes on. Every SJK player sees it where you choose.",
        );
    }

    /// `words` in lines from `[x, y]` to the right edge; answers where they end.
    fn sjk_words(&mut self, frame: &Frame, [x, y]: [f32; 2], words: &str) -> f32 {
        let columns = ((RIGHT - x) / 14.0) as usize;
        let mut end = y;
        for words in wrap(words, columns) {
            text(
                &mut self.canvas,
                TextFamily::Body,
                format_args!("{words}"),
                frame.rect(x, end, RIGHT - x, 28.0),
                19.0 * frame.s,
                color::alpha(color::text(), 0.85),
                FontWeight::Regular,
                TextAlign::Start,
            );
            end += 28.0;
        }
        end
    }
}

impl PlayerMenu {
    /// Browse the kybers `lines` on, wearing nothing.
    pub(super) fn browse_kybers(&mut self, lines: isize) {
        let span = kyber_span(self.blade_choice.count());
        let by = lines * KYBER_COLUMNS as isize;
        self.blade_choice.browse(self.blade_first, by, span);
    }

    /// Show the kybers from line `line` on.
    pub(super) fn scroll_kybers(&mut self, line: usize) {
        let span = kyber_span(self.blade_choice.count());
        self.blade_choice.browse(line * KYBER_COLUMNS, 0, span);
    }
}

/// The first kyber the grid shows, always the first of a line: the player's browsing, else
/// the line above the chosen one's.
fn kyber_first(choice: &BladeChoice) -> usize {
    let line = (choice.chosen() / KYBER_COLUMNS).saturating_sub(1);
    choice.first(line * KYBER_COLUMNS, kyber_span(choice.count()))
}

/// How many of `count` kybers show from the last first line on: what keeps the browsing on
/// whole lines.
fn kyber_span(count: usize) -> usize {
    let last = count.div_ceil(KYBER_COLUMNS).saturating_sub(KYBER_LINES);
    count - (last * KYBER_COLUMNS).min(count)
}

// The strip's grid and the callouts keep to their room.
const _: () = assert!(
    BODY_Y + KYBER_LINES as f32 * (KYBER[1] + KYBER_GAP[1]) <= BOTTOM + 6.0
        && LEFT + KYBER_COLUMNS as f32 * (KYBER[0] + KYBER_GAP[0]) + 30.0 < COLOUR_X
        && BELOW_Y + CALLOUT[1] < RULE_Y
        && ABOVE_Y + CALLOUT[1] < SABER_AREA[1]
);
