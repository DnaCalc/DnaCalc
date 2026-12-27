//! Pointer resizing for worksheet row and column dividers.
use calc_skin::{Batch, Change, ModelChange, Refusal, SourceRef};
use dna_kit::{InputMode, Invocation, Live, Session, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

#[derive(Clone)]
struct Drag {
    pointer: i32,
    rows: bool,
    index: u32,
    origin: i32,
    extent: f64,
    scale: f64,
    cursor: (i32, i32),
    /// The worksheet body the guide line crosses (left, top, width, height in client pixels).
    body: (f64, f64, f64, f64),
}

impl Drag {
    fn delta(&self) -> i32 {
        let coordinate = if self.rows {
            self.cursor.1
        } else {
            self.cursor.0
        };
        coordinate.saturating_sub(self.origin)
    }

    fn size(&self) -> (f64, f64) {
        let pixels = ((self.extent + f64::from(self.delta())) / self.scale)
            .round()
            .max(0.0);
        if pixels < 3.0 {
            (0.0, 0.0)
        } else if self.rows {
            let points = (pixels * 0.75).min(409.0);
            (points, (points / 0.75).floor() * self.scale)
        } else {
            let chars = ((pixels - 5.0) / 7.0).clamp(1.0, 255.0);
            (chars, (chars * 7.0 + 5.0).round() * self.scale)
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Resize(RwSignal<Option<Drag>>);

/// A press on a divider grip. `lead` marks the grip at the start of the next heading: Excel's
/// grip straddles the line, so the press there resizes the band before it.
pub(crate) fn begin(session: Session, event: PointerEvent, rows: bool, index: u32, reveal: bool, lead: bool) {
    if event.button() != 0
        || event.pointer_type() != "mouse"
        || session.mode() != InputMode::Ready
        || session
            .summary()
            .is_some_and(|summary| summary.capabilities.read_only)
        || session.mounted::<Resize>().0.get_untracked().is_some()
    {
        return;
    }
    if session.stamp().is_none() || session.selection().is_none() {
        return;
    }
    let Some(handle) = event
        .current_target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    let Some(mut heading) = handle.parent_element() else {
        return;
    };
    if lead {
        let previous = if rows {
            heading.parent_element().and_then(|row| row.previous_element_sibling())
                .and_then(|row| row.first_element_child())
        } else {
            heading.previous_element_sibling()
        };
        match previous {
            Some(previous) if previous.tag_name() == "TH" => heading = previous,
            _ => return,
        }
    }
    let bounds = heading.get_bounding_client_rect();
    // The capture is the grid's, which stays while a redraw replaces the headings: a recalculation
    // during the drag no longer ends it (dc-necv1).
    let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() else {
        return;
    };
    let area = grid.get_bounding_client_rect();
    let body = (area.left(), area.top(), f64::from(grid.client_width()), f64::from(grid.client_height()));
    let extent = if reveal {
        0.0
    } else if rows {
        bounds.height()
    } else {
        bounds.width()
    };
    let scale = match session.worksheet_geometry() {
        Live::Ready(answer) => {
            let zoom = super::worksheet_display_zoom(answer.body.zoom);
            if rows { zoom } else { zoom * super::column_display_scale(answer.body.show_formulas) }
        }
        _ => 1.0,
    };
    let cursor = (event.client_x(), event.client_y());
    let pointer = event.pointer_id();
    if grid.set_pointer_capture(pointer).is_err() {
        return;
    }
    event.prevent_default();
    session.mounted::<Resize>().0.set(Some(Drag {
        pointer,
        rows,
        index,
        origin: if rows { cursor.1 } else { cursor.0 },
        extent,
        scale,
        cursor,
        body,
    }));
}

/// The divider (rows, band) a double-click landed on. The press gave the pointer to the grid, so the
/// browser sends the click and the double-click there, not to the divider under the pointer.
pub(crate) fn captured_divider(event: &leptos::ev::MouseEvent) -> Option<(bool, u32)> {
    if event.button() != 0 || event.target() != event.current_target() {
        return None;
    }
    let divider = document()
        .element_from_point(event.client_x() as f32, event.client_y() as f32)?
        .closest(".dna-axis-divider").ok()??;
    let index = divider.get_attribute("data-band")?.parse().ok()?;
    Some((divider.get_attribute("data-axis")? == "row", index))
}

/// A resize is being dragged: the wheel then does nothing, as in Excel.
pub(crate) fn active(session: Session) -> bool {
    session.mounted::<Resize>().0.with_untracked(Option::is_some)
}

pub(crate) fn update(session: Session, event: PointerEvent) {
    let state = session.mounted::<Resize>().0;
    if let Some(mut drag) = state
        .get_untracked()
        .filter(|drag| drag.pointer == event.pointer_id())
    {
        drag.cursor = (event.client_x(), event.client_y());
        state.set(Some(drag));
    }
}

pub(crate) fn cancel(session: Session, event: PointerEvent) {
    let state = session.mounted::<Resize>().0;
    if state
        .get_untracked()
        .is_some_and(|drag| drag.pointer == event.pointer_id())
    {
        state.set(None);
    }
}

pub(crate) fn cancel_active(session: Session) -> bool {
    session.mounted::<Resize>().0.try_update(Option::take).flatten().is_some()
}

pub(crate) fn finish(session: Session, event: PointerEvent) {
    let state = session.mounted::<Resize>().0;
    let Some(mut drag) = state
        .get_untracked()
        .filter(|drag| drag.pointer == event.pointer_id())
    else {
        return;
    };
    state.set(None);
    drag.cursor = (event.client_x(), event.client_y());
    // A press that did not move is no resize. Anything else applies at release, to the workbook
    // as it is then (a recalculation during the drag no longer drops it, dc-necv1).
    if drag.delta().unsigned_abs() < 2 {
        return;
    }
    let (size, _) = drag.size();
    if drag.extent == 0.0 && size == 0.0 {
        return;
    }
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.resize-axis"),
        args: serde_json::json!([drag.rows, drag.index, size]),
    });
}

pub(crate) fn commit(session: Session, invocation: &Invocation) -> Result<(), String> {
    let (rows, index, size) = serde_json::from_value::<(bool, u32, f64)>(invocation.args.clone())
        .map_err(|_| "Choose a worksheet divider and size.")?;
    let last_axis = if rows {
        super::LAST_ROW
    } else {
        super::LAST_COLUMN
    };
    if !(1..=last_axis).contains(&index) {
        return Err("Choose a worksheet divider.".into());
    }
    if !rows
        && !matches!(session.worksheet_geometry(), Live::Ready(answer) if answer.body.default_digit_px == 7.0)
    {
        session.refuse(Refusal::NotModelled {
            owner: "dc-s2xup".into(),
            what: "Column divider resizing with this worksheet font".into(),
        });
        return Ok(());
    }
    let (Some(selection), Some(stamp)) = (session.selection(), session.stamp()) else {
        return Err("Select worksheet cells first.".into());
    };
    let SourceRef::Cells { sheet, areas } = selection.target else {
        return Err("Select worksheet cells first.".into());
    };
    let bands = divider_bands(&areas, rows, index);
    let change = ModelChange::SetAxisSize {
        sheet,
        rows,
        bands,
        size,
    };
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(if rows { "Row Height" } else { "Column Width" }.into()),
        changes: vec![Change::Model(change)],
    });
    Ok(())
}

