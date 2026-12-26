//! What the dark window of a long start says: the emblem over two lines.
//!
//! Drawn on the CPU, as the game's own text needs the world that is still being built.

use super::DARK;
use fontdue::{Font, FontSettings};
use image::{Rgba, RgbaImage, imageops};

const EMBLEM: &[u8] = include_bytes!("../../../../assets/branding/sjk-logo-512.png");
const TITLE: &str = "SJK is starting";
const NOTE: &str = "The first start after an update takes longer.";
const TITLE_COLOUR: [u8; 3] = [236, 232, 224];
const NOTE_COLOUR: [u8; 3] = [158, 166, 182];

/// Sizes in a 1280x720 window, scaled with it.
const EMBLEM_SIZE: f32 = 132.0;
const TITLE_SIZE: f32 = 22.0;
const NOTE_SIZE: f32 = 14.0;
/// From the emblem's bottom to the title's baseline, and from there to the note's.
const TITLE_DOWN: f32 = 44.0;
const NOTE_DOWN: f32 = 28.0;
/// Room under the note's baseline.
const FOOT: f32 = 10.0;

/// The picture for a window of `size` pixels, opaque on [`DARK`]; `None` for one too small
/// to read it in.
pub(super) fn picture([width, height]: [u32; 2]) -> Option<RgbaImage> {
    let unit = (width as f32 / 1280.0).min(height as f32 / 720.0);
    if unit < 0.4 {
        return None;
    }
    let font = |bytes| Font::from_bytes(bytes, FontSettings::default()).ok();
    let title = font(crate::text::INTER_SEMIBOLD)?;
    let note = font(crate::text::INTER_REGULAR)?;
    let widest = line_width(&title, TITLE_SIZE * unit, TITLE)
        .max(line_width(&note, NOTE_SIZE * unit, NOTE))
        .max(EMBLEM_SIZE * unit);
    let tall = (EMBLEM_SIZE + TITLE_DOWN + NOTE_DOWN + FOOT) * unit;
    let [red, green, blue] = DARK;
    let mut picture = RgbaImage::from_pixel(
        widest.ceil() as u32 + 4,
        tall.ceil() as u32,
        Rgba([red, green, blue, 255]),
    );
    let side = (EMBLEM_SIZE * unit).round() as u32;
    let emblem = image::load_from_memory_with_format(EMBLEM, image::ImageFormat::Png).ok()?;
    let emblem = imageops::resize(
        &emblem.into_rgba8(),
        side,
        side,
        imageops::FilterType::CatmullRom,
    );
    let left = i64::from((picture.width() - side) / 2);
    imageops::overlay(&mut picture, &emblem, left, 0);
    let baseline = (EMBLEM_SIZE + TITLE_DOWN) * unit;
    line(
        &mut picture,
        &title,
        TITLE_SIZE * unit,
        TITLE,
        baseline,
        TITLE_COLOUR,
    );
    let baseline = baseline + NOTE_DOWN * unit;
    line(
        &mut picture,
        &note,
        NOTE_SIZE * unit,
        NOTE,
        baseline,
        NOTE_COLOUR,
    );
    Some(picture)
}

/// Every character of `text` with its pen position, and the pen after the last.
fn pens(font: &Font, size: f32, text: &str) -> (Vec<(char, f32)>, f32) {
    let mut pen = 0.0;
    let mut before = None;
    let mut placed = Vec::with_capacity(text.len());
    for character in text.chars() {
        if let Some(before) = before {
            pen += font.horizontal_kern(before, character, size).unwrap_or(0.0);
        }
        placed.push((character, pen));
        pen += font.metrics(character, size).advance_width;
        before = Some(character);
    }
    (placed, pen)
}

fn line_width(font: &Font, size: f32, text: &str) -> f32 {
    pens(font, size, text).1
}

/// Draw `text` centred across `picture` on `baseline`.
fn line(
    picture: &mut RgbaImage,
    font: &Font,
    size: f32,
    text: &str,
    baseline: f32,
    colour: [u8; 3],
) {
    let (placed, width) = pens(font, size, text);
    let left = (picture.width() as f32 - width) * 0.5;
    let baseline = baseline.round() as i32;
    for (character, pen) in placed {
        let (metrics, coverage) = font.rasterize(character, size);
        let x = (left + pen).round() as i32 + metrics.xmin;
        let y = baseline - metrics.ymin - metrics.height as i32;
        for (index, coverage) in coverage.into_iter().enumerate() {
            let column = x + (index % metrics.width) as i32;
            let row = y + (index / metrics.width) as i32;
            let (Ok(column), Ok(row)) = (u32::try_from(column), u32::try_from(row)) else {
                continue;
            };
            if let Some(pixel) = picture.get_pixel_mut_checked(column, row) {
                for (under, over) in pixel.0.iter_mut().zip(colour) {
                    let share = f32::from(coverage) / 255.0;
                    *under =
                        (f32::from(*under) * (1.0 - share) + f32::from(over) * share).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_fit_every_window_and_stand_clear_of_the_edge() {
        let [red, green, blue] = DARK;
        let dark = Rgba([red, green, blue, 255]);
        for size in [
            [640, 480],
            [1024, 768],
            [1280, 720],
            [1920, 1080],
            [3440, 1440],
            [3840, 2160],
        ] {
            let picture = picture(size).expect("a picture");
            let (width, height) = picture.dimensions();
            assert!(width < size[0] && height < size[1], "{size:?}");
            // Nothing is cut: the outermost pixels are all the background's.
            assert!((0..width).all(|x| *picture.get_pixel(x, height - 1) == dark));
            for y in 0..height {
                assert_eq!(*picture.get_pixel(0, y), dark, "{size:?}");
                assert_eq!(*picture.get_pixel(width - 1, y), dark, "{size:?}");
            }
            assert!(picture.pixels().any(|pixel| *pixel != dark));
        }
        assert!(super::picture([320, 200]).is_none());
        assert!(super::picture([0, 0]).is_none());
    }
}
