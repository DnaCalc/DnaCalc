//! Characters drawn from a font file: the font's hints run by skrifa, then six samples across each pixel and one sample
//! row per pixel, as Windows' classic text has them.
//!
//! Compared with Windows' own Calibri at five heights: the same pixel rows and the same weight in all 535 characters, and
//! 530 within two of the six samples. Windows also hints sideways in sixths of a pixel, which skrifa does not.
//! The widths are Windows' own in every character of Calibri, Arial and Segoe UI that was compared.

use crate::{Glyph, Line, Set, Wanted};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, HintingInstance, HintingOptions, OutlinePen, SmoothMode, Target},
};

/// The outline as straight lines, with y upwards.
#[derive(Default)]
struct Lines {
    all: Vec<[(f32, f32); 2]>,
    start: (f32, f32),
    at: (f32, f32),
}

impl Lines {
    fn curve(&mut self, point: impl Fn(f32, f32) -> (f32, f32)) {
        for i in 1..=16 {
            let t = i as f32 / 16.;
            let (x, y) = point(t, 1. - t);
            self.line_to(x, y);
        }
    }
}

impl OutlinePen for Lines {
    fn move_to(&mut self, x: f32, y: f32) {
        (self.start, self.at) = ((x, y), (x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.all.push([self.at, (x, y)]);
        self.at = (x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let from = self.at;
        self.curve(|t, u| (u * u * from.0 + 2. * u * t * cx + t * t * x, u * u * from.1 + 2. * u * t * cy + t * t * y));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let from = self.at;
        self.curve(|t, u| {
            let [k0, k1, k2, k3] = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
            (k0 * from.0 + k1 * ax + k2 * bx + k3 * x, k0 * from.1 + k1 * ay + k2 * by + k3 * y)
        });
    }

    fn close(&mut self) {
        if self.at != self.start {
            self.line_to(self.start.0, self.start.1);
        }
    }
}

/// The spans inside the outline along one row.
fn spans(lines: &Lines, y: f32) -> Vec<(f32, f32)> {
    let mut cuts: Vec<(f32, i32)> = lines.all.iter().filter(|[a, b]| (a.1 <= y) != (b.1 <= y)).map(|&[a, b]| {
        (a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0), if b.1 > a.1 { 1 } else { -1 })
    }).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut wind, mut from) = (Vec::new(), 0, 0.);
    for (x, turn) in cuts {
        if wind == 0 {
            from = x;
        }
        wind += turn;
        if wind == 0 {
            out.push((from, x));
        }
    }
    out
}

fn sample(lines: &Lines, advance: i32) -> Glyph {
    let (x0, x1, y0, y1) = lines.all.iter().flatten().fold(
        (f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
    if lines.all.is_empty() {
        return Glyph { advance: advance as i16, ..Glyph::default() };
    }
    let most = f32::from(crate::set::MOST) - 2.;
    if !(x1.ceil() - x0.floor() <= most && y1.ceil() - y0.floor() <= most && x0.abs() < 32_000. && y1.abs() < 32_000.) {
        return Glyph { advance: advance as i16, ..Glyph::default() };
    }
    let (left, top) = (x0.floor() as i32 - 1, y1.ceil() as i32);
    let (width, height) = ((x1.ceil() as i32 + 1 - left) as usize, (top - y0.floor() as i32) as usize);
    let across = width * 6;
    let mut levels = Vec::with_capacity(width * height);
    for row in 0..height {
        let mut samples = vec![false; across];
        for (a, b) in spans(lines, top as f32 - row as f32 - 0.5) {
            let first = ((a - left as f32) * 6. - 0.5).ceil().max(0.) as usize;
            let end = (((b - left as f32) * 6. - 0.5).floor() + 1.).max(0.) as usize;
            samples.iter_mut().take(end).skip(first).for_each(|sample| *sample = true);
        }
        // A colour's window is a whole pixel wide, and stands a third of a pixel from the next one's.
        levels.extend((0..width).map(|x| [0, 1, 2].map(|colour| {
            let from = (x * 6 + colour * 2) as isize - 2;
            (from..from + 6).filter(|&s| s >= 0 && samples.get(s as usize) == Some(&true)).count() as u8
        })));
    }
    Glyph::trimmed(left, -top, width, &levels, advance)
}

/// The characters of `wanted` that the font has, or why the file is no font.
pub fn draw(file: &[u8], index: u32, wanted: &Wanted) -> Result<Set, String> {
    let font = FontRef::from_index(file, index).map_err(|error| error.to_string())?;
    let (size, plain) = (Size::new(f32::from(wanted.pixels)), LocationRef::default());
    let outlines = font.outline_glyphs();
    let hints = |target| HintingInstance::new(&outlines, size, plain, HintingOptions { target, ..HintingOptions::default() }).ok();
    let smooth = hints(Target::Smooth { mode: SmoothMode::Lcd, symmetric_rendering: false, preserve_linear_metrics: false });
    // Excel's widths are those the hints give for characters without any smoothing.
    let sharp = hints(Target::Mono);
    let widths = font.glyph_metrics(size, plain);
    let trace = |id: GlyphId, hints: &Option<HintingInstance>| {
        let mut lines = Lines::default();
        let settings = match hints {
            Some(hints) => DrawSettings::hinted(hints, false),
            None => DrawSettings::unhinted(size, plain),
        };
        let adjusted = outlines.get(id)?.draw(settings, &mut lines).ok()?;
        Some((lines, adjusted.advance_width.or_else(|| widths.advance_width(id))?))
    };
    let glyphs = wanted.characters.iter().filter_map(|&c| {
        let id = font.charmap().map(c)?;
        let (lines, _) = trace(id, &smooth)?;
        let (_, advance) = trace(id, &sharp)?;
        Some((c, sample(&lines, advance.round() as i32)))
    }).collect();
    let metrics = font.metrics(size, plain);
    let line = |found: Option<skrifa::metrics::Decoration>, offset: f32| {
        let (top, thick) = found.map_or((offset, 0.05 * f32::from(wanted.pixels)), |line| (line.offset, line.thickness));
        Line { top: -top.round() as i16, thick: thick.round().max(1.) as u16 }
    };
    Ok(Set {
        contrast: 1200,
        underline: line(metrics.underline, -0.1 * f32::from(wanted.pixels)),
        strike: line(metrics.strikeout, 0.25 * f32::from(wanted.pixels)),
        glyphs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square from (1, 0) to (3, 2), three sixths of a pixel to the right.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_a_stroke_is_smoothed_sideways_only() {
        let mut lines = Lines::default();
        lines.move_to(1.5, 0.);
        lines.line_to(3.5, 0.);
        lines.line_to(3.5, 2.);
        lines.line_to(1.5, 2.);
        lines.close();
        let glyph = sample(&lines, 5);
        assert_eq!((glyph.left, glyph.top, glyph.width, glyph.height, glyph.advance), (1, -2, 3, 2, 5));
        assert_eq!(glyph.levels[..3], [[1, 3, 5], [6, 6, 6], [5, 3, 1]]);
        assert_eq!(glyph.levels[..3], glyph.levels[3..]);
        assert!(draw(b"no font", 0, &Wanted { family: String::new(), pixels: 9, bold: false, italic: false, characters: vec![], stand_in: false }).is_err());
    }
}
