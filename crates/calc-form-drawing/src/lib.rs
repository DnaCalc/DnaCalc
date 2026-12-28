//! A CalcForms form as plain data for a page: its drawing as one list of steps in painting order
//! ([`steps`]) and its controls for a screen reader ([`controls`]). The page needs no knowledge of
//! CalcForms. Text is measured with the letters of the page's own canvas ([`PageLetters`]).
//!
//! Each step is an array: its name, then numbers in points and colors as CSS text.
//! `save` (scale x, scale y, move x, move y) and `clip` (rectangle) hold until their `restore`.
//! A line `width` of 0 is one pixel of the screen.

mod cut;
mod svg;

pub use cut::{Cut, cut_text};
pub use svg::{place_of, svg};

use base64::Engine as _;
use calcforms_pal::Color;
use calcforms_pal::accessibility::AccessibilitySnapshot;
use calcforms_pal::picture::Picture;
use calcforms_pal::scene::{
    Affine, CaretTable, EdgeBorder, EdgeEffect, FontFace, ImageHandle, NodeId, Paint, Prim, PrimSink, RectF, RunMetrics, Scene, Stroke, TextAlign,
    TextKey, TextRun, TextShaper, render_full, text_run_id,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// How far above and below its room a line of text may be drawn, in points: what whole pixels can move it.
const ROUNDING: f32 = 1.5;

/// The steps that draw `scene` whole.
pub fn steps(scene: &Scene) -> Value {
    let mut list = List { scene, steps: Vec::new() };
    render_full(scene, &mut list);
    Value::Array(list.steps)
}

/// The steps that draw one node of `scene` and what is in it, in the coordinates of the scene.
fn steps_of(scene: &Scene, node: NodeId) -> Vec<Value> {
    let mut list = List { scene, steps: Vec::new() };
    let mut own = scene.clone();
    own.root = node;
    render_full(&own, &mut list);
    list.steps
}

/// The visible controls of CalcForms' accessibility rows, as the page reads them. The form itself is
/// the first, without a name, and has the focus when no control does.
pub fn controls(rows: &str) -> Result<Value, String> {
    let list = AccessibilitySnapshot::parse(rows).map_err(|error| format!("{error:?}"))?;
    let controls: Vec<_> = list
        .nodes
        .iter()
        .filter(|node| node.visible)
        .map(|node| {
            json!({
                "role": node.role, "name": if node.role == "form" { "" } else { &node.name },
                "value": node.value, "caption": node.caption, "tip": node.tip,
                "enabled": node.enabled, "focused": node.focused, "focusable": node.focusable,
                "place": node.place, "tab": node.tab_index,
                "start": node.selection_start, "length": node.selection_length, "chosen": node.selection_text,
                "rows": node.row_count, "multiLine": node.patterns.iter().any(|pattern| pattern == "multiline"),
            })
        })
        .collect();
    Ok(controls.into())
}

/// The pictures that `scene` shows and a page can draw. A metafile holds no pixels: no page draws it.
pub fn pictures(scene: &Scene) -> Vec<Arc<Picture>> {
    let prims = scene.nodes.iter().flat_map(|node| &node.prims);
    prims
        .filter_map(|prim| match prim {
            Prim::DrawImage { image, .. } => Picture::of(*image),
            _ => None,
        })
        .filter(|picture| picture.mime().is_some())
        .collect()
}

pub fn data_url(picture: &Picture) -> String {
    let bytes = base64::engine::general_purpose::STANDARD.encode(&picture.bytes);
    format!("data:{};base64,{bytes}", picture.mime().unwrap_or_default())
}

/// The CSS cursor for the kept picture `number`, as Windows makes a mouse pointer of it: the point of a cursor file is
/// where the file says, that of any other picture in its middle.
pub fn cursor(number: u64) -> Option<String> {
    let picture = Picture::of(ImageHandle(number)).filter(|picture| picture.mime().is_some())?;
    let [x, y] = match picture.bytes[..] {
        [0, 0, 2, 0, _, _, _, _, _, _, x, high_x, y, high_y, ..] => [u16::from_le_bytes([x, high_x]), u16::from_le_bytes([y, high_y])],
        _ => [picture.width, picture.height].map(|points| (points / 0.75 / 2.) as u16),
    };
    Some(format!("url(\"{}\") {x} {y}, default", data_url(&picture)))
}

struct List<'a> {
    scene: &'a Scene,
    steps: Vec<Value>,
}

