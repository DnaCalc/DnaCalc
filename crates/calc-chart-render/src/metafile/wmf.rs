//! Windows' first metafiles (MS-WMF): records of 16-bit numbers, with what a call is given in the opposite order.

use super::bitmap::{self, Over};
use super::canvas::{Arc, Brush, Canvas, Font, Object, Pen, Point};
use super::emf::{mix, over, paint};
use super::{Bytes, Drawn, Limits, NotDrawn};

/// The bytes of a text in a font of `charset`. A font with signs of its own has them at the bytes' own places.
pub(super) fn letters(bytes: &[u8], charset: u8, face: &str) -> String {
    let encoding = match charset {
        _ if face.eq_ignore_ascii_case("Symbol") || face.eq_ignore_ascii_case("MT Extra") => None,
        2 => None,
        128 => Some(encoding_rs::SHIFT_JIS),
        129 | 130 => Some(encoding_rs::EUC_KR),
        134 => Some(encoding_rs::GBK),
        136 => Some(encoding_rs::BIG5),
        161 => Some(encoding_rs::WINDOWS_1253),
        162 => Some(encoding_rs::WINDOWS_1254),
        163 => Some(encoding_rs::WINDOWS_1258),
        177 => Some(encoding_rs::WINDOWS_1255),
        178 => Some(encoding_rs::WINDOWS_1256),
        186 => Some(encoding_rs::WINDOWS_1257),
        204 => Some(encoding_rs::WINDOWS_1251),
        222 => Some(encoding_rs::WINDOWS_874),
        238 => Some(encoding_rs::WINDOWS_1250),
        _ => Some(encoding_rs::WINDOWS_1252),
    };
    match encoding {
        Some(encoding) => encoding.decode_without_bom_handling(bytes).0.into_owned(),
        None => bytes.iter().copied().map(char::from).collect(),
    }
}

const PLACEABLE: [u8; 4] = [0xD7, 0xCD, 0xC6, 0x9A];

pub(super) fn draw(bytes: &[u8]) -> Drawn<Canvas> {
    let placeable = bytes.starts_with(&PLACEABLE);
    let file = Bytes(bytes.get(if placeable { 22 } else { 0 }..).ok_or(NotDrawn)?);
    // The box and its units to the inch from the header that Aldus gave the format.
    let header = Bytes(bytes);
    let own_box = placeable.then(|| Some([header.i16(6)?, header.i16(8)?, header.i16(10)?, header.i16(12)?])).flatten().filter(|[l, t, r, b]| l != r && t != b);
    let per_inch = placeable.then(|| header.u16(14)).flatten().filter(|per| *per > 0).map(f64::from);
    let window = window(file);
    let [left, top, width, height] = match (window, own_box) {
        (Some(window), _) => window,
        (None, Some([l, t, r, b])) => [l, t, r - l, b - t],
        (None, None) => return Err(NotDrawn),
    };
    let (wide, high) = (width.abs(), height.abs());
    let hair = per_inch.map_or(wide.max(high) / 600., |per| per / 96.);
    let size = own_box.zip(per_inch).map(|([l, t, r, b], per)| ((r - l).abs() / per * 96., (b - t).abs() / per * 96.));
    let mut canvas = Canvas::new([0., 0., wide, high], (1., 1.), hair, size);
    // Whoever plays the file gives the window its place: here a box of its own size.
    canvas.state.mode = 8;
    canvas.state.window = [left, top, width, height];
    canvas.state.view = [0., 0., wide, high];
    if let Some([l, t, r, b]) = own_box {
        let ((l, t), (r, b)) = (canvas.map().at((l, t)), canvas.map().at((r, b)));
        canvas.frame = [l.min(r), t.min(b), (r - l).abs(), (b - t).abs()];
    }

    let mut objects: Vec<Option<Object>> = Vec::new();
    let mut at = 18;
    for _ in 0..Limits::RECORDS {
        let Some((kind, data, next)) = next(file, at) else { return Ok(canvas) };
        if let Some(done) = record(&mut canvas, &mut objects, kind, data) {
            done?;
        }
        at = next;
    }
    Err(NotDrawn)
}

