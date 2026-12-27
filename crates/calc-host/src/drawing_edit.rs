//! New shapes, text boxes, lines and pictures, and what Arrange and the Shape Format tab do to selected ones.

use std::sync::Arc;

use calc_doc_model::{LineEnd, Shape, ShapeColour, ShapeFill, ShapeKind, ShapeLine};
use calc_value::SheetId;

use crate::shapes::{self, Points, ShapeChange, ShapeOrder};
use crate::{CellEdit, HostSession, HostState};

/// EMU in a point.
const EMU: f64 = 12_700.0;

/// The longest alternative text DNA Calc takes.
const MAX_ALT_TEXT: usize = 32_767;

/// An object that Insert adds.
#[derive(Clone, Debug, PartialEq)]
pub enum NewObject {
    /// A shape.
    Shape {
        /// The DrawingML preset name of its outline.
        outline: String,
        /// What it is called, before its number.
        caption: String,
    },
    /// A text box.
    TextBox,
    /// A straight line, with an arrowhead at its start and at its end or without.
    Line {
        /// Its arrowheads.
        arrows: (bool, bool),
        /// Whether it runs from right to left and from the bottom to the top.
        flips: (bool, bool),
    },
    /// A picture.
    Picture {
        /// Its MIME type.
        content_type: String,
        /// Its file.
        bytes: Arc<[u8]>,
        /// Its alternative text.
        description: Option<String>,
    },
}

/// A change of selected shapes and pictures.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawingChange {
    /// Their places in the drawing order.
    Order(ShapeOrder),
    /// Turned clockwise by so many degrees.
    Turn(i32),
    /// Mirrored left to right, or top to bottom.
    Flip {
        /// Whether left to right.
        horizontal: bool,
    },
    /// Two or more become one group.
    Group,
    /// Groups come apart.
    Ungroup,
    /// The text of one shape, a line for each paragraph.
    Text(String),
    /// The alternative text of one object, a chart too. Empty text takes it away.
    AltText(String),
    /// The color inside, or none.
    Fill(Option<ShapeColour>),
    /// Colors inside that run into each other.
    Blend(calc_doc_model::ShapeGradient),
    /// The color of the outline, or none.
    Outline(Option<ShapeColour>),
    /// The width of the outline in points.
    OutlineWidth(f64),
    /// The preset dash of the outline, by its DrawingML name.
    OutlineDash(&'static str),
    /// The arrowheads of lines and connectors. Other objects have none and stay as they are.
    Arrows {
        /// One at the line's start.
        start: bool,
        /// One at the line's end.
        end: bool,
    },
    /// How the text looks and where it stands. Objects that hold no text stay as they are.
    Font(ShapeFontChange),
    /// The shadow, or none.
    Shadow(Option<calc_doc_model::ShapeShadow>),
}

/// What changes about the text of a shape. What is not there stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeFontChange {
    /// The name of the typeface.
    pub face: Option<String>,
    /// The size in hundredths of a point.
    pub size: Option<i64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// The color, or the one the shape's style gives.
    pub color: Option<Option<ShapeColour>>,
    /// The alignment of every paragraph: `l`, `ctr`, `r` or `just`.
    pub across: Option<&'static str>,
    /// Where the text stands: `t`, `ctr` or `b`.
    pub down: Option<&'static str>,
}

impl ShapeFontChange {
    fn body(&self, shape: &Shape) -> calc_doc_model::ShapeBody {
        let mut body = shape.body.clone();
        // Parts of the text that differ keep what isn't changed.
        for run in body.runs.iter_mut().flatten() {
            run.face = self.face.clone().or(run.face.take());
            run.size = self.size.unwrap_or(run.size);
            run.bold = self.bold.unwrap_or(run.bold);
            run.italic = self.italic.unwrap_or(run.italic);
            run.underline = self.underline.unwrap_or(run.underline);
            run.colour = self.color.clone().unwrap_or(run.colour.take());
        }
        body.face = self.face.clone().or(body.face);
        body.size = self.size.or(body.size);
        body.bold = self.bold.unwrap_or(body.bold);
        body.italic = self.italic.unwrap_or(body.italic);
        body.underline = self.underline.unwrap_or(body.underline);
        body.colour = self.color.clone().unwrap_or(body.colour);
        if let Some(across) = self.across {
            body.alignment = vec![Some(across.to_owned()); shape.text.as_ref().map_or(1, |text| text.len().max(1))];
        }
        body.anchor = self.down.map(str::to_owned).or(body.anchor);
        body
    }
}