fn css(color: Color) -> String {
    let Color { red, green, blue, alpha } = color;
    format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
}

fn paint(paint: &Paint) -> String {
    match paint {
        Paint::Solid(color) => css(*color),
        // No control of CalcForms draws a gradient.
        Paint::LinearGradient { stops, .. } => stops.first().map(|stop| css(stop.1)).unwrap_or_default(),
    }
}

/// The color and width of a line, or `null` for none.
fn line(stroke: Option<&Stroke>) -> Value {
    stroke.map_or(Value::Null, |stroke| json!([paint(&stroke.paint), stroke.width]))
}

impl List<'_> {
    fn add(&mut self, step: Value) {
        self.steps.push(step);
    }

    fn edge(&mut self, r: RectF, border: EdgeBorder, inside: u8, near: Color, far: Color) {
        let EdgeBorder { left, top, right, bottom } = border;
        self.add(json!(["edge", r.x, r.y, r.w, r.h, inside, css(near), css(far), [left, top, right, bottom]]));
    }
}

impl PrimSink for List<'_> {
    fn push_transform(&mut self, t: Affine) {
        self.add(json!(["save", t.sx, t.sy, t.tx, t.ty]));
    }

    fn pop_transform(&mut self) {
        self.add(json!(["restore"]));
    }

    fn push_clip(&mut self, r: RectF) {
        self.add(json!(["clip", r.x, r.y, r.w, r.h]));
    }

    fn pop_clip(&mut self) {
        self.add(json!(["restore"]));
    }

    fn draw(&mut self, prim: &Prim) {
        match prim {
            Prim::FillRect { rect: r, paint: fill } => self.add(json!(["fill", r.x, r.y, r.w, r.h, paint(fill)])),
            Prim::Gradient { rect: r, stops, .. } => {
                self.add(json!(["fill", r.x, r.y, r.w, r.h, stops.first().map(|stop| css(stop.1))]));
            }
            Prim::StrokeRect { rect: r, stroke } => {
                self.add(json!(["frame", r.x, r.y, r.w, r.h, line(Some(stroke))]));
            }
            Prim::RoundRect { rect: r, radius, fill, stroke } => self.add(json!([
                "round", r.x, r.y, r.w, r.h, radius, fill.as_ref().map(paint), line(stroke.as_ref())
            ])),
            Prim::Ellipse { rect: r, fill, stroke } => {
                self.add(json!(["ellipse", r.x, r.y, r.w, r.h, fill.as_ref().map(paint), line(stroke.as_ref())]));
            }
            Prim::Line { a, b, stroke } => self.add(json!(["line", [a.x, a.y, b.x, b.y], false, null, line(Some(stroke))])),
            Prim::Polygon { pts, fill, stroke } => {
                let points: Vec<f32> = pts.iter().flat_map(|point| [point.x, point.y]).collect();
                self.add(json!(["line", points, true, fill.as_ref().map(paint), line(stroke.as_ref())]));
            }
            Prim::DrawText { run, rect, align, clip, paint: color, .. } => {
                let Some(run) = self.scene.text_run(*run) else { return };
                let spare = rect.w - run.metrics.advance;
                let left = rect.x
                    + match align {
                        TextAlign::Left => 0.0,
                        TextAlign::Center => spare / 2.0,
                        TextAlign::Right => spare,
                    };
                let height = run.metrics.ascent + run.metrics.descent;
                let base = rect.y + (rect.h - height) / 2.0 + run.metrics.ascent;
                let size = run.key.size_milli_pt as f32 / 1000.0;
                // The line under the access key's letter.
                let key = run
                    .accelerator
                    .and_then(|at| Some([*run.caret.stops.get(at)?, *run.caret.stops.get(at + 1)?]));
                let face = FontFace::of(run.key.font);
                let style = u8::from(face.bold) + 2 * u8::from(face.italic);
                let lines = u8::from(face.underline) + 2 * u8::from(face.strikethrough);
                // A page draws a face that it did not measure as the default one, as it was laid out.
                let name = PageLetters::told().and_then(|letters| letters.face(&face.name));
                let font = json!([name, style, lines, run.metrics.advance]);
                let step = json!(["text", run.source, left, base, size, paint(color), key, font]);
                if *clip {
                    // The page puts the line on whole pixels, which can take the feet of its letters out of its room.
                    self.push_clip(RectF::new(rect.x, rect.y - ROUNDING, rect.w, rect.h + 2.0 * ROUNDING));
                }
                self.add(step);
                if *clip {
                    self.pop_clip();
                }
            }
            Prim::DrawImage { image, src, dst, .. } => {
                let Some(picture) = Picture::of(*image) else { return };
                // The part of the picture, in parts of its whole size.
                let (w, h) = (picture.width, picture.height);
                let part = [src.x / w, src.y / h, src.w / w, src.h / h];
                self.add(json!(["picture", image.0.to_string(), part, dst.x, dst.y, dst.w, dst.h]));
            }
            Prim::DrawEdge { rect, effect, border, light, shadow } => {
                let (light, shadow) = (*light, *shadow);
                match effect {
                    EdgeEffect::Flat => self.edge(*rect, *border, 0, shadow, shadow),
                    EdgeEffect::Raised => self.edge(*rect, *border, 0, light, shadow),
                    EdgeEffect::Sunken => self.edge(*rect, *border, 0, shadow, light),
                    EdgeEffect::Etched => {
                        self.edge(*rect, *border, 0, shadow, light);
                        self.edge(*rect, *border, 1, light, shadow);
                    }
                    EdgeEffect::Bump => {
                        self.edge(*rect, *border, 0, light, shadow);
                        self.edge(*rect, *border, 1, shadow, light);
                    }
                }
            }
        }
    }
}