/// A divider changes the whole selection only when it belongs to a selected heading
/// and every selected area consists of whole rows (or whole columns).
pub(super) fn divider_bands(areas: &[calc_skin::grid::Area], rows: bool, index: u32) -> Vec<(u32, u32)> {
    selected_bands(areas, rows)
        .filter(|bands| bands.iter().any(|&(first, last)| (first..=last).contains(&index)))
        .unwrap_or_else(|| vec![(index, index)])
}

pub(super) fn selected_bands(areas: &[calc_skin::grid::Area], rows: bool) -> Option<Vec<(u32, u32)>> {
    (!areas.is_empty() && areas.iter().all(|area| {
        if rows {
            area.0.3 == 1 && area.1.3 == super::LAST_COLUMN
        } else {
            area.0.2 == 1 && area.1.2 == super::LAST_ROW
        }
    })).then(|| dna_kit::dialogs::axis_size::area_bands(areas, rows))
}

/// How large the range is that the mouse is drawing for a box that takes cells, beside the mouse as in Excel.
pub(crate) fn picked_size(session: Session) -> impl IntoView {
    let pick = session.local::<dna_kit::range_pick::RangePick>();
    move || {
        pick.size().map(|(size, (x, y))| view! {
            <span class="dna-axis-resize-tooltip" data-dnacalc="picked-size" aria-hidden="true"
                style:left=format!("{}px", x.saturating_add(10)) style:top=format!("{}px", y.saturating_add(18))>
                {size}
            </span>
        })
    }
}

pub(crate) fn tooltip(session: Session) -> impl IntoView {
    let state = session.mounted::<Resize>().0;
    move || {
        state.get().and_then(|drag| {
            if drag.delta().unsigned_abs() < 2 {
                return None;
            }
            let (size, pixels) = drag.size();
            let label = if drag.rows { "Height" } else { "Width" };
            let left = format!("{}px", drag.cursor.0.saturating_add(10));
            let top = format!("{}px", drag.cursor.1.saturating_add(10));
            // Excel's guide: a line across the worksheet where the band's edge will be.
            let (body_left, body_top, width, height) = drag.body;
            let px = |value: f64| format!("{value}px");
            let edge = drag.origin.saturating_add(drag.delta().max(-(drag.extent as i32)));
            let (guide_left, guide_top, guide_width, guide_height) = if drag.rows {
                (px(body_left), px(f64::from(edge)), px(width), "0px".to_owned())
            } else {
                (px(f64::from(edge)), px(body_top), "0px".to_owned(), px(height))
            };
            let axis = if drag.rows { "row" } else { "column" };
            Some(view! {
                <span class="dna-axis-resize-guide" data-dnacalc="resize-guide" data-axis=axis aria-hidden="true"
                    style:left=guide_left style:top=guide_top style:width=guide_width style:height=guide_height></span>
                <span class="dna-axis-resize-tooltip" data-dnacalc="resize-preview" role="status"
                    style:left=left style:top=top>
                    {format!("{label} {size:.2} ({pixels:.0} pixels)")}
                </span>
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Key, heading_area};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn divider_resizes_only_selected_whole_bands_or_only_itself() {
        let at = Key(0, 1, 2, 2);
        for rows in [true, false] {
            let band = |first, last| heading_area(at, rows, first, last);
            let areas = [band(8, 8), band(2, 3), band(4, 5)];
            assert_eq!(divider_bands(&areas, rows, 3), [(2, 5), (8, 8)]);
            assert_eq!(divider_bands(&areas, rows, 7), [(7, 7)]);
            assert_eq!(divider_bands(&areas, !rows, 3), [(3, 3)]);
            assert_eq!(divider_bands(&[band(2, 3), Area(at, at)], rows, 2), [(2, 2)]);
        }
    }
}
