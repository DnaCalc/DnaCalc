//! A metafile's bitmaps (device-independent ones, MS-WMF 2.2.2.9) as PNG.

use super::{Bytes, Drawn, NotDrawn};
use base64::Engine as _;
use resvg::tiny_skia;

/// How a bitmap goes over what is there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Over {
    Copy,
    /// The picture's colors turned around.
    Inverted,
    /// Only darkens: a mask, black where the picture that follows goes.
    And,
    /// Only lightens: a picture on black, over its mask.
    Or,
    /// With the picture's own transparency.
    Alpha(u8),
    /// All but one color.
    Without([u8; 3]),
}

/// The pixels of a bitmap, four bytes each from the top left on.
#[derive(Debug, PartialEq)]
pub(super) struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Stored from the bottom up, as is usual.
    pub upward: bool,
    pub pixels: Vec<[u8; 4]>,
}

/// Reads the bitmap with its header at the start of `header` and its pixels at the start of `bits`, or right after its
/// header and colors without `bits`. `left` is how many pixels the picture may still hold.
pub(super) fn read(header: &[u8], bits: Option<&[u8]>, left: &mut usize) -> Drawn<Bitmap> {
    parts(header, bits, left).ok_or(NotDrawn)?
}

/// A small pattern of one bit to the pixel, black for 0 and white for 1.
pub(super) fn two_colors(header: &[u8], bits: &[u8]) -> Option<Bitmap> {
    let header = header.get(..40)?;
    let mut whole = header.to_vec();
    if Bytes(header).u32(0)? != 40 || Bytes(header).u16(14)? != 1 {
        return None;
    }
    whole[32..36].copy_from_slice(&2u32.to_le_bytes());
    whole.extend([0, 0, 0, 0, 255, 255, 255, 0]);
    read(&whole, Some(bits), &mut (64 * 64)).ok()
}

