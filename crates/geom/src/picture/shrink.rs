//! Reading a picture too large to hold whole (a poster scan of 100 megapixels takes over 400 MB):
//! its pixels are averaged over square blocks as they are read, so only the smaller picture is kept.

use image::{DynamicImage, ImageBuffer};
use nodalia_image_codecs::{ChannelLayout, CodecError, DecodeOptions, PngDecodeRows, SampleType, decode_as_with};

use super::{Probe, Refusal, broken, codec_limits, probe, to_codec_format};

/// The most pixels read of a picture that is kept smaller: a few seconds of reading. A small file
/// can declare far more.
const MOST_READ: u64 = 512 * 1024 * 1024;

/// Rows read at a time.
const ROWS: u32 = 64;

/// The picture at most `max_pixels` large, averaged down by a whole number of pixels a side. Only
/// the smaller picture is held for a PNG read in rows; any other is decoded first, within `budget` bytes.
///
/// # Errors
///
/// Returns `Refusal::TooLarge` when even that passes `budget`, and otherwise what
/// [`super::decode_for_drawing`] would.
pub fn decode_shrunk(bytes: &[u8], budget: u64, max_side: u32, max_pixels: u64) -> Result<DynamicImage, Refusal> {
    let p = probe(bytes)?;
    if p.width > max_side || p.height > max_side {
        return Err(Refusal::Broken("it has no pixels or a side past the limit".into()));
    }
    let too_large = || Refusal::TooLarge { width: p.width, height: p.height };
    let pixels = u64::from(p.width) * u64::from(p.height);
    // The smaller picture is held beside a premultiplied copy.
    let max_pixels = max_pixels.min(budget / 8);
    if pixels > MOST_READ || max_pixels == 0 {
        return Err(too_large());
    }
    let limits = codec_limits(Some(max_side), Some(max_side), budget);
    let refused = |e| match e {
        CodecError::LimitExceeded(_) => too_large(),
        other => broken(other),
    };
    if p.format == image::ImageFormat::Png
        && let Ok(mut png) = PngDecodeRows::new_bounded_streaming(bytes, &limits)
        && png.streamable()
    {
        let h = png.header();
        let mut out = Blocks::new(h.width, h.height, max_pixels, h.layout, h.sample).ok_or_else(too_large)?;
        png.step_stream(ROWS, &mut || true, &mut |_, rows| {
            out.push(rows);
            Ok::<(), CodecError>(())
        })
        .map_err(refused)?;
        return out.finish().ok_or_else(|| Refusal::Broken("it ends before its last row".into()));
    }
    whole(&p, bytes, budget, max_pixels, &DecodeOptions { limits, keep_orientation: true }).map_err(|e| e.map_or_else(too_large, refused))
}

/// Decodes the whole picture, then averages it. The error is None when it doesn't fit.
fn whole(p: &Probe<'_>, bytes: &[u8], budget: u64, max_pixels: u64, opts: &DecodeOptions) -> Result<DynamicImage, Option<CodecError>> {
    let format = to_codec_format(p.format).filter(|_| p.decoding <= budget).ok_or(None)?;
    let img = decode_as_with(format, bytes, opts).map_err(Some)?;
    let mut out = Blocks::new(img.width(), img.height(), max_pixels, img.layout(), img.sample_type()).ok_or(None)?;
    out.push(img.data());
    out.finish().ok_or(None)
}

/// The smaller picture as it fills up, a row of blocks at a time.
struct Blocks {
    /// Pixels a side of a block.
    k: usize,
    width: usize,
    /// Samples a pixel, and whether the last is its opacity.
    channels: usize,
    alpha: bool,
    /// Bytes a sample.
    depth: usize,
    /// Each block of the current row: its colour times its opacity, its opacity, and its pixels.
    sums: Vec<[u64; 5]>,
    rows_in: usize,
    left: usize,
    out: Vec<u8>,
    size: (u32, u32),
}

impl Blocks {
    /// None for a layout that isn't grey or RGB, or a size that can't be held.
    fn new(width: u32, height: u32, max_pixels: u64, layout: ChannelLayout, sample: SampleType) -> Option<Self> {
        let (channels, alpha) = match layout {
            ChannelLayout::Gray => (1, false),
            ChannelLayout::GrayA => (2, true),
            ChannelLayout::Rgb => (3, false),
            ChannelLayout::Rgba => (4, true),
            _ => return None,
        };
        let depth = match sample {
            SampleType::U8 => 1,
            SampleType::U16 => 2,
            _ => return None,
        };
        if width == 0 || height == 0 || max_pixels == 0 {
            return None;
        }
        let mut k = 1u32;
        while u64::from(width.div_ceil(k)) * u64::from(height.div_ceil(k)) > max_pixels {
            k = k.checked_add(1)?;
        }
        let size = (width.div_ceil(k), height.div_ceil(k));
        let mut out = Vec::new();
        out.try_reserve_exact((size.0 as usize).checked_mul(size.1 as usize)?.checked_mul(4)?).ok()?;
        Some(Self {
            k: k as usize,
            width: width as usize,
            channels,
            alpha,
            depth,
            sums: vec![[0; 5]; size.0 as usize],
            rows_in: 0,
            left: height as usize,
            out,
            size,
        })
    }

