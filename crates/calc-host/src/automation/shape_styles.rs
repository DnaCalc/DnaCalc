//! `Shape.ShapeStyle` and `BackgroundStyle`, the looks that Excel offers for shapes and lines, glow, soft edges and
//! reflections, and `PickUp` with `Apply` (dc-3zb90). What each look is made of was read from the shapes that Excel
//! 16.0.20729 saved after a macro had gone through all of them.
use super::chart_parts::one;
use super::drawing_facts::{transparency, with_transparency};
use super::report_draw::number;
use super::*;
use crate::ShapeChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{
    LineEnd, Shape, ShapeColour, ShapeEffects, ShapeFill, ShapeGlow, ShapeGradient, ShapeKind, ShapeLine, ShapeReflection, ShapeStyle,
    ShapeStyleRef,
};
use calc_object_model::{Handler, ReportItem, ShapeLook};

const EMU: f64 = 12_700.0;
/// A number that a shape without the effect answers.
pub(super) const UNSET: f32 = i32::MIN as f32;
/// The colors in the order of the looks.
const COLOURS: [&str; 7] = ["dk1", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];
/// `SoftEdgeFormat.Type` from 1 on, in EMU.
const EDGES: [i64; 6] = [12_700, 31_750, 63_500, 127_000, 317_500, 635_000];
/// `ReflectionFormat.Type` from 1 on: how opaque at the start and the end, the size, and the distance.
const REFLECTIONS: [(i64, i64, i64, i64); 9] = [
    (52_000, 300, 35_000, 0), (50_000, 300, 55_000, 0), (50_000, 300, 90_000, 0),
    (50_000, 300, 38_500, 50_800), (50_000, 300, 55_500, 50_800), (50_000, 300, 90_000, 50_800),
    (50_000, 275, 40_000, 101_600), (50_000, 300, 55_500, 101_600), (50_000, 295, 92_000, 101_600),
];

fn wrong() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() { Ok(()) } else { Err(geometry::bad_count()) }
}

fn scheme(name: &str) -> ShapeColour {
    ShapeColour::Scheme(name.to_owned())
}

fn changed(colour: &str, modifiers: &[(&str, i64)]) -> ShapeColour {
    ShapeColour::Modified(Box::new(scheme(colour)), modifiers.iter().map(|(name, value)| ((*name).to_owned(), *value)).collect())
}

/// What a look gives a shape.
#[derive(Clone, PartialEq)]
struct Look {
    style: ShapeStyle,
    fill: ShapeFill,
    line: ShapeLine,
}

/// The references of a look to the theme's formats: each number with its color.
fn references(line: (i64, ShapeColour), fill: (i64, ShapeColour), effect: (i64, ShapeColour), font: &str) -> ShapeStyle {
    let held = |(index, colour)| ShapeStyleRef { index, colour: Some(colour) };
    ShapeStyle { line: held(line), fill: held(fill), effect: held(effect), font: Some(scheme(font)) }
}

/// An outline that a look states itself.
fn outline(weight: i64, colour: &str, dash: &str, head: &str, tail: &str) -> ShapeLine {
    let end = |kind: &str| Some(LineEnd { kind: kind.to_owned(), width: Some("med".into()), length: Some("med".into()) });
    ShapeLine {
        weight: Some(weight), colour: Some(scheme(colour)), dash: Some(dash.to_owned()), head: end(head), tail: end(tail), ..Default::default()
    }
}

