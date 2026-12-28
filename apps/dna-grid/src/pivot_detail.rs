//! Show Details: a double-click on a value of a PivotTable puts its source rows on a new sheet (dc-b4k8c).
use calc_skin::grid::{Area, Key};
use calc_skin::{Batch, Change, ModelChange, PivotDetailColumns, PivotExpander, PivotLabel, Refusal, VerticalAlignment, WorkbookCell, query};
use dna_kit::{InputMode, Invocation, Session, commands::CommandId};
use leptos::prelude::GetUntracked;
use leptos::wasm_bindgen::JsCast;
use web_sys::HtmlElement;

/// Whether a double-click on `at` belongs to a PivotTable, whose cells are not edited.
pub(crate) fn covers(tables: &[Area], at: Key) -> bool {
    tables.iter().any(|Area(first, last)| {
        (first.0, first.1) == (at.0, at.1) && (first.2..=last.2).contains(&at.2) && (first.3..=last.3).contains(&at.3)
    })
}

/// Whether the items under the PivotTable label in `cell` are hidden, when it has a button.
pub(crate) fn collapsed(cell: &WorkbookCell) -> Option<bool> {
    match cell.mark.as_ref()?.expander? {
        PivotExpander::Expanded => Some(false),
        PivotExpander::Collapsed => Some(true),
        PivotExpander::Room => None,
    }
}

/// The left edge, the top and the side of the button in a cell `height` pixels high: nine pixels, after the label's
/// indent and beside the first line of its text.
pub(crate) fn button_place(cell: &WorkbookCell, height: f64, scale: f64) -> (f64, f64, f64) {
    let side = (9. * scale).round();
    let left = ((3. + 13. * f64::from(cell.alignment.indent)) * scale).round();
    let top = match cell.alignment.vertical {
        VerticalAlignment::Top => (5. * scale).round(),
        VerticalAlignment::Center => ((height - 1. - side) / 2.).round(),
        _ => (height - 1. - side - 5. * scale).round(),
    };
    (left, top.max(0.), side)
}

/// The button under a mouse event in the cell drawn by `element`: whether a click shows the items under the label.
pub(crate) fn on_button(event: &web_sys::Event, element: &web_sys::Element, cell: &WorkbookCell, scale: f64) -> Option<bool> {
    let (event, collapsed) = (event.dyn_ref::<web_sys::MouseEvent>()?, collapsed(cell)?);
    let shown = element.get_bounding_client_rect();
    let (x, y) = (f64::from(event.client_x()) - shown.left(), f64::from(event.client_y()) - shown.top());
    let (left, top, side) = button_place(cell, shown.height(), scale);
    ((left - 1.)..=(left + side + 1.)).contains(&x).then_some(collapsed)
        .filter(|_| ((top - 1.)..=(top + side + 1.)).contains(&y))
}

/// Show or hide the items under the label at `at`.
pub(crate) fn turn(session: Session, at: Key, expand: bool) {
    if let Some(stamp) = session.stamp() {
        submit(session, stamp, ModelChange::ExpandPivotItem { at, expand });
    }
}

/// Asks about the active cell `at` and goes on with the answer. While the workbook changes, an answer can be for another
/// version than the page shows: it is then asked again, so that a click soon after a change is not lost.
pub(crate) fn ask_here<Q: query::Query + Clone>(
    session: Session, at: Key, query: Q, budget: calc_skin::Budget, then: impl FnOnce(calc_skin::Answer<Q::Answer>) + 'static,
) {
    ask_again(session, at, query, budget, 20, then);
}

fn ask_again<Q: query::Query + Clone>(
    session: Session, at: Key, query: Q, budget: calc_skin::Budget, times: u32,
    then: impl FnOnce(calc_skin::Answer<Q::Answer>) + 'static,
) {
    session.ask_in_turn_with_budget(query.clone(), budget, move |result| {
        let answer = match result {
            Ok(answer) => answer,
            Err(reason) => return session.refuse(reason),
        };
        if session.mode() != InputMode::Ready || session.active() != Some(at) {
            return;
        }
        if session.stamp() == Some(answer.stamp) {
            then(answer);
        } else if times > 0 {
            ask_again(session, at, query, budget, times - 1, then);
        } else {
            session.refuse(Refusal::StaleSelection);
        }
    });
}

