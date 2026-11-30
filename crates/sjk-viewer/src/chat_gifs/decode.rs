//! A fetched GIF made ready to draw, on the GIFs' worker: decoded frame by frame
//! (each frame composed over the last as the file says), made to fit [`MAX_SIDE`]
//! pixels, its delays clamped as browsers clamp them ([`delay_ms`]). What could take
//! too much memory is refused or cut: a canvas over [`MAX_CANVAS`] pixels a side is
//! refused; an animation over [`MAX_FRAMES`] frames or [`MAX_DECODED`] bytes of pixels
//! keeps its first frame only, still.
//!
//! WebP files (animated or still, from trusted sources) go the same way, decoded by
//! the pure Rust `image-webp`; MP4 clips go to [`super::video`].

use image::{AnimationDecoder, ImageDecoder, RgbaImage};
use std::io::Cursor;

/// The largest side a decoded GIF keeps; a larger one is scaled down to it.
pub(crate) const MAX_SIDE: u32 = 480;
/// The largest canvas side decoded at all.
pub(crate) const MAX_CANVAS: u32 = 2_048;
/// The most frames kept.
pub(crate) const MAX_FRAMES: usize = 240;
/// The most bytes of RGBA pixels one GIF keeps, every frame together.
pub(crate) const MAX_DECODED: usize = 32 << 20;
/// What the decoder may allocate while it works.
const DECODER_ALLOC: u64 = 64 << 20;
/// Delays shorter than this are taken as [`SLOW_DELAY_MS`], as browsers do: GIFs made
/// with a delay of 0 or 10 ms mean "as fast as you like", which browsers show slowly.
pub(crate) const FAST_DELAY_MS: u32 = 20;
pub(crate) const SLOW_DELAY_MS: u32 = 100;

/// A decoded GIF.
#[derive(Debug)]
pub(crate) struct Gif {
    /// Width and height of every frame.
    pub(crate) size: [u32; 2],
    pub(crate) frames: Vec<Frame>,
    /// The frames' delays added up, in milliseconds.
    pub(crate) length_ms: u64,
}

/// One frame: RGBA pixels of [`Gif::size`] and how long it shows.
#[derive(Debug)]
pub(crate) struct Frame {
    pub(crate) rgba: Box<[u8]>,
    pub(crate) delay_ms: u32,
}

impl Gif {
    /// Bytes of pixels kept.
    pub(crate) fn bytes(&self) -> usize {
        self.frames.iter().map(|frame| frame.rgba.len()).sum()
    }

    /// The frame showing `elapsed_ms` after the animation began, looping.
    pub(crate) fn frame_at(&self, elapsed_ms: u64) -> usize {
        if self.frames.len() < 2 || self.length_ms == 0 {
            return 0;
        }
        let mut left = elapsed_ms % self.length_ms;
        for (index, frame) in self.frames.iter().enumerate() {
            let delay = u64::from(frame.delay_ms);
            if left < delay {
                return index;
            }
            left -= delay;
        }
        self.frames.len() - 1
    }
}

/// A frame's delay as it shows: under [`FAST_DELAY_MS`], [`SLOW_DELAY_MS`].
pub(crate) fn delay_ms(stated_ms: u32) -> u32 {
    if stated_ms < FAST_DELAY_MS {
        SLOW_DELAY_MS
    } else {
        stated_ms
    }
}

/// The size `size` is drawn at within [`MAX_SIDE`]: unchanged when it fits, else
/// scaled down keeping its shape (at least a pixel a side).
pub(crate) fn fitted(size: [u32; 2]) -> [u32; 2] {
    let [width, height] = size;
    let largest = width.max(height);
    if largest <= MAX_SIDE {
        return size;
    }
    let scale = |side: u32| ((u64::from(side) * u64::from(MAX_SIDE)) / u64::from(largest)).max(1);
    [scale(width) as u32, scale(height) as u32]
}

