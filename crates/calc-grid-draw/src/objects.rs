//! Charts, pictures, shapes and form controls on a printed region.

use crate::fonts::{Fonts, Line, Style};
use crate::list::{Color, Face, Item, Matrix, Rect};
use crate::sheet::Region;
use crate::text::{self, Look, Place};
use base64::Engine as _;
use calc_skin::{
    CellFace, DrawnShape, FormControlObject, ObjectFrame, ObjectRect, OpenNote, ShapeParagraph, ShapeParagraphRun, ShapeText, UnderlineStyle,
};
use resvg::usvg;
use std::sync::Arc;

/// `a` after `b`.
pub(crate) fn after(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn shift(x: f64, y: f64) -> Matrix {
    [1., 0., 0., 1., x as f32, y as f32]
}

/// A box `w` by `h` at (x, y), turned about its middle. Its own upper left corner is the origin.
fn boxed(x: f64, y: f64, w: f64, h: f64, degrees: f64) -> Matrix {
    if degrees.rem_euclid(360.) == 0. {
        return shift(x, y);
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turn = [cos as f32, sin as f32, -sin as f32, cos as f32, 0., 0.];
    after(shift(x + w / 2., y + h / 2.), after(turn, shift(-w / 2., -h / 2.)))
}

/// The drawing `svg` filling `rect`, which `outer` places on the page. `None` for one that does not read.
pub(crate) fn art(fonts: &Fonts, svg: &str, rect: Rect, outer: Option<Matrix>, clip: Rect, gray: bool) -> Option<Item> {
    let tree = usvg::Tree::from_str(svg, &fonts.svg()).ok()?;
    let size = tree.size();
    let own = [rect.w / size.width(), 0., 0., rect.h / size.height(), rect.x, rect.y];
    // A drawing ends at its own edge. One that `outer` turns sees to that itself, for a shape may stand out of its box.
    let clip = if outer.is_some() { clip } else { clip.meet(rect) };
    Some(Item::Art { tree: Arc::new(tree), place: outer.map_or(own, |outer| after(outer, own)), clip, gray })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `#RRGGBB`, the colours the host gives a shape's text.
fn hex(text: &str) -> Color {
    let part = |at: usize| text.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok()).unwrap_or(0);
    [part(1), part(3), part(5)]
}

/// The image of a `data:` URL that holds SVG.
/// An image that is an SVG document, in `place`.
pub(crate) fn picture(fonts: &Fonts, url: &str, place: Rect, clip: Rect, gray: bool) -> Option<Item> {
    art(fonts, &data(url)?, place, None, clip, gray)
}

fn data(url: &str) -> Option<String> {
    let encoded = url.strip_prefix("data:image/svg+xml;base64,")?;
    String::from_utf8(base64::engine::general_purpose::STANDARD.decode(encoded).ok()?).ok()
}

impl Region<'_> {
    /// Where an object lies on the page, before its rotation: left, top, width and height.
    fn frame(&self, frame: ObjectFrame, degrees: f64) -> Option<(f64, f64, f64, f64)> {
        let rect = frame.rect(self.layout, 1.);
        // On the sheet a turned object's box is the one it had before; the page's may be stretched, so map its corners.
        let (x0, y0) = self.point(rect.x, rect.y);
        let (x1, y1) = self.point(rect.x + rect.width, rect.y + rect.height);
        let ObjectRect { x, y, width, height } = ObjectRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }.unturned(degrees);
        // A level or upright line has no area, but shows.
        let bounds = ObjectRect { x, y, width, height }.turned_extent(degrees);
        let whole = self.whole();
        let outside = bounds.x >= f64::from(whole.right()) || bounds.y >= f64::from(whole.bottom())
            || bounds.x + bounds.width < f64::from(whole.x) || bounds.y + bounds.height < f64::from(whole.y);
        (!outside).then_some((x, y, width, height))
    }

    pub fn objects(&self, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Result<(), String> {
        let print = self.paper.print;
        let fonts = self.paper.fonts;
        let gray = self.paper.gray();
        let clip = self.whole();
        let broken = |name: &str| format!("The object {name} cannot be read for printing.");
        let mut drawn: Vec<(u32, Vec<Item>)> = Vec::new();
        for (index, (frame, image)) in print.charts.iter().enumerate() {
            let Some((x, y, w, h)) = self.frame(*frame, 0.) else { continue };
            let item = data(&image.data_url).and_then(|svg| art(fonts, &svg, Rect::between(x, y, x + w, y + h), None, clip, gray));
            drawn.push((print.chart_layers.get(index).copied().unwrap_or(0), vec![item.ok_or_else(|| broken(&image.label))?]));
        }
        for object in &print.pictures {
            let Some(frame) = object.frame else { continue };
            if let Some(shape) = &object.appearance {
                let Some((x, y, w, h)) = self.frame(frame, shape.rotation) else { continue };
                let mut items = Vec::new();
                self.shape(shape, (w, h), boxed(x, y, w, h, shape.rotation), clip, faces, &mut items).ok_or_else(|| broken(&object.name))?;
                drawn.push((object.layer, items));
                continue;
            }
            let degrees = object.rotation as f64 / 60_000.;
            let Some((x, y, w, h)) = self.frame(frame, degrees) else { continue };
            let picture = object.picture.as_ref().ok_or_else(|| broken(&object.name))?;
            let url = picture.data_url.as_deref().ok_or_else(|| broken(&object.name))?;
            let [left, top, right, bottom] = picture.crop.map(|part| part as f64 / 100_000.);
            let (wide, high) = ((1. - left - right).max(0.001), (1. - top - bottom).max(0.001));
            let flip = |flip: bool| if flip { -1. } else { 1. };
            let svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\">\
                 <g transform=\"translate({} {}) scale({} {}) translate({} {})\"><svg width=\"{w}\" height=\"{h}\">\
                 <image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"{}\"/></svg></g></svg>",
                w / 2., h / 2., flip(object.flip_horizontal), flip(object.flip_vertical), -w / 2., -h / 2.,
                -left / wide * w, -top / high * h, w / wide, h / high, escape(url));
            let place = Rect { x: 0., y: 0., w: w as f32, h: h as f32 };
            let item = art(fonts, &svg, place, Some(boxed(x, y, w, h, degrees)), clip, gray).ok_or_else(|| broken(&object.name))?;
            drawn.push((object.layer, vec![item]));
        }
        drawn.sort_by_key(|&(layer, _)| layer);
        out.extend(drawn.into_iter().flat_map(|(_, items)| items));
        for control in &print.controls {
            let Some((x, y, w, h)) = control.frame.and_then(|frame| self.frame(frame, 0.)) else { continue };
            if w < 1. || h < 1. {
                continue;
            }
            let pixel = self.pixel();
            let svg = control_svg(control, w / pixel, h / pixel);
            out.push(art(fonts, &svg, Rect::between(x, y, x + w, y + h), None, clip, gray).ok_or_else(|| broken(&control.name))?);
        }
        for note in &print.open_notes {
            self.open_note(note, clip, faces, out).ok_or("A note that stays open cannot be read for printing.")?;
        }
        Ok(())
    }

    /// A note that stays open: a line from its cell to its box, and the text in the box, which ends at the box's edge.
    fn open_note(&self, note: &OpenNote, clip: Rect, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Option<()> {
        let Some((x, y, w, h)) = self.frame(note.look.frame(), 0.) else { return Some(()) };
        let pixel = self.pixel();
        // From the cell's upper right corner to the nearest place on the upper edge of the box.
        let (from_x, from_y) = self.point(self.layout.col_start(note.at.3 + 1), self.layout.row_start(note.at.2));
        let to_x = from_x.clamp(x, x + w.max(0.));
        let (left, top) = (from_x.min(to_x) - 4. * pixel, from_y.min(y) - 4. * pixel);
        let (wide, high) = ((to_x - from_x).abs() + 8. * pixel, (y - from_y).abs() + 8. * pixel);
        let turn = (y - from_y).atan2(to_x - from_x).to_degrees();
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\">\
             <path d=\"M{} {}L{} {}\" stroke=\"#000\" stroke-width=\"{pixel}\"/>\
             <path transform=\"translate({} {}) rotate({turn}) scale({pixel})\" d=\"M0 0L7 -3L7 3Z\"/></svg>",
            from_x - left, from_y - top, to_x - left, y - top, from_x - left, from_y - top);
        out.push(art(self.paper.fonts, &svg, Rect::between(left, top, left + wide, top + high), None, clip, self.paper.gray())?);
        let filled = note.look.fill.as_deref() != Some("none");
        let fill = self.paper.color(hex(&format!("#{}", note.look.fill.as_deref().unwrap_or("FFFFE1"))));
        let line = pixel.round().max(1.);
        let mut block = |x0: f64, y0: f64, x1: f64, y1: f64, color: Color| {
            let rect = Rect::between(x0, y0, x1, y1).meet(clip);
            if !rect.is_empty() {
                out.push(Item::Fill { rect, color });
            }
        };
        if filled {
            block(x, y, x + w, y + h, fill);
        }
        for (x0, y0, x1, y1) in [(x, y, x + w, y + line), (x, y + h - line, x + w, y + h), (x, y, x + line, y + h), (x + w - line, y, x + w, y + h)] {
            block(x0, y0, x1, y1, [0; 3]);
        }
        let runs: Vec<_> = note.look.pieces(&note.text).into_iter().map(|(text, run)| {
            let size = run.and_then(|run| run.size.as_deref()?.parse::<f64>().ok()).unwrap_or(9.) * 96. / 72.;
            let colour = format!("#{}", run.and_then(|run| run.color.as_deref()).unwrap_or("000000"));
            let is = |which: fn(&calc_skin::NoteRun) -> bool| run.is_some_and(which);
            ShapeParagraphRun {
                text: text.replace("\r\n", "\n").replace('\r', "\n"), face: None, size, bold: is(|run| run.bold), italic: is(|run| run.italic),
                underline: is(|run| run.underline), colour, strike: is(|run| run.strike), raise: None, spacing: None, math: None,
            }
        }).collect();
        let text = ShapeText {
            paragraphs: vec![ShapeParagraph {
                text: runs.iter().map(|run| run.text.as_str()).collect(), align: "l".into(), runs, indents: [0.; 3], room: [0.; 2],
                line_share: None, line_pixels: None,
            }],
            face: Some("Tahoma".into()), inset: [5., 2., 5., 3.], anchor: "t".into(), centred: false, wrap: true, clip: false, clip_across: false,
            size: 12., bold: false, italic: false, underline: false, colour: "#000000".into(),
        };
        let inside = clip.meet(Rect::between(x + line, y + line, x + w - line, y + h - line));
        self.text_in([0., 0., w, h], false, &text, shift(x, y), inside, faces, out);
        Some(())
    }

    /// A shape and the shapes in it, in a box `w` by `h` that `place` puts on the page. `None` for one not drawn.
    fn shape(&self, shape: &DrawnShape, (w, h): (f64, f64), place: Matrix, clip: Rect, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Option<()> {
        if shape.picture.is_some() {
            return None;
        }
        let bare = DrawnShape { text: None, children: Vec::new(), ..shape.clone() };
        let svg = calc_skin::shape_markup(&bare, w, h, self.pixel(), "s", &|_| None)?;
        if !svg.is_empty() {
            let size = Rect { x: 0., y: 0., w: w.max(1.) as f32, h: h.max(1.) as f32 };
            out.push(art(self.paper.fonts, &svg, size, Some(place), clip, self.paper.gray())?);
        }
        if let Some(text) = &shape.text {
            self.shape_text(shape, text, (w, h), place, clip, faces, out);
        }
        for child in &shape.children {
            let [x, y, wide, high] = child.rel;
            let size = (w * wide, h * high);
            self.shape(&child.shape, size, after(place, boxed(w * x, h * y, size.0, size.1, child.shape.rotation)), clip, faces, out)?;
        }
        Some(())
    }

    /// The text of a shape, as `calc_skin::shape_markup` states it: 1.2 of its size from line to line, a pixel lower
    /// than its box.
    #[allow(clippy::too_many_arguments)]
    fn shape_text(&self, shape: &DrawnShape, text: &ShapeText, (w, h): (f64, f64), place: Matrix, clip: Rect, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
        let place_of_text = match shape.custom_text {
            Some([l, t, r, b]) => [l * w, t * h, r * w, b * h],
            None => calc_skin::text_rect(&shape.geometry, w, h, &shape.adjust),
        };
        self.text_in(place_of_text, shape.flip_vertical, text, place, clip, faces, out);
    }

    #[allow(clippy::too_many_arguments)]
    fn text_in(
        &self, [left, top, right, bottom]: [f64; 4], upside_down: bool, text: &ShapeText, place: Matrix, clip: Rect, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>,
    ) {
        let pixel = self.pixel();
        let place = if upside_down {
            after(place, after(shift(left + right, top + bottom + 2. * pixel), [-1., 0., 0., -1., 0., 0.]))
        } else {
            place
        };
        let inset = text.inset.map(|part| part * pixel);
        let face = |name: Option<&str>| CellFace { name: name.or(text.face.as_deref()).unwrap_or("Calibri").to_owned(), size: 11. };
        // Each paragraph as stretches of one look, broken into lines.
        struct Part {
            face: CellFace,
            size: f64,
            bold: bool,
            italic: bool,
            underline: bool,
            strike: bool,
            /// How far it stands above the line.
            raise: f64,
            color: Color,
            line: Line,
        }
        /// A line of a paragraph, and whether it begins the paragraph.
        struct Row<'a> {
            parts: Vec<Part>,
            paragraph: &'a calc_skin::ShapeParagraph,
            first: bool,
        }
        let mut lines: Vec<Row<'_>> = Vec::new();
        for paragraph in &text.paragraphs {
            let [from, to, indent] = paragraph.indents.map(|part| part * pixel);
            let width = right - left - inset[0] - inset[2] - from - to;
            let whole = paragraph.runs.iter().map(|run| run.text.as_str()).collect::<String>() == paragraph.text;
            let parts: Vec<_> = if whole && !paragraph.runs.is_empty() {
                paragraph.runs.iter().map(|run| {
                    let size = if run.raise.is_some() { run.size * calc_skin::RAISED_SIZE } else { run.size };
                    let place = (run.strike, run.raise.unwrap_or(0.) * run.size * pixel, run.spacing.unwrap_or(0.) * pixel);
                    (face(run.face.as_deref()), size, run.bold, run.italic, run.underline, place, hex(&run.colour), run.text.as_str())
                }).collect()
            } else {
                vec![(face(None), text.size, text.bold, text.italic, text.underline, (false, 0., 0.), hex(&text.colour), paragraph.text.as_str())]
            };
            let mut line: Vec<Part> = Vec::new();
            let mut first = true;
            let mut open = indent;
            for (face, size, bold, italic, underline, (strike, raise, spacing), color, words) in parts {
                let size = size * pixel;
                let part = |line: Line| Part { face: face.clone(), size, bold, italic, underline, strike, raise, color, line: text::spread(line, spacing) };
                for (forced, words) in words.split(['\n', '\u{b}']).enumerate().map(|(index, words)| (index > 0, words)) {
                    if forced {
                        lines.push(Row { parts: std::mem::take(&mut line), paragraph, first: std::mem::take(&mut first) });
                        open = 0.;
                    }
                    let style = Style { face: &face, size, bold, italic };
                    let mut from = 0;
                    // The words that still fit go on this line, a word at a time.
                    for word in words.split_inclusive(' ') {
                        let at = word.as_ptr() as usize - words.as_ptr() as usize;
                        let held = words[from..at + word.len()].trim_end_matches(' ');
                        let so_far = self.paper.fonts.width(style, held) + spacing * held.chars().count() as f64;
                        if text.wrap && open + so_far > width && (at > from || !line.is_empty()) {
                            if at > from {
                                line.push(part(self.paper.fonts.line(style, &words[from..at])));
                            }
                            lines.push(Row { parts: std::mem::take(&mut line), paragraph, first: std::mem::take(&mut first) });
                            (open, from) = (0., at);
                        }
                    }
                    let rest = part(self.paper.fonts.line(style, &words[from..]));
                    open += rest.line.width;
                    line.push(rest);
                }
            }
            lines.push(Row { parts: line, paragraph, first });
        }
        let height = |row: &Row<'_>| {
            let size = row.parts.iter().map(|part| part.size).fold(0., f64::max).max(if row.parts.is_empty() { text.size * pixel } else { 0. });
            row.paragraph.line_height(size / pixel) * pixel
        };
        let room = bottom - top - inset[1] - inset[3];
        if text.clip && text.wrap {
            // Excel leaves out a line that does not fit whole.
            let mut used = 0.;
            lines.retain(|row| {
                used += height(row);
                used <= room.max(1.) + 0.5
            });
        }
        let total: f64 = lines.iter().map(height).sum::<f64>()
            + text.paragraphs.iter().flat_map(|paragraph| paragraph.room).sum::<f64>() * pixel;
        let mut y = top + pixel + inset[1] + match text.anchor.as_str() { "ctr" => (room - total) / 2., "b" => room - total, _ => 0. };
        // Lines that stand together in the middle are aligned within the widest of them.
        let between = right - left - inset[0] - inset[2];
        let together = text.centred.then(|| lines.iter().map(|row| {
            let [from, to, indent] = row.paragraph.indents.map(|part| part * pixel);
            from + to + if row.first { indent } else { 0. } + row.parts.iter().map(|part| part.line.width).sum::<f64>()
        }).fold(0., f64::max)).filter(|width| *width < between);
        let aside = together.map_or(0., |width| (between - width) / 2.);
        let level = place[1] == 0. && place[0] > 0.;
        let clip = if level && (text.clip || text.clip_across) {
            clip.meet(Rect::between(f64::from(place[4]) + left, f64::from(clip.y), f64::from(place[4]) + right, f64::from(clip.bottom())))
        } else {
            clip
        };
        for (index, row) in lines.iter().enumerate() {
            let [from, to, indent] = row.paragraph.indents.map(|part| part * pixel);
            if row.first {
                y += row.paragraph.room[0] * pixel;
            }
            let width = together.unwrap_or(between) - from - to;
            let tall = height(row);
            let wide: f64 = row.parts.iter().map(|part| part.line.width).sum();
            let mut x = left + inset[0] + aside + from + match row.paragraph.align.as_str() {
                "ctr" => (width - wide) / 2.,
                "r" => width - wide,
                _ if row.first => indent,
                _ => 0.,
            };
            for part in &row.parts {
                let style = Style { face: &part.face, size: part.size, bold: part.bold, italic: part.italic };
                let baseline = y + (tall - style.ascent() - style.descent()) / 2. + style.ascent();
                let look = Look { style, color: self.paper.color(part.color), underline: part.underline.then_some(UnderlineStyle::Single), strike: part.strike };
                // A shape that is not turned is placed on whole pixels, like the text of the cells.
                let (dx, dy, turn) = if level { (f64::from(place[4]), f64::from(place[5]), None) } else { (0., 0., Some(place)) };
                text::place(&part.line, &look, Place { x: x + dx, baseline: baseline - part.raise + dy, clip: Some(clip), turn, stretch: 0. }, faces, out);
                x += part.line.width;
            }
            y += tall;
            if lines.get(index + 1).is_none_or(|next| next.first) {
                y += row.paragraph.room[1] * pixel;
            }
        }
    }
}