/// The letters of one face in one style, in parts of the font size.
#[derive(Clone, Debug, Default, PartialEq)]
struct Letters {
    /// From the base line to the top and to the bottom of the font.
    ascent: f32,
    descent: f32,
    /// The width of a letter that `widths` leaves out.
    other: f32,
    widths: BTreeMap<char, f32>,
}

/// Text measured with the letter widths of the canvas that draws the forms, which the canvas's
/// side reads out once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LetterWidths {
    tables: Vec<Letters>,
    /// For each face the page measured, its table in the four styles: regular, bold, italic, both.
    faces: BTreeMap<String, [usize; 4]>,
}

/// The letters of a table, and the tables and faces, that a page may tell.
const MOST_LETTERS: u64 = 65_536;
const MOST_TABLES: usize = 256;

/// What a page tells: numbers in ten-thousandths of the font size, and faces that share a table.
#[derive(serde::Deserialize)]
struct Told {
    /// The first and last letter of each run of letters that every table has.
    ranges: Vec<[u32; 2]>,
    /// Ascent, descent, the width of any other letter, then of each letter in `ranges`.
    tables: Vec<Vec<u32>>,
    /// The first is the default face.
    faces: Vec<(String, [usize; 4])>,
}

impl LetterWidths {
    pub fn read(told: &str) -> Result<Self, String> {
        let told: Told = serde_json::from_str(told).map_err(|error| error.to_string())?;
        // A page tells some hundreds of letters and a few faces.
        let many = told.ranges.iter().fold(0u64, |many, [first, last]| {
            many.saturating_add(u64::from(last.saturating_sub(*first)) + 1)
        });
        if many > MOST_LETTERS || told.tables.len() > MOST_TABLES || told.faces.len() > MOST_TABLES {
            return Err("more letter widths than a page measures".into());
        }
        let letters: Vec<char> =
            told.ranges.iter().flat_map(|[first, last]| *first..=*last).filter_map(char::from_u32).collect();
        let part = |number: u32| number as f32 / 10_000.0;
        let tables = told
            .tables
            .iter()
            .map(|table| match table.as_slice() {
                [ascent, descent, other, widths @ ..] if widths.len() == letters.len() => Ok(Letters {
                    ascent: part(*ascent),
                    descent: part(*descent),
                    other: part(*other),
                    widths: letters.iter().copied().zip(widths.iter().map(|width| part(*width))).collect(),
                }),
                _ => Err("a table without a width for each letter".to_owned()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if told.faces.is_empty() || told.faces.iter().any(|(_, styles)| styles.iter().any(|at| *at >= tables.len())) {
            return Err("a face without its table".into());
        }
        let default = told.faces[0].1;
        let mut faces: BTreeMap<_, _> = told.faces.into_iter().map(|(name, styles)| (name.to_lowercase(), styles)).collect();
        faces.insert(String::new(), default);
        Ok(Self { tables, faces })
    }

    /// The face as the page knows it, if it measured it.
    fn face(&self, name: &str) -> Option<String> {
        let name = name.to_lowercase();
        self.faces.contains_key(&name).then_some(name)
    }
}

impl TextShaper for LetterWidths {
    fn shape(&self, key: &TextKey, text: &str) -> TextRun {
        let size = key.size_milli_pt as f32 / 1000.0;
        let face = FontFace::of(key.font);
        let styles = self.faces.get(&face.name.to_lowercase()).or_else(|| self.faces.get(""));
        let style = usize::from(face.bold) + 2 * usize::from(face.italic);
        let none = Letters::default();
        let letters = styles.map_or(&none, |styles| &self.tables[styles[style]]);
        let mut at = 0.0;
        let mut stops = vec![at];
        stops.extend(text.chars().map(|letter| {
            at += letters.widths.get(&letter).unwrap_or(&letters.other) * size;
            at
        }));
        TextRun {
            id: text_run_id(key, text),
            key: key.clone(),
            glyphs: Vec::new(),
            metrics: RunMetrics {
                advance: at,
                ascent: letters.ascent * size,
                descent: letters.descent * size,
                line_gap: 0.0,
            },
            caret: CaretTable { stops },
            accelerator: key.accelerator_index.map(|index| index as usize),
            source: text.into(),
        }
    }
}

static PAGE_LETTERS: Mutex<Option<Arc<LetterWidths>>> = Mutex::new(None);

/// The text measure of the page that is connected to this process. The page tells its
/// [`LetterWidths`] when it loads, on whichever thread holds its connection.
#[derive(Clone, Copy, Debug)]
pub struct PageLetters;

impl PageLetters {
    /// Take the letter widths that a page told, as JSON.
    pub fn tell(widths: &str) -> Result<(), String> {
        let widths = LetterWidths::read(widths)?;
        *PAGE_LETTERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(widths));
        Ok(())
    }

    fn told() -> Option<Arc<LetterWidths>> {
        PAGE_LETTERS.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl TextShaper for PageLetters {
    fn shape(&self, key: &TextKey, text: &str) -> TextRun {
        match Self::told() {
            Some(widths) => widths.shape(key, text),
            None => calcforms_pal::scene::StubShaper.shape(key, text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_a_mouse_pointer_with_its_point() {
        let file = |kind: u8| [&[0, 0, kind, 0, 1, 0, 16, 32, 0, 0, 3, 0, 4, 1], &[0; 8][..]].concat();
        let point = |bytes: &[u8]| {
            let (handle, _) = Picture::keep(bytes).unwrap();
            let cursor = cursor(handle.0).unwrap();
            let (address, point) = cursor.split_once("\") ").unwrap();
            assert!(address.starts_with("url(\"data:image/"), "{address}");
            point.to_owned()
        };
        assert_eq!(point(&file(2)), "3 260, default");
        // An icon has the number of its planes and of its bits there.
        assert_eq!(point(&file(1)), "8 16, default");
        assert_eq!(cursor(12345), None);
    }

    #[test]
    fn text_is_measured_with_the_letters_of_its_face_and_style() {
        let widths = LetterWidths::read(
            r#"{"ranges":[[97,98]],"tables":[[9000,2000,10000,5000,6000],[9000,2000,10000,7000,8000]],
                "faces":[["Tahoma",[0,1,0,1]],["Arial",[1,1,1,1]]]}"#,
        )
        .unwrap();
        let width = |name: &str, style: u8, text: &str| {
            let key = TextKey {
                font: FontFace::id(name, style),
                size_milli_pt: 10_000,
                wrap_width_milli_pt: None,
                accelerator_index: None,
                device_scale_micros: None,
                device_em_pixels: None,
            };
            widths.shape(&key, text).metrics.advance
        };
        assert_eq!(width("Tahoma", 0, "ab"), 11.0);
        assert_eq!(width("Tahoma", 1, "ab"), 15.0);
        assert_eq!(width("ARIAL", 4, "a"), 7.0);
        assert_eq!(width("Not Measured", 0, "a\u{4e00}"), 15.0);
        assert!(LetterWidths::read(r#"{"ranges":[[97,98]],"tables":[[1,2,3,4]],"faces":[]}"#).is_err());
        assert!(LetterWidths::read(r#"{"ranges":[[0,4294967295]],"tables":[],"faces":[]}"#).unwrap_err().contains("more letter widths"));
    }

    /// A line of text on a tight room keeps the feet of its letters when the page draws it on the next whole pixel.
    #[test]
    fn dc_zjsg_6__a_line_of_text_has_room_for_whole_pixels() {
        use calcforms_pal::scene::{SceneNode, TextFlags};
        use calcforms_pal::{DpiScale, SurfaceSize};
        let widths = LetterWidths::read(r#"{"ranges":[[97,98]],"tables":[[9000,2000,10000,5000,6000]],"faces":[["Tahoma",[0,0,0,0]]]}"#).unwrap();
        let key = TextKey {
            font: FontFace::id("Tahoma", 0), size_milli_pt: 10_000, wrap_width_milli_pt: None, accelerator_index: None, device_scale_micros: None,
            device_em_pixels: None,
        };
        let run = widths.shape(&key, "ab");
        let mut scene = Scene::new(SurfaceSize { width: 100, height: 100 }, DpiScale { dpi_x: 96.0, dpi_y: 96.0, scale_x: None, scale_y: None }, NodeId(0));
        let rect = RectF::new(3.0, 5.0, 40.0, run.metrics.ascent + run.metrics.descent);
        let text = Prim::DrawText {
            run: run.id, rect, align: TextAlign::Left, wrap: false, clip: true, paint: Paint::Solid(Color::rgba(0, 0, 0, 255)), flags: TextFlags::default(),
        };
        scene.upsert_text_run(run);
        scene.nodes = vec![SceneNode { prims: vec![text], ..SceneNode::new(NodeId(0)) }];
        let steps = steps(&scene);
        let clip = steps.as_array().unwrap().iter().find(|step| step[0] == "clip").unwrap();
        let [x, y, w, h] = std::array::from_fn(|at| clip[at + 1].as_f64().unwrap() as f32);
        // One pixel of a screen at 100% is 0.75 points.
        assert!((x, w) == (rect.x, rect.w) && y <= rect.y - 0.75 && y + h >= rect.y + rect.h + 0.75, "{clip}");
    }
}