/// What a double-click on `at` does. The label of an item opens or closes it, and one of the innermost field asks for
/// the field to show under it. A value gets a sheet with its rows. Any other cell does nothing.
pub(crate) fn show(session: Session, at: Key) {
    ask_here(session, at, query::PivotLabelAt { at }, dna_kit::PAGE_BUDGET, move |answer| {
        match answer.body {
            None => show_rows(session, at),
            Some(PivotLabel { expanded: Some(expanded), .. }) => {
                submit(session, answer.stamp, ModelChange::ExpandPivotItem { at, expand: !expanded });
            }
            Some(PivotLabel { expanded: None, fields }) if !fields.is_empty() => {
                let _ = session.run(&Invocation {
                    command: CommandId::new(dna_kit::dialogs::pivot_detail::SHOW_DETAIL),
                    args: serde_json::Value::Null,
                });
            }
            Some(_) => {}
        }
    });
}

fn submit(session: Session, stamp: calc_skin::Stamp, change: ModelChange) {
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(dna_kit::dialogs::pivot_detail::LABEL.into()),
        changes: vec![Change::Model(change)],
    });
}

/// Make the sheet with the rows behind the value at `at`.
fn show_rows(session: Session, at: Key) {
    let budget = calc_skin::Budget { cells: 1 << 20, millis: 500, ..dna_kit::PAGE_BUDGET };
    ask_here(session, at, query::PivotDetailAt { at }, budget, move |answer| {
        let Some(columns) = answer.body else { return };
        let grid = session.mounted::<super::autofit::GridElement>().0.get_untracked().filter(|grid| grid.is_connected());
        let digit = match session.worksheet_geometry() {
            dna_kit::Live::Ready(geometry) => super::headings::digit(geometry.body.default_digit_px),
            _ => return session.refuse(Refusal::StaleSelection),
        };
        let Some(widths) = grid.and_then(|grid| widths(&grid, digit, &columns)) else {
            return session.refuse(Refusal::StaleSelection);
        };
        submit(session, answer.stamp, ModelChange::ShowPivotDetail { at, widths });
    });
}

fn widths(grid: &HtmlElement, digit: f64, columns: &PivotDetailColumns) -> Option<Vec<f64>> {
    let fit = |contents| super::autofit::extents(grid, Some(digit), contents);
    let headers = fit(&columns.headers)?;
    let rows = if columns.rows.samples.is_empty() { Default::default() } else { fit(&columns.rows)? };
    Some((1..=columns.headers.samples.len() as u32).map(|band| {
        let header = headers.get(&band).copied().unwrap_or(0.);
        let pixels = column(header, rows.get(&band).copied().unwrap_or(0.), columns.empty);
        ((pixels - 5.) / digit).clamp(1., 255.)
    }).collect())
}

/// A column's width in pixels: the header with the room AutoFit leaves for its filter button (16 pixels) or the longest text, and not narrower
/// than an ordinary column. With rows below, Excel makes the header's part one pixel wider
/// (docs/research/show-details-2026-12-23).
fn column(header: f64, rows: f64, empty: bool) -> f64 {
    let header = (header.ceil() + 16.).max(64.);
    if empty { header } else { (header + 1.).max(rows.ceil()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_b4k8c_a_column_leaves_room_for_the_filter_button() {
        // Excel 16.0.20625: "Quarter" takes 54 pixels and "Amount" 55; a date 73; an ordinary column is 64.
        assert_eq!(column(54., 31., false), 71.);
        assert_eq!(column(55., 31., false), 72.);
        assert_eq!(column(54., 0., true), 70.);
        assert_eq!(column(31., 73., false), 73.);
        assert_eq!(column(31., 20., false), 65.);
        assert_eq!(column(31., 0., true), 64.);
    }
}
