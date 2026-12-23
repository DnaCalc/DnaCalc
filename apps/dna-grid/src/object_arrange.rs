//! Arrange on Page Layout and on the Shape Format and Picture Format tabs, and the colors of a shape.

use calc_skin::grid::Sheet;
use calc_skin::{DrawingEdit, FormatColor, ModelChange, ObjectFrame, ObjectRect};
use dna_kit::commands::Args;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::object_drag::Drawn;
use super::{charts, model_batch};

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
    let selection = session.selection().ok_or("Select a worksheet object first.")?;
    let (sheet, names) = selection.target.object_names().ok_or("Select a worksheet object first.")?;
    Ok((sheet, names.to_vec()))
}

fn change(session: Session, label: &str, change: DrawingEdit) -> Result<(), String> {
    let (sheet, names) = chosen(session)?;
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    session.submit(model_batch(stamp, label, ModelChange::ChangeDrawings { sheet, names, change }));
    Ok(())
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

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let object = "mode:object && writable";
    let edits = EDITS.into_iter().map(|(id, label, edit)| {
        ViewCommand::new(view, id, label, &[], move |_| change(session, label, edit.clone())).when(object)
    });
    let places = PLACES.into_iter().map(|(id, label, arrange)| {
        ViewCommand::new(view, id, label, &[], move |_| place(session, label, arrange)).when(object)
    });
    let mut commands: Vec<_> = edits.chain(places).collect();
    let color = |id, label, edit: fn(Option<FormatColor>) -> DrawingEdit| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            change(session, label, edit(Some(super::formatting::color(&invocation.args)?)))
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
    commands.push(ViewCommand::new(view, "grid.group-objects", "Group", &[], move |_| {
        let (sheet, names) = chosen(session)?;
        if names.len() < 2 {
            return Err("Select two or more objects.".into());
        }
        // Excel selects the new group.
        charts::expect(session, sheet);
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
}
