//! Arrange on Page Layout and on the Shape Format and Picture Format tabs, and the colors of a shape.

use calc_skin::grid::Sheet;
use calc_skin::{
    DrawingEdit, FormatColor, HorizontalAlignment, ModelChange, ObjectFrame, ObjectRect, TextLook, VerticalAlignment, WorksheetObjects,
};
use dna_kit::charts::{NO_OBJECT, change};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::edits::in_common;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::object_drag::{Drawn, INCH};
use super::model_batch;

/// Commands that do one thing to every selected object.
const EDITS: [(&str, &str, DrawingEdit); 11] = [
    ("grid.bring-forward", "Bring Forward", DrawingEdit::BringForward),
    ("grid.bring-to-front", "Bring to Front", DrawingEdit::BringToFront),
    ("grid.send-backward", "Send Backward", DrawingEdit::SendBackward),
    ("grid.send-to-back", "Send to Back", DrawingEdit::SendToBack),
    ("grid.rotate-right", "Rotate Right 90°", DrawingEdit::Turn(90)),
    ("grid.rotate-left", "Rotate Left 90°", DrawingEdit::Turn(-90)),
    ("grid.flip-vertical", "Flip Vertical", DrawingEdit::FlipVertical),
    ("grid.flip-horizontal", "Flip Horizontal", DrawingEdit::FlipHorizontal),
    ("grid.shape-no-fill", "No Fill", DrawingEdit::Fill(None)),
    ("grid.shape-no-outline", "No Outline", DrawingEdit::Outline(None)),
    ("grid.ungroup-objects", "Ungroup", DrawingEdit::Ungroup),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arrange {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// Equal gaps from the first to the last object.
    Across,
    Down,
}

const PLACES: [(&str, &str, Arrange); 8] = [
    ("grid.align-objects-left", "Align Left", Arrange::Left),
    ("grid.align-objects-center", "Align Center", Arrange::Center),
    ("grid.align-objects-right", "Align Right", Arrange::Right),
    ("grid.align-objects-top", "Align Top", Arrange::Top),
    ("grid.align-objects-middle", "Align Middle", Arrange::Middle),
    ("grid.align-objects-bottom", "Align Bottom", Arrange::Bottom),
    ("grid.distribute-objects-across", "Distribute Horizontally", Arrange::Across),
    ("grid.distribute-objects-down", "Distribute Vertically", Arrange::Down),
];

fn arranged(rects: &[ObjectRect], arrange: Arrange) -> Vec<ObjectRect> {
    let least = |of: fn(&ObjectRect) -> f64| rects.iter().map(of).fold(f64::INFINITY, f64::min);
    let most = |of: fn(&ObjectRect) -> f64| rects.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
    let (left, right) = (least(|rect| rect.x), most(|rect| rect.x + rect.width));
    let (top, bottom) = (least(|rect| rect.y), most(|rect| rect.y + rect.height));
    let mut moved = rects.to_vec();
    for rect in &mut moved {
        match arrange {
            Arrange::Left => rect.x = left,
            Arrange::Center => rect.x = (left + right - rect.width) / 2.0,
            Arrange::Right => rect.x = right - rect.width,
            Arrange::Top => rect.y = top,
            Arrange::Middle => rect.y = (top + bottom - rect.height) / 2.0,
            Arrange::Bottom => rect.y = bottom - rect.height,
            Arrange::Across | Arrange::Down => {}
        }
    }
    if matches!(arrange, Arrange::Across | Arrange::Down) && rects.len() > 2 {
        let across = arrange == Arrange::Across;
        let (start, length): (fn(&ObjectRect) -> f64, fn(&ObjectRect) -> f64) =
            if across { (|rect| rect.x, |rect| rect.width) } else { (|rect| rect.y, |rect| rect.height) };
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by(|&a, &b| start(&rects[a]).total_cmp(&start(&rects[b])));
        let room = if across { right - left } else { bottom - top };
        let gap = (room - rects.iter().map(length).sum::<f64>()) / (rects.len() - 1) as f64;
        let mut at = if across { left } else { top };
        for index in order {
            *(if across { &mut moved[index].x } else { &mut moved[index].y }) = at;
            at += length(&rects[index]) + gap;
        }
    }
    moved
}

fn chosen(session: Session) -> Result<(Sheet, Vec<String>), String> {
    let selection = session.selection().ok_or(NO_OBJECT)?;
    let (sheet, names) = selection.target.object_names().ok_or(NO_OBJECT)?;
    Ok((sheet, names.to_vec()))
}

fn place(session: Session, label: &str, arrange: Arrange) -> Result<(), String> {
    let (sheet, names) = chosen(session)?;
    let several = if matches!(arrange, Arrange::Across | Arrange::Down) { 3 } else { 2 };
    let places: Vec<(String, ObjectFrame)> = session.mounted::<Drawn>().0.with_value(|drawn| {
        let held: Vec<_> = names.iter().filter_map(|name| Some((name, drawn.rect(sheet, name)?))).collect();
        let rects: Vec<_> = held.iter().map(|(_, rect)| *rect).collect();
        if rects.len() < several {
            return Vec::new();
        }
        held.iter().zip(arranged(&rects, arrange)).filter(|((_, before), after)| before != after)
            .map(|((name, _), rect)| ((*name).clone(), drawn.frame(sheet, rect))).collect()
    });
    if names.len() < several {
        return Err(format!("Select {} or more objects.", if several == 3 { "three" } else { "two" }));
    }
    if !places.is_empty() {
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        session.submit(model_batch(stamp, label, ModelChange::PlaceObjects { sheet, places }));
    }
    Ok(())
}

/// How the text of the selected shapes looks, as far as it is one look.
pub(super) fn text_look(objects: &WorksheetObjects, names: &[String]) -> Option<TextLook> {
    let points = |pixels: f64| ((pixels * 75.0).round() / 100.0).to_string();
    in_common(objects.drawings.iter().filter(|drawing| names.contains(&drawing.name)).filter_map(|drawing| {
        let text = drawing.appearance.as_ref()?.text.as_ref()?;
        let across = |align: &str| match align {
            "ctr" => HorizontalAlignment::Center,
            "r" => HorizontalAlignment::Right,
            "just" => HorizontalAlignment::Justify,
            _ => HorizontalAlignment::Left,
        };
        let down = match text.anchor.as_str() {
            "ctr" => VerticalAlignment::Center,
            "b" => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Top,
        };
        let one = |face: &Option<String>, size: f64, bold, italic, underline, align: &str| TextLook {
            face: face.clone().or_else(|| text.face.clone()), size: Some(points(size)), bold: Some(bold), italic: Some(italic), underline: Some(underline),
            color: None, across: Some(across(align)), down: Some(down),
        };
        in_common(text.paragraphs.iter().flat_map(|paragraph| {
            let whole = paragraph.runs.is_empty().then(|| one(&None, text.size, text.bold, text.italic, text.underline, &paragraph.align));
            whole.into_iter().chain(paragraph.runs.iter().map(|run| one(&run.face, run.size, run.bold, run.italic, run.underline, &paragraph.align)))
        }))
    }))
}

/// The arrow keys move the selected objects, and with Ctrl by one pixel (Microsoft's blog "Nudging"). How far Excel
/// goes without Ctrl is not published; it is asked in dc-sei2d.
const NUDGES: [(&str, &str, &str, f64, f64); 8] = [
    ("grid.nudge-left", "Move Object Left", "ArrowLeft", -NUDGE, 0.0),
    ("grid.nudge-right", "Move Object Right", "ArrowRight", NUDGE, 0.0),
    ("grid.nudge-up", "Move Object Up", "ArrowUp", 0.0, -NUDGE),
    ("grid.nudge-down", "Move Object Down", "ArrowDown", 0.0, NUDGE),
    ("grid.nudge-left-pixel", "Move Object Left One Pixel", "Ctrl+ArrowLeft", -1.0, 0.0),
    ("grid.nudge-right-pixel", "Move Object Right One Pixel", "Ctrl+ArrowRight", 1.0, 0.0),
    ("grid.nudge-up-pixel", "Move Object Up One Pixel", "Ctrl+ArrowUp", 0.0, -1.0),
    ("grid.nudge-down-pixel", "Move Object Down One Pixel", "Ctrl+ArrowDown", 0.0, 1.0),
];
const NUDGE: f64 = 10.0;

/// The rectangles moved together, as far as the sheet's top left corner lets them.
fn nudged(rects: &[ObjectRect], dx: f64, dy: f64) -> Vec<ObjectRect> {
    let least = |of: fn(&ObjectRect) -> f64| rects.iter().map(of).fold(f64::INFINITY, f64::min);
    let (dx, dy) = (dx.max(-least(|rect| rect.x)), dy.max(-least(|rect| rect.y)));
    rects.iter().map(|rect| ObjectRect { x: rect.x + dx, y: rect.y + dy, ..*rect }).collect()
}

fn nudge(session: Session, label: &str, dx: f64, dy: f64) -> Result<(), String> {
    // In a chart that is selected alone the arrow keys go through its parts: up and right to the next, down and left to
    // the one before (Microsoft's "Keyboard shortcuts in Excel", charts). With Ctrl they move it as they do any object.
    if dx.abs().max(dy.abs()) == NUDGE && super::chart_parts::step(session, dx > 0.0 || dy < 0.0, dx != 0.0) {
        return Ok(());
    }
    let (sheet, names) = chosen(session)?;
    let places: Vec<(String, ObjectFrame)> = session.mounted::<Drawn>().0.with_value(|drawn| {
        let held: Vec<_> = names.iter().filter_map(|name| Some((name, drawn.rect(sheet, name)?))).collect();
        let rects: Vec<_> = held.iter().map(|(_, rect)| *rect).collect();
        let scale = drawn.scale();
        held.iter().zip(nudged(&rects, dx * scale, dy * scale)).filter(|((_, before), after)| before != after)
            .map(|((name, _), rect)| ((*name).clone(), drawn.frame(sheet, rect))).collect()
    });
    if !places.is_empty() {
        let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
        session.submit(model_batch(stamp, label, ModelChange::PlaceObjects { sheet, places }));
    }
    Ok(())
}

/// Excel's largest object is 22.75 feet long: 1,584 points for a line's width, and 169.3 inches for a side.
const LONGEST: f64 = 169.3;

/// A length as a person types it: a number of inches, or one with its unit.
fn inches(typed: &str) -> Option<f64> {
    let typed = typed.trim();
    let units = [("\"", 1.0), ("in", 1.0), ("cm", 1.0 / 2.54), ("mm", 1.0 / 25.4), ("pt", 1.0 / 72.0), ("px", 1.0 / INCH)];
    let (number, unit) = units.iter().find_map(|(unit, inch)| Some((typed.strip_suffix(unit)?, *inch))).unwrap_or((typed, 1.0));
    let inches = number.trim().replace(',', ".").parse::<f64>().ok()? * unit;
    (0.0..=LONGEST).contains(&inches).then_some(inches)
}

/// One object with this height or width. A picture keeps its proportions, as Excel's pictures do.
fn sized(rect: ObjectRect, side: f64, height: bool, locked: bool) -> ObjectRect {
    let old = if height { rect.height } else { rect.width };
    let factor = if locked && old > 0.0 { side / old } else { 1.0 };
    if height {
        ObjectRect { height: side, width: rect.width * factor, ..rect }
    } else {
        ObjectRect { width: side, height: rect.height * factor, ..rect }
    }
}

fn size(session: Session, label: &str, typed: &str, height: bool) -> Result<(), String> {
    let (sheet, names) = chosen(session)?;
    let inches = inches(typed).ok_or("Enter a length from 0 to 169.3 inches.")?;
    let shown = session.local::<dna_kit::charts::ObjectSize>().0.get_untracked();
    // A box that is left as it was shows a rounded length, and changes nothing.
    if shown.and_then(|(tall, wide)| if height { tall } else { wide }).is_some_and(|now| (now - inches).abs() < 0.005) {
        return Ok(());
    }
    let pictures = untrack(|| session.selection_targets()).iter().any(|kind| kind == "picture");
    let places: Vec<(String, ObjectFrame)> = session.mounted::<Drawn>().0.with_value(|drawn| {
        let side = inches * INCH * drawn.scale();
        names.iter().filter_map(|name| {
            Some((name.clone(), drawn.frame(sheet, sized(drawn.rect(sheet, name)?, side, height, pictures))))
        }).collect()
    });
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    session.submit(model_batch(stamp, label, ModelChange::PlaceObjects { sheet, places }));
    Ok(())
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let object = "mode:object && writable";
    let edits = EDITS.into_iter().map(|(id, label, edit)| {
        ViewCommand::new(view, id, label, &[], move |_| change(session, label, edit.clone())).when(object)
    });
    let places = PLACES.into_iter().map(|(id, label, arrange)| {
        ViewCommand::new(view, id, label, &[], move |_| place(session, label, arrange)).when(object)
    });
    let nudges = NUDGES.into_iter().map(|(id, label, key, dx, dy)| {
        ViewCommand::new(view, id, label, &[key], move |_| nudge(session, label, dx, dy)).when(object)
    });
    let mut commands: Vec<_> = edits.chain(places).chain(nudges).collect();
    let color = |id, label, edit: fn(Option<FormatColor>) -> DrawingEdit| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            change(session, label, edit(Some(dna_kit::edits::color(&invocation.args)?)))
        })
        .when(object)
        .args(Args::Schema(json!({ "type": "string" })))
    };
    commands.push(color("grid.shape-fill", "Shape Fill", DrawingEdit::Fill));
    commands.push(color("grid.shape-outline", "Shape Outline", DrawingEdit::Outline));
    commands.push(ViewCommand::new(view, "grid.shape-outline-weight", "Weight", &[], move |invocation| {
        let points = invocation.args.as_f64().filter(|points| (0.25..=1_584.0).contains(points)).ok_or("Choose a width from the list.")?;
        change(session, "Weight", DrawingEdit::OutlineWidth((points * 4.0).round() as u16))
    })
    .when(object)
    .args(Args::Schema(json!({ "type": "number", "minimum": 0.25, "maximum": 1584 }))));
    commands.push(ViewCommand::new(view, "grid.shape-outline-dash", "Dashes", &[], move |invocation| {
        let dash = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a dash from the list.")?;
        change(session, "Dashes", DrawingEdit::OutlineDash(dash))
    })
    .when(object)
    .args(Args::Schema(json!({
        "enum": ["solid", "sysDot", "sysDash", "dash", "dashDot", "lgDash", "lgDashDot", "lgDashDotDot"],
    }))));
    commands.push(ViewCommand::new(view, "grid.shape-shadow", "Shadow", &[], move |invocation| {
        let place = match invocation.args.as_str() {
            Some("none") => None,
            _ => Some(serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a shadow from the list.")?),
        };
        change(session, "Shadow", DrawingEdit::Shadow(place))
    })
    .when(object)
    .args(Args::Schema(json!({
        "enum": ["none", "bottomRight", "bottom", "bottomLeft", "right", "center", "left", "topRight", "top", "topLeft"],
    }))));
    commands.push(ViewCommand::new(view, "grid.line-arrows", "Arrows", &[], move |invocation| {
        let (start, end) = match invocation.args.as_str() {
            Some("none") => (false, false),
            Some("start") => (true, false),
            Some("end") => (false, true),
            Some("both") => (true, true),
            _ => return Err("Choose arrows from the list.".into()),
        };
        change(session, "Arrows", DrawingEdit::Arrows { start, end })
    })
    .when(object)
    .args(Args::Schema(json!({ "enum": ["none", "start", "end", "both"] }))));
    for (id, label, height) in [("grid.object-height", "Shape Height", true), ("grid.object-width", "Shape Width", false)] {
        let state = if height { StateBinding::ObjectHeight } else { StateBinding::ObjectWidth };
        commands.push(ViewCommand::new(view, id, label, &[], move |invocation| {
            size(session, label, invocation.args.as_str().ok_or("Enter a length.")?, height)
        })
        .when(object)
        .args(Args::Schema(json!({ "type": "string" })))
        .state(state));
    }
    commands.push(ViewCommand::new(view, "grid.group-objects", "Group", &[], move |_| {
        let (sheet, names) = chosen(session)?;
        if names.len() < 2 {
            return Err("Select two or more objects.".into());
        }
        // Excel selects the new group.
        dna_kit::charts::expect(session, sheet);
        change(session, "Group", DrawingEdit::Group)
    })
    .when(object));
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__objects_line_up_and_spread_between_the_outermost() {
        let rect = |x, width| ObjectRect { x, y: x / 2.0, width, height: 10.0 };
        let held = [rect(100.0, 20.0), rect(0.0, 40.0), rect(30.0, 10.0)];
        let across = |arrange| arranged(&held, arrange).iter().map(|rect| rect.x).collect::<Vec<_>>();
        assert_eq!(across(Arrange::Left), [0.0, 0.0, 0.0]);
        assert_eq!(across(Arrange::Center), [50.0, 40.0, 55.0]);
        assert_eq!(across(Arrange::Right), [100.0, 80.0, 110.0]);
        assert_eq!(across(Arrange::Across), [100.0, 0.0, 65.0]);
        let down = |arrange| arranged(&held, arrange).iter().map(|rect| rect.y).collect::<Vec<_>>();
        assert_eq!((down(Arrange::Top), down(Arrange::Bottom)), (vec![0.0; 3], vec![50.0; 3]));
        assert_eq!(down(Arrange::Down), [50.0, 0.0, 25.0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_typed_length_sizes_an_object() {
        let close = |typed: &str, wanted: f64| assert!((inches(typed).unwrap() - wanted).abs() < 1e-9, "{typed}");
        close("2.5", 2.5);
        close("1\"", 1.0);
        close(" 5,08 cm", 2.0);
        close("36pt", 0.5);
        assert_eq!((inches("wide"), inches("-1"), inches("200")), (None, None, None));
        let rect = ObjectRect { x: 5.0, y: 6.0, width: 40.0, height: 20.0 };
        assert_eq!(sized(rect, 30.0, true, false), ObjectRect { height: 30.0, ..rect });
        assert_eq!(sized(rect, 30.0, true, true), ObjectRect { height: 30.0, width: 60.0, ..rect });
        assert_eq!(sized(rect, 80.0, false, true), ObjectRect { width: 80.0, height: 40.0, ..rect });
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__objects_move_together_and_stay_on_the_sheet() {
        let rect = |x, y| ObjectRect { x, y, width: 20.0, height: 10.0 };
        let held = [rect(4.0, 50.0), rect(30.0, 0.0)];
        assert_eq!(nudged(&held, 10.0, 0.0), [rect(14.0, 50.0), rect(40.0, 0.0)]);
        assert_eq!(nudged(&held, -10.0, 0.0), [rect(0.0, 50.0), rect(26.0, 0.0)]);
        assert_eq!(nudged(&held, 0.0, -1.0), held);
    }
}