/// The look with the number `asked`: 1 to 77 for shapes, 10001 to 10042 for lines.
fn look(asked: i64) -> Option<Look> {
    let lines = asked > 10_000;
    let place = usize::try_from(if lines { asked - 10_001 } else { asked - 1 }).ok()?;
    let (row, colour) = (place / 7, COLOURS[place % 7]);
    let own = |index| (index, scheme(colour));
    let none = |font: &str| {
        let none = ShapeStyleRef::default;
        ShapeStyle { line: none(), fill: none(), effect: none(), font: Some(scheme(font)) }
    };
    let bare = || ShapeLine { hidden: true, ..Default::default() };
    if lines {
        let (style, line) = match row {
            0..=2 => {
                let row = row as i64;
                (references(own(row + 1), own(0), own(row), "tx1"), ShapeLine::default())
            }
            3 => (none("tx1"), outline(19_050, colour, "dash", "none", "none")),
            4 => (none("tx1"), outline(19_050, colour, "solid", "none", "arrow")),
            5 => (none("tx1"), outline(19_050, colour, "solid", "arrow", "arrow")),
            _ => return None,
        };
        return Some(Look { style, fill: ShapeFill::Style, line });
    }
    let themed = |style| Look { style, fill: ShapeFill::Style, line: ShapeLine::default() };
    Some(match row {
        0 => themed(references(own(2), (1, scheme("lt1")), own(0), "dk1")),
        1 => themed(references((2, changed(colour, &[("shade", 15_000)])), own(1), own(0), "lt1")),
        2 => themed(references((3, scheme("lt1")), own(1), own(1), "lt1")),
        3 => themed(references(own(1), own(2), own(1), "dk1")),
        4 => themed(references(own(1), own(3), own(2), "lt1")),
        5 => themed(references(own(0), own(3), own(3), "lt1")),
        6 => Look { style: none(colour), fill: ShapeFill::None, line: bare() },
        7 => Look { style: none(colour), fill: ShapeFill::None, line: outline(9_525, colour, "solid", "none", "none") },
        8 => Look { style: none("lt1"), fill: ShapeFill::Solid(changed(colour, &[("alpha", 50_000)])), line: bare() },
        9 => Look { style: none("lt1"), fill: ShapeFill::Solid(scheme(colour)), line: bare() },
        10 => Look {
            style: none("lt1"),
            fill: ShapeFill::Gradient(ShapeGradient {
                stops: vec![
                    (0, changed(colour, &[("lumMod", 67_000)])),
                    (48_000, changed(colour, &[("lumMod", 97_000), ("lumOff", 3_000)])),
                    (100_000, changed(colour, &[("lumMod", 60_000), ("lumOff", 40_000)])),
                ],
                angle: Some(16_200_000),
                scaled: true,
                ..Default::default()
            }),
            line: bare(),
        },
        _ => return None,
    })
}

/// The look with what makes no difference to it left out, to compare two.
fn plain(mut look: Look) -> Look {
    for held in [&mut look.style.line, &mut look.style.fill, &mut look.style.effect] {
        if held.index == 0 {
            held.colour = None;
        }
    }
    look.line.dash = look.line.dash.filter(|dash| dash != "solid");
    for end in [&mut look.line.head, &mut look.line.tail] {
        *end = end.take().filter(|end| end.kind != "none").map(|end| LineEnd { kind: end.kind, ..Default::default() });
    }
    look
}

/// The number of the look a shape has; 0 for one that has something of its own.
fn number_of(shape: &Shape) -> i64 {
    if shape.shadow.is_some() || shape.effects != ShapeEffects::default() || !matches!(shape.kind, ShapeKind::Shape | ShapeKind::Connector) {
        return 0;
    }
    let style = match (&shape.style, shape.kind) {
        (Some(style), _) => style.clone(),
        (None, ShapeKind::Connector) => look(10_009).expect("a line's look").style,
        (None, _) => look(9).expect("a shape's look").style,
    };
    let held = plain(Look { style, fill: shape.fill.clone(), line: shape.line.clone() });
    (1..=77).chain(10_001..=10_042).find(|asked| look(*asked).map(plain).as_ref() == Some(&held)).unwrap_or(0)
}

/// The backgrounds: three fills of the theme, each in four colors.
fn background(asked: i64) -> Option<ShapeStyleRef> {
    (1..=12).contains(&asked).then(|| ShapeStyleRef {
        index: 1_001 + (asked - 1) / 4,
        colour: Some(scheme(["lt1", "lt2", "dk2", "dk1"][(asked as usize - 1) % 4])),
    })
}

/// The reflection a shape gets when a macro sets only one of its measures.
fn whole_reflection() -> ShapeReflection {
    ShapeReflection { blur: 0, start: 100_000, end: 0, size: 100_000, distance: 0 }
}

fn preset_reflection(asked: i64) -> Option<ShapeReflection> {
    let (start, end, size, distance) = *REFLECTIONS.get(usize::try_from(asked - 1).ok()?)?;
    Some(ShapeReflection { blur: 6_350, start, end, size, distance })
}

/// A number from 0 to `most`.
fn within(call: &Call<'_>, most: f64) -> Result<f64, AutoError> {
    let value = number(one(call)?)?;
    if (0.0..=most).contains(&value) { Ok(value) } else { Err(wrong()) }
}