/// The record at `at` and the place of the one behind it, `None` at the end or at a damaged place.
fn next(file: Bytes<'_>, at: usize) -> Option<(u16, Bytes<'_>, usize)> {
    let size = file.size(at)?.checked_mul(2)?;
    let kind = file.u16(at.checked_add(4)?)?;
    let data = file.part(at, size).filter(|_| kind != 0)?.get(6..)?;
    Some((kind, Bytes(data), at + size))
}

/// The first window that the file sets, before it draws.
fn window(file: Bytes<'_>) -> Option<[f64; 4]> {
    let (mut origin, mut extent) = ((0., 0.), None);
    let mut at = 18;
    for _ in 0..64 {
        let Some((kind, data, next)) = next(file, at) else { break };
        match kind {
            0x020B => origin = (data.i16(2)?, data.i16(0)?),
            0x020C if extent.is_none() => extent = Some((data.i16(2)?, data.i16(0)?)),
            _ => {}
        }
        at = next;
        if extent.is_some() && kind != 0x020C && kind != 0x020B {
            break;
        }
    }
    extent.filter(|(w, h)| *w != 0. && *h != 0.).map(|(w, h)| [origin.0, origin.1, w, h])
}

/// `None` when the record ends before what it needs.
fn record(canvas: &mut Canvas, objects: &mut Vec<Option<Object>>, kind: u16, data: Bytes<'_>) -> Option<Drawn> {
    let point = |at: usize| Some((data.i16(at + 2)?, data.i16(at)?));
    // Bottom, right, top, left.
    let corners = |at: usize| Some([data.i16(at + 6)?, data.i16(at + 4)?, data.i16(at + 2)?, data.i16(at)?]);
    let points = |at: usize, count: usize| -> Option<Vec<Point>> {
        let part = Bytes(data.part(at, count.checked_mul(4)?)?);
        (0..count).map(|i| Some((part.i16(i * 4)?, part.i16(i * 4 + 2)?))).collect()
    };
    // A new object takes the first free place.
    let keep = |objects: &mut Vec<Option<Object>>, object: Object| -> Option<Drawn> {
        match objects.iter().position(Option::is_none) {
            Some(place) => objects[place] = Some(object),
            None if objects.len() >= Limits::OBJECTS => return Some(Err(NotDrawn)),
            None => objects.push(Some(object)),
        }
        Some(Ok(()))
    };
    let read = |canvas: &mut Canvas, at: usize| Some(bitmap::read(data.from(at)?, None, &mut canvas.pixels_left));
    let state = &mut canvas.state;
    match kind {
        // The mapping and the place on the device belong to whoever plays the file; palettes and escapes leave no mark.
        0x0103 | 0x0107 | 0x020A | 0x020D | 0x020E | 0x0211 | 0x0412 | 0x0231 | 0x0234 | 0x0035 | 0x0436 | 0x0037 | 0x0139 | 0x0626 => {}
        0x0149 => return Some(if data.u16(0)? & 1 == 0 { Ok(()) } else { Err(NotDrawn) }),
        0x0201 => state.back_color = data.u32(0)?,
        0x0102 => state.back_opaque = data.u16(0)? != 1,
        0x0104 => return Some(mix(u32::from(data.u16(0)?))),
        0x0106 => state.winding = data.u16(0)? == 2,
        0x0108 => state.spacing = data.i16(0)?,
        0x0209 => state.text_color = data.u32(0)?,
        0x012E => state.align = u32::from(data.u16(0)?),
        0x020B => (state.window[0], state.window[1]) = point(0)?,
        0x020C => {
            let (width, height) = point(0)?;
            if width != 0. && height != 0. {
                (state.window[2], state.window[3]) = (width, height);
            }
        }
        0x020F => {
            let (x, y) = point(0)?;
            (state.window[0], state.window[1]) = (state.window[0] + x, state.window[1] + y);
        }
        0x0410 => {
            let scale = |over: f64, under: f64| if under == 0. || over == 0. { 1. } else { over / under };
            let by = (scale(data.i16(6)?, data.i16(4)?), scale(data.i16(2)?, data.i16(0)?));
            (state.window[2], state.window[3]) = (state.window[2] * by.0, state.window[3] * by.1);
        }
        0x001E => return Some(canvas.save()),
        0x0127 => canvas.restore(data.i16(0)?),

        0x02FA => return keep(objects, Object::Pen(Pen { style: u32::from(data.u16(0)?), width: data.i16(2)?, color: data.u32(6)? })),
        0x02FC => {
            let color = data.u32(2)?;
            let brush = match data.u16(0)? {
                0 => Brush::Solid(color),
                1 => Brush::None,
                2 => Brush::Hatch(u32::from(data.u16(6)?), color),
                _ => return Some(Err(NotDrawn)),
            };
            return keep(objects, Object::Brush(brush));
        }
        0x02FB => {
            let byte = |at: usize| data.0.get(at).copied();
            let face: Vec<u8> = data.from(18)?.iter().copied().take(32).take_while(|byte| *byte != 0).collect();
            return keep(objects, Object::Font(Font {
                height: data.i16(0)?,
                angle: data.i16(4)?,
                weight: u32::from(data.u16(8)?),
                italic: byte(10)? != 0,
                underline: byte(11)? != 0,
                strike: byte(12)? != 0,
                charset: byte(13)?,
                face: letters(&face, if byte(13)? == 2 { 0 } else { byte(13)? }, ""),
            }));
        }
        0x0142 => {
            let bitmap = match read(canvas, 4)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            return match canvas.pattern(&bitmap) {
                Ok(brush) => keep(objects, Object::Brush(brush)),
                Err(not) => Some(Err(not)),
            };
        }
        0x00F7 | 0x06FF => return keep(objects, Object::Other),
        0x012D => {
            if let Some(Some(object)) = objects.get(usize::from(data.u16(0)?)) {
                canvas.select(object);
            }
        }
        0x01F0 => {
            if let Some(place) = objects.get_mut(usize::from(data.u16(0)?)) {
                *place = None;
            }
        }

        0x0415 => return Some(canvas.clip_box(corners(0)?, false)),
        0x0416 => return Some(canvas.clip_box(corners(0)?, true)),

        0x0214 => canvas.move_to(point(0)?),
        0x0213 => return Some(canvas.onward(&[point(0)?], false)),
        0x0324 => return Some(canvas.polygons(&[&points(2, usize::from(data.u16(0)?))?])),
        0x0325 => return Some(canvas.lines(&points(2, usize::from(data.u16(0)?))?, false)),
        0x0538 => {
            let count = usize::from(data.u16(0)?);
            let mut from = 2 + count * 2;
            let mut parts = Vec::with_capacity(count);
            for i in 0..count {
                let own = usize::from(data.u16(2 + i * 2)?);
                parts.push(points(from, own)?);
                from += own * 4;
            }
            return Some(canvas.polygons(&parts.iter().map(Vec::as_slice).collect::<Vec<_>>()));
        }
        0x041F => {
            let ((x, y), color) = (point(4)?, data.u32(0)?);
            let hair = canvas.hair;
            return Some(canvas.fill_box([x, y, x + hair, y + hair], color));
        }
        0x0418 => return Some(canvas.ellipse(corners(0)?)),
        0x041B => return Some(canvas.rectangle(corners(0)?)),
        0x061C => return Some(canvas.round_box(corners(4)?, data.i16(2)?, data.i16(0)?)),
        0x0817 | 0x081A | 0x0830 => {
            let kind = match kind {
                0x0817 => Arc::Open,
                0x081A => Arc::Pie,
                _ => Arc::Chord,
            };
            return Some(canvas.arc(corners(8)?, point(4)?, point(0)?, kind));
        }

        0x061D => {
            let ((width, height), (x, y)) = (point(4)?, point(8)?);
            return Some(paint(canvas, data.u32(0)?, [x, y, x + width, y + height]));
        }
        // A picture: its operation, then its part, its place and the bitmap.
        0x0940 | 0x0B41 | 0x0F43 => {
            let operation = data.u32(0)?;
            let ((width, height), (x, y), (left, top), (wide, high), start) = match kind {
                0x0940 if data.0.len() < 24 => {
                    // Without a bitmap there is a number that means nothing.
                    let ((width, height), (x, y)) = (point(10)?, point(14)?);
                    return Some(paint(canvas, operation, [x, y, x + width, y + height]));
                }
                0x0940 => (point(8)?, point(12)?, point(4)?, point(8)?, 16),
                0x0B41 if data.0.len() < 28 => {
                    let ((width, height), (x, y)) = (point(14)?, point(18)?);
                    return Some(paint(canvas, operation, [x, y, x + width, y + height]));
                }
                0x0B41 => (point(12)?, point(16)?, point(8)?, point(4)?, 20),
                _ => (point(14)?, point(18)?, point(10)?, point(6)?, 22),
            };
            let Some(over) = over(operation) else { return Some(paint(canvas, operation, [x, y, x + width, y + height])) };
            let bitmap = match read(canvas, start)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            let top = if kind == 0x0F43 && bitmap.upward { bitmap.height as f64 - top - high } else { top };
            return Some(canvas.picture(&bitmap, [left, top, wide, high], [x, y, width, height], over));
        }
        0x0D33 => {
            // Rows of it from the first on, all at once.
            let (rows, first) = (data.i16(2)?, data.u16(4)?);
            let ((left, below), (wide, high), (x, y)) = (point(6)?, point(10)?, point(14)?);
            if first != 0 || rows < high {
                return Some(Err(NotDrawn));
            }
            let bitmap = match read(canvas, 18)? {
                Ok(bitmap) => bitmap,
                Err(not) => return Some(Err(not)),
            };
            let top = if bitmap.upward { bitmap.height as f64 - below - high } else { below };
            return Some(canvas.picture(&bitmap, [left, top, wide, high], [x, y, wide * canvas.hair, high * canvas.hair], Over::Copy));
        }

        0x0521 => {
            let count = usize::from(data.u16(0)?);
            let font = canvas.font();
            let text = letters(data.part(2, count)?, font.0, &font.1);
            return Some(canvas.text(point(2 + count.next_multiple_of(2))?, &text, None, None, None));
        }
        0x0A32 => {
            let (count, options) = (usize::from(data.u16(4)?), data.u16(6)?);
            if options & 0x10 != 0 {
                return Some(Err(NotDrawn));
            }
            let boxed = options & 6 != 0;
            let own = if boxed { Some([data.i16(8)?, data.i16(10)?, data.i16(12)?, data.i16(14)?]) } else { None };
            let from = if boxed { 16 } else { 8 };
            let font = canvas.font();
            let text = letters(data.part(from, count)?, font.0, &font.1);
            let widths = data.part(from + count.next_multiple_of(2), count * 2).filter(|_| count > 0 && text.encode_utf16().count() == count);
            let advances: Option<Vec<f64>> = widths.and_then(|part| (0..count).map(|i| Bytes(part).i16(i * 2)).collect());
            return Some(canvas.text(point(0)?, &text, advances.as_deref(), own.filter(|_| options & 2 != 0), own.filter(|_| options & 4 != 0)));
        }
        _ => return Some(Err(NotDrawn)),
    }
    Some(Ok(()))
}