    /// Adds whole rows, native-endian.
    fn push(&mut self, rows: &[u8]) {
        let pixel = self.channels * self.depth;
        for row in rows.chunks_exact(self.width * pixel) {
            if self.left == 0 {
                return;
            }
            for (sum, block) in self.sums.iter_mut().zip(row.chunks(self.k * pixel)) {
                match (self.channels, self.depth) {
                    // The usual photo or scan.
                    (3, 1) => {
                        for p in block.as_chunks::<3>().0 {
                            sum[0] += u64::from(p[0]);
                            sum[1] += u64::from(p[1]);
                            sum[2] += u64::from(p[2]);
                        }
                    }
                    _ => {
                        for p in block.chunks_exact(pixel) {
                            // The high byte of a 16-bit sample is the 8-bit one.
                            let at = |c: usize| match p.get(c * self.depth..) {
                                Some([v, ..]) if self.depth == 1 => u64::from(*v),
                                Some([a, b, ..]) => u64::from(u16::from_ne_bytes([*a, *b]) >> 8),
                                _ => 0,
                            };
                            let a = if self.alpha { at(self.channels - 1) } else { 1 };
                            let (r, g, b) = if self.channels < 3 { (at(0), at(0), at(0)) } else { (at(0), at(1), at(2)) };
                            sum[0] += r * a;
                            sum[1] += g * a;
                            sum[2] += b * a;
                            sum[3] += a;
                        }
                    }
                }
                sum[4] += (block.len() / pixel) as u64;
            }
            self.rows_in += 1;
            self.left -= 1;
            if self.rows_in == self.k || self.left == 0 {
                self.end_row();
            }
        }
    }

    fn end_row(&mut self) {
        for s in &mut self.sums {
            let n = s[4].max(1);
            let weight = if self.alpha { s[3] } else { n };
            let mean = |v: u64| (v + weight / 2).checked_div(weight).unwrap_or(0).min(255) as u8;
            let a = if self.alpha { ((s[3] + n / 2) / n).min(255) as u8 } else { 255 };
            self.out.extend_from_slice(&[mean(s[0]), mean(s[1]), mean(s[2]), a]);
            *s = [0; 5];
        }
        self.rows_in = 0;
    }

    /// The picture, once every row was added.
    fn finish(self) -> Option<DynamicImage> {
        if self.left > 0 {
            return None;
        }
        ImageBuffer::from_raw(self.size.0, self.size.1, self.out).map(DynamicImage::ImageRgba8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::{check_for_drawing, decode_for_drawing, decode_for_page, encode_format};
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    fn encode(img: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        encode_format(&img.into(), format).unwrap()
    }

    /// A picture that doesn't fit is drawn smaller, not left out: read in rows (PNG) or whole (JPEG).
    #[test]
    fn a_picture_too_large_to_hold_is_read_smaller() {
        let half = RgbImage::from_fn(200, 100, |x, _| if x < 100 { Rgb([200, 40, 40]) } else { Rgb([20, 40, 220]) });
        for (format, slack) in [(ImageFormat::Png, 0), (ImageFormat::Jpeg, 12)] {
            let bytes = encode(half.clone(), format);
            // Its pixels fit as they are read, not as they are drawn.
            let budget = 200 * 100 * 4;
            assert!(matches!(decode_for_drawing(&bytes, budget, 1000), Err(Refusal::TooLarge { .. })), "{format:?}");
            let img = decode_for_page(&bytes, budget, 1000).unwrap().into_rgba8();
            assert_eq!(img.dimensions(), (100, 50), "{format:?}");
            for (x, want) in [(10, [200, 40, 40]), (90, [20, 40, 220])] {
                let got = img.get_pixel(x, 25).0;
                assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= slack), "{format:?} {got:?}");
                assert_eq!(got[3], 255);
            }
        }
    }

    /// A transparent pixel adds no colour, and the last column and row of blocks may be narrower.
    #[test]
    fn blocks_average_opacity_and_edges() {
        let mut px = RgbaImage::from_pixel(5, 3, Rgba([10, 20, 30, 255]));
        px.put_pixel(0, 0, Rgba([255, 255, 255, 0]));
        let img = decode_shrunk(&encode(px, ImageFormat::Png), 1 << 20, 100, 6).unwrap().into_rgba8();
        assert_eq!(img.dimensions(), (3, 2));
        assert_eq!(img.get_pixel(0, 0).0, [10, 20, 30, 191]);
        assert_eq!(img.get_pixel(2, 1).0, [10, 20, 30, 255]);
        let grey = image::ImageBuffer::<image::Luma<u16>, _>::from_pixel(4, 4, image::Luma([0x8000u16]));
        let img = decode_shrunk(&encode(DynamicImage::ImageLuma16(grey), ImageFormat::Png), 1 << 20, 100, 4).unwrap().into_rgba8();
        assert_eq!((img.dimensions(), img.get_pixel(1, 1).0), ((2, 2), [128, 128, 128, 255]));
    }

    #[test]
    fn a_cut_short_picture_is_still_refused() {
        let png = encode(RgbImage::from_fn(64, 64, |x, y| Rgb([(x * y) as u8, x as u8, y as u8])), ImageFormat::Png);
        assert!(decode_shrunk(&png[..png.len() / 2], 1 << 20, 100, 256).is_err());
        assert!(decode_shrunk(&png, 1 << 20, 10, 256).is_err(), "a side past the limit");
        assert!(decode_shrunk(&png, 0, 100, 256).is_err());
        assert!(check_for_drawing(&png[..png.len() / 2], 100).is_err());
    }
}
