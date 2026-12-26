//! `image::imageops::resize` with its triangle filter, for 8-bit pictures: the same bytes,
//! many times quicker. Every texture's mip chain is made with it at load, one halving
//! after another, and that was most of a map's texture preparation.
//!
//! The crate's version reads every texel through a generic pixel view, one column at a
//! time in its second pass. This one does the same sums, in the same order and precision
//! (so with the same rounding), row by row over the bytes.
use image::{GrayImage, RgbaImage};

/// The source texels one line of texels takes along one axis: the first, and where its
/// weights lie in [`Axis::weights`].
struct Taps {
    first: usize,
    weights: std::ops::Range<usize>,
}

/// One axis of the resize, as the crate's `vertical_sample` and `horizontal_sample` set
/// it up.
struct Axis {
    taps: Vec<Taps>,
    weights: Vec<f32>,
}

impl Axis {
    fn new(from: u32, to: u32) -> Self {
        let ratio = from as f32 / to as f32;
        let scale = if ratio < 1.0 { 1.0 } else { ratio };
        // The triangle reaches one texel each way, `scale` of them here.
        let support = scale;
        let mut axis = Self {
            taps: Vec::with_capacity(to as usize),
            weights: Vec::with_capacity(to as usize * 4),
        };
        for out in 0..to {
            let centre = (out as f32 + 0.5) * ratio;
            let left = ((centre - support).floor() as i64).clamp(0, i64::from(from) - 1);
            let right = ((centre + support).ceil() as i64).clamp(left + 1, i64::from(from));
            // A texel's centre counts as 0.
            let centre = centre - 0.5;
            let start = axis.weights.len();
            let mut sum = 0.0;
            for texel in left as u32..right as u32 {
                let distance = ((texel as f32 - centre) / scale).abs();
                let weight = if distance < 1.0 { 1.0 - distance } else { 0.0 };
                axis.weights.push(weight);
                sum += weight;
            }
            for weight in &mut axis.weights[start..] {
                *weight /= sum;
            }
            axis.taps.push(Taps {
                first: left as usize,
                weights: start..axis.weights.len(),
            });
        }
        axis
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &[f32])> {
        self.taps
            .iter()
            .map(|taps| (taps.first, &self.weights[taps.weights.clone()]))
    }
}

/// `value` within a byte, to the nearest one, halves up (`f32::round`, which is a call per
/// value where the processor's own instruction cannot be assumed).
fn nearest(value: f32) -> u8 {
    let value = value.clamp(0.0, 255.0);
    let whole = value as u8;
    whole + u8::from(value - f32::from(whole) >= 0.5)
}

/// `image` resized to `width` x `height`: `imageops::resize(image, width, height,
/// FilterType::Triangle)`, byte for byte.
pub(crate) fn triangle(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let bytes = resized::<4>(image.as_raw(), image.dimensions(), (width, height));
    RgbaImage::from_raw(width, height, bytes).expect("four bytes a texel")
}

/// [`triangle`] for a single-channel picture.
pub(crate) fn triangle_gray(image: &GrayImage, width: u32, height: u32) -> GrayImage {
    let bytes = resized::<1>(image.as_raw(), image.dimensions(), (width, height));
    GrayImage::from_raw(width, height, bytes).expect("a byte a texel")
}

/// The bytes of a picture of `from` texels of `CHANNELS` bytes at `to` texels.
fn resized<const CHANNELS: usize>(source: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    let length = to.0 as usize * to.1 as usize * CHANNELS;
    if from == to {
        return source[..length].to_vec();
    }
    if from.0 == 0 || from.1 == 0 || length == 0 {
        return vec![0; length];
    }
    let (columns, rows) = (Axis::new(from.0, to.0), Axis::new(from.1, to.1));
    let stride = from.0 as usize * CHANNELS;
    let mut out = Vec::with_capacity(length);
    // One row of the result at the source's width.
    let mut line = vec![0.0_f32; stride];
    for (first, weights) in rows.iter() {
        line.fill(0.0);
        let source = source[first * stride..].chunks_exact(stride);
        for (row, &weight) in source.zip(weights) {
            for (sum, &value) in line.iter_mut().zip(row) {
                *sum += f32::from(value) * weight;
            }
        }
        for (first, weights) in columns.iter() {
            let mut texel = [0.0_f32; CHANNELS];
            let source = line[first * CHANNELS..].chunks_exact(CHANNELS);
            for (source, &weight) in source.zip(weights) {
                for (sum, value) in texel.iter_mut().zip(source) {
                    *sum += value * weight;
                }
            }
            out.extend_from_slice(&texel.map(nearest));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::imageops::{FilterType, resize};

    /// A picture of every kind of neighbour: noise, flat runs and hard edges.
    fn picture(width: u32, height: u32, seed: u32) -> RgbaImage {
        let mut state = seed.wrapping_mul(2_654_435_761) | 1;
        RgbaImage::from_fn(width, height, |x, y| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            image::Rgba(match (x / 7 + y / 5) % 3 {
                0 => state.to_le_bytes(),
                1 => [255, 0, 128, 255],
                _ => [(x * 3) as u8, (y * 5) as u8, (x + y) as u8, 254],
            })
        })
    }

    #[test]
    fn the_bytes_are_the_image_crates() {
        let sizes = [1, 2, 3, 5, 8, 17, 31, 64, 100, 129, 256];
        for (index, &width) in sizes.iter().enumerate() {
            for (step, &height) in sizes.iter().enumerate() {
                let source = picture(width, height, (index * 31 + step) as u32 + 1);
                let halved = ((width / 2).max(1), (height / 2).max(1));
                for (w, h) in [halved, (width, height), (7, 40), (90, 3)] {
                    assert_eq!(
                        triangle(&source, w, h),
                        resize(&source, w, h, FilterType::Triangle),
                        "{width}x{height} to {w}x{h}"
                    );
                    let gray = image::DynamicImage::ImageRgba8(source.clone()).into_luma8();
                    assert_eq!(
                        triangle_gray(&gray, w, h),
                        resize(&gray, w, h, FilterType::Triangle),
                        "gray {width}x{height} to {w}x{h}"
                    );
                }
            }
        }
    }

    #[test]
    fn halves_round_as_the_image_crate_rounds_them() {
        for step in 0..=255 * 64 {
            let value = step as f32 / 64.0;
            for value in [value, value.next_down(), value.next_up()] {
                assert_eq!(nearest(value), value.clamp(0.0, 255.0).round() as u8);
            }
        }
    }

    /// `cargo test --release -p sjk-viewer --bin sjk shrink_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn shrink_cost() {
        let mut last = picture(1024, 1024, 1);
        let mut other = last.clone();
        let started = std::time::Instant::now();
        while last.width() > 1 {
            last = resize(
                &last,
                last.width() / 2,
                last.height() / 2,
                FilterType::Triangle,
            );
        }
        let crates = started.elapsed();
        let started = std::time::Instant::now();
        while other.width() > 1 {
            other = triangle(&other, other.width() / 2, other.height() / 2);
        }
        println!(
            "a 1024x1024 texture's mips: image crate {:.2} ms, here {:.2} ms",
            crates.as_secs_f64() * 1e3,
            started.elapsed().as_secs_f64() * 1e3
        );
        assert_eq!(last, other);
    }
}
