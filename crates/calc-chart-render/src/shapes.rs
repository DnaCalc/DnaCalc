//! The shapes and pictures that lie in a chart (dc-3zb90), over everything the chart itself draws.
use crate::svg::{escape, text_width};
use base64::Engine as _;
use calc_host::ChartView;
use calc_host::chart::ChartShapeEnd;
use calc_skin::{DrawnShape, ShapeText};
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
        crate::drawn::name_typeface(&mut drawn, &chart.body_font);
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
struct Run<'a> {
    text: String,
    size: f64,
    look: String,
    align: &'a str,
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
    let mut lines: Vec<Vec<Run<'_>>> = Vec::new();
    for paragraph in &text.paragraphs {
        let align = paragraph.align.as_str();
        let whole = paragraph.runs.iter().map(|run| run.text.as_str()).collect::<String>() == paragraph.text;
        let runs: Vec<(&str, f64, String)> = if whole && !paragraph.runs.is_empty() {
            paragraph.runs.iter().map(|run| {
                let face = run.face.as_deref().or(text.face.as_deref());
                (run.text.as_str(), run.size, look(face, run.bold, run.italic, run.underline, &run.colour))
            }).collect()
        } else {
            let own = look(text.face.as_deref(), text.bold, text.italic, text.underline, &text.colour);
            vec![(paragraph.text.as_str(), text.size, own)]
        };
        let mut line: Vec<Run<'_>> = Vec::new();
        let mut used = 0.;
        for (words, size, look) in runs {
            for (index, stretch) in words.split('\n').enumerate() {
                if index > 0 {
                    lines.push(std::mem::take(&mut line));
                    used = 0.;
                }
                let mut open = String::new();
                for word in stretch.split_inclusive(' ') {
                    let wide = text_width(word.trim_end(), size);
                    if text.wrap && used > 0. && used + wide > right - left {
                        line.push(Run { text: std::mem::take(&mut open), size, look: look.clone(), align });
                        lines.push(std::mem::take(&mut line));
                        used = 0.;
                    }
                    used += text_width(word, size);
                    open.push_str(word);
                }
                line.push(Run { text: open, size, look: look.clone(), align });
            }
        }
        lines.push(line);
    }
    let height = |line: &[Run<'_>]| 1.2 * line.iter().map(|run| run.size).fold(0., f64::max);
    let total: f64 = lines.iter().map(|line| height(line)).sum();
    let mut y = match text.anchor.as_str() {
        "ctr" => (top + bottom - total) / 2.,
        "b" => bottom - total,
        _ => top,
    };
    for line in &lines {
        let (anchor, x) = match line.first().map_or("l", |run| run.align) {
            "ctr" => ("middle", (left + right) / 2.),
            "r" => ("end", right),
            _ => ("start", left),
        };
        let tall = height(line);
        let _ = write!(out, "<text xml:space=\"preserve\" text-anchor=\"{anchor}\" x=\"{x:.2}\" y=\"{:.2}\">", y + tall * 0.79);
        for (index, run) in line.iter().enumerate() {
            // A space at the end of a line moves nothing.
            let text = if index + 1 == line.len() { run.text.trim_end() } else { &run.text };
            let _ = write!(out, "<tspan font-size=\"{:.2}\"{}>{}</tspan>", run.size, run.look, escape(text));
        }
        out.push_str("</text>");
        y += tall;
    }
}
