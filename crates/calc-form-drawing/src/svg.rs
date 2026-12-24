//! One control of a scene as an SVG picture, for a place that shows it among other pictures (a control on a
//! worksheet). It draws the same steps as the page's `calcforms.js`.

use super::{data_url, steps_of};
use calcforms_pal::picture::Picture;
use calcforms_pal::scene::{ImageHandle, NodeId, Scene};
use serde_json::Value;
use std::fmt::Write as _;

/// The width of a line that is one pixel wide, in points.
const PIXEL: f64 = 0.75;

/// The node `node` of `scene` and what is in it, seen through the rectangle. `None` when the scene has no such node.
pub fn svg(scene: &Scene, node: u64, x: f32, y: f32, w: f32, h: f32) -> Option<String> {
    scene.get(NodeId(node))?;
    let mut writer = Writer::default();
    for step in steps_of(scene, NodeId(node)) {
        writer.step(step.as_array()?);
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}pt\" height=\"{h}pt\" viewBox=\"{x} {y} {w} {h}\">{}</svg>",
        writer.out
    ))
}

/// The rectangle that the node `node` of `scene` takes: left, top, width, height.
pub fn place_of(scene: &Scene, node: u64) -> Option<[f32; 4]> {
    let bounds = scene.get(NodeId(node))?.bounds;
    Some([bounds.x, bounds.y, bounds.w, bounds.h])
}

#[derive(Default)]
struct Writer {
    out: String,
    clips: usize,
}

fn escaped(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control())
        .fold(String::with_capacity(text.len()), |mut out, letter| {
            match letter {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(letter),
            }
            out
        })
}

/// The faces that stand in for `face`, as the page's canvas has them.
fn family(face: &str) -> &'static str {
    match face {
        "arial" | "microsoft sans serif" => "Arial, 'Liberation Sans', sans-serif",
        "calibri" => "Calibri, Carlito, sans-serif",
        "segoe ui" => "'Segoe UI', Tahoma, 'DejaVu Sans', sans-serif",
        "verdana" => "Verdana, 'DejaVu Sans', sans-serif",
        "cambria" => "Cambria, Caladea, 'Liberation Serif', serif",
        "times new roman" => "'Times New Roman', 'Liberation Serif', serif",
        "georgia" => "Georgia, 'Liberation Serif', serif",
        "consolas" => "Consolas, 'Liberation Mono', monospace",
        "courier new" => "'Courier New', 'Liberation Mono', monospace",
        _ => "Tahoma, 'Segoe UI', 'DejaVu Sans', sans-serif",
    }
}

impl Writer {
    fn rect(&mut self, [x, y, w, h]: [f64; 4], color: &str) {
        let _ = write!(self.out, "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{color}\"/>");
    }

    fn step(&mut self, step: &[Value]) {
        let n = |at: usize| step.get(at).and_then(Value::as_f64).unwrap_or(0.0);
        let four = || [n(1), n(2), n(3), n(4)];
        let color = |at: usize| step.get(at).and_then(Value::as_str).unwrap_or("none");
        // A line of `[color, width]`, its width in points.
        let line = |at: usize| {
            let line = step.get(at).and_then(Value::as_array)?;
            Some((line.first()?.as_str()?, line.get(1)?.as_f64()?.max(PIXEL)))
        };
        let stroke = |at: usize| {
            line(at).map(|(color, width)| format!(" stroke=\"{color}\" stroke-width=\"{width}\"")).unwrap_or_default()
        };
        match step.first().and_then(Value::as_str).unwrap_or_default() {
            "save" => {
                let _ = write!(self.out, "<g transform=\"matrix({} 0 0 {} {} {})\">", n(1), n(2), n(3), n(4));
            }
            "restore" => self.out.push_str("</g>"),
            "clip" => {
                let ([x, y, w, h], id) = (four(), self.clips);
                self.clips += 1;
                let _ = write!(
                    self.out,
                    "<clipPath id=\"c{id}\"><rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\"/></clipPath><g clip-path=\"url(#c{id})\">"
                );
            }
            "fill" => self.rect(four(), color(5)),
            "frame" => {
                let ([x, y, w, h], wide) = (four(), line(5).map_or(0.0, |line| line.1));
                let _ = write!(
                    self.out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\"{}/>",
                    x + wide / 2.0, y + wide / 2.0, (w - wide).max(0.0), (h - wide).max(0.0), stroke(5)
                );
            }
            "round" => {
                let [x, y, w, h] = four();
                let _ = write!(
                    self.out,
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{}\" fill=\"{}\"{}/>",
                    n(5), color(6), stroke(7)
                );
            }
            "ellipse" => {
                let [x, y, w, h] = four();
                let _ = write!(
                    self.out,
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{}\"{}/>",
                    x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, color(5), stroke(6)
                );
            }
            "line" => {
                let points: Vec<_> = step[1].as_array().into_iter().flatten().map(ToString::to_string).collect();
                let shape = if step[2] == true { "polygon" } else { "polyline" };
                let _ = write!(self.out, "<{shape} points=\"{}\" fill=\"{}\"{}/>", points.join(" "), color(3), stroke(4));
            }
            "edge" => {
                let ([x, y, w, h], inside) = (four(), n(5) * PIXEL);
                let [x, y, w, h] = [x + inside, y + inside, w - 2.0 * inside, h - 2.0 * inside];
                let on = |side: usize| step[8].get(side).is_some_and(|on| *on == true);
                for (side, place, color) in [
                    (1, [x, y, w, PIXEL], color(6)),
                    (0, [x, y, PIXEL, h], color(6)),
                    (3, [x, y + h - PIXEL, w, PIXEL], color(7)),
                    (2, [x + w - PIXEL, y, PIXEL, h], color(7)),
                ] {
                    if on(side) {
                        self.rect(place, color);
                    }
                }
            }
            "text" => self.text(step),
            "picture" => {
                let picture = color(1).parse().ok().and_then(|id| Picture::of(ImageHandle(id)));
                let Some(picture) = picture.filter(|picture| picture.mime().is_some()) else { return };
                let part = |at: usize| step[2].get(at).and_then(Value::as_f64).unwrap_or(0.0);
                let [x, y, w, h] = [n(3), n(4), n(5), n(6)];
                // The part of the picture fills the place.
                let _ = write!(
                    self.out,
                    "<svg x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" viewBox=\"{} {} {} {}\" preserveAspectRatio=\"none\">\
                     <image width=\"1\" height=\"1\" preserveAspectRatio=\"none\" href=\"{}\"/></svg>",
                    part(0), part(1), part(2), part(3), data_url(&picture)
                );
            }
            _ => {}
        }
    }

