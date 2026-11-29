//! A pointer drag from the corner of one worksheet selection.

use calc_skin::{ModelChange, Stamp, grid::{Area, Key}};
use dna_kit::{InputMode, Invocation, Seam, Session, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    stamp: Stamp,
    from: Area,
    target: Option<FillTarget>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FillTarget {
    Extend(Area),
    Clear(Area),
}

impl FillTarget {
    pub(super) fn area(self) -> Area {
        match self {
            Self::Extend(area) | Self::Clear(area) => area,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FillDrag(RwSignal<Option<Drag>>);

fn source(session: Session) -> Option<Area> {
    match super::selected_areas(session).as_slice() {
        [area] => Some(*area),
        _ => None,
    }
}

pub(super) fn corner(session: Session) -> Option<Key> {
    if session.mode() != InputMode::Ready
        || !matches!(session.seam(), Seam::Idle)
        || session.summary().is_some_and(|book| book.capabilities.read_only)
    {
        return None;
    }
    source(session).map(|area| area.1)
}

pub(super) fn preview(session: Session) -> Option<FillTarget> {
    session.local::<FillDrag>().0.get().and_then(|drag| drag.target)
}

fn handle_element(event: &PointerEvent) -> Option<Element> {
    event.current_target()?.dyn_into().ok()
}

fn destination(event: &PointerEvent, Area(first, last): Area) -> Option<FillTarget> {
    let viewport = handle_element(event)?.closest("[data-dnacalc=grid]").ok()??;
    let cell = document().element_from_point(event.client_x() as f32, event.client_y() as f32)?
        .closest("td[data-cell]").ok()??;
    if !viewport.contains(Some(&cell)) {
        return None;
    }
    let row: u32 = cell.parent_element()?.get_attribute("aria-rowindex")?.parse().ok()?;
    let column: u32 = cell.get_attribute("aria-colindex")?.parse().ok()?;
    let distance = |index: u32, first: u32, last: u32| first.saturating_sub(index).max(index.saturating_sub(last));
    let rows = distance(row, first.2, last.2);
    let columns = distance(column, first.3, last.3);
    if rows == 0 && columns == 0 {
        let up = last.2 - row;
        let left = last.3 - column;
        let first_cleared = if up > 0 && up >= left {
            Key(first.0, first.1, row + 1, first.3)
        } else if left > 0 {
            Key(first.0, first.1, first.2, column + 1)
        } else {
            return None;
        };
        return Some(FillTarget::Clear(Area(first_cleared, last)));
    }
    let mut result = Area(first, last);
    if rows >= columns && row < first.2 {
        result.0.2 = row;
        result.1.2 = first.2 - 1;
    } else if rows >= columns {
        result.0.2 = last.2 + 1;
        result.1.2 = row;
    } else if column < first.3 {
        result.0.3 = column;
        result.1.3 = first.3 - 1;
    } else {
        result.0.3 = last.3 + 1;
        result.1.3 = column;
    }
    Some(FillTarget::Extend(result))
}

fn begin(session: Session, event: PointerEvent) {
    if event.button() != 0 || event.pointer_type() != "mouse" || corner(session).is_none() {
        return;
    }
    let (Some(from), Some(stamp), Some(handle)) = (source(session), session.stamp(), handle_element(&event)) else {
        return;
    };
    let pointer = event.pointer_id();
    if handle.set_pointer_capture(pointer).is_err() {
        return;
    }
    event.prevent_default();
    event.stop_propagation();
    session.local::<FillDrag>().0.set(Some(Drag { pointer, stamp, from, target: None }));
}

fn update(session: Session, event: PointerEvent) {
    let state = session.local::<FillDrag>().0;
    let Some(mut drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    let next = destination(&event, drag.from)
        .filter(|target| !event.shift_key() || matches!(target, FillTarget::Extend(_)));
    if next != drag.target {
        drag.target = next;
        state.set(Some(drag));
    }
}

fn finish(session: Session, event: PointerEvent) {
    let state = session.local::<FillDrag>().0;
    let Some(drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    state.set(None);
    if session.stamp() != Some(drag.stamp) || source(session) != Some(drag.from) {
        return;
    }
    let Some(target) = destination(&event, drag.from) else {
        return;
    };
    let args = match target {
        FillTarget::Extend(to) if event.ctrl_key() => serde_json::json!((to, true)),
        FillTarget::Extend(to) => serde_json::json!(to),
        FillTarget::Clear(_) if event.shift_key() => {
            super::refuse_selection(session, "Shifting worksheet cells with the Fill Handle");
            return;
        }
        FillTarget::Clear(to) => serde_json::json!({ "clear_tail": to }),
    };
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.fill-handle"),
        args,
    });
}

fn cancel(session: Session, event: PointerEvent) {
    let state = session.local::<FillDrag>().0;
    if state.get_untracked().is_some_and(|drag| drag.pointer == event.pointer_id()) {
        state.set(None);
    }
}

pub(super) fn cancel_active(session: Session) -> bool {
    session.local::<FillDrag>().0.try_update(Option::take).flatten().is_some()
}

fn keep_after_clear(Area(first, last): Area, Area(cleared, end): Area) -> Result<Area, String> {
    if end == last && (cleared.0, cleared.1) == (first.0, first.1) {
        let Key(slot, generation, row, column) = cleared;
        if column == first.3 && (first.2 + 1..=last.2).contains(&row) {
            return Ok(Area(first, Key(slot, generation, row - 1, last.3)));
        }
        if row == first.2 && (first.3 + 1..=last.3).contains(&column) {
            return Ok(Area(first, Key(slot, generation, last.2, column - 1)));
        }
    }
    Err("Drag inside the selected range to clear its trailing cells.".into())
}

pub(super) fn commit(session: Session, invocation: &Invocation) -> Result<(), String> {
    let from = source(session).ok_or("Select one worksheet range.")?;
    let active = session.active().ok_or("Select a worksheet cell.")?;
    let view = session.view();
    let (change, selection) = if let Some(value) = invocation.args.get("clear_tail") {
        let tail: Area = serde_json::from_value(value.clone()).map_err(|_| "Choose a tail to clear.")?;
        (ModelChange::ClearContents { areas: vec![tail] }, keep_after_clear(from, tail)?)
    } else {
        let (to, invert_series): (Area, bool) = serde_json::from_value::<Area>(invocation.args.clone())
            .map(|to| (to, false))
            .or_else(|_| serde_json::from_value(invocation.args.clone()))
            .map_err(|_| "Choose an area to fill.")?;
        let Area(Key(slot, generation, top, left), Key(_, _, bottom, right)) = from;
        let expanded = Area(
            Key(slot, generation, top.min(to.0.2), left.min(to.0.3)),
            Key(slot, generation, bottom.max(to.1.2), right.max(to.1.3)),
        );
        (ModelChange::ExtendFill { from, to, invert_series }, expanded)
    };
    let batch = super::range_batch(session, "Fill Handle", "Select one worksheet range.", |_| change)?;
    let workbook = batch.workbook;
    session.submit_then_with_stamp(batch, move |stamp| {
        if Some(stamp.workbook) == workbook && session.view() == view
            && source(session) == Some(from) && session.active() == Some(active)
        {
            let at = if super::contains_cell(&[selection], active) { active } else { selection.0 };
            super::select_areas(session, at, vec![selection]);
        }
    });
    Ok(())
}

pub(super) fn handle(session: Session) -> impl IntoView {
    view! {
        <button type="button" tabindex="-1" aria-hidden="true" class="dna-fill-handle"
            data-dnacalc="fill-handle" title="Drag outward to fill cells or inward to clear them"
            on:pointerdown=move |event| begin(session, event)
            on:pointermove=move |event| update(session, event)
            on:pointerup=move |event| finish(session, event)
            on:pointercancel=move |event| cancel(session, event)
            on:lostpointercapture=move |event| cancel(session, event)
            on:click=|event| event.stop_propagation()>
        </button>
    }
}
