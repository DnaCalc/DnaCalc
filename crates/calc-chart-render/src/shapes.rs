//! The shapes and pictures that lie in a chart (dc-3zb90), over everything the chart itself draws.
use crate::svg::{escape, text_width};
use base64::Engine as _;
use calc_host::ChartView;
use calc_host::chart::ChartShapeEnd;
use calc_skin::{DrawnShape, ShapeParagraph, ShapeText};
use std::fmt::Write as _;

/// Pixels in an EMU at 96 to an inch.
const PIXEL: f64 = 1. / 9_525.;

/// The markup of the shapes of a chart that is `width` by `height` pixels.
pub(crate) fn markup(chart: &ChartView, width: f64, height: f64) -> String {
    let mut out = String::from("<g data-dnacalc=\"chart-shapes\">");
    for (index, held) in chart.shapes.iter().enumerate() {
        let part = |share: i64, whole: f64| share as f64 / 1_000_000. * whole;
        let (x, y) = (part(held.from.0, width), part(held.from.1, height));
        let (w, h) = match held.to {
            ChartShapeEnd::Corner(right, bottom) => (part(right, width) - x, part(bottom, height) - y),
            ChartShapeEnd::Size(wide, high) => (wide as f64 * PIXEL, high as f64 * PIXEL),
        };
        let mut shape = held.shape.clone();
        // A custom outline is measured in the shape's own size.
        shape.extent = ((w / PIXEL) as i64, (h / PIXEL) as i64);
        let Some(mut drawn) = crate::drawn::drawn(&shape, &chart.theme, &chart.theme_lines) else { continue };
        crate::drawn::name_typeface(&mut drawn, &|named| match named {
            Some(named) if !named.starts_with('+') => named.to_owned(),
            _ => chart.body_font.clone(),
        });
        let id = format!("cs{index}");
        put(&mut out, &shape, &drawn, (x, y, w.max(0.), h.max(0.)), &id);
    }
    out.push_str("</g>");
    out
}

/// One shape in the box at `x`, `y`, and the shapes in it.
fn put(out: &mut String, shape: &calc_host::Shape, drawn: &DrawnShape, (x, y, w, h): (f64, f64, f64, f64), id: &str) {
    let _ = write!(out, "<g transform=\"translate({x:.2} {y:.2})");
    if drawn.rotation.rem_euclid(360.) != 0. {
        let _ = write!(out, " rotate({:.3} {:.2} {:.2})", drawn.rotation, w / 2., h / 2.);
    }
    out.push_str("\">");
    if let Some(picture) = &drawn.picture {
        if let Some(Ok((kind, bytes))) = shape.media.as_ref().map(crate::picture::source) {
            let [left, top, right, bottom] = picture.crop;
            let (wide, high) = ((1. - left - right).max(0.001), (1. - top - bottom).max(0.001));
            let _ = write!(
                out,
                "<svg width=\"{w:.2}\" height=\"{h:.2}\"><image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"none\" href=\"data:{kind};base64,{}\"/></svg>",
                -left / wide * w, -top / high * h, w / wide, h / high,
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
        }
    }
    let bare = DrawnShape { text: None, math: None, picture: None, children: Vec::new(), ..drawn.clone() };
    if let Some(outline) = calc_skin::shape_markup(&bare, w, h, 1., id, &|_| None) {
        out.push_str(&outline);
    }
    if let Some(text) = &drawn.text {
        words(out, drawn, text, w, h);
    }
    // A shape that is not drawn has no part in the drawing, so the two lists are matched by the shapes' numbers.
    for (index, child) in drawn.children.iter().enumerate() {
        let Some(own) = shape.children.iter().find(|own| own.id == child.shape.id) else { continue };
        let [left, top, wide, high] = child.rel;
        put(out, own, &child.shape, (left * w, top * h, wide * w, high * h), &format!("{id}c{index}"));
    }
    out.push_str("</g>");
}

/// A stretch of text of one look.
struct Run {
    text: String,
    size: f64,
    look: String,
    /// How far it stands above the line, in pixels.
    raise: f64,
}

/// A line of a paragraph's text.
struct TextLine<'a> {
    runs: Vec<Run>,
    paragraph: &'a ShapeParagraph,
    /// It begins the paragraph.
    first: bool,
}

fn look(face: Option<&str>, bold: bool, italic: bool, underline: bool, colour: &str) -> String {
    let mut look = format!(
        " font-weight=\"{}\" font-style=\"{}\" fill=\"{}\"",
        if bold { "700" } else { "400" }, if italic { "italic" } else { "normal" }, escape(colour)
    );
    if let Some(face) = face {
        let _ = write!(look, " font-family=\"{}\"", escape(&format!("'{}',Calibri,'Segoe UI',system-ui,sans-serif", face.replace('\'', ""))));
    }
    if underline {
        look.push_str(" text-decoration=\"underline\"");
    }
    look
}