    /// `["text", text, x, base line, size, color, access key, [face, style, lines, advance]]`
    fn text(&mut self, step: &[Value]) {
        let n = |at: usize| step.get(at).and_then(Value::as_f64).unwrap_or(0.0);
        let (x, base, size) = (n(2), n(3), n(4));
        let text = step[1].as_str().unwrap_or_default();
        let color = step[5].as_str().unwrap_or_default();
        let font = |at: usize| step[7].get(at);
        let whole = |at: usize| font(at).and_then(Value::as_u64).unwrap_or(0);
        let advance = font(3).and_then(Value::as_f64).unwrap_or(0.0);
        if !text.trim().is_empty() {
            let bold = if whole(1) & 1 > 0 { " font-weight=\"bold\"" } else { "" };
            let italic = if whole(1) & 2 > 0 { " font-style=\"italic\"" } else { "" };
            let family = family(font(0).and_then(Value::as_str).unwrap_or_default());
            let _ = write!(
                self.out,
                "<text x=\"{x}\" y=\"{base}\" font-family=\"{family}\" font-size=\"{size}\"{bold}{italic} fill=\"{color}\" \
                 textLength=\"{advance}\" lengthAdjust=\"spacingAndGlyphs\" xml:space=\"preserve\">{}</text>",
                escaped(text)
            );
        }
        if let (Some(from), Some(to)) = (step[6].get(0).and_then(Value::as_f64), step[6].get(1).and_then(Value::as_f64)) {
            self.rect([x + from, base + PIXEL, to - from, PIXEL], color);
        }
        let thick = PIXEL.max(size / 14.0);
        if whole(2) & 1 > 0 {
            self.rect([x, base + size / 10.0, advance, thick], color);
        }
        if whole(2) & 2 > 0 {
            self.rect([x, base - size * 0.28, advance, thick], color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calcforms_pal::{Color, SurfaceSize, input::DpiScale};
    use calcforms_pal::scene::{Paint, Prim, RectF, SceneNode};

    #[test]
    fn a_node_is_drawn_without_its_neighbours() {
        let ink = |red| Paint::Solid(Color { red, green: 0, blue: 0, alpha: 255 });
        let node = |id, red| SceneNode {
            clip: Some(RectF::new(10.0, 20.0, 30.0, 40.0)),
            prims: vec![Prim::FillRect { rect: RectF::new(10.0, 20.0, 5.0, 6.0), paint: ink(red) }],
            ..SceneNode::new(NodeId(id))
        };
        let mut scene = Scene::new(SurfaceSize { width: 100, height: 100 }, DpiScale { dpi_x: 96.0, dpi_y: 96.0, scale_x: None, scale_y: None }, NodeId(0));
        scene.nodes = vec![SceneNode { children: vec![NodeId(1), NodeId(2)], ..SceneNode::new(NodeId(0)) }, node(1, 1), node(2, 2)];
        let picture = svg(&scene, 2, 10.0, 20.0, 30.0, 40.0).unwrap();
        assert!(picture.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" width="30pt" height="40pt" viewBox="10 20 30 40">"#));
        assert!(picture.contains(r##"<rect x="10" y="20" width="5" height="6" fill="#020000ff"/>"##), "{picture}");
        assert!(!picture.contains("#010000ff"));
        assert_eq!(picture.matches("<g").count(), picture.matches("</g>").count());
        assert!(svg(&scene, 3, 0.0, 0.0, 1.0, 1.0).is_none());
    }
}