/// The one shape or picture of that name.
pub(crate) fn shape_named<'a>(host: &'a HostState, sheet: SheetId, name: &str) -> Result<&'a Shape, String> {
    let mut held = host.shapes(sheet).iter().filter(|shape| shape.name == name);
    held.next().filter(|_| held.next().is_none())
        .ok_or_else(|| "Select one object: its name is not on the sheet or is there twice.".into())
}

/// The arrowhead a line gets.
fn arrowhead() -> LineEnd {
    LineEnd { kind: "triangle".into(), width: None, length: None }
}

fn one(host: &HostState, sheet: SheetId, id: u32, chosen: &[u32], change: &DrawingChange) -> Result<Vec<CellEdit>, String> {
    let held = host.shapes(sheet);
    let at = held.iter().position(|shape| shape.id == id).ok_or("The object is not on the sheet any more.")?;
    let shape = &held[at];
    let change = match change {
        DrawingChange::Order(order) => {
            let passed = match order {
                ShapeOrder::Forward => &held[at + 1..(at + 2).min(held.len())],
                ShapeOrder::Front => &held[at + 1..],
                ShapeOrder::Backward => &held[at.saturating_sub(1)..at],
                ShapeOrder::Back => &held[..at],
            };
            // Selected objects keep their order among themselves.
            if passed.iter().all(|other| chosen.contains(&other.id)) {
                return Ok(Vec::new());
            }
            ShapeChange::Order { id, order: *order }
        }
        DrawingChange::Turn(degrees) => {
            ShapeChange::Rotate { id, rotation: (shape.rotation + i64::from(*degrees) * 60_000).rem_euclid(21_600_000) }
        }
        DrawingChange::Flip { horizontal } => ShapeChange::Flip { id, horizontal: *horizontal },
        DrawingChange::Ungroup => ShapeChange::Ungroup { id },
        DrawingChange::Text(text) => ShapeChange::Text { id, text: text.replace("\r\n", "\n").replace('\n', "\r") },
        DrawingChange::AltText(text) => {
            ShapeChange::Description { id, text: Some(text.clone()).filter(|text| !text.is_empty()) }
        }
        _ if shape.kind == ShapeKind::Group => return Err("Ungroup the objects first (dc-sei2d).".into()),
        DrawingChange::Fill(_) | DrawingChange::Blend(_) if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) => return Ok(Vec::new()),
        DrawingChange::Fill(color) => ShapeChange::Fill { id, fill: color.clone().map_or(ShapeFill::None, ShapeFill::Solid) },
        DrawingChange::Blend(gradient) => ShapeChange::Fill { id, fill: ShapeFill::Gradient(gradient.clone()) },
        DrawingChange::Outline(color) => {
            let mut line = shape.line.clone();
            line.hidden = color.is_none();
            line.colour.clone_from(color);
            ShapeChange::Line { id, line }
        }
        DrawingChange::OutlineWidth(points) => {
            let mut line = shape.line.clone();
            line.weight = Some((points * EMU).round() as i64);
            line.hidden = false;
            ShapeChange::Line { id, line }
        }
        DrawingChange::OutlineDash(dash) => {
            let line = ShapeLine { dash: Some((*dash).into()), hidden: false, ..shape.line.clone() };
            ShapeChange::Line { id, line }
        }
        DrawingChange::Arrows { .. } if shape.kind != ShapeKind::Connector => return Ok(Vec::new()),
        DrawingChange::Arrows { start, end } => {
            // An arrowhead that is there keeps its form.
            let end_of = |wanted: bool, held: &Option<LineEnd>| {
                let held = held.clone().filter(|held| held.kind != "none");
                wanted.then(|| held.unwrap_or_else(arrowhead))
            };
            let line = ShapeLine { head: end_of(*start, &shape.line.head), tail: end_of(*end, &shape.line.tail), ..shape.line.clone() };
            ShapeChange::Line { id, line }
        }
        DrawingChange::Font(_) if !matches!(shape.kind, ShapeKind::Shape | ShapeKind::TextBox) => return Ok(Vec::new()),
        DrawingChange::Font(change) => ShapeChange::Body { id, body: Box::new(change.body(shape)) },
        DrawingChange::Shadow(shadow) => ShapeChange::Shadow { id, shadow: shadow.clone() },
        DrawingChange::Group => unreachable!("a group is one step"),
    };
    shapes::prepare(host, sheet, host.revision().get(), change)
}

