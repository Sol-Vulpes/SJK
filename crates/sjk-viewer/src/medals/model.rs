//! The medals as 3D models (Sol's request, 10/12/2026: "remake the medals into 3d
//! models, with better effects too"). Each medal is a small mesh built by
//! `scripts/medals/build_medals.py` (Blender, headless) into `assets/medals/models`: the
//! ribbon a curved cloth strip with its stripes, its bar and bail, and the medallion in
//! bevelled relief with its emblem raised from the face, in metals, cloth, glass and
//! lit (emissive) parts. The file format is the script's (`<id>.medal`), read here
//! without copying ([`Mesh::parse`]).
//!
//! Where a medal is shown large (the new medal pop-up, the Collection's medal up close)
//! the screen asks for it live ([`show`]) with a [`Pose`]: how far the medallion has
//! turned on its ribbon, where a band of light crosses the metal and how lit the lamp
//! over it is. The UI renderer draws the asked medals into textures of their own each
//! frame (`ui_renderer/medal_model.rs`), framed exactly as the whole pictures in
//! `assets/medals` are (which are drawn from the same models), and the screen draws that
//! texture ([`super::Medal::live`]) where it drew the picture. Until it is ready, or
//! where it cannot be made, the picture stands in. Motion follows the menus' effects
//! ([`crate::menu::sjk::effects::enabled`]): off, a medal stands still, facing.

use super::Medal;
use std::f32::consts::TAU;
use std::sync::Mutex;

/// Bytes of one vertex in a `.medal` file: position (3 × f32), normal (3 × i8) and
/// part (u8), base colour (sRGB) and occlusion (4 × u8), metallic, roughness,
/// emission and kind (4 × u8), and the picture coordinates (2 × f16).
pub(crate) const VERTEX_BYTES: usize = 28;
/// The file's magic and the version this client reads.
const MAGIC: &[u8; 4] = b"SJKM";
const VERSION: u32 = 1;
const HEADER_BYTES: usize = 16;

/// Where the camera looks and how wide: the whole picture's frame on the medal's plane,
/// in model units (the medallion's radius 1), as `assets/medals/<id>.png` frames it (its
/// medallion's middle at [`crate::medal_popup::award::MEDALLION`] of the picture, its
/// radius [`crate::medal_popup::award::MEDALLION_RADIUS`] of the side).
pub(crate) fn frame() -> FrameSpan {
    let [_, middle] = crate::medal_popup::award::MEDALLION;
    let side = 1.0 / crate::medal_popup::award::MEDALLION_RADIUS;
    FrameSpan {
        centre_y: (middle - 0.5) * side,
        half: side * 0.5,
    }
}

/// The square of the medal's plane a picture of it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameSpan {
    /// Its middle's height above the medallion's middle.
    pub(crate) centre_y: f32,
    /// Half its side.
    pub(crate) half: f32,
}

/// A medal's mesh as its file holds it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mesh<'a> {
    /// The vertices, [`VERTEX_BYTES`] each, as the GPU takes them.
    pub(crate) vertices: &'a [u8],
    /// Three `u16` indices (little-endian) per triangle.
    pub(crate) indices: &'a [u8],
    /// How many vertices (the tests check the indices against it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) vertex_count: u32,
    pub(crate) index_count: u32,
}

impl<'a> Mesh<'a> {
    /// Read a `.medal` file; `None` when it is not one this client reads or is cut short.
    pub(crate) fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < HEADER_BYTES || &bytes[..4] != MAGIC {
            return None;
        }
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
        if word(4) != VERSION {
            return None;
        }
        let (vertex_count, index_count) = (word(8), word(12));
        let vertex_end = HEADER_BYTES + vertex_count as usize * VERTEX_BYTES;
        let index_end = vertex_end + index_count as usize * 2;
        if index_count % 3 != 0
            || vertex_count > u32::from(u16::MAX) + 1
            || bytes.len() != index_end
        {
            return None;
        }
        Some(Self {
            vertices: &bytes[HEADER_BYTES..vertex_end],
            indices: &bytes[vertex_end..index_end],
            vertex_count,
            index_count,
        })
    }

    /// The `index`th vertex's position.
    #[cfg(test)]
    pub(crate) fn position(&self, index: usize) -> [f32; 3] {
        let at = index * VERTEX_BYTES;
        std::array::from_fn(|axis| {
            let from = at + axis * 4;
            f32::from_le_bytes(self.vertices[from..from + 4].try_into().unwrap())
        })
    }

    /// The `index`th vertex's part (0 the ribbon, 1 the medallion), base colour and
    /// kind (0 metal, 1 cloth, 2 glass).
    #[cfg(test)]
    pub(crate) fn surface(&self, index: usize) -> (u8, [u8; 3], u8) {
        let at = index * VERTEX_BYTES;
        (
            self.vertices[at + 15],
            [
                self.vertices[at + 16],
                self.vertices[at + 17],
                self.vertices[at + 18],
            ],
            self.vertices[at + 23],
        )
    }

    /// Every index.
    #[cfg(test)]
    pub(crate) fn index_list(&self) -> impl Iterator<Item = u16> + '_ {
        self.indices
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
    }
}