fn parts(data: &[u8], bits: Option<&[u8]>, left: &mut usize) -> Option<Drawn<Bitmap>> {
    let header = Bytes(data);
    let size = header.size(0)?;
    let old = size == 12;
    if !old && size < 40 {
        return None;
    }
    let (width, height) = if old { (f64::from(header.u16(4)?), f64::from(header.u16(6)?)) } else { (header.i32(4)?, header.i32(8)?) };
    let (depth, compression) = if old { (header.u16(10)?, 0) } else { (header.u16(14)?, header.u32(16)?) };
    let (width, upward, height) = (width as usize, height > 0., height.abs() as usize);
    // A width below zero became zero.
    let count = width.checked_mul(height).filter(|count| *count > 0)?;
    if count > *left {
        return Some(Err(NotDrawn));
    }
    *left -= count;
    let mut after = size;
    let masks = match (compression, depth) {
        (3, 16 | 32) => {
            // A header of 40 bytes has them behind it, a longer one within.
            if size == 40 {
                after = after.checked_add(12)?;
            }
            [header.u32(40)?, header.u32(44)?, header.u32(48)?]
        }
        (_, 16) => [0x7C00, 0x03E0, 0x001F],
        _ => [0x00FF_0000, 0x0000_FF00, 0x0000_00FF],
    };
    let used = if old { 0 } else { header.size(32)? };
    let colors = match (depth, used) {
        (1..=8, 0) => 1usize << depth,
        (1..=8, used) => used.min(1 << depth),
        _ => used,
    };
    let entry = if old { 3 } else { 4 };
    let palette: Vec<[u8; 4]> = header.part(after, if depth <= 8 { colors.checked_mul(entry)? } else { 0 })?.chunks_exact(entry).map(|c| [c[2], c[1], c[0], 255]).collect();
    let bits = match bits {
        Some(bits) => bits,
        None => header.from(after.checked_add(colors.checked_mul(entry)?)?)?,
    };
    let color = |index: usize| palette.get(index).copied().unwrap_or([0, 0, 0, 255]);
    let mut pixels = vec![[0, 0, 0, 255]; count];
    let mut put = |x: usize, row: usize, color: [u8; 4]| {
        if x < width && row < height {
            pixels[(if upward { height - 1 - row } else { row }) * width + x] = color;
        }
    };
    match (compression, depth) {
        (1, 8) | (2, 4) => {
            let (mut x, mut row, mut at) = (0, 0, 0);
            let nibble = |byte: u8, odd: bool| usize::from(if odd { byte & 15 } else { byte >> 4 });
            while row < height {
                let (Some(&first), Some(&second)) = (bits.get(at), bits.get(at + 1)) else { break };
                at += 2;
                match (first, second) {
                    (0, 0) => (x, row) = (0, row + 1),
                    (0, 1) => break,
                    (0, 2) => {
                        let (Some(&right), Some(&up)) = (bits.get(at), bits.get(at + 1)) else { break };
                        (x, row, at) = (x + usize::from(right), row + usize::from(up), at + 2);
                    }
                    (0, literal) => {
                        let literal = usize::from(literal);
                        let stored = if depth == 8 { literal } else { literal.div_ceil(2) };
                        let Some(own) = bits.get(at..at + stored) else { break };
                        for i in 0..literal {
                            put(x + i, row, color(if depth == 8 { usize::from(own[i]) } else { nibble(own[i / 2], i % 2 == 1) }));
                        }
                        (x, at) = (x + literal, at + stored.next_multiple_of(2));
                    }
                    (run, value) => {
                        for i in 0..usize::from(run) {
                            put(x + i, row, color(if depth == 8 { usize::from(value) } else { nibble(value, i % 2 == 1) }));
                        }
                        x += usize::from(run);
                    }
                }
            }
        }
        (0, 1 | 4 | 8 | 16 | 24 | 32) | (3, 16 | 32) => {
            let depth = usize::from(depth);
            let stride = width.checked_mul(depth)?.div_ceil(32).checked_mul(4)?;
            let level = |value: u32, mask: u32| -> u8 {
                let (value, most) = ((value & mask) >> mask.trailing_zeros().min(31), mask >> mask.trailing_zeros().min(31));
                if most == 0 { 0 } else { (u64::from(value) * 255 / u64::from(most)) as u8 }
            };
            // Rows that the file leaves out stay black.
            for (row, line) in bits.chunks(stride).take(height).enumerate() {
                for x in 0..width {
                    let own = match depth {
                        1 => line.get(x / 8).map(|byte| color(usize::from(byte >> (7 - x % 8) & 1))),
                        4 => line.get(x / 2).map(|byte| color(usize::from(if x % 2 == 1 { byte & 15 } else { byte >> 4 }))),
                        8 => line.get(x).map(|byte| color(usize::from(*byte))),
                        24 => line.get(x * 3..x * 3 + 3).map(|c| [c[2], c[1], c[0], 255]),
                        16 => Bytes(line).u16(x * 2).map(|c| u32::from(c)).map(|c| [level(c, masks[0]), level(c, masks[1]), level(c, masks[2]), 255]),
                        _ => Bytes(line).u32(x * 4).map(|c| [level(c, masks[0]), level(c, masks[1]), level(c, masks[2]), (c >> 24) as u8]),
                    };
                    let Some(own) = own else { break };
                    put(x, row, own);
                }
            }
        }
        // JPEG and PNG inside a bitmap are for printers.
        _ => return Some(Err(NotDrawn)),
    }
    Some(Ok(Bitmap { width, height, upward, pixels }))
}

impl Bitmap {
    /// The part of `width` by `height` pixels at `x`, `y` from the top left as a PNG in a `data:` address.
    pub fn address(&self, (x, y, width, height): (usize, usize, usize, usize), over: Over) -> Drawn<String> {
        let (width, height) = (width.min(self.width.saturating_sub(x)), height.min(self.height.saturating_sub(y)));
        let size = |size: usize| u32::try_from(size).map_err(|_| NotDrawn);
        let mut out = tiny_skia::Pixmap::new(size(width)?, size(height)?).ok_or(NotDrawn)?;
        for (row, line) in out.pixels_mut().chunks_exact_mut(width).enumerate() {
            let from = (y + row) * self.width + x;
            for (pixel, own) in line.iter_mut().zip(&self.pixels[from..from + width]) {
                let [r, g, b, a] = *own;
                // A pixmap holds colors already multiplied by how solid they are.
                let [r, g, b, a] = match over {
                    Over::Copy => [r, g, b, 255],
                    Over::Inverted => [!r, !g, !b, 255],
                    Over::And => {
                        let least = r.min(g).min(b);
                        [r - least, g - least, b - least, 255 - least]
                    }
                    Over::Or => [r, g, b, r.max(g).max(b)],
                    Over::Alpha(all) => {
                        // The file has them multiplied by its own transparency.
                        let by = |value: u8| (u16::from(value) * u16::from(all) / 255) as u8;
                        [by(r.min(a)), by(g.min(a)), by(b.min(a)), by(a)]
                    }
                    Over::Without(left_out) if left_out == [r, g, b] => [0; 4],
                    Over::Without(_) => [r, g, b, 255],
                };
                *pixel = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a).ok_or(NotDrawn)?;
            }
        }
        let png = out.encode_png().map_err(|_| NotDrawn)?;
        Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
    }
}