impl HostSession {
    /// Plan a new object in front of the others, in a rectangle of left, top, width and height in points.
    pub fn prepare_new_object(&self, sheet: SheetId, object: &NewObject, place: [f64; 4]) -> Result<Vec<CellEdit>, String> {
        let [left, top, width, height] = place.map(Points::new);
        let add = |kind, geometry: &str, flips, name| ShapeChange::Add {
            kind, geometry: geometry.into(), left, top, width, height, flips, name,
        };
        let id = self.host().next_drawing_id(sheet);
        let change = match object {
            NewObject::Shape { outline, caption } => {
                if calc_doc_model::preset_geometry::preset(outline, &[]).is_none() || caption.is_empty() || caption.len() > 100 {
                    return Err("Choose a shape of the list.".into());
                }
                add(ShapeKind::Shape, outline, (false, false), Some(format!("{caption} {}", id - 1)))
            }
            NewObject::TextBox => add(ShapeKind::TextBox, "rect", (false, false), None),
            NewObject::Line { arrows: (false, false), flips } => add(ShapeKind::Connector, "line", *flips, None),
            NewObject::Line { flips, .. } => add(ShapeKind::Connector, "straightConnector1", *flips, None),
            NewObject::Picture { content_type, bytes, description } => ShapeChange::AddPicture {
                left, top, width, height,
                content_type: content_type.clone(), bytes: bytes.clone(), description: description.clone(), link: None, name: None,
            },
        };
        let mut steps = vec![change];
        if let NewObject::Line { arrows, .. } = object && *arrows != (false, false) {
            let end = |on: bool| on.then(arrowhead);
            let line = ShapeLine { head: end(arrows.0), tail: end(arrows.1), ..Default::default() };
            steps.push(ShapeChange::Line { id, line });
        }
        if *object == NewObject::TextBox {
            // As Excel writes a text box that Insert made: white, with a thin line of half its brightness.
            let paper = ShapeColour::Scheme("lt1".into());
            let line = ShapeColour::Modified(Box::new(paper.clone()), vec![("shade".into(), 50_000)]);
            steps.push(ShapeChange::Fill { id, fill: ShapeFill::Solid(paper) });
            steps.push(ShapeChange::Line {
                id, line: calc_doc_model::ShapeLine { weight: Some(9_525), colour: Some(line), ..Default::default() },
            });
        }
        self.prepare_steps(steps, |host, change| shapes::prepare(host, sheet, host.revision().get(), change))
    }

    /// Plan a change to the shapes and pictures of these names, all of them or none.
    pub fn prepare_drawing_change(&self, sheet: SheetId, names: &[String], change: &DrawingChange) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        if let DrawingChange::AltText(text) = change {
            if names.len() != 1 {
                return Err("Select one object.".into());
            }
            if text.chars().count() > MAX_ALT_TEXT || text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
                return Err(format!("Use a description of up to {MAX_ALT_TEXT} characters."));
            }
            if let Some(chart) = host.model().definitions().charts(sheet).iter().find(|chart| chart.name == names[0]) {
                return crate::chart::prepare_description(host, sheet, &chart.part, text);
            }
        }
        if host.model().definitions().charts(sheet).iter().any(|chart| names.contains(&chart.name)) {
            return Err("A chart cannot be ordered, turned, grouped or colored this way yet (dc-sei2d).".into());
        }
        let mut chosen = names.iter().map(|name| Ok(shape_named(host, sheet, name)?.id)).collect::<Result<Vec<u32>, String>>()?;
        if let DrawingChange::Text(_) = change && chosen.len() != 1 {
            return Err("Select one shape or text box.".into());
        }
        if *change == DrawingChange::Group {
            return shapes::prepare(host, sheet, host.revision().get(), ShapeChange::Group { ids: chosen });
        }
        // What moves up begins with the topmost, what moves down with the lowest, so that they keep their order.
        chosen.sort_by_key(|id| host.shapes(sheet).iter().position(|shape| shape.id == *id));
        if matches!(change, DrawingChange::Order(ShapeOrder::Forward | ShapeOrder::Back)) {
            chosen.reverse();
        }
        let steps = chosen.clone();
        self.prepare_steps(steps, |host, id| one(host, sheet, id, &chosen, change))
    }
}
