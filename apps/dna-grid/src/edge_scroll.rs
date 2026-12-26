//! A drag that goes past the edge of the cells moves the sheet under it, and goes on to the cell nearest to the
//! pointer: selecting cells and headings, pointing at them for a formula, filling, moving, drawing borders.
//!
//! The pointer's moves outside the grid come to the window while its button is held. The view goes on for as long as
//! the pointer stays outside, moving or not, and faster the further out it is.

use super::paging;
use dna_kit::Session;
use leptos::{ev::PointerEvent, html::Div, leptos_dom::helpers::request_animation_frame, prelude::*};

/// Which ways a drag moves the sheet: columns, rows.
pub(super) type Ways = (bool, bool);

/// How many pixels a second the view moves when the pointer is `beyond` pixels outside. Not measured in Excel.
fn speed(beyond: f64) -> f64 {
    let far = beyond.abs();
    if far == 0.0 { 0.0 } else { (150.0 + 10.0 * far + 0.1 * far * far).min(8000.0).copysign(beyond) }
}

/// How far `at` lies outside `from..to`, less than nothing before it.
fn beyond(at: f64, (from, to): (f64, f64)) -> f64 {
    if at < from { at - from } else { (at - to).max(0.0) }
}

/// Moves the sheet for the drags of `grid`. `held` says which ways the drag that goes on moves it, and `reach` takes
/// that drag to the cell nearest to the pointer.
pub(super) fn watch(
    session: Session,
    grid: NodeRef<Div>,
    held: impl Fn(&PointerEvent) -> Option<Ways> + Copy + 'static,
    reach: impl Fn(&PointerEvent) + Copy + 'static,
) {
    if !cfg!(target_arch = "wasm32") {
        return;
    }
    let pointer = StoredValue::new_local(None::<PointerEvent>);
    // When the last frame of a movement was (ms).
    let going = StoredValue::new(None::<f64>);
    let outside = move |event: &PointerEvent| {
        let (columns, rows) = held(event)?;
        let grid = grid.try_get_untracked().flatten()?;
        let (across, down) = paging::cells_box(&grid)?;
        let by = (
            if columns { beyond(f64::from(event.client_x()), across) } else { 0.0 },
            if rows { beyond(f64::from(event.client_y()), down) } else { 0.0 },
        );
        (by != (0.0, 0.0)).then_some(by)
    };
    let moved = window_event_listener(leptos::ev::pointermove, move |event| {
        let out = outside(&event).is_some();
        pointer.set_value(out.then_some(event));
        if out && going.get_value().is_none() {
            going.set_value(Some(paging::now()));
            request_animation_frame(move || step(session, pointer, going, outside, reach));
        }
    });
    let released = window_event_listener(leptos::ev::pointerup, move |_| pointer.set_value(None));
    on_cleanup(move || {
        moved.remove();
        released.remove();
    });
}

fn step(
    session: Session,
    pointer: StoredValue<Option<PointerEvent>, LocalStorage>,
    going: StoredValue<Option<f64>>,
    outside: impl Fn(&PointerEvent) -> Option<(f64, f64)> + Copy + 'static,
    reach: impl Fn(&PointerEvent) + Copy + 'static,
) {
    // Nothing is held any more when the view has closed meanwhile.
    let event = pointer.try_get_value().flatten();
    let (Some(event), Some(before)) = (event, going.try_get_value().flatten()) else {
        going.try_set_value(None);
        return;
    };
    let Some((across, down)) = outside(&event) else {
        going.set_value(None);
        return;
    };
    let time = paging::now();
    let passed = (time - before).clamp(1.0, 100.0) / 1000.0;
    paging::push(session, (speed(across) * passed, speed(down) * passed));
    reach(&event);
    going.set_value(Some(time));
    request_animation_frame(move || step(session, pointer, going, outside, reach));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_view_moves_only_for_a_pointer_outside_and_faster_further_out() {
        let edges = (20.0, 300.0);
        assert_eq!([20.0, 150.0, 300.0].map(|at| speed(beyond(at, edges))), [0.0; 3]);
        assert!(speed(beyond(19.0, edges)) < 0.0 && speed(beyond(301.0, edges)) > 0.0);
        assert!(speed(beyond(400.0, edges)) > 2.0 * speed(beyond(310.0, edges)));
        assert_eq!(speed(beyond(5000.0, edges)), 8000.0);
    }
}
