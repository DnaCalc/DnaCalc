//! A form's drawing as one list of plain steps in painting order, so that a page or a window
//! can draw it with no knowledge of CalcForms' scene.
//!
//! Each step is an array: its name, then numbers in points and colors as CSS text.
//! `save` (scale x, scale y, move x, move y) and `clip` (rectangle) hold until their `restore`.
//! A line `width` of 0 is one pixel of the screen.

use calcforms_pal::Color;
use calcforms_pal::scene::{
    Affine, CaretTable, EdgeBorder, EdgeEffect, Paint, Prim, PrimSink, RectF, RunMetrics, Scene, Stroke, TextAlign,
    TextKey, TextRun, TextShaper, render_full, text_run_id,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// The steps that draw `scene` whole.
pub(crate) fn steps(scene: &Scene) -> Value {
    let mut list = List { scene, steps: Vec::new() };
    render_full(scene, &mut list);
    Value::Array(list.steps)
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
                let step = json!(["text", run.source, left, base, size, paint(color), key]);
                if *clip {
                    self.push_clip(*rect);
                }
                self.add(step);
                if *clip {
                    self.pop_clip();
                }
            }
            // CalcForms has no pictures yet.
            Prim::DrawImage { .. } => {}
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

/// Text measured with the letter widths of the canvas that draws the forms, which the canvas's
/// side reads out once. All sizes are parts of the font size.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct LetterWidths {
    /// From the base line to the top of the font.
    pub ascent: f32,
    /// From the base line to the bottom of the font.
    pub descent: f32,
    /// The width of a letter that `letters` leaves out.
    pub other: f32,
    /// The width of each letter.
    pub letters: BTreeMap<char, f32>,
}

impl TextShaper for LetterWidths {
    fn shape(&self, key: &TextKey, text: &str) -> TextRun {
        let size = key.size_milli_pt as f32 / 1000.0;
        let mut at = 0.0;
        let mut stops = vec![at];
        stops.extend(text.chars().map(|letter| {
            at += self.letters.get(&letter).unwrap_or(&self.other) * size;
            at
        }));
        TextRun {
            id: text_run_id(key, text),
            key: key.clone(),
            glyphs: Vec::new(),
            metrics: RunMetrics {
                advance: at,
                ascent: self.ascent * size,
                descent: self.descent * size,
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
        let widths: LetterWidths = serde_json::from_str(widths).map_err(|error| error.to_string())?;
        *PAGE_LETTERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(widths));
        Ok(())
    }
}

impl TextShaper for PageLetters {
    fn shape(&self, key: &TextKey, text: &str) -> TextRun {
        let widths = PAGE_LETTERS.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match widths {
            Some(widths) => widths.shape(key, text),
            None => calcforms_calcvba_adapter::StubShaper.shape(key, text),
        }
    }
}