impl WorkbookAutomation {
    pub(super) fn register_shape_styles(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        on("Shape", "ShapeStyle", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(number_of(&m.own_shape(t)?) as i32))
        });
        on("Shape", "ShapeStyle", Put, |m, t, c| {
            let look = look(geometry::integer(one(c)?)?).ok_or_else(wrong)?;
            let id = Self::look_id(t)?;
            m.shape_command(t, c, ShapeChange::Look {
                id, style: Some(Box::new(look.style)), fill: look.fill, line: Box::new(look.line), shadow: None, effects: ShapeEffects::default(),
                body: None,
            })
        });
        on("Shape", "BackgroundStyle", Get, |m, t, c| {
            no_args(c)?;
            let shape = m.own_shape(t)?;
            let held = shape.style.as_ref().filter(|_| shape.fill == ShapeFill::Style).map(|style| &style.fill);
            Ok(AutoValue::I4((1..=12).find(|asked| background(*asked).as_ref() == held).unwrap_or(0) as i32))
        });
        on("Shape", "BackgroundStyle", Put, |m, t, c| {
            let fill = background(geometry::integer(one(c)?)?).ok_or_else(wrong)?;
            let shape = m.own_shape(t)?;
            let style = shape.style.clone().or_else(|| look(9).map(|look| look.style)).unwrap_or_default();
            m.shape_command(t, c, ShapeChange::Look {
                id: shape.id, style: Some(Box::new(ShapeStyle { fill, ..style })), fill: ShapeFill::Style, line: Box::new(shape.line),
                shadow: shape.shadow, effects: shape.effects, body: None,
            })
        });
        on("Shape", "PickUp", Method, |m, t, c| {
            no_args(c)?;
            let shape = m.own_shape(t)?;
            *m.picked_up.borrow_mut() = Some(Box::new(shape));
            Ok(AutoValue::Empty)
        });
        on("Shape", "Apply", Method, |m, t, c| {
            no_args(c)?;
            let held = m.picked_up.borrow().clone().ok_or_else(|| AutoError::excel(1004, ""))?;
            let shape = m.own_shape(t)?;
            // The look of the text goes along, not the text, nor how it breaks and where it stands.
            let from = &held.body;
            let first = from.runs.iter().flatten().next();
            let body = calc_doc_model::ShapeBody {
                size: first.map(|run| run.size).or(from.size),
                face: first.and_then(|run| run.face.clone()).or_else(|| from.face.clone()),
                bold: first.map_or(from.bold, |run| run.bold),
                italic: first.map_or(from.italic, |run| run.italic),
                underline: first.map_or(from.underline, |run| run.underline),
                colour: first.and_then(|run| run.colour.clone()).or_else(|| from.colour.clone()),
                runs: Vec::new(),
                ..shape.body
            };
            m.shape_command(t, c, ShapeChange::Look {
                id: shape.id,
                style: held.style.or_else(|| look(if held.kind == ShapeKind::Connector { 10_009 } else { 9 }).map(|look| look.style)).map(Box::new),
                fill: held.fill, line: Box::new(held.line), shadow: held.shadow, effects: held.effects, body: Some(Box::new(body)),
            })
        });

        for (member, class) in [("Glow", "GlowFormat"), ("SoftEdge", "SoftEdgeFormat"), ("Reflection", "ReflectionFormat")] {
            let _ = class;
            on("Shape", member, Get, |m, t, c| {
                Self::shape_only(t)?;
                match c.member.name.as_str() {
                    "Glow" => m.look_part(t, c, "GlowFormat", ShapeLook::Glow),
                    "SoftEdge" => m.look_part(t, c, "SoftEdgeFormat", ShapeLook::SoftEdge),
                    _ => m.look_part(t, c, "ReflectionFormat", ShapeLook::Reflection),
                }
            });
        }
        on("GlowFormat", "Color", Get, |m, t, c| m.look_part(t, c, "ColorFormat", ShapeLook::GlowColour));
        on("GlowFormat", "Radius", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R4(m.own_shape(t)?.effects.glow.map_or(0.0, |glow| glow.radius as f64 / EMU) as f32))
        });
        on("GlowFormat", "Radius", Put, |m, t, c| {
            let radius = (within(c, 150.0)? * EMU).round() as i64;
            m.change_effects(t, c, |effects| {
                if radius == 0 {
                    effects.glow = None;
                } else {
                    let colour = effects.glow.take().map_or(ShapeColour::Rgb(0), |glow| glow.colour);
                    effects.glow = Some(ShapeGlow { radius, colour });
                }
            })
        });
        on("GlowFormat", "Transparency", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R4(m.own_shape(t)?.effects.glow.map_or(UNSET, |glow| transparency(&glow.colour) as f32)))
        });
        on("GlowFormat", "Transparency", Put, |m, t, c| {
            let clear = within(c, 1.0)?;
            m.change_effects(t, c, |effects| {
                let glow = effects.glow.take().unwrap_or(ShapeGlow { radius: 0, colour: ShapeColour::Rgb(0) });
                effects.glow = Some(ShapeGlow { colour: with_transparency(glow.colour, clear), ..glow });
            })
        });
        on("SoftEdgeFormat", "Type", Get, |m, t, c| {
            no_args(c)?;
            let held = m.own_shape(t)?.effects.soft_edge;
            Ok(AutoValue::I4(EDGES.iter().position(|radius| Some(*radius) == held).map_or(0, |at| at as i32 + 1)))
        });
        on("SoftEdgeFormat", "Type", Put, |m, t, c| {
            let asked = geometry::integer(one(c)?)?;
            let edge = match asked {
                0 => None,
                _ => Some(*usize::try_from(asked - 1).ok().and_then(|at| EDGES.get(at)).ok_or_else(wrong)?),
            };
            m.change_effects(t, c, |effects| effects.soft_edge = edge)
        });
        on("SoftEdgeFormat", "Radius", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R4((m.own_shape(t)?.effects.soft_edge.unwrap_or(0) as f64 / EMU) as f32))
        });
        on("SoftEdgeFormat", "Radius", Put, |m, t, c| {
            let radius = (within(c, 100.0)? * EMU).round() as i64;
            m.change_effects(t, c, |effects| effects.soft_edge = Some(radius).filter(|radius| *radius > 0))
        });
        for member in ["Type", "Transparency", "Size", "Offset", "Blur"] {
            on("ReflectionFormat", member, Get, |m, t, c| {
                no_args(c)?;
                let held = m.own_shape(t)?.effects.reflection;
                Ok(match c.member.name.as_str() {
                    "Type" => AutoValue::I4(match held {
                        None => 0,
                        Some(_) => (1..=9).find(|asked| preset_reflection(*asked) == held).unwrap_or(-2) as i32,
                    }),
                    "Transparency" => AutoValue::R4(held.map_or(UNSET, |held| (1.0 - held.start as f64 / 100_000.0) as f32)),
                    "Size" => AutoValue::R4(held.map_or(100.0, |held| (held.size as f64 / 1_000.0) as f32)),
                    "Offset" => AutoValue::R4(held.map_or(UNSET, |held| (held.distance as f64 / EMU) as f32)),
                    _ => AutoValue::R4(held.map_or(0.0, |held| (held.blur as f64 / EMU) as f32)),
                })
            });
            on("ReflectionFormat", member, Put, |m, t, c| {
                let name = c.member.name.as_str();
                let held = if name == "Type" {
                    match geometry::integer(one(c)?)? {
                        0 => None,
                        asked => Some(preset_reflection(asked).ok_or_else(wrong)?),
                    }
                } else {
                    let value = within(c, if name == "Transparency" { 1.0 } else { 100.0 })?;
                    let mut held = m.own_shape(t)?.effects.reflection.unwrap_or_else(whole_reflection);
                    match name {
                        "Transparency" => held.start = ((1.0 - value) * 100_000.0).round() as i64,
                        "Size" => held.size = (value * 1_000.0).round() as i64,
                        "Offset" => held.distance = (value * EMU).round() as i64,
                        _ => held.blur = (value * EMU).round() as i64,
                    }
                    Some(held)
                };
                m.change_effects(t, c, |effects| effects.reflection = held)
            });
        }
    }

    /// The shape itself, without what its style takes from the theme.
    fn own_shape(&self, target: &ObjectRef) -> Result<Shape, AutoError> {
        let id = Self::look_id(target)?;
        self.read_host(target, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.clone()))
    }

    /// Changes glow, soft edges and reflection. The shape keeps the shadow it shows.
    pub(super) fn change_effects(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ShapeEffects)) -> Reply {
        let shape = self.look_read(target, |shape| Ok(shape.clone()))?;
        let mut effects = shape.effects;
        change(&mut effects);
        effects.own = true;
        self.shape_command(target, call, ShapeChange::Effects { id: shape.id, shadow: shape.shadow, effects })
    }
}
