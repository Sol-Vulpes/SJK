//! The moment something is made (`docs/sjk-ui.md`, "Forge"; Sol, 10/12/2026: "pimp up
//! the forge ui too"): over what a purchase, a craft, a fusion or a refine gave, a lamp
//! opening over its top, a flash, a ring spreading from its middle and a few sparks
//! flying out and fading. One call a frame while the moment lasts; nothing kept, nothing
//! allocated: the sparks' paths are hashed from their number. Off (`ui_effects 0`):
//! nothing (the screen's words say it).

use super::{Frame, color, effects, elements, push};
use crate::menu_widgets::MenuCanvas;
use sjk_ui::DrawCommand;

/// The sparks: how many, how long they fly (milliseconds) and how far (frame pixels).
const SPARKS: usize = 18;
const SPARK_MS: f32 = 950.0;
const SPARK_REACH: f32 = 170.0;
/// The flash's length, and when the lamp starts fading and is gone (milliseconds).
const FLASH_MS: f32 = 420.0;
const LAMP_FADE_MS: f32 = 1_600.0;
const LAMP_GONE_MS: f32 = 2_400.0;

/// A small hash, 0 to 1, for spark `index`'s `salt`th number.
fn hash(index: usize, salt: u32) -> f32 {
    let mut x = (index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x % 10_000) as f32 / 10_000.0
}

/// The burst over `rect` (frame pixels, corners of `radius`), `millis` after the thing
/// was made.
pub(crate) fn burst(
    canvas: &mut MenuCanvas,
    frame: &Frame,
    rect: [f32; 4],
    radius: f32,
    millis: u64,
) {
    if !effects::enabled() {
        return;
    }
    let t = millis as f32;
    let [x, y, width, height] = rect;
    let s = frame.s;
    let area = frame.rect(x, y, width, height);
    // The lamp over its top, opening as it came, fading after a while.
    let lamp = 1.0 - ((t - LAMP_FADE_MS) / (LAMP_GONE_MS - LAMP_FADE_MS)).clamp(0.0, 1.0);
    if lamp > 0.0 {
        push(canvas, DrawCommand::PushOpacity(lamp));
        effects::lamp(
            canvas,
            frame,
            [x, y - 24.0, width, height.min(320.0)],
            22.0,
            width * 0.32,
            t / 1_000.0,
        );
        push(canvas, DrawCommand::PopOpacity);
    }
    // The flash, quick in, slower out.
    let flash = 1.0 - (t / FLASH_MS).clamp(0.0, 1.0);
    if flash > 0.0 {
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: area,
                radius: radius * s,
                color: color::alpha(color::gold_bright(), 0.22 * flash * flash),
            },
        );
    }
    // The ring from its middle.
    let middle = [area.x + area.width * 0.5, area.y + area.height * 0.4];
    elements::ripple(canvas, frame, rect, radius, middle, t);
    // The sparks, out from its upper middle, slowing and fading.
    let flown = (t / SPARK_MS).clamp(0.0, 1.0);
    if flown >= 1.0 {
        return;
    }
    let eased = 1.0 - (1.0 - flown).powi(3);
    let origin = [x + width * 0.5, y + height * 0.4];
    for index in 0..SPARKS {
        let angle = (index as f32 + hash(index, 1) * 0.8) / SPARKS as f32 * std::f32::consts::TAU;
        let reach = SPARK_REACH * (0.55 + 0.45 * hash(index, 2));
        let size = 3.0 + 3.0 * hash(index, 3);
        let along = eased * reach;
        let [sx, sy] = [
            origin[0] + angle.cos() * along,
            // A little fall as they slow.
            origin[1] + angle.sin() * along + 30.0 * flown * flown,
        ];
        let fade = (1.0 - flown) * (1.0 - flown);
        let colour = if index % 3 == 0 {
            color::alpha(color::text(), 0.9 * fade)
        } else {
            color::alpha(color::gold_bright(), fade)
        };
        let size = size * (1.0 - 0.5 * flown);
        push(
            canvas,
            DrawCommand::RoundedRect {
                rect: frame.rect(sx - size * 0.5, sy - size * 0.5, size, size),
                radius: size * 0.5 * s,
                color: colour,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sparks' numbers stay between 0 and 1 and differ spark to spark.
    #[test]
    fn spark_numbers_are_spread() {
        let numbers: Vec<f32> = (0..SPARKS).map(|index| hash(index, 2)).collect();
        assert!(numbers.iter().all(|n| (0.0..1.0).contains(n)));
        let first = numbers[0];
        assert!(numbers.iter().any(|n| (n - first).abs() > 0.2));
    }
}