/// Whether `bytes` start as a GIF file does.
pub(crate) fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// Whether `bytes` start as a WebP file does: a RIFF container of form `WEBP`.
pub(crate) fn is_webp(bytes: &[u8]) -> bool {
    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

/// `bytes` (a GIF, WebP or MP4 file) decoded, or `None` when it is none of them, is
/// broken, has no frame or a canvas over [`MAX_CANVAS`].
pub(crate) fn decode(bytes: &[u8]) -> Option<Gif> {
    if super::video::is_mp4(bytes) {
        return super::video::decode(bytes);
    }
    decode_within(bytes, MAX_DECODED)
}

/// [`decode`] of a GIF or WebP file, keeping at most `budget` bytes of pixels.
fn decode_within(bytes: &[u8], budget: usize) -> Option<Gif> {
    if is_gif(bytes) {
        let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
        limit(&mut decoder)?;
        animation(decoder, budget)
    } else if is_webp(bytes) {
        let mut decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
        limit(&mut decoder)?;
        if decoder.has_animation() {
            animation(decoder, budget)
        } else {
            still(decoder, budget)
        }
    } else {
        None
    }
}

/// Hold `decoder` to [`MAX_CANVAS`] and [`DECODER_ALLOC`]; `None` when the canvas
/// stated in the header is over it or empty.
fn limit(decoder: &mut impl ImageDecoder) -> Option<()> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_CANVAS);
    limits.max_image_height = Some(MAX_CANVAS);
    limits.max_alloc = Some(DECODER_ALLOC);
    decoder.set_limits(limits).ok()?;
    let (width, height) = decoder.dimensions();
    (width > 0 && height > 0).then_some(())
}

/// An animated file's frames, within [`MAX_FRAMES`] and `budget`.
fn animation<'a>(decoder: impl ImageDecoder + AnimationDecoder<'a>, budget: usize) -> Option<Gif> {
    let (width, height) = decoder.dimensions();
    let size = fitted([width, height]);
    let frame_bytes = size[0] as usize * size[1] as usize * 4;
    let mut frames = Vec::new();
    let mut over = false;
    for frame in decoder.into_frames() {
        let Ok(frame) = frame else {
            // A broken frame ends the animation; what came before it stays.
            break;
        };
        if frames.len() >= MAX_FRAMES || (frames.len() + 1) * frame_bytes > budget {
            over = true;
            break;
        }
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let stated = numerator.checked_div(denominator).unwrap_or(0);
        let rgba = scaled(frame.into_buffer(), size);
        frames.push(Frame {
            rgba: rgba.into_raw().into_boxed_slice(),
            delay_ms: delay_ms(stated),
        });
    }
    if over {
        frames.truncate(1);
    }
    let length_ms = if frames.len() > 1 {
        frames.iter().map(|frame| u64::from(frame.delay_ms)).sum()
    } else {
        0
    };
    (!frames.is_empty()).then_some(Gif {
        size,
        frames,
        length_ms,
    })
}

/// A still picture as a one-frame [`Gif`].
fn still(decoder: impl ImageDecoder, budget: usize) -> Option<Gif> {
    let (width, height) = decoder.dimensions();
    let size = fitted([width, height]);
    if size[0] as usize * size[1] as usize * 4 > budget {
        return None;
    }
    let image = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .into_rgba8();
    Some(Gif {
        size,
        frames: vec![Frame {
            rgba: scaled(image, size).into_raw().into_boxed_slice(),
            delay_ms: SLOW_DELAY_MS,
        }],
        length_ms: 0,
    })
}

/// `image` at `size`: as it is when it already is, else resized.
fn scaled(image: RgbaImage, size: [u32; 2]) -> RgbaImage {
    if image.dimensions() == (size[0], size[1]) {
        image
    } else {
        image::imageops::resize(
            &image,
            size[0],
            size[1],
            image::imageops::FilterType::Triangle,
        )
    }
}

/// A GIF file of `frames` (each `size`, RGBA, with its delay in milliseconds), made for
/// the tests and the world shots.
#[cfg(test)]
pub(crate) fn encode_for_test(size: [u32; 2], frames: &[(Vec<u8>, u32)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(&mut bytes, 30);
        encoder
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .expect("repeat");
        for (rgba, delay) in frames {
            let buffer = RgbaImage::from_raw(size[0], size[1], rgba.clone()).expect("pixels");
            let frame = image::Frame::from_parts(
                buffer,
                0,
                0,
                image::Delay::from_numer_denom_ms(*delay, 1),
            );
            encoder.encode_frame(frame).expect("frame");
        }
    }
    bytes
}