/// The text of a shape in lines, 1.2 of its size from one to the next.
fn words(out: &mut String, shape: &DrawnShape, text: &ShapeText, w: f64, h: f64) {
    let [left, top, right, bottom] = match shape.custom_text {
        Some([l, t, r, b]) => [l * w, t * h, r * w, b * h],
        None => calc_skin::text_rect(&shape.geometry, w, h, &shape.adjust),
    };
    let (left, right) = (left + text.inset[0], right - text.inset[2]);
    let (top, bottom) = (top + text.inset[1], bottom - text.inset[3]);
    let mut lines: Vec<TextLine<'_>> = Vec::new();
    for paragraph in &text.paragraphs {
        let whole = paragraph.runs.iter().map(|run| run.text.as_str()).collect::<String>() == paragraph.text;
        let runs: Vec<(&str, f64, String, f64)> = if whole && !paragraph.runs.is_empty() {
            paragraph.runs.iter().map(|run| {
                let face = run.face.as_deref().or(text.face.as_deref());
                let mut own = look(face, run.bold, run.italic, false, &run.colour);
                match (run.underline, run.strike) {
                    (true, true) => own.push_str(" text-decoration=\"underline line-through\""),
                    (true, false) => own.push_str(" text-decoration=\"underline\""),
                    (false, true) => own.push_str(" text-decoration=\"line-through\""),
                    (false, false) => {}
                }
                if let Some(spacing) = run.spacing {
                    let _ = write!(own, " letter-spacing=\"{spacing:.2}\"");
                }
                let size = if run.raise.is_some() { run.size * calc_skin::RAISED_SIZE } else { run.size };
                (run.text.as_str(), size, own, run.raise.unwrap_or(0.) * run.size)
            }).collect()
        } else {
            let own = look(text.face.as_deref(), text.bold, text.italic, text.underline, &text.colour);
            vec![(paragraph.text.as_str(), text.size, own, 0.)]
        };
        let room = right - left - paragraph.indents[0] - paragraph.indents[1];
        let mut line: Vec<Run> = Vec::new();
        let mut first = true;
        let mut used = paragraph.indents[2];
        for (words, size, look, raise) in runs {
            for (index, stretch) in words.split(['\n', '\u{b}']).enumerate() {
                if index > 0 {
                    lines.push(TextLine { runs: std::mem::take(&mut line), paragraph, first: std::mem::take(&mut first) });
                    used = 0.;
                }
                let mut open = String::new();
                for word in stretch.split_inclusive(' ') {
                    let wide = text_width(word.trim_end(), size);
                    if text.wrap && used > 0. && used + wide > room {
                        line.push(Run { text: std::mem::take(&mut open), size, look: look.clone(), raise });
                        lines.push(TextLine { runs: std::mem::take(&mut line), paragraph, first: std::mem::take(&mut first) });
                        used = 0.;
                    }
                    used += text_width(word, size);
                    open.push_str(word);
                }
                line.push(Run { text: open, size, look: look.clone(), raise });
            }
        }
        lines.push(TextLine { runs: line, paragraph, first });
    }
    let height = |line: &TextLine<'_>| line.paragraph.line_height(line.runs.iter().map(|run| run.size).fold(0., f64::max));
    let total: f64 = lines.iter().map(height).sum::<f64>() + text.paragraphs.iter().flat_map(|paragraph| paragraph.room).sum::<f64>();
    let mut y = match text.anchor.as_str() {
        "ctr" => (top + bottom - total) / 2.,
        "b" => bottom - total,
        _ => top,
    };
    for (index, line) in lines.iter().enumerate() {
        let [from, to, indent] = line.paragraph.indents;
        let (left, right) = (left + from, right - to);
        let (anchor, x) = match line.paragraph.align.as_str() {
            "ctr" => ("middle", (left + right) / 2.),
            "r" => ("end", right),
            _ => ("start", if line.first { left + indent } else { left }),
        };
        if line.first {
            y += line.paragraph.room[0];
        }
        let tall = height(line);
        let _ = write!(out, "<text xml:space=\"preserve\" text-anchor=\"{anchor}\" x=\"{x:.2}\" y=\"{:.2}\">", y + tall * 0.79);
        let mut raised = 0.;
        for (index, run) in line.runs.iter().enumerate() {
            // A space at the end of a line moves nothing.
            let text = if index + 1 == line.runs.len() { run.text.trim_end() } else { &run.text };
            // Each part moves from where the one before stood.
            let moved = if run.raise == raised { String::new() } else { format!(" dy=\"{:.2}\"", raised - run.raise) };
            raised = run.raise;
            let _ = write!(out, "<tspan font-size=\"{:.2}\"{moved}{}>{}</tspan>", run.size, run.look, escape(text));
        }
        out.push_str("</text>");
        y += tall;
        if lines.get(index + 1).is_none_or(|next| next.first) {
            y += line.paragraph.room[1];
        }
    }
}
