//! Drawing and erasing borders with the pointer: the commands of the Borders menu and what the pointer does on
//! the cells while one of its tools is on. The selection stays as it is.

use calc_skin::grid::{Area, Key};
use calc_skin::{BorderLine, CellFormatting, EdgeStroke, ModelChange, RangeBorders};
use dna_kit::border_pen::{BorderPen, BorderTool};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::{Seam, Session, ViewCommand};
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use leptos::web_sys::Element;
use leptos::wasm_bindgen::JsCast;
use serde_json::json;

use super::model_batch;

/// How near to a grid line the pointer has to stay for a drag along it, in screen pixels.
const NEAR: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The side of a cell that is nearest to the pointer, and how far it is.
type Nearest = (Side, f64);

#[derive(Clone, Copy)]
struct Stroke {
    pointer: i32,
    from: Area,
    to: Area,
    side: Nearest,
}

#[derive(Clone, Copy, Default)]
struct Drawing(RwSignal<Option<Stroke>>);

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let tool = |id, label, tool: BorderTool| {
        ViewCommand::new(view, id, label, &[], move |_| {
            session.local::<BorderPen>().tool.update(|current| *current = (*current != Some(tool)).then_some(tool));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::BorderTool(tool))
    };
    // A line is chosen to draw with it, so choosing one takes up the pen.
    let choose = move |change: &dyn Fn(&mut EdgeStroke)| {
        let pen = session.local::<BorderPen>();
        pen.stroke.update(|stroke| change(stroke));
        pen.tool.update(|tool| if !matches!(tool, Some(BorderTool::Grid)) { *tool = Some(BorderTool::Line) });
    };
    vec![
        tool("grid.draw-border", "Draw Border", BorderTool::Line),
        tool("grid.draw-border-grid", "Draw Border Grid", BorderTool::Grid),
        tool("grid.erase-border", "Erase Border", BorderTool::Eraser),
        ViewCommand::new(view, "grid.border-line-color", "Line Color", &[], move |invocation| {
            let color = super::formatting::color(&invocation.args)?;
            choose(&|stroke| stroke.color = color);
            Ok(())
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string" }))),
        ViewCommand::new(view, "grid.border-line-style", "Line Style", &[], move |invocation| {
            let line = invocation.args.as_str().and_then(BorderLine::named).ok_or("Choose one of the list.")?;
            choose(&|stroke| stroke.line = line);
            Ok(())
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string", "enum": BorderLine::ALL.map(BorderLine::name) }))),
    ]
}

/// Whether the pointer draws on the cells instead of selecting them.
pub(super) fn active(session: Session) -> bool {
    session.local::<BorderPen>().tool.get_untracked().is_some()
}

pub(super) fn preview(session: Session) -> Option<Area> {
    session.mounted::<Drawing>().0.get().map(area)
}

fn area(stroke: Stroke) -> Area {
    let (from, to) = (stroke.from, stroke.to);
    Area(
        Key(from.0.0, from.0.1, from.0.2.min(to.0.2), from.0.3.min(to.0.3)),
        Key(from.0.0, from.0.1, from.1.2.max(to.1.2), from.1.3.max(to.1.3)),
    )
}

fn nearest(event: &PointerEvent) -> Option<Nearest> {
    let cell = event.target()?.dyn_into::<Element>().ok()?.closest("td[data-cell]").ok()??;
    let bounds = cell.get_bounding_client_rect();
    let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
    Some(nearest_side([x - bounds.left(), bounds.right() - x, y - bounds.top(), bounds.bottom() - y]))
}

fn nearest_side([left, right, top, bottom]: [f64; 4]) -> Nearest {
    [(Side::Left, left), (Side::Right, right), (Side::Top, top), (Side::Bottom, bottom)].into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1)).expect("four sides")
}

/// Starts a stroke at a cell, or at a merged one with all its cells.
pub(super) fn begin(session: Session, at: Area, event: &PointerEvent) -> bool {
    if !active(session) {
        return false;
    }
    if let Some(side) = nearest(event).filter(|_| matches!(session.seam(), Seam::Idle)) {
        session.mounted::<Drawing>().0.set(Some(Stroke { pointer: event.pointer_id(), from: at, to: at, side }));
    }
    true
}

/// The pointer came over the cell at `to`. Whether it is drawing.
pub(super) fn over(session: Session, to: Area) -> bool {
    let drawing = session.mounted::<Drawing>().0;
    let Some(stroke) = drawing.get_untracked() else { return false };
    if stroke.to != to && (to.0.0, to.0.1) == (stroke.from.0.0, stroke.from.0.1) {
        drawing.set(Some(Stroke { to, ..stroke }));
    }
    true
}

pub(super) fn finish(session: Session, event: &PointerEvent) {
    let drawing = session.mounted::<Drawing>().0;
    let Some(stroke) = drawing.get_untracked().filter(|stroke| stroke.pointer == event.pointer_id()) else { return };
    drawing.set(None);
    let pen = session.local::<BorderPen>();
    let (Some(tool), Some(stamp)) = (pen.tool.get_untracked(), session.stamp()) else { return };
    let (label, line) = match tool {
        BorderTool::Eraser => ("Erase Border", EdgeStroke::NONE),
        BorderTool::Line => ("Draw Border", pen.stroke.get_untracked()),
        BorderTool::Grid => ("Draw Border Grid", pen.stroke.get_untracked()),
    };
    let areas = vec![area(stroke)];
    let format = Box::new(CellFormatting {
        borders: borders(tool, line, stroke.from, area(stroke), stroke.side, nearest(event)),
        ..Default::default()
    });
    session.submit(model_batch(stamp, label, ModelChange::FormatCells { areas, format }));
}

/// Stops the stroke, or the tool when none is being drawn.
pub(super) fn cancel(session: Session) -> bool {
    drop_stroke(session) || {
        let tool = session.local::<BorderPen>().tool;
        let on = tool.get_untracked().is_some();
        if on {
            tool.set(None);
        }
        on
    }
}

pub(super) fn drop_stroke(session: Session) -> bool {
    let drawing = session.mounted::<Drawing>().0;
    let on = drawing.try_get_untracked().flatten().is_some();
    if on {
        drawing.set(None);
    }
    on
}

/// The borders a stroke over `area` gives, which began near one side of the cell `from` and ended near another side.
fn borders(tool: BorderTool, line: EdgeStroke, from: Area, area: Area, began: Nearest, ended: Option<Nearest>) -> RangeBorders {
    let one_row = (area.0.2, area.1.2) == (from.0.2, from.1.2);
    let one_column = (area.0.3, area.1.3) == (from.0.3, from.1.3);
    let one = |side| {
        let mut borders = RangeBorders::default();
        *match side {
            Side::Left => &mut borders.left,
            Side::Right => &mut borders.right,
            Side::Top => &mut borders.top,
            Side::Bottom => &mut borders.bottom,
        } = Some(line);
        borders
    };
    let around = RangeBorders { left: Some(line), right: Some(line), top: Some(line), bottom: Some(line), ..Default::default() };
    let all = RangeBorders {
        inside_horizontal: (!one_row).then_some(line), inside_vertical: (!one_column).then_some(line), ..around
    };
    if tool == BorderTool::Grid {
        return all;
    }
    // A click is about the line it is nearest to, and so is a drag that stays on one line.
    let along = match began.0 {
        Side::Top | Side::Bottom => one_row,
        Side::Left | Side::Right => one_column,
    };
    let stays = ended.is_some_and(|ended| ended.0 == began.0 && ended.1 <= NEAR) && began.1 <= NEAR;
    if one_row && one_column || along && stays {
        return one(began.0);
    }
    if tool == BorderTool::Eraser { all } else { around }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::FormatColor;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__a_stroke_draws_the_line_it_follows_or_the_cells_it_covers() {
        let line = EdgeStroke { line: BorderLine::Medium, color: FormatColor::Rgb([1, 2, 3]) };
        let area = |bottom, right| Area(Key(1, 1, 2, 2), Key(1, 1, bottom, right));
        let counts = |borders: RangeBorders| (
            [borders.left, borders.right, borders.top, borders.bottom].into_iter().flatten().count(),
            [borders.inside_horizontal, borders.inside_vertical].into_iter().flatten().count(),
        );
        let draw = |tool, covered, began, ended| borders(tool, line, area(2, 2), covered, began, Some(ended));
        assert_eq!(nearest_side([30.0, 34.0, 3.0, 17.0]), (Side::Top, 3.0));
        // A click draws the nearest line, however far it is.
        let one = draw(BorderTool::Line, area(2, 2), (Side::Left, 9.0), (Side::Left, 9.0));
        assert_eq!((counts(one), one.left), ((1, 0), Some(line)));
        // Along the line under three cells, and through the middle of the same cells.
        let under = draw(BorderTool::Line, area(2, 4), (Side::Bottom, 2.0), (Side::Bottom, 4.0));
        assert_eq!((counts(under), under.bottom), ((1, 0), Some(line)));
        assert_eq!(counts(draw(BorderTool::Line, area(2, 4), (Side::Bottom, 9.0), (Side::Bottom, 9.0))), (4, 0));
        // Across rows a line under the first row is not what the pointer follows.
        assert_eq!(counts(draw(BorderTool::Line, area(3, 4), (Side::Bottom, 2.0), (Side::Bottom, 2.0))), (4, 0));
        assert_eq!(counts(draw(BorderTool::Grid, area(2, 2), (Side::Left, 1.0), (Side::Left, 1.0))), (4, 0));
        assert_eq!(counts(draw(BorderTool::Grid, area(3, 4), (Side::Left, 1.0), (Side::Left, 1.0))), (4, 2));
        assert_eq!(counts(draw(BorderTool::Eraser, area(3, 4), (Side::Left, 9.0), (Side::Top, 9.0))), (4, 2));
        assert_eq!(counts(draw(BorderTool::Eraser, area(2, 2), (Side::Left, 1.0), (Side::Left, 1.0))), (1, 0));
    }
}