/// A small test animation: `count` frames of `size`, a gold disc moving across a dark
/// blue field, `delay` milliseconds each.
#[cfg(test)]
pub(crate) fn test_animation(size: [u32; 2], count: usize, delay: u32) -> Vec<u8> {
    encode_for_test(size, &test_frames(size, count, delay))
}

/// [`test_animation`]'s frames, RGBA with their delays.
#[cfg(test)]
fn test_frames(size: [u32; 2], count: usize, delay: u32) -> Vec<(Vec<u8>, u32)> {
    let [width, height] = size;
    (0..count)
        .map(|index| {
            let centre = [
                (index as f32 + 0.5) / count as f32 * width as f32,
                height as f32 * 0.5,
            ];
            let radius = height as f32 * 0.3;
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                for x in 0..width {
                    let dx = x as f32 + 0.5 - centre[0];
                    let dy = y as f32 + 0.5 - centre[1];
                    let pixel = if dx * dx + dy * dy <= radius * radius {
                        [0xf5, 0xc7, 0x56, 0xff]
                    } else if (x / 8 + y / 8) % 2 == 0 {
                        [0x14, 0x22, 0x3a, 0xff]
                    } else {
                        [0x1c, 0x30, 0x50, 0xff]
                    };
                    rgba.extend_from_slice(&pixel);
                }
            }
            (rgba, delay)
        })
        .collect()
}

/// An animated WebP file of `frames` (each `size`, RGBA, with its delay in
/// milliseconds), made for the tests: each frame encoded lossless by `image-webp`,
/// the frames put together in an `ANIM`/`ANMF` container as the WebP container
/// specification lays it out. One frame gives a still, simple-format file.
#[cfg(test)]
pub(crate) fn encode_webp_for_test(size: [u32; 2], frames: &[(Vec<u8>, u32)]) -> Vec<u8> {
    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = kind.to_vec();
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(body);
        if body.len() % 2 == 1 {
            bytes.push(0);
        }
        bytes
    }
    fn u24(value: u32) -> [u8; 3] {
        let [a, b, c, _] = value.to_le_bytes();
        [a, b, c]
    }
    let still = |rgba: &[u8]| {
        let mut bytes = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
            .encode(rgba, size[0], size[1], image::ExtendedColorType::Rgba8)
            .expect("webp frame");
        bytes
    };
    if let [(rgba, _)] = frames {
        return still(rgba);
    }
    let mut body = b"WEBP".to_vec();
    let mut header = vec![0x12, 0, 0, 0]; // animation and alpha
    header.extend(u24(size[0] - 1));
    header.extend(u24(size[1] - 1));
    body.extend(chunk(b"VP8X", &header));
    body.extend(chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
    for (rgba, delay) in frames {
        let file = still(rgba);
        assert_eq!(&file[12..16], b"VP8L", "a simple lossless file");
        let mut frame = [
            u24(0),
            u24(0),
            u24(size[0] - 1),
            u24(size[1] - 1),
            u24(*delay),
        ]
        .concat();
        frame.push(0b10); // drawn over nothing: no blending, no disposal
        frame.extend_from_slice(&file[12..]);
        body.extend(chunk(b"ANMF", &frame));
    }
    chunk(b"RIFF", &body)
}

