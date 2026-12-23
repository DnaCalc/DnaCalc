//! Insert > Checkbox, and ticking a checkbox with the mouse and with Space.

use calc_skin::grid::{Area, Key};
use calc_skin::{CellFace, CheckboxChange, ModelChange, WorkbookCell};
use dna_kit::checkboxes::{TOGGLE, ticked};
use dna_kit::commands::Args;
use dna_kit::{Session, ViewCommand};
use leptos::wasm_bindgen::JsCast;

use super::{alignment, cell_icons, model_batch, selected_areas};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> [ViewCommand; 2] {
    let submit = move |areas: Vec<Area>, label: &'static str, change| {
        let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells first.")?;
        session.submit(model_batch(stamp, label, ModelChange::Checkboxes { areas, change }));
        Ok(())
    };
    [
        ViewCommand::new(view, "grid.insert-checkboxes", "Insert Checkbox", &[], move |_| {
            submit(selected_areas(session), "Checkbox", CheckboxChange::Insert)
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, TOGGLE, "Tick or Clear Checkbox", &[], move |invocation| {
            let one: Option<Key> = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a cell with a checkbox.")?;
            let at = one.or_else(|| session.active()).ok_or("Select a cell with a checkbox.")?;
            // The active cell decides for the whole selection.
            let change = match ticked(session, at).ok_or("Select a cell with a checkbox.")? {
                true => CheckboxChange::Untick,
                false => CheckboxChange::Tick,
            };
            submit(one.map_or_else(|| selected_areas(session), |at| vec![Area(at, at)]), "Checkbox", change)
        })
        .args(Args::Any)
        .when("mode:ready && writable"),
    ]
}

/// The left edge, the top and the side of the checkbox in `cell`, drawn `size` pixels large.
pub(super) fn place(cell: &WorkbookCell, size: (f64, f64), normal: Option<&CellFace>, scale: f64) -> (f64, f64, f64) {
    let horizontal = alignment::horizontal(cell.alignment.horizontal, Some(&cell.shown.value));
    cell_icons::checkbox_place(alignment::points(cell, normal), (horizontal, cell.alignment.vertical), size, scale)
}

/// Whether a mouse event in the cell drawn by `element` is on its checkbox.
pub(super) fn under(
    event: &leptos::web_sys::Event, element: &leptos::web_sys::Element, cell: &WorkbookCell, normal: Option<&CellFace>, scale: f64,
) -> bool {
    let Some(event) = event.dyn_ref::<leptos::web_sys::MouseEvent>() else { return false };
    if cell.mark.as_ref().is_none_or(|mark| mark.checkbox.is_none()) {
        return false;
    }
    let shown = element.get_bounding_client_rect();
    let (x, y) = (f64::from(event.client_x()) - shown.left(), f64::from(event.client_y()) - shown.top());
    let (left, top, side) = place(cell, (shown.width(), shown.height()), normal, scale);
    (left..=left + side).contains(&x) && (top..=top + side).contains(&y)
}
