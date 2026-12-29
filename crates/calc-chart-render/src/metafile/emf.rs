//! Enhanced metafiles (MS-EMF): a list of records, each with its number and its size.

use super::bitmap::{self, Over};
use super::canvas::{Arc, Brush, Canvas, Font, Map, Object, Pen, Point};
use super::{Bytes, Drawn, Limits, NotDrawn};
use std::collections::BTreeMap;

struct Record<'a> {
    kind: u32,
    data: Bytes<'a>,
}

impl<'a> Record<'a> {
    fn point(&self, at: usize) -> Option<Point> {
        Some((self.data.i32(at)?, self.data.i32(at + 4)?))
    }
    fn corners(&self, at: usize) -> Option<[f64; 4]> {
        let ((l, t), (r, b)) = (self.point(at)?, self.point(at + 8)?);
        Some([l, t, r, b])
    }
    /// `count` points from `at` on, of two or four bytes a number.
    fn points(&self, at: usize, count: usize, short: bool) -> Option<Vec<Point>> {
        let size = if short { 4 } else { 8 };
        let part = Bytes(self.data.part(at, count.checked_mul(size)?)?);
        (0..count).map(|i| if short { Some((part.i16(i * 4)?, part.i16(i * 4 + 2)?)) } else { Some((part.i32(i * 8)?, part.i32(i * 8 + 4)?)) }).collect()
    }
    fn map(&self, at: usize) -> Option<Map> {
        let mut own = [0.; 6];
        for (i, value) in own.iter_mut().enumerate() {
            *value = self.data.f32(at + i * 4)?;
        }
        Some(Map(own))
    }
    /// The boxes of a region (`RGNDATA`) at `at`.
    fn region(&self, at: usize, size: usize) -> Option<Vec<[f64; 4]>> {
        let data = Bytes(self.data.part(at, size)?);
        let (header, count) = (data.size(0)?, data.size(8)?);
        let boxes = Bytes(data.part(header, count.checked_mul(16)?)?);
        (0..count).map(|i| Some([boxes.i32(i * 16)?, boxes.i32(i * 16 + 4)?, boxes.i32(i * 16 + 8)?, boxes.i32(i * 16 + 12)?])).collect()
    }
    /// A bitmap whose header and pixels are named by the four numbers at `at`.
    fn bitmap(&self, at: usize, left: &mut usize) -> Option<Drawn<bitmap::Bitmap>> {
        let part = |at: usize| self.data.part(self.data.size(at)?, self.data.size(at + 4)?);
        let (header, bits) = (part(at)?, part(at + 8)?);
        Some(bitmap::read(header, Some(bits), left))
    }
    fn face(&self, at: usize) -> Option<String> {
        let units: Vec<u16> = self.data.part(at, 64)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|unit| *unit != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// How a raster operation of a picture puts it over what is there; `None` for one that is not drawn.
pub(super) fn over(operation: u32) -> Option<Over> {
    Some(match operation {
        0x00CC_0020 => Over::Copy,
        0x0033_0008 => Over::Inverted,
        0x0088_00C6 => Over::And,
        0x00EE_0086 => Over::Or,
        _ => return None,
    })
}

/// A raster operation without a picture.
pub(super) fn paint(canvas: &mut Canvas, operation: u32, corners: [f64; 4]) -> Drawn {
    match operation {
        0x00F0_0021 => canvas.paint_box(corners),
        0x0000_0042 => canvas.fill_box(corners, 0),
        0x00FF_0062 => canvas.fill_box(corners, 0x00FF_FFFF),
        // Leaves what is there.
        0x00AA_0029 => Ok(()),
        _ => Err(NotDrawn),
    }
}

/// How lines mix with what is there (`SetROP2`): over it, or, on paper nearly the same, the darker of both.
pub(super) fn mix(mode: u32) -> Drawn {
    if matches!(mode, 9 | 13) { Ok(()) } else { Err(NotDrawn) }
}

pub(super) fn draw(bytes: &[u8]) -> Drawn<Canvas> {
    let file = Bytes(bytes);
    let mut canvas = start(file).ok_or(NotDrawn)?;
    let mut objects = BTreeMap::new();
    let mut at = 0;
    for _ in 0..Limits::RECORDS {
        let (Some(kind), Some(size)) = (file.u32(at), file.size(at + 4)) else { return Ok(canvas) };
        // The end, or a damaged place: what stands before it is the picture.
        let Some(data) = file.part(at, size).filter(|_| kind != 14 && size >= 8) else { return Ok(canvas) };
        // Lines and texts longer than a whole drawing may be; only pictures and comments are large.
        if size > Limits::DRAWING && !matches!(kind, 70 | 76..=81 | 93 | 94 | 114 | 116) {
            return Err(NotDrawn);
        }
        // A record that is cut short does nothing.
        if let Some(done) = record(&mut canvas, &mut objects, &Record { kind, data: Bytes(data) }) {
            done?;
        }
        at += size;
    }
    Err(NotDrawn)
}

fn start(file: Bytes<'_>) -> Option<Canvas> {
    let frame = [file.i32(24)?, file.i32(28)?, file.i32(32)?, file.i32(36)?];
    let device = (file.i32(72)?, file.i32(76)?);
    // The screen's size, in thousandths of a millimetre where the header has room for it.
    let fine = file.size(4)? >= 108;
    let screen = if fine { (file.i32(100)? / 1000., file.i32(104)? / 1000.) } else { (0., 0.) };
    let screen = if screen.0 > 0. && screen.1 > 0. { screen } else { (file.i32(80)?, file.i32(84)?) };
    let per_mm = (device.0 / screen.0, device.1 / screen.1);
    if !(per_mm.0.is_finite() && per_mm.1.is_finite() && per_mm.0 > 0. && per_mm.1 > 0.) {
        return None;
    }
    let mut own = [frame[0] / 100. * per_mm.0, frame[1] / 100. * per_mm.1, (frame[2] - frame[0]) / 100. * per_mm.0, (frame[3] - frame[1]) / 100. * per_mm.1];
    let size = ((frame[2] - frame[0]) / 2540. * 96., (frame[3] - frame[1]) / 2540. * 96.);
    if !(own[2] > 0. && own[3] > 0.) {
        // Without a frame, the box of what is drawn.
        let bounds = [file.i32(8)?, file.i32(12)?, file.i32(16)?, file.i32(20)?];
        own = [bounds[0], bounds[1], bounds[2] - bounds[0] + 1., bounds[3] - bounds[1] + 1.];
    }
    Some(Canvas::new(own, per_mm, 1., Some(size)))
}

/// `None` when the record ends before what it needs.
fn record(canvas: &mut Canvas, objects: &mut BTreeMap<u32, Object>, record: &Record<'_>) -> Option<Drawn> {
    let data = record.data;
    let keep = |objects: &mut BTreeMap<u32, Object>, object: Object| -> Option<Drawn> {
        if objects.len() >= Limits::OBJECTS {
            return Some(Err(NotDrawn));
        }
        objects.insert(data.u32(8)?, object);
        Some(Ok(()))
    };
    let state = &mut canvas.state;
    match record.kind {
        // Pictures' settings, palettes and color management, and others that leave no mark.
        1 | 13 | 16 | 21 | 23 | 28 | 48 | 50..=52 | 58 | 98..=101 | 104 | 109..=113 | 121 | 122 => {}
        9 => (state.window[2], state.window[3]) = record.point(8)?,
        10 => (state.window[0], state.window[1]) = record.point(8)?,
        11 => (state.view[2], state.view[3]) = record.point(8)?,
        12 => (state.view[0], state.view[1]) = record.point(8)?,
        17 => state.mode = data.u32(8)?,
        18 => state.back_opaque = data.u32(8)? != 1,
        19 => state.winding = data.u32(8)? == 2,
        20 => return Some(mix(data.u32(8)?)),
        22 => state.align = data.u32(8)?,
        24 => state.text_color = data.u32(8)?,
        25 => state.back_color = data.u32(8)?,
        31 | 32 => {
            let scale = |over: f64, under: f64| if under == 0. { 1. } else { over / under };
            let by = (scale(data.i32(8)?, data.i32(12)?), scale(data.i32(16)?, data.i32(20)?));
            let extent = if record.kind == 31 { &mut state.view } else { &mut state.window };
            (extent[2], extent[3]) = (extent[2] * by.0, extent[3] * by.1);
        }
        33 => return Some(canvas.save()),
        34 => canvas.restore(data.i32(8)?),
        35 => state.world = record.map(8)?,
        36 => {
            state.world = match data.u32(32)? {
                1 => Map::SAME,
                2 => record.map(8)?.then(state.world),
                3 => state.world.then(record.map(8)?),
                4 => record.map(8)?,
                _ => return Some(Err(NotDrawn)),
            }
        }
        57 => state.counter_clockwise = data.u32(8)? != 2,
        115 => return Some(if data.u32(8)? & 1 == 0 { Ok(()) } else { Err(NotDrawn) }),

        37 => {
            let index = data.u32(8)?;
            if index & 0x8000_0000 != 0 {
                canvas.select_stock(index & 0x7FFF_FFFF);
            } else if let Some(object) = objects.get(&index) {
                canvas.select(object);
            }
        }
        38 => return keep(objects, Object::Pen(Pen { style: data.u32(12)?, width: data.i32(16)?, color: data.u32(24)? })),
        95 => {
            let style = data.u32(28)?;
            // One that is not geometric is as thin as can be.
            let width = if style & 0x1_0000 != 0 { f64::from(data.u32(32)?) } else { 0. };
            let style = if data.u32(36)? == 1 { 5 } else { style };
            return keep(objects, Object::Pen(Pen { style, width, color: data.u32(40)? }));
        }
        39 => {
            let color = data.u32(16)?;
            let brush = match data.u32(12)? {
                0 => Brush::Solid(color),
                1 => Brush::None,
                2 => Brush::Hatch(data.u32(20)?, color),
                _ => return Some(Err(NotDrawn)),
            };
            return keep(objects, Object::Brush(brush));
        }
        // Two colors that the bitmap leaves open.
        93 | 94 if record.kind == 93 || data.u32(12)? == 2 => {
            let header = data.part(data.size(16)?, 40)?;
            let bits = data.part(data.size(24)?, data.size(28)?)?;
            return match bitmap::two_colors(header, bits) {
                Some(bitmap) => keep(objects, Object::Brush(Brush::TwoColors(bitmap.into()))),
                None => Some(Err(NotDrawn)),
            };
        }
        94 => {
            let bitmap = match record.bitmap(16, &mut canvas.pixels_left)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            return match canvas.pattern(&bitmap) {
                Ok(brush) => keep(objects, Object::Brush(brush)),
                Err(not) => Some(Err(not)),
            };
        }
        49 => return keep(objects, Object::Other),
        82 => {
            let byte = |at: usize| data.0.get(at).copied();
            return keep(objects, Object::Font(Font {
                height: data.i32(12)?,
                angle: data.i32(20)?,
                weight: data.u32(28)?,
                italic: byte(32)? != 0,
                underline: byte(33)? != 0,
                strike: byte(34)? != 0,
                charset: byte(35)?,
                face: record.face(40)?,
            }));
        }
        40 => {
            objects.remove(&data.u32(8)?);
        }

        29 => return Some(canvas.clip_box(record.corners(8)?, false)),
        30 => return Some(canvas.clip_box(record.corners(8)?, true)),
        67 => return Some(canvas.clip_path(data.u32(8)?)),
        75 => {
            let (size, mode) = (data.size(8)?, data.u32(12)?);
            if size == 0 && mode == 5 {
                canvas.clip_all();
            } else {
                let boxes = record.region(16, size)?;
                return Some(canvas.clip_region(mode, &boxes));
            }
        }

        59 => canvas.begin_path(),
        60 => canvas.end_path(),
        61 => canvas.close_figure(),
        62 => return Some(canvas.paint_path(true, false)),
        63 => return Some(canvas.paint_path(true, true)),
        64 => return Some(canvas.paint_path(false, true)),
        // Curves as lines: they stay curves here.
        65 => {}
        68 => canvas.abort_path(),

        27 => canvas.move_to(record.point(8)?),
        54 => return Some(canvas.onward(&[record.point(8)?], false)),
        2..=6 | 85..=89 => {
            let short = record.kind >= 85;
            let points = record.points(28, data.size(24)?, short)?;
            return Some(match if short { record.kind - 83 } else { record.kind } {
                2 => canvas.lines(&points, true),
                3 => canvas.polygons(&[&points]),
                4 => canvas.lines(&points, false),
                5 => canvas.onward(&points, true),
                _ => canvas.onward(&points, false),
            });
        }
        7 | 8 | 90 | 91 => {
            let (count, all) = (data.size(24)?, data.size(28)?);
            let counts = Bytes(data.part(32, count.checked_mul(4)?)?);
            let points = record.points(32 + count * 4, all, record.kind >= 90)?;
            let mut parts = Vec::with_capacity(count);
            let mut from = 0usize;
            for i in 0..count {
                let to = from.checked_add(counts.size(i * 4)?)?;
                parts.push(points.get(from..to)?);
                from = to;
            }
            if matches!(record.kind, 8 | 91) {
                return Some(canvas.polygons(&parts));
            }
            return Some(parts.into_iter().try_for_each(|line| canvas.lines(line, false)));
        }
        15 => {
            let ((x, y), color) = (record.point(8)?, data.u32(16)?);
            return Some(canvas.fill_box([x, y, x + 1., y + 1.], color));
        }
        42 => return Some(canvas.ellipse(record.corners(8)?)),
        43 => return Some(canvas.rectangle(record.corners(8)?)),
        44 => return Some(canvas.round_box(record.corners(8)?, data.i32(24)?, data.i32(28)?)),
        45 | 46 | 47 | 55 => {
            let kind = match record.kind {
                45 => Arc::Open,
                46 => Arc::Chord,
                47 => Arc::Pie,
                _ => Arc::Onward,
            };
            return Some(canvas.arc(record.corners(8)?, record.point(24)?, record.point(32)?, kind));
        }
        71 => {
            let boxes = record.region(32, data.size(24)?)?;
            return Some(canvas.paint_region(&boxes, objects.get(&data.u32(28)?)));
        }
        74 => {
            let boxes = record.region(28, data.size(24)?)?;
            return Some(canvas.paint_region(&boxes, None));
        }

        76 | 77 | 114 | 116 => {
            let ((x, y), (width, height)) = (record.point(24)?, record.point(32)?);
            let operation = data.u32(40)?;
            if data.u32(88)? == 0 {
                return Some(if record.kind < 100 { paint(canvas, operation, [x, y, x + width, y + height]) } else { Ok(()) });
            }
            let over = match record.kind {
                // Its own transparency, or one for all of it.
                114 if operation >> 24 & 1 == 1 => Over::Alpha((operation >> 16) as u8),
                114 if operation >> 16 & 255 == 255 => Over::Copy,
                114 => return Some(Err(NotDrawn)),
                116 => Over::Without([operation as u8, (operation >> 8) as u8, (operation >> 16) as u8]),
                _ => match over(operation) {
                    Some(over) => over,
                    None => return Some(paint(canvas, operation, [x, y, x + width, y + height])),
                },
            };
            let (left, top) = record.point(44)?;
            let (wide, high) = if record.kind == 76 { (width, height) } else { record.point(100)? };
            let bitmap = match record.bitmap(84, &mut canvas.pixels_left)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            return Some(canvas.picture(&bitmap, [left, top, wide, high], [x, y, width, height], over));
        }
        80 | 81 => {
            let ((x, y), (left, below), (wide, high)) = (record.point(24)?, record.point(32)?, record.point(40)?);
            let ((width, height), over) = if record.kind == 80 {
                // A part of the rows only.
                if data.u32(68)? != 0 || f64::from(data.u32(72)?) < high {
                    return Some(Err(NotDrawn));
                }
                ((wide, high), Over::Copy)
            } else {
                match over(data.u32(68)?) {
                    Some(over) => (record.point(72)?, over),
                    None => {
                        let (width, height) = record.point(72)?;
                        return Some(paint(canvas, data.u32(68)?, [x, y, x + width, y + height]));
                    }
                }
            };
            let bitmap = match record.bitmap(48, &mut canvas.pixels_left)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            // Counted from the bottom row where the rows are stored so.
            let top = if bitmap.upward { bitmap.height as f64 - below - high } else { below };
            return Some(canvas.picture(&bitmap, [left, top, wide, high], [x, y, width, height], over));
        }

        83 | 84 => {
            let (count, options) = (data.size(44)?, data.u32(52)?);
            // Numbers of the font's glyphs, not letters.
            if options & 0x10 != 0 {
                return Some(Err(NotDrawn));
            }
            let from = data.size(48)?;
            let (font, wide) = (canvas.font(), record.kind == 84);
            let text = if wide {
                let units: Vec<u16> = data.part(from, count.checked_mul(2)?)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&units)
            } else {
                super::wmf::letters(data.part(from, count)?, font.0, &font.1)
            };
            let corners = record.corners(56)?;
            let step = if options & 0x2000 != 0 { 8 } else { 4 };
            let advances: Option<Vec<f64>> = data.size(72).filter(|at| *at >= 76 && text.encode_utf16().count() == count)
                .and_then(|at| data.part(at, count.checked_mul(step)?))
                .and_then(|part| (0..count).map(|i| Bytes(part).i32(i * step)).collect());
            let (align, right_to_left) = (canvas.state.align, options & 0x80 != 0);
            canvas.state.align |= if right_to_left { 0x100 } else { 0 };
            let done = canvas.text(record.point(36)?, &text, advances.as_deref(), (options & 2 != 0).then_some(corners), (options & 4 != 0).then_some(corners));
            canvas.state.align = align;
            return Some(done);
        }
        // The newer format's records in comments: where nothing repeats them as these calls, they are the picture.
        70 => {
            if data.part(12, 4) == Some(b"EMF+") && data.u16(16) == Some(0x4001) && data.u16(18)? & 1 == 0 {
                return Some(Err(NotDrawn));
            }
        }
        // A drawing call that is not drawn here, or none that is known.
        _ => return Some(Err(NotDrawn)),
    }
    Some(Ok(()))
}