/// [`test_animation`]'s frames as an animated WebP.
#[cfg(test)]
pub(crate) fn test_webp(size: [u32; 2], count: usize, delay: u32) -> Vec<u8> {
    encode_webp_for_test(size, &test_frames(size, count, delay))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_animated_webp_keeps_its_frames_and_delays() {
        let bytes = test_webp([40, 20], 4, 80);
        assert!(is_webp(&bytes));
        let gif = decode(&bytes).expect("decoded");
        assert_eq!(gif.size, [40, 20]);
        assert_eq!(gif.frames.len(), 4);
        assert!(gif.frames.iter().all(|frame| frame.delay_ms == 80));
        assert_eq!(gif.length_ms, 320);
        assert_ne!(gif.frames[0].rgba, gif.frames[3].rgba);
        // Lossless: the same pixels as the GIF made of the same frames.
        let same = decode(&test_animation([40, 20], 4, 80)).expect("gif");
        assert_eq!(gif.frames[2].rgba, same.frames[2].rgba);
        assert_eq!(gif.frame_at(80), 1);
        // A WebP's fast delays are slowed as a GIF's are.
        let fast = decode(&test_webp([16, 16], 3, 0)).expect("decoded");
        assert!(fast.frames.iter().all(|frame| frame.delay_ms == 100));
    }

    #[test]
    fn a_still_webp_is_one_frame_and_webp_limits_are_the_gif_ones() {
        let gif = decode(&test_webp([960, 240], 1, 0)).expect("still");
        assert_eq!(
            (gif.size, gif.frames.len(), gif.length_ms),
            ([480, 120], 1, 0)
        );
        assert_eq!(gif.frames[0].rgba.len(), 480 * 120 * 4);
        let gif = decode(&test_webp([8, 8], MAX_FRAMES + 1, 40)).expect("decoded");
        assert_eq!(gif.frames.len(), 1, "over the frame cap: still");
        let budget = 10 * 16 * 16 * 4;
        let gif = decode_within(&test_webp([16, 16], 11, 40), budget).expect("decoded");
        assert_eq!(gif.frames.len(), 1, "over the pixel budget: still");
        // A canvas wider than the cap, stated in the VP8X header.
        let mut wide = test_webp([8, 8], 2, 40);
        wide[24..27].copy_from_slice(&MAX_CANVAS.to_le_bytes()[..3]);
        assert!(decode(&wide).is_none());
        assert!(decode(b"RIFF   WEBP").is_none());
    }

    #[test]
    fn an_animation_keeps_its_frames_and_delays() {
        let gif = decode(&test_animation([40, 20], 4, 80)).expect("decoded");
        assert_eq!(gif.size, [40, 20]);
        assert_eq!(gif.frames.len(), 4);
        assert!(gif.frames.iter().all(|frame| frame.delay_ms == 80));
        assert!(
            gif.frames
                .iter()
                .all(|frame| frame.rgba.len() == 40 * 20 * 4)
        );
        assert_eq!(gif.length_ms, 320);
        // The disc moved: the frames differ.
        assert_ne!(gif.frames[0].rgba, gif.frames[3].rgba);
        assert_eq!(gif.frame_at(0), 0);
        assert_eq!(gif.frame_at(79), 0);
        assert_eq!(gif.frame_at(80), 1);
        assert_eq!(gif.frame_at(319), 3);
        assert_eq!(gif.frame_at(320), 0, "it loops");
    }

    #[test]
    fn fast_delays_are_slowed_as_browsers_do() {
        assert_eq!(delay_ms(0), 100);
        assert_eq!(delay_ms(10), 100);
        assert_eq!(delay_ms(19), 100);
        assert_eq!(delay_ms(20), 20);
        assert_eq!(delay_ms(70), 70);
        let gif = decode(&test_animation([16, 16], 3, 10)).expect("decoded");
        assert!(gif.frames.iter().all(|frame| frame.delay_ms == 100));
        let gif = decode(&test_animation([16, 16], 3, 0)).expect("decoded");
        assert_eq!(gif.length_ms, 300);
    }

    #[test]
    fn a_large_gif_is_scaled_to_fit() {
        assert_eq!(fitted([200, 200]), [200, 200]);
        assert_eq!(fitted([480, 270]), [480, 270]);
        assert_eq!(fitted([960, 540]), [480, 270]);
        assert_eq!(fitted([600, 200]), [480, 160]);
        assert_eq!(fitted([10, 2000]), [2, 480]);
        assert_eq!(fitted([2000, 1]), [480, 1]);
        let gif = decode(&test_animation([960, 240], 2, 50)).expect("decoded");
        assert_eq!(gif.size, [480, 120]);
        assert!(
            gif.frames
                .iter()
                .all(|frame| frame.rgba.len() == 480 * 120 * 4)
        );
    }

    #[test]
    fn too_many_frames_or_bytes_keep_the_first_frame_still() {
        let gif = decode(&test_animation([8, 8], MAX_FRAMES + 1, 40)).expect("decoded");
        assert_eq!(gif.frames.len(), 1);
        assert_eq!(gif.length_ms, 0);
        assert_eq!(gif.frame_at(12_345), 0);
        let gif = decode(&test_animation([8, 8], MAX_FRAMES, 40)).expect("decoded");
        assert_eq!(gif.frames.len(), MAX_FRAMES, "at the cap it animates");
        // 480 x 480 x 4 bytes a frame: 36 frames fit 32 MiB, 37 do not.
        assert_eq!(MAX_DECODED / (MAX_SIDE * MAX_SIDE * 4) as usize, 36);
        // The same rule on a smaller budget: 10 frames of 16 x 16 fit 10 KiB, 11 do not.
        let budget = 10 * 16 * 16 * 4;
        let gif = decode_within(&test_animation([16, 16], 10, 40), budget).expect("decoded");
        assert_eq!(gif.frames.len(), 10);
        assert_eq!(gif.bytes(), budget);
        let gif = decode_within(&test_animation([16, 16], 11, 40), budget).expect("decoded");
        assert_eq!(gif.frames.len(), 1);
        assert!(gif.bytes() <= budget);
    }

    /// One frame of a hand-made GIF: a `size` rectangle at `at` on the canvas, its
    /// pixels indices into [`PALETTE`], what is done with it after it shows.
    struct Raw {
        at: [u16; 2],
        size: [u16; 2],
        indices: Vec<u8>,
        dispose: gif::DisposalMethod,
        transparent: Option<u8>,
    }

    /// Black, red, green, blue.
    const PALETTE: [u8; 12] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];

    /// A GIF file of `frames` on a `canvas`, 50 ms each, written by the `gif` crate.
    fn raw_gif(canvas: [u16; 2], frames: &[Raw]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder =
                gif::Encoder::new(&mut bytes, canvas[0], canvas[1], &PALETTE).expect("encoder");
            for raw in frames {
                let frame = gif::Frame {
                    delay: 5,
                    dispose: raw.dispose,
                    transparent: raw.transparent,
                    left: raw.at[0],
                    top: raw.at[1],
                    width: raw.size[0],
                    height: raw.size[1],
                    buffer: std::borrow::Cow::Borrowed(&raw.indices),
                    ..gif::Frame::default()
                };
                encoder.write_frame(&frame).expect("frame");
            }
        }
        bytes
    }

    /// What a browser shows for each of `frames` (the GIF89a specification's rules as
    /// Chrome and Firefox apply them): the canvas starts transparent; a frame draws its
    /// rectangle's pixels over it, but for its transparent index; after it shows,
    /// "keep" (and "unspecified") leaves it, "background" clears its rectangle to
    /// transparent, "previous" puts back the canvas as it was before it.
    fn reference(canvas: [u16; 2], frames: &[Raw]) -> Vec<Vec<u8>> {
        let [width, height] = [usize::from(canvas[0]), usize::from(canvas[1])];
        let mut screen = vec![0u8; width * height * 4];
        let mut shown = Vec::new();
        for raw in frames {
            let before = screen.clone();
            let rect = |x: usize, y: usize| {
                let [left, top] = [usize::from(raw.at[0]), usize::from(raw.at[1])];
                let [w, h] = [usize::from(raw.size[0]), usize::from(raw.size[1])];
                (x >= left && x < left + w && y >= top && y < top + h)
                    .then(|| (y - top) * w + (x - left))
            };
            for y in 0..height {
                for x in 0..width {
                    let Some(at) = rect(x, y) else { continue };
                    let index = raw.indices[at];
                    if Some(index) != raw.transparent {
                        let pixel = &mut screen[(y * width + x) * 4..][..4];
                        pixel[..3].copy_from_slice(&PALETTE[usize::from(index) * 3..][..3]);
                        pixel[3] = 255;
                    }
                }
            }
            shown.push(screen.clone());
            match raw.dispose {
                gif::DisposalMethod::Any | gif::DisposalMethod::Keep => {}
                gif::DisposalMethod::Background => {
                    for y in 0..height {
                        for x in 0..width {
                            if rect(x, y).is_some() {
                                screen[(y * width + x) * 4..][..4].fill(0);
                            }
                        }
                    }
                }
                gif::DisposalMethod::Previous => screen = before,
            }
        }
        shown
    }

    /// A full red 6 x 4 frame disposed as `first`; a green 2 x 2 patch at (1, 1) with a
    /// transparent hole at (2, 1), disposed as `second`; a blue 2 x 1 strip at (3, 2),
    /// half transparent; a fully transparent pixel at (0, 3). Every frame is checked
    /// against [`reference`]; the second and the last frames are given back.
    fn disposal_case(first: gif::DisposalMethod, second: gif::DisposalMethod) -> [Vec<u8>; 2] {
        use gif::DisposalMethod::Keep;
        let frames = [
            Raw {
                at: [0, 0],
                size: [6, 4],
                indices: vec![1; 24],
                dispose: first,
                transparent: None,
            },
            Raw {
                at: [1, 1],
                size: [2, 2],
                indices: vec![2, 0, 2, 2],
                dispose: second,
                transparent: Some(0),
            },
            Raw {
                at: [3, 2],
                size: [2, 1],
                indices: vec![3, 0],
                dispose: Keep,
                transparent: Some(0),
            },
            Raw {
                at: [0, 3],
                size: [1, 1],
                indices: vec![0],
                dispose: Keep,
                transparent: Some(0),
            },
        ];
        let gif = decode(&raw_gif([6, 4], &frames)).expect("decoded");
        let ours: Vec<Vec<u8>> = gif.frames.iter().map(|f| f.rgba.to_vec()).collect();
        let theirs = reference([6, 4], &frames);
        assert_eq!(ours.len(), theirs.len());
        for (index, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
            assert_eq!(ours, theirs, "frame {index}, {first:?} then {second:?}");
        }
        [ours[1].clone(), ours[3].clone()]
    }

    #[test]
    fn every_disposal_method_composes_as_browsers_do() {
        use gif::DisposalMethod::{Any, Background, Keep, Previous};
        for first in [Any, Keep, Background, Previous] {
            for second in [Any, Keep, Background, Previous] {
                disposal_case(first, second);
            }
        }
        // The cases spelled out: (1, 1) is the green patch's corner, (2, 1) its hole,
        // (0, 0) only the red frame's.
        let pixel = |rgba: &[u8], x: usize, y: usize| -> [u8; 4] {
            rgba[(y * 6 + x) * 4..][..4].try_into().expect("a pixel")
        };
        const RED: [u8; 4] = [255, 0, 0, 255];
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        const CLEAR: [u8; 4] = [0, 0, 0, 0];
        let [second, last] = disposal_case(Keep, Keep);
        assert_eq!(pixel(&second, 2, 1), RED, "the hole shows the frame before");
        assert_eq!((pixel(&last, 1, 1), pixel(&last, 0, 0)), (GREEN, RED));
        let [second, last] = disposal_case(Background, Keep);
        assert_eq!(pixel(&second, 2, 1), CLEAR, "the red frame was cleared");
        assert_eq!((pixel(&last, 1, 1), pixel(&last, 0, 0)), (GREEN, CLEAR));
        let [_, last] = disposal_case(Keep, Background);
        assert_eq!((pixel(&last, 1, 1), pixel(&last, 2, 1)), (CLEAR, CLEAR));
        assert_eq!(
            pixel(&last, 0, 0),
            RED,
            "only the patch's rectangle is cleared"
        );
        let [_, last] = disposal_case(Keep, Previous);
        assert_eq!((pixel(&last, 1, 1), pixel(&last, 0, 0)), (RED, RED));
        let [_, last] = disposal_case(Background, Previous);
        assert_eq!((pixel(&last, 1, 1), pixel(&last, 0, 0)), (CLEAR, CLEAR));
    }

    #[test]
    fn a_frame_reaching_past_its_canvas_is_cut_to_it() {
        use gif::DisposalMethod::Keep;
        let frames = [
            Raw {
                at: [0, 0],
                size: [4, 4],
                indices: vec![1; 16],
                dispose: Keep,
                transparent: None,
            },
            Raw {
                at: [3, 3],
                size: [3, 3],
                indices: vec![2; 9],
                dispose: Keep,
                transparent: None,
            },
        ];
        let gif = decode(&raw_gif([4, 4], &frames)).expect("decoded");
        assert_eq!(gif.size, [4, 4]);
        assert_eq!(gif.frames[1].rgba.to_vec(), reference([4, 4], &frames)[1]);
    }

    #[test]
    fn what_is_not_a_gif_or_too_big_is_refused() {
        assert!(decode(b"").is_none());
        assert!(decode(b"\x89PNG\r\n\x1a\n").is_none());
        assert!(decode(b"GIF89a broken").is_none());
        // A canvas wider than the cap, stated in the header.
        let mut wide = test_animation([8, 8], 1, 40);
        wide[6..8].copy_from_slice(&(MAX_CANVAS as u16 + 1).to_le_bytes());
        assert!(decode(&wide).is_none());
    }
}