impl Medal {
    /// Its model's file (`assets/medals/models/<id>.medal`).
    pub(crate) const fn model_bytes(self) -> &'static [u8] {
        match self {
            Self::Tester => include_bytes!("../../assets/medals/models/early_tester.medal"),
            Self::Contributor => {
                include_bytes!("../../assets/medals/models/early_contributor.medal")
            }
            Self::BugHunter => include_bytes!("../../assets/medals/models/bug_hunter.medal"),
            Self::Supporter => include_bytes!("../../assets/medals/models/supporter.medal"),
            Self::Videographer => include_bytes!("../../assets/medals/models/videographer.medal"),
        }
    }

    /// Its model.
    pub(crate) fn model(self) -> Option<Mesh<'static>> {
        Mesh::parse(self.model_bytes())
    }
}

/// How a live medal stands and is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    /// How far the medallion has turned on its ribbon about the upright, radians (0
    /// facing; positive turns its right side away).
    pub(crate) turn: f32,
    /// How far the ribbon has turned with it, radians.
    pub(crate) sway: f32,
    /// How far it leans back at its top, radians.
    pub(crate) tilt: f32,
    /// Where a band of light crosses it, 0 (its left) to 1 (its right), and how
    /// strong it is (0: none).
    pub(crate) sweep: [f32; 2],
    /// How lit the lamp over it is, 0 to 1.
    pub(crate) lamp: f32,
    /// Its own clock, seconds: the lit parts' slow breath.
    pub(crate) seconds: f32,
}

/// Seconds of a medal's idle sway each way, and how far it turns (radians).
const SWAY_SECONDS: f32 = 9.0;
const SWAY_TURN: f32 = 0.32;
const NOD_SECONDS: f32 = 13.0;
const NOD: f32 = 0.05;
/// Seconds between two bands of light crossing an idle medal, and how long one takes.
const SWEEP_PERIOD: f32 = 7.0;
const SWEEP_TIME: f32 = 1.4;

impl Pose {
    /// Facing, lit, still: what a picture of it shows.
    pub(crate) const STILL: Self = Self {
        turn: 0.0,
        sway: 0.0,
        tilt: 0.0,
        sweep: [0.0, 0.0],
        lamp: 1.0,
        seconds: 0.0,
    };

    /// A medal on show `seconds` into its own clock: it turns slowly a little each way
    /// on its ribbon and a band of light crosses it every [`SWEEP_PERIOD`] seconds; with
    /// the menus' effects off, [`Self::STILL`].
    pub(crate) fn idle(seconds: f32) -> Self {
        if crate::menu::sjk::effects::enabled() {
            Self::idle_moving(seconds)
        } else {
            Self::STILL
        }
    }