/// A button's caption in its font, each of its lines on one line.
fn button_caption(c: &FormControlObject, w: f64, h: f64, caption: &str) -> String {
    let look = c.caption_look.as_ref();
    let font = look.and_then(|look| look.font.as_ref());
    let size = font.map_or(11., |font| font.size * 96. / 72.);
    let (x, anchor) = match look.and_then(|look| look.across.as_deref()) {
        None | Some("left") => (4., "start"),
        Some("right") => (w - 4., "end"),
        Some(_) => (w / 2., "middle"),
    };
    let lines: Vec<&str> = caption.lines().collect();
    let tall = if font.is_some() { 1.2 * size } else { 15. };
    let all = tall * lines.len() as f64;
    let top = match look.and_then(|look| look.down.as_deref()) {
        Some("top") => 1.,
        Some("bottom") => h - 1. - all,
        _ => (h - all) / 2.,
    };
    let looks = match font {
        Some(font) => {
            let line = match (font.underline, font.strikethrough) {
                (true, true) => "underline line-through",
                (true, false) => "underline",
                (false, true) => "line-through",
                _ => "none",
            };
            format!(
                "font-family=\"'{}', Calibri, Carlito\" font-weight=\"{}\" font-style=\"{}\" text-decoration=\"{line}\" fill=\"{}\"",
                escape(&font.face.replace('\'', "")), if font.bold { "bold" } else { "normal" },
                if font.italic { "italic" } else { "normal" }, escape(&font.color),
            )
        }
        None => "font-family=\"Segoe UI, Tahoma\" fill=\"#000000\"".to_owned(),
    };
    lines.iter().enumerate().map(|(index, line)| format!(
        "<text x=\"{x}\" y=\"{}\" text-anchor=\"{anchor}\" font-size=\"{size}\" {looks} xml:space=\"preserve\">{}</text>",
        top + tall * (index as f64 + 0.5) + size * 4. / 11., escape(line),
    )).collect()
}

