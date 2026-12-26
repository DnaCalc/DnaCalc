//! Paints a drawing list with the processor.

use crate::list::{Color, DrawingList, Face, Item, Matrix, Rect, Text, blend_ellipse, blend_line, reach};
use crate::marks::GradientShape;
use resvg::tiny_skia::{
    self, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pattern, Pixmap, PixmapPaint, Point,
    PremultipliedColorU8, RadialGradient, Shader, SpreadMode, Transform,
};
use resvg::usvg;
use skrifa::{MetadataProvider, instance::{LocationRef, Size}, outline::{DrawSettings, OutlinePen}};
use std::collections::HashMap;

/// The page in the size the list was made for, on white paper.
pub fn draw(list: &DrawingList) -> Result<Pixmap, String> {
    let mut pixmap = pixels(list.width.round(), list.height.round())
        .ok_or_else(|| format!("A page of {} by {} pixels cannot be drawn.", list.width, list.height))?;
    pixmap.fill(tiny_skia::Color::WHITE);
    let mut outlines = HashMap::new();
    for item in &list.items {
        match item {
            Item::Fill { rect, color } => fill(&mut pixmap, *rect, *color, Transform::identity()),
            Item::Dashes { rect, down, dashes, phase, color } => {
                for dash in dash(*rect, *down, dashes, *phase) {
                    fill(&mut pixmap, dash, *color, Transform::identity());
                }
            }
            Item::Dots { rect, tile, dot, origin, ink, paper } => {
                if let Some(paper) = paper {
                    fill(&mut pixmap, *rect, *paper, Transform::identity());
                }
                dots(&mut pixmap, *rect, tile, *dot, *origin, *ink);
            }
            Item::Blend { rect, shape, stops } => blend(&mut pixmap, *rect, *shape, stops),
            Item::Text(text) => write(&mut pixmap, text, &list.faces[text.face], &mut outlines),
            Item::Art { tree, place, clip, gray } => {
                let reach = reach(tree, *place, *clip);
                if let Some((part, x, y)) = art(tree, *place, reach, *gray, 1.) {
                    pixmap.draw_pixmap(x, y, part.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                }
            }
        }
    }
    Ok(pixmap)
}

/// The most pixels one picture here holds, 256 MiB of them: more than four sheets of A0 at 96 dots an inch.
pub(crate) const MOST_PIXELS: f32 = (1 << 26) as f32;

fn pixels(width: f32, height: f32) -> Option<Pixmap> {
    (width * height <= MOST_PIXELS).then(|| Pixmap::new(width as u32, height as u32))?
}

/// The page as a PNG file.
pub fn png(list: &DrawingList) -> Result<Vec<u8>, String> {
    draw(list)?.encode_png().map_err(|error| error.to_string())
}

fn solid(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint
}

fn fill(pixmap: &mut Pixmap, rect: Rect, color: Color, place: Transform) {
    if let Some(rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h) {
        pixmap.fill_rect(rect, &solid(color), place, None);
    }
}

/// The drawn lengths of a dashed line.
fn dash(rect: Rect, down: bool, dashes: &[f32], phase: f32) -> Vec<Rect> {
    let (start, end) = if down { (rect.y, rect.bottom()) } else { (rect.x, rect.right()) };
    let mut out = Vec::new();
    let period = dashes.iter().sum::<f32>();
    if !(period > 0. && dashes.iter().all(|length| *length >= 0.) && start.is_finite() && end.is_finite() && phase.is_finite()) {
        return out;
    }
    // Twice, for an odd number of lengths.
    let mut at = start - phase % (2. * period);
    // No page has room for more dashes than this.
    for (index, length) in dashes.iter().cycle().enumerate().take(1 << 20) {
        if at >= end {
            break;
        }
        let (from, to) = (at.max(start), (at + length).min(end));
        at += length;
        // An odd number of lengths swaps drawn and blank at each repeat, as in PDF.
        if index % 2 == 0 && to > from {
            out.push(if down { Rect { y: from, h: to - from, ..rect } } else { Rect { x: from, w: to - from, ..rect } });
        }
    }
    out
}

fn dots(pixmap: &mut Pixmap, rect: Rect, tile: &[&str], dot: f32, origin: (f32, f32), ink: Color) {
    let (columns, rows) = (tile.first().map_or(0, |row| row.len()) as u32, tile.len() as u32);
    let (Some(mut one), Some(rect)) = (Pixmap::new(columns, rows), tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h)) else { return };
    let ink = PremultipliedColorU8::from_rgba(ink[0], ink[1], ink[2], 255);
    for (pixel, byte) in one.pixels_mut().iter_mut().zip(tile.iter().flat_map(|row| row.bytes())) {
        if let (b'#', Some(ink)) = (byte, ink) {
            *pixel = ink;
        }
    }
    let place = Transform::from_row(dot, 0., 0., dot, origin.0, origin.1);
    let shader = Pattern::new(one.as_ref(), SpreadMode::Repeat, FilterQuality::Nearest, 1., place);
    pixmap.fill_rect(rect, &Paint { shader, anti_alias: false, ..Paint::default() }, Transform::identity(), None);
}

