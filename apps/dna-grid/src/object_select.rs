//! Find & Select > Select Objects: while it is on, the pointer takes hold of objects and leaves the cells alone.
//!
//! A drag over the sheet selects the objects that lie wholly inside its box. With Ctrl or Shift they join the
//! selection. A click beside the objects selects none. Escape, or the same command again, turns it off.

use calc_skin::grid::{Area, Sheet};
use calc_skin::ObjectRect;
use dna_kit::commands::StateBinding;
use dna_kit::shapes::ObjectPicker;
use dna_kit::{Session, ViewCommand};
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

use super::object_draw::between;
use super::object_drag::Drawn;
use super::objects::{Viewport, pane_axes, pane_place, pixels, take};

/// The box that the pointer draws, on the sheet's own scale.
#[derive(Clone, Copy, PartialEq)]
struct Lasso {
    pointer: i32,
    from: (f64, f64),
    to: (f64, f64),
}

#[derive(Clone, Copy, Default)]
struct Pointer(RwSignal<Option<Lasso>>);

pub(super) fn cancel(session: Session) -> bool {
    session.mounted::<Pointer>().0.set(None);
    let picker = session.local::<ObjectPicker>().0;
    let on = picker.get_untracked();
    if on {
        picker.set(false);
    }
    on
}

pub(super) fn command(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, "grid.select-objects", "Select Objects", &[], move |_| {
        super::object_draw::cancel(session);
        session.local::<ObjectPicker>().0.update(|on| *on = !*on);
        Ok(())
    })
    .when("!editing")
    .state(StateBinding::ObjectPicker)
}

/// The names of the objects that lie wholly inside `area`, after those of `kept`.
fn caught(frames: &[(String, ObjectRect)], area: ObjectRect, mut kept: Vec<String>) -> Vec<String> {
    for (name, rect) in frames {
        let inside = rect.x >= area.x && rect.y >= area.y
            && rect.x + rect.width <= area.x + area.width && rect.y + rect.height <= area.y + area.height;
        if inside && !kept.contains(name) {
            kept.push(name.clone());
        }
    }
    kept
}

/// What takes the pointer in place of the cells. It lies under the objects.
pub(super) fn surface(session: Session, viewport: Viewport<'_>) -> Option<AnyView> {
    if !session.local::<ObjectPicker>().0.get() {
        return None;
    }
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    let sheet = Sheet(first.0, first.1);
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let lasso = session.mounted::<Pointer>().0;
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let at = move |event: &PointerEvent| {
                let bounds = event.current_target()
                    .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
                    .map(|surface| surface.get_bounding_client_rect());
                let (left, top) = bounds.map_or((0.0, 0.0), |bounds| (bounds.left(), bounds.top()));
                (f64::from(event.client_x()) - left + column.origin, f64::from(event.client_y()) - top + row.origin)
            };
            let press = move |event: PointerEvent| {
                if event.button() != 0 {
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                let surface = event.current_target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok());
                if surface.is_some_and(|surface| surface.set_pointer_capture(event.pointer_id()).is_ok()) {
                    let from = at(&event);
                    lasso.set(Some(Lasso { pointer: event.pointer_id(), from, to: from }));
                }
            };
            let held = move |event: &PointerEvent| lasso.get_untracked().filter(|lasso| lasso.pointer == event.pointer_id());
            let pull = move |event: PointerEvent| {
                if let Some(held) = held(&event) {
                    lasso.set(Some(Lasso { to: at(&event), ..held }));
                }
            };
            let release = move |event: PointerEvent| {
                let Some(held) = held(&event) else { return };
                lasso.set(None);
                event.stop_propagation();
                let kept = session.selection()
                    .filter(|_| event.shift_key() || event.ctrl_key() || event.meta_key())
                    .and_then(|selection| {
                        let (owner, names) = selection.target.object_names()?;
                        (owner == sheet).then(|| names.to_vec())
                    })
                    .unwrap_or_default();
                let area = between(held.from, held.to).0;
                let names = session.mounted::<Drawn>().0.with_value(|drawn| caught(drawn.frames(sheet), area, kept));
                take(session, sheet, names);
            };
            let (left, top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-sheet-objects" data-object-pane=row.pane(column) style:left=left style:top=top
                    style:width=pixels(column.extent) style:height=pixels(row.extent)>
                    <div class="dna-pick-surface" data-dnacalc="pick-surface"
                        on:pointerdown=press on:pointermove=pull on:pointerup=release on:pointercancel=move |_| lasso.set(None)>
                        {move || lasso.get().map(|lasso| {
                            let rect = between(lasso.from, lasso.to).0;
                            view! {
                                <div class="dna-object-outline" style:left=pixels(rect.x - column.origin) style:top=pixels(rect.y - row.origin)
                                    style:width=pixels(rect.width) style:height=pixels(rect.height)></div>
                            }
                        })}
                    </div>
                </div>
            });
        }
    }
    Some(panes.collect_view().into_any())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_box_catches_the_objects_wholly_inside_it() {
        let rect = |x, y, width, height| ObjectRect { x, y, width, height };
        let frames = [("Oval 1".to_owned(), rect(10.0, 10.0, 20.0, 20.0)), ("Chart 2".to_owned(), rect(25.0, 25.0, 50.0, 50.0))];
        assert_eq!(caught(&frames, rect(0.0, 0.0, 40.0, 40.0), Vec::new()), ["Oval 1"]);
        assert_eq!(caught(&frames, rect(0.0, 0.0, 80.0, 80.0), vec!["Chart 2".into()]), ["Chart 2", "Oval 1"]);
        assert!(caught(&frames, rect(12.0, 12.0, 0.0, 0.0), Vec::new()).is_empty());
    }
}