/// A form control as `calc_skin::control_markup` states it, in its own `w` by `h` screen pixels.
fn control_svg(c: &FormControlObject, w: f64, h: f64) -> String {
    let text = |x: f64, y: f64, text: &str, color: &str| format!(
        "<text x=\"{x}\" y=\"{}\" font-family=\"Segoe UI, Tahoma\" font-size=\"11\" fill=\"{color}\" xml:space=\"preserve\">{}</text>", y + 4., escape(text));
    let rect = |x: f64, y: f64, w: f64, h: f64, fill: &str| format!(
        "<rect x=\"{x}\" y=\"{y}\" width=\"{}\" height=\"{}\" fill=\"{fill}\"/>", w.max(0.), h.max(0.));
    let framed = |x: f64, y: f64, w: f64, h: f64, line: f64, fill: &str, stroke: &str| format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{line}\"/>",
        x + line / 2., y + line / 2., (w - line).max(0.), (h - line).max(0.));
    // A raised face: white above and at the left, black below and at the right.
    let raised = |x: f64, y: f64, w: f64, h: f64| [
        rect(x, y, w, h, "#000000"), rect(x, y, w - 1., h - 1., "#FFFFFF"), rect(x + 1., y + 1., w - 2., h - 2., "#F0F0F0"),
    ].concat();
    let arrow = |x: f64, y: f64, w: f64, h: f64, way: char| {
        let (x, y) = (x + w / 2., y + h / 2.);
        let path = match way {
            'u' => format!("M{} {}h7l-3.5 -5z", x - 3.5, y + 2.5),
            'd' => format!("M{} {}h7l-3.5 5z", x - 3.5, y - 2.5),
            'l' => format!("M{} {}v7l-5 -3.5z", x + 2.5, y - 3.5),
            _ => format!("M{} {}v7l5 -3.5z", x - 2.5, y - 3.5),
        };
        format!("<path d=\"{path}\" fill=\"#000000\"/>")
    };
    let caption = c.caption.as_deref().unwrap_or("");
    let body = match c.kind.as_str() {
        "Button" => raised(0., 0., w, h) + &button_caption(c, w, h, caption),
        "CheckBox" | "Radio" => {
            let y = (h - 13.) / 2.;
            let radio = c.kind == "Radio";
            let face = if radio {
                format!("<circle cx=\"6.5\" cy=\"{}\" r=\"6\" fill=\"#FFFFFF\" stroke=\"#333333\"/>", y + 6.5)
            } else {
                framed(0., y, 13., 13., 1., "#FFFFFF", "#333333")
            };
            let mark = match (radio, c.checked.as_str()) {
                (false, "Checked") => format!("<path d=\"M3 {}l2.5 2.5L10 {}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"1.6\"/>", y + 6.5, y + 3.5),
                (false, "Mixed") => rect(3., y + 3., 7., 7., "#000000"),
                (true, "Checked") => format!("<circle cx=\"6.5\" cy=\"{}\" r=\"3\" fill=\"#000000\"/>", y + 6.5),
                _ => String::new(),
            };
            face + &mark + &text(17., h / 2., caption, "#000000")
        }
        "List" => {
            let rows = c.items.iter().enumerate().take_while(|(index, _)| 2. + 15. * (*index as f64) < h).map(|(index, item)| {
                let (y, on) = (2. + 15. * index as f64, c.chosen.as_ref().map_or(c.selected == Some(index), |chosen| chosen.contains(&(index as u32 + 1))));
                let bar = if on { rect(2., y, w - 4., 15., "#0078D7") } else { String::new() };
                bar + &text(4., y + 7.5, item, if on { "#FFFFFF" } else { "#000000" })
            }).collect::<String>();
            // The frame goes over a last row that is cut.
            rect(0., 0., w, h, "#FFFFFF") + &rows + &framed(0., 0., w, h, 2., "none", "#000000")
        }
        "Drop" => {
            let side = 19f64.min(w / 2.);
            let chosen = c.selected.and_then(|index| c.items.get(index)).map_or("", String::as_str);
            framed(0., 0., w, h, 1., "#FFFFFF", "#ADADAD") + &text(3., h / 2., chosen, "#000000")
                + &raised(w - 1. - side, 1., side, h - 2.) + &arrow(w - 1. - side, 0., side, h, 'd')
        }
        "Scroll" | "Spin" => {
            let level = c.kind == "Scroll" && c.horizontal;
            let side = if level { h.min(w / 2.) } else { w.min(h / 2.) };
            let ends = if level {
                raised(0., 0., side, h) + &arrow(0., 0., side, h, 'l') + &raised(w - side, 0., side, h) + &arrow(w - side, 0., side, h, 'r')
            } else {
                raised(0., 0., w, side) + &arrow(0., 0., w, side, 'u') + &raised(0., h - side, w, side) + &arrow(0., h - side, w, side, 'd')
            };
            let thumb = if c.kind == "Scroll" {
                let (min, max) = (c.min.unwrap_or(0), c.max.unwrap_or(100));
                let at = (c.value.saturating_sub(min) as f64 / max.saturating_sub(min).max(1) as f64).clamp(0., 1.);
                let track = if level { w } else { h } - 2. * side;
                let long = (track / 6.).max(8.).min(track.max(0.));
                let from = side + at * (track - long).max(0.);
                if level { rect(from, 1., long, h - 2., "#C2C3C9") } else { rect(1., from, w - 2., long, "#C2C3C9") }
            } else {
                String::new()
            };
            rect(0., 0., w, h, "#F0F0F0") + &ends + &thumb
        }
        // The caption stands on the frame's upper edge, on its own paper.
        "GBox" => framed(0., 5.5, w, h - 5.5, 1., "none", "#000000") + &format!(
            "<g>{}{}</g>", if caption.is_empty() { String::new() } else { rect(6., 0., 4. + 5.5 * caption.chars().count() as f64, 13., "#FFFFFF") },
            text(8., 6.5, caption, "#000000")),
        "Label" => text(0., 6.5, caption, "#000000"),
        _ => framed(0., 0., w, h, 1., "none", "#ADADAD") + &text(1., 7.5, caption, "#000000"),
    };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><svg width=\"{w}\" height=\"{h}\"{}>{body}</svg></svg>", if c.disabled { " opacity=\"0.55\"" } else { "" })
}