    /// [`Self::idle`] with the effects on.
    pub(crate) fn idle_moving(seconds: f32) -> Self {
        let turn = SWAY_TURN * (seconds / SWAY_SECONDS * TAU).sin();
        let since = seconds.rem_euclid(SWEEP_PERIOD) / SWEEP_TIME;
        let sweep = if since < 1.0 {
            [smooth(since), (since * std::f32::consts::PI).sin() * 0.8]
        } else {
            [0.0, 0.0]
        };
        Self {
            turn,
            sway: turn * 0.35,
            tilt: NOD * (seconds / NOD_SECONDS * TAU).sin(),
            sweep,
            lamp: 1.0,
            seconds,
        }
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// One medal asked for live this frame: its pose and the side in pixels it is drawn at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) pose: Pose,
    pub(crate) side: f32,
}

#[cfg(not(test))]
static SHOWN: Mutex<[Option<Shown>; Medal::COUNT]> = Mutex::new([None; Medal::COUNT]);

#[cfg(test)]
thread_local! {
    /// Each test thread's own table, so tests running at once do not see each other's.
    static SHOWN: Mutex<[Option<Shown>; Medal::COUNT]> = const { Mutex::new([None; Medal::COUNT]) };
}

/// Run `change` on the table of medals asked for.
fn with_shown<T>(change: impl FnOnce(&mut [Option<Shown>; Medal::COUNT]) -> T) -> T {
    let run = |table: &Mutex<[Option<Shown>; Medal::COUNT]>| {
        change(
            &mut table
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    };
    #[cfg(not(test))]
    return run(&SHOWN);
    #[cfg(test)]
    SHOWN.with(run)
}

/// Ask for `medal` drawn live this frame at `side` pixels in `pose`. A medal asked twice
/// in a frame is drawn once, in its last pose at its largest side.
pub(crate) fn show(medal: Medal, side: f32, pose: Pose) {
    with_shown(|shown| {
        let slot = &mut shown[medal.index()];
        let side = slot.map_or(side, |old| old.side.max(side));
        *slot = Some(Shown { pose, side });
    });
}

/// The medals asked for since the last call, by [`Medal::index`].
pub(crate) fn take() -> [Option<Shown>; Medal::COUNT] {
    with_shown(|shown| std::mem::replace(shown, [None; Medal::COUNT]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every medal's model reads, has triangles whose indices are in range, and stands
    /// in the pictures' frame: the medallion round the origin at radius 1, the ribbon
    /// above it inside the picture's top.
    #[test]
    fn every_model_reads_and_fits_the_pictures_frame() {
        let span = frame();
        for medal in Medal::ALL {
            let mesh = medal.model().unwrap_or_else(|| panic!("{medal:?}'s model"));
            assert!(mesh.index_count >= 3 * 1_000, "{medal:?}");
            assert!(
                mesh.index_list()
                    .all(|index| u32::from(index) < mesh.vertex_count)
            );
            let (mut medallion, mut top) = (0.0_f32, f32::MIN);
            for index in 0..mesh.vertex_count as usize {
                let [x, y, z] = mesh.position(index);
                let (part, _, _) = mesh.surface(index);
                if part == 1 && y < 0.9 {
                    medallion = medallion.max(x.hypot(y));
                }
                top = top.max(y);
                assert!(z.abs() < 0.5, "{medal:?}: flat enough to turn in its frame");
                assert!(x.abs() < span.half, "{medal:?}: {x}");
            }
            assert!((0.95..=1.06).contains(&medallion), "{medal:?}: {medallion}");
            assert!(top < span.centre_y + span.half, "{medal:?}: {top}");
        }
        // The frame is the pictures': 512 pixels, the medallion's middle at 353.
        assert!((span.half * 2.0 * 0.29 - 1.0).abs() < 1e-5);
        assert!((span.centre_y - 0.19 / 0.29).abs() < 1e-5);
    }

    /// Each ribbon is cloth in its ribbon bar's colours (`medals.rs`), so the bars on the
    /// scoreboard and the model agree.
    #[test]
    fn every_ribbon_is_cloth_in_its_bars_colours() {
        let byte = |value: f32| (value * 255.0).round() as u8;
        for medal in Medal::ALL {
            let mesh = medal.model().unwrap();
            let mut cloth = std::collections::BTreeSet::new();
            for index in 0..mesh.vertex_count as usize {
                let (part, colour, kind) = mesh.surface(index);
                if kind == 1 {
                    assert_eq!(part, 0, "{medal:?}: cloth is the ribbon's");
                    cloth.insert(colour);
                }
            }
            let ribbon = medal.ribbon();
            let expected: std::collections::BTreeSet<[u8; 3]> = std::iter::once(ribbon.base)
                .chain(ribbon.stripes.iter().map(|stripe| stripe.color))
                .map(|colour| [byte(colour.r), byte(colour.g), byte(colour.b)])
                .collect();
            assert_eq!(cloth, expected, "{medal:?}");
        }
    }

    #[test]
    fn a_file_cut_short_or_of_another_version_is_refused() {
        let bytes = Medal::Tester.model_bytes();
        assert!(Mesh::parse(&bytes[..bytes.len() - 2]).is_none());
        let mut other = bytes.to_vec();
        other[4] = 9;
        assert!(Mesh::parse(&other).is_none());
        assert!(Mesh::parse(b"SJKM").is_none());
    }

    #[test]
    fn an_idle_medal_sways_gently_and_a_still_one_faces() {
        for step in 0..200 {
            let pose = Pose::idle_moving(step as f32 * 0.13);
            assert!(pose.turn.abs() <= SWAY_TURN + 1e-6);
            assert!((0.0..=1.0).contains(&pose.sweep[0]));
        }
        assert_eq!(Pose::STILL.turn, 0.0);
        assert_eq!(Pose::STILL.sweep[1], 0.0);
    }

    #[test]
    fn a_medal_asked_twice_is_drawn_once_at_its_largest() {
        let _ = take();
        show(Medal::BugHunter, 200.0, Pose::STILL);
        show(Medal::BugHunter, 120.0, Pose::idle_moving(1.0));
        let shown = take();
        let bug = shown[Medal::BugHunter.index()].unwrap();
        assert_eq!(bug.side, 200.0);
        assert_eq!(bug.pose, Pose::idle_moving(1.0));
        assert!(take().iter().all(Option::is_none));
    }
}