fn blend(pixmap: &mut Pixmap, rect: Rect, shape: GradientShape, stops: &[(f32, Color)]) {
    let stops = stops.iter().map(|&(at, [r, g, b])| GradientStop::new(at, tiny_skia::Color::from_rgba8(r, g, b, 255))).collect();
    let shader: Option<Shader<'_>> = match shape {
        GradientShape::Linear { degrees } => {
            let [x0, y0, x1, y1] = blend_line(rect, degrees);
            LinearGradient::new(Point::from_xy(x0, y0), Point::from_xy(x1, y1), stops, SpreadMode::Pad, Transform::identity())
        }
        GradientShape::Path { left, top } => {
            let [x, y, across, down] = blend_ellipse(rect, left, top);
            let place = Transform::from_row(across, 0., 0., down, x, y);
            RadialGradient::new(Point::zero(), 0., Point::zero(), 1., stops, SpreadMode::Pad, place)
        }
    };
    if let (Some(shader), Some(rect)) = (shader, tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h)) {
        pixmap.fill_rect(rect, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
    }
}

struct Pen(PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, -y1, x, -y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, -y1, x2, -y2, x, -y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

/// The outline of a character in the units of its face, downwards. `None` for a blank.
fn outline(face: &Face, glyph: u32) -> Option<Path> {
    let font = skrifa::FontRef::from_index(&face.data, face.index).ok()?;
    let mut pen = Pen(PathBuilder::new());
    font.outline_glyphs().get(glyph.into())?.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
    pen.0.finish()
}

fn write(pixmap: &mut Pixmap, text: &Text, face: &Face, outlines: &mut HashMap<(usize, u32), Option<Path>>) {
    let turn = text.turn.map_or(Transform::identity(), |[a, b, c, d, e, f]| Transform::from_row(a, b, c, d, e, f));
    let mut on = |pixmap: &mut Pixmap, place: Transform| {
        let paint = solid(text.color);
        let unit = text.size / face.units_per_em;
        for glyph in &text.glyphs {
            if let Some(path) = outlines.entry((text.face, glyph.id)).or_insert_with(|| outline(face, glyph.id)) {
                let place = place.pre_concat(Transform::from_row(unit, 0., 0., unit, text.at.0 + glyph.x, text.at.1 + glyph.y));
                pixmap.fill_path(path, &paint, FillRule::Winding, place, None);
            }
        }
        for rule in &text.rules {
            fill(pixmap, rule.moved(text.at), text.color, place);
        }
    };
    match text.clip {
        Some(clip) if text.turn.is_some() || !clip.contains(text.extent()) => {
            // A turned text is drawn in the whole of its clip, a level one where it stands.
            let clip = if text.turn.is_some() { clip } else { clip.meet(text.extent()) };
            let page = Rect { x: 0., y: 0., w: pixmap.width() as f32, h: pixmap.height() as f32 };
            let Some((mut part, x, y)) = sheet(clip.meet(page), 1.) else { return };
            on(&mut part, Transform::from_translate(-x as f32, -y as f32).pre_concat(turn));
            pixmap.draw_pixmap(x, y, part.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        _ => on(pixmap, turn),
    }
}

/// An empty picture for `rect` at `scale`, and where its corner goes.
fn sheet(rect: Rect, scale: f32) -> Option<(Pixmap, i32, i32)> {
    let (x0, y0) = ((rect.x * scale).round(), (rect.y * scale).round());
    let (x1, y1) = ((rect.right() * scale).round(), (rect.bottom() * scale).round());
    Some((pixels(x1 - x0, y1 - y0)?, x0 as i32, y0 as i32))
}

/// The part of a drawing in `rect` at `scale`, and where its corner goes.
pub(crate) fn art(tree: &usvg::Tree, [a, b, c, d, e, f]: Matrix, rect: Rect, gray: bool, scale: f32) -> Option<(Pixmap, i32, i32)> {
    let (mut part, x, y) = sheet(rect, scale)?;
    let place = Transform::from_row(a, b, c, d, e, f).post_scale(scale, scale).post_translate(-x as f32, -y as f32);
    resvg::render(tree, place, &mut part.as_mut());
    if gray {
        for pixel in part.pixels_mut() {
            let shade = shade(pixel.red(), pixel.green(), pixel.blue()).min(pixel.alpha());
            *pixel = PremultipliedColorU8::from_rgba(shade, shade, shade, pixel.alpha()).unwrap_or(*pixel);
        }
    }
    Some((part, x, y))
}

/// The gray that a colour prints as in black and white.
pub(crate) fn shade(red: u8, green: u8, blue: u8) -> u8 {
    (0.2126 * f64::from(red) + 0.7152 * f64::from(green) + 0.0722 * f64::from(blue)).round() as u8
}
