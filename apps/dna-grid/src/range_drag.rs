//! Move or copy a selected worksheet rectangle from its border.

use calc_skin::{InsertShift, ModelChange, Stamp, address, grid::{Area, Key, Sheet}};
use dna_kit::{Invocation, Seam, Session, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    stamp: Stamp,
    source: Area,
    grabbed: Key,
    start: (i32, i32),
    started: bool,
    copy: bool,
    insert: bool,
    target: Option<Area>,
}

#[derive(Clone, Copy, Default)]
struct RangeDrag(RwSignal<Option<Drag>>);

fn source(session: Session) -> Option<Area> {
    match super::selected_areas(session).as_slice() {
        [area] => Some(*area),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Preview {
    pub(super) source: Area,
    pub(super) target: Area,
    pub(super) copy: bool,
    pub(super) insert: Option<InsertAxis>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InsertAxis {
    Row,
    Column,
}

impl InsertAxis {
    fn between(source: Area, target: Area) -> Option<Self> {
        match (target.0.2 == source.0.2, target.0.3 == source.0.3) {
            (false, true) => Some(Self::Row),
            (true, false) => Some(Self::Column),
            _ => None,
        }
    }

    fn shift(self) -> InsertShift {
        match self {
            Self::Row => InsertShift::Down,
            Self::Column => InsertShift::Right,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Column => "column",
        }
    }

    pub(super) fn leads(self, first: Key, at: Key) -> bool {
        match self {
            Self::Row => at.2 == first.2,
            Self::Column => at.3 == first.3,
        }
    }
}

pub(super) fn preview(session: Session) -> Option<Preview> {
    let drag = session.local::<RangeDrag>().0.get()?;
    let target = drag.target?;
    let insert = if drag.insert {
        Some(InsertAxis::between(drag.source, target)?)
    } else {
        None
    };
    Some(Preview { source: drag.source, target, copy: drag.copy, insert })
}

pub(super) fn begin(session: Session, at: Key, event: &PointerEvent) -> bool {
    if !super::preferences::cell_dragging(session).enabled()
        || !matches!(session.seam(), Seam::Idle)
        || session.summary().is_some_and(|book| book.capabilities.read_only)
        || super::selected_border(session, at, event).is_none()
    {
        return false;
    }
    let (Some(stamp), Some(source)) = (session.stamp(), source(session)) else {
        return false;
    };
    session.local::<RangeDrag>().0.set(Some(Drag {
        pointer: event.pointer_id(),
        stamp,
        source,
        grabbed: at,
        start: (event.client_x(), event.client_y()),
        started: false,
        copy: event.ctrl_key(),
        insert: event.shift_key(),
        target: None,
    }));
    true
}

fn viewport(event: &PointerEvent) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()?.closest("[data-dnacalc=grid]").ok()?
}

fn destination(drag: Drag, viewport: &Element, event: &PointerEvent) -> Option<Area> {
    let at = super::pointer_cell(viewport, event, Sheet(drag.grabbed.0, drag.grabbed.1))?;
    let rows = i64::from(at.2) - i64::from(drag.grabbed.2);
    let columns = i64::from(at.3) - i64::from(drag.grabbed.3);
    let Area(first, last) = drag.source;
    let to = Area(super::step(first, rows, columns), super::step(last, rows, columns));
    let exact = i64::from(to.0.2) - i64::from(first.2) == rows
        && i64::from(to.0.3) - i64::from(first.3) == columns
        && i64::from(to.1.2) - i64::from(last.2) == rows
        && i64::from(to.1.3) - i64::from(last.3) == columns;
    (exact && to != drag.source).then_some(to)
}

pub(super) fn update(session: Session, event: &PointerEvent) {
    let state = session.local::<RangeDrag>().0;
    let Some(mut drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    let Some(viewport) = viewport(event) else { return; };
    let starting = !drag.started;
    if starting {
        if event.client_x().abs_diff(drag.start.0).max(event.client_y().abs_diff(drag.start.1)) < 4 {
            return;
        }
        drag.started = true;
        let _ = viewport.set_pointer_capture(drag.pointer);
    }
    let target = destination(drag, &viewport, event);
    let copy = event.ctrl_key();
    let insert = event.shift_key();
    if starting || target != drag.target || copy != drag.copy || insert != drag.insert {
        drag.target = target;
        drag.copy = copy;
        drag.insert = insert;
        state.set(Some(drag));
    }
}

pub(super) fn finish(session: Session, event: &PointerEvent) {
    let state = session.local::<RangeDrag>().0;
    let Some(drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    state.set(None);
    if !drag.started || session.stamp() != Some(drag.stamp) || source(session) != Some(drag.source) {
        return;
    }
    let Some(to) = viewport(event).and_then(|viewport| destination(drag, &viewport, event)) else {
        return;
    };
    if event.shift_key() {
        let Some(axis) = InsertAxis::between(drag.source, to) else {
            super::refuse_selection(session, "Inserting a selection outside its worksheet stripe");
            return;
        };
        let _ = session.run(&Invocation {
            command: CommandId::new("grid.insert-range"),
            args: serde_json::json!({ "to": to, "shift": axis.shift(), "copy": event.ctrl_key() }),
        });
        return;
    }
    let command = if event.ctrl_key() { "grid.copy-range" } else { "grid.move-range" };
    let _ = session.run(&Invocation {
        command: CommandId::new(command),
        args: serde_json::json!(to),
    });
}

pub(super) fn cancel_pointer(session: Session, event: &PointerEvent) {
    let state = session.local::<RangeDrag>().0;
    if state.get_untracked().is_some_and(|drag| drag.pointer == event.pointer_id()) {
        state.set(None);
    }
}

pub(super) fn captured(session: Session) -> bool {
    session.local::<RangeDrag>().0.get_untracked().is_some_and(|drag| drag.started)
}

pub(super) fn cancel_active(session: Session) -> bool {
    session.local::<RangeDrag>().0.try_update(Option::take).flatten().is_some()
}

pub(super) fn address_of(Area(first, last): Area) -> String {
    let start = address::address(first.2, first.3);
    if first == last {
        start
    } else {
        format!("{start}:{}", address::address(last.2, last.3))
    }
}

pub(super) fn commit(session: Session, invocation: &Invocation, copy: bool) -> Result<(), String> {
    let to: Area = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a worksheet destination.")?;
    let label = if copy { "Copy Cells" } else { "Move Cells" };
    let alert_before_overwriting = super::preferences::overwrite_alert(session).enabled();
    let batch = super::range_batch(session, label, "Select one worksheet range.", |from| {
        if copy {
            ModelChange::CopyRange { from, to, alert_before_overwriting }
        } else {
            ModelChange::MoveRange { from, to, alert_before_overwriting }
        }
    })?;
    session.submit(batch);
    Ok(())
}

pub(super) fn commit_insert(session: Session, invocation: &Invocation) -> Result<(), String> {
    let missing_destination = || "Choose a worksheet insertion boundary.".to_owned();
    let to = serde_json::from_value(invocation.args["to"].clone()).map_err(|_| missing_destination())?;
    let shift = serde_json::from_value(invocation.args["shift"].clone()).map_err(|_| missing_destination())?;
    let copy = invocation.args["copy"].as_bool().ok_or_else(missing_destination)?;
    let label = if copy { "Insert Copied Cells" } else { "Insert Cut Cells" };
    let batch = super::range_batch(session, label, "Select one worksheet range.", |from| {
        ModelChange::InsertRange { from, to, shift, copy }
    })?;
    session.submit(batch);
    Ok(())
}
