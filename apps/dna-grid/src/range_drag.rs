//! Move or copy a selected worksheet rectangle from its border.

use calc_skin::{InsertShift, ModelChange, SourceRef, Stamp, address, grid::{Area, Key, Sheet}};
use dna_kit::{Invocation, Seam, Session, commands::CommandId};
use leptos::{ev::PointerEvent, prelude::*, wasm_bindgen::JsCast, web_sys::Element};
use std::time::Duration;

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    button: i16,
    stamp: Stamp,
    source: Area,
    grabbed: Key,
    active: Key,
    sheet: Sheet,
    switched_sheet: bool,
    tab_hover: Option<(Sheet, u64)>,
    capture: Capture,
    start: (i32, i32),
    started: bool,
    copy: bool,
    insert: bool,
    target: Option<Area>,
    /// The browser asked for the menu as the button went down, as it does off Windows. A press that drags nothing opens it.
    menu: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    Stable,
    WorksheetChanging,
    Reacquire,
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
        if Sheet(target.0.0, target.0.1) != Sheet(source.0.0, source.0.1) {
            return None;
        }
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
    let drag = session.mounted::<RangeDrag>().0.get()?;
    let target = drag.target?;
    let insert = if drag.insert {
        Some(InsertAxis::between(drag.source, target)?)
    } else {
        None
    };
    Some(Preview { source: drag.source, target, copy: drag.copy, insert })
}

pub(super) fn begin(session: Session, drawn: Area, event: &PointerEvent) -> bool {
    if !super::preferences::cell_dragging(session).enabled()
        || !matches!(session.seam(), Seam::Idle)
        || session.summary().is_some_and(|book| book.capabilities.read_only)
        || super::selected_border(session, drawn, event).is_none()
    {
        return false;
    }
    let (Some(stamp), Some(source)) = (session.stamp(), source(session)) else {
        return false;
    };
    let at = drawn.0;
    let grabbed = if drawn.0 == drawn.1 {
        at
    } else {
        let Some(cell) = event.target().and_then(|e| e.dyn_into::<Element>().ok())
            .and_then(|e| e.closest("td[data-cell]").ok().flatten()) else { return false };
        drag_cell(at, &cell, event)
    };
    session.mounted::<RangeDrag>().0.set(Some(Drag {
        pointer: event.pointer_id(),
        button: event.button(),
        stamp,
        source,
        grabbed,
        active: session.active().unwrap_or(source.0),
        sheet: Sheet(at.0, at.1),
        switched_sheet: false,
        tab_hover: None,
        capture: Capture::Stable,
        start: (event.client_x(), event.client_y()),
        started: false,
        copy: dna_kit::mac::control_held(&event),
        insert: event.shift_key(),
        target: None,
        menu: false,
    }));
    true
}

fn viewport(event: &PointerEvent) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()?.closest("[data-dnacalc=grid]").ok()?
}

// Retain the pointer's offset within a merged cell. The row and column
// headings share the drawn bands, including custom sizes, zoom and frozen
// panes. Only visit the visible bands spanned by this piece of the merge.
fn drag_cell(mut at: Key, cell: &Element, event: &PointerEvent) -> Key {
    let span = |name| cell.get_attribute(name).and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
    let rows = span("rowspan");
    if rows > 1 && let Some(mut row) = cell.parent_element() {
        for _ in 1..rows {
            let Some(next) = row.next_element_sibling() else { break };
            row = next;
            let Some(heading) = row.first_element_child() else { break };
            if heading.get_bounding_client_rect().top() > f64::from(event.client_y()) { break; }
            let Some(index) = row.get_attribute("aria-rowindex").and_then(|n| n.parse().ok()) else { break };
            at.2 = index;
        }
    }
    let columns = span("colspan");
    if columns > 1 && let Some(table) = cell.closest("table").ok().flatten()
        && let Ok(Some(mut heading)) = table.query_selector(&format!("th[data-sheet-column={}]", address::column_letters(at.3)))
    {
        for _ in 1..columns {
            let Some(next) = heading.next_element_sibling() else { break };
            heading = next;
            if heading.get_bounding_client_rect().left() > f64::from(event.client_x()) { break; }
            let Some(letters) = heading.get_attribute("data-sheet-column") else { break };
            let Some((_, column)) = address::parse_address(&format!("{letters}1")) else { break };
            at.3 = column;
        }
    }
    at
}

fn destination(session: Session, drag: Drag, viewport: &Element, event: &PointerEvent) -> Option<Area> {
    let at = match super::pointer_hit(viewport, event, drag.sheet) {
        Some((first_shown, cell)) => drag_cell(first_shown, &cell, event),
        // With Alt the pointer is on its way to a sheet tab.
        None if event.alt_key() => return None,
        None => super::nearest_cell(session, event, drag.sheet)?,
    };
    let rows = i64::from(at.2) - i64::from(drag.grabbed.2);
    let columns = i64::from(at.3) - i64::from(drag.grabbed.3);
    let Area(first, last) = drag.source;
    let place = |at| {
        let moved = super::step(at, rows, columns);
        Key(drag.sheet.0, drag.sheet.1, moved.2, moved.3)
    };
    let to = Area(place(first), place(last));
    let exact = i64::from(to.0.2) - i64::from(first.2) == rows
        && i64::from(to.0.3) - i64::from(first.3) == columns
        && i64::from(to.1.2) - i64::from(last.2) == rows
        && i64::from(to.1.3) - i64::from(last.3) == columns;
    (exact && to != drag.source).then_some(to)
}

fn held(drag: Drag, event: &PointerEvent) -> bool {
    let button = if drag.button == 2 { 2 } else { 1 };
    event.buttons() & button != 0
}

fn same_workbook(session: Session, drag: Drag) -> bool {
    session.stamp().is_some_and(|stamp| stamp.workbook == drag.stamp.workbook && stamp.model == drag.stamp.model)
}

fn select_origin(session: Session, drag: Drag) {
    if let Some(mut selection) = session.selection() {
        selection.target = SourceRef::Cells {
            sheet: Sheet(drag.source.0.0, drag.source.0.1),
            areas: vec![drag.source],
        };
        selection.active = Some(drag.active);
        session.select(selection);
    }
}

fn restore_origin(session: Session, drag: Drag) {
    if drag.switched_sheet && same_workbook(session, drag) {
        select_origin(session, drag);
    }
}

fn tab_at(event: &PointerEvent) -> Option<Sheet> {
    let element = document().element_from_point(event.client_x() as f32, event.client_y() as f32)?;
    let tab = element.closest("button[data-worksheet-slot][data-worksheet-generation]").ok()??;
    Some(Sheet(
        tab.get_attribute("data-worksheet-slot")?.parse().ok()?,
        tab.get_attribute("data-worksheet-generation")?.parse().ok()?,
    ))
}

fn update_tab_hover(
    session: Session,
    state: RwSignal<Option<Drag>>,
    drag: &mut Drag,
    event: &PointerEvent,
) -> bool {
    if event.alt_key() {
        session.use_alt_for_pointer();
    }
    let tab = event.alt_key().then(|| tab_at(event)).flatten().filter(|sheet| *sheet != drag.sheet);
    if tab == drag.tab_hover.map(|(sheet, _)| sheet) {
        return false;
    }
    drag.tab_hover = tab.map(|sheet| (sheet, event.time_stamp().to_bits()));
    if let Some(hover @ (sheet, _)) = drag.tab_hover {
        set_timeout(move || {
            let Some(mut current) = state.try_get_untracked().flatten()
                .filter(|current| current.tab_hover == Some(hover) && same_workbook(session, *current))
            else { return };
            current.sheet = sheet;
            current.switched_sheet = true;
            current.capture = Capture::WorksheetChanging;
            current.target = None;
            current.tab_hover = None;
            state.set(Some(current));
            if sheet == Sheet(current.source.0.0, current.source.0.1) {
                select_origin(session, current);
            } else {
                session.select_cell(Key(sheet.0, sheet.1, 1, 1));
            }
        }, Duration::from_millis(400));
    }
    true
}

/// Whether cells are dragged with this pointer, and not to another sheet's tab.
pub(super) fn moves(session: Session, event: &PointerEvent) -> bool {
    session.mounted::<RangeDrag>().0.get_untracked().is_some_and(|drag| {
        drag.started && drag.pointer == event.pointer_id() && held(drag, event) && !event.alt_key()
    })
}

pub(super) fn update(session: Session, event: &PointerEvent) {
    let state = session.mounted::<RangeDrag>().0;
    let Some(mut drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    if !held(drag, event) {
        cancel_pointer(session, event);
        return;
    }
    let Some(viewport) = viewport(event) else { return; };
    let starting = !drag.started;
    if starting {
        if event.client_x().abs_diff(drag.start.0).max(event.client_y().abs_diff(drag.start.1)) < 4 {
            return;
        }
        drag.started = true;
        let _ = viewport.set_pointer_capture(drag.pointer);
    }
    let reclaimed = drag.capture == Capture::Reacquire
        && viewport.set_pointer_capture(drag.pointer).is_ok();
    if reclaimed {
        drag.capture = Capture::Stable;
    }
    let tab_changed = update_tab_hover(session, state, &mut drag, event);
    let target = destination(session, drag, &viewport, event);
    let copy = dna_kit::mac::control_held(event);
    let insert = event.shift_key();
    if starting || reclaimed || tab_changed || target != drag.target || copy != drag.copy || insert != drag.insert {
        drag.target = target;
        drag.copy = copy;
        drag.insert = insert;
        state.set(Some(drag));
    }
}

pub(super) fn finish(session: Session, event: &PointerEvent) {
    let state = session.mounted::<RangeDrag>().0;
    let Some(drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    state.set(None);
    if !drag.started && drag.menu {
        super::cell_menu::open_at(session, drag.grabbed, event.client_x(), event.client_y());
    }
    if !drag.started || !same_workbook(session, drag) {
        return;
    }
    let origin = Sheet(drag.source.0.0, drag.source.0.1);
    let selection_is_current = if drag.sheet == origin {
        source(session) == Some(drag.source)
    } else {
        let first = Key(drag.sheet.0, drag.sheet.1, 1, 1);
        source(session) == Some(Area(first, first))
    };
    if !selection_is_current || (!drag.switched_sheet && session.stamp() != Some(drag.stamp)) {
        return;
    }
    let Some(to) = viewport(event).and_then(|viewport| destination(session, drag, &viewport, event)) else {
        restore_origin(session, drag);
        return;
    };
    if drag.button == 2 {
        super::range_drop::open(session, drag.source, to, event);
        return;
    }
    if event.shift_key() {
        let Some(axis) = InsertAxis::between(drag.source, to) else {
            super::refuse_selection(session, "Inserting a selection outside its worksheet stripe");
            return;
        };
        let _ = session.run(&Invocation {
            command: CommandId::new("grid.insert-range"),
            args: serde_json::json!({ "to": to, "shift": axis.shift(), "copy": dna_kit::mac::control_held(&event) }),
        });
        return;
    }
    let command = if dna_kit::mac::control_held(&event) { "grid.copy-range" } else { "grid.move-range" };
    let _ = session.run(&Invocation {
        command: CommandId::new(command),
        args: if drag.sheet == origin { serde_json::json!(to) }
            else { serde_json::json!({ "from": drag.source, "to": to }) },
    });
}

pub(super) fn cancel_pointer(session: Session, event: &PointerEvent) {
    let state = session.mounted::<RangeDrag>().0;
    if let Some(drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) {
        state.set(None);
        restore_origin(session, drag);
    }
}

pub(super) fn release_outside(session: Session, event: &PointerEvent) {
    if viewport(event).is_none()
        && session.mounted::<RangeDrag>().0.get_untracked().is_some_and(|drag| drag.switched_sheet)
    {
        cancel_pointer(session, event);
    }
}

pub(super) fn lost_capture(session: Session, event: &PointerEvent) {
    let state = session.mounted::<RangeDrag>().0;
    if let Some(mut drag) = state.get_untracked().filter(|drag| {
        drag.pointer == event.pointer_id() && drag.capture == Capture::WorksheetChanging
            && held(*drag, event) && same_workbook(session, *drag)
    }) {
        drag.capture = Capture::Reacquire;
        state.set(Some(drag));
        return;
    }
    cancel_pointer(session, event);
}

pub(super) fn unmount(session: Session) {
    let state = session.mounted::<RangeDrag>().0;
    if !state.try_get_untracked().flatten().is_some_and(|drag| {
        drag.capture != Capture::Stable && same_workbook(session, drag)
    }) {
        cancel_active(session);
    }
}

pub(super) fn suppress_context_menu(session: Session, event: &leptos::ev::MouseEvent) {
    if super::range_drop::is_open(session)
        || session.mounted::<RangeDrag>().0.get_untracked().is_some_and(|drag| drag.button == 2)
    {
        event.prevent_default();
        session.mounted::<RangeDrag>().0.update(|drag| {
            if let Some(drag) = drag {
                drag.menu = !event.shift_key();
            }
        });
    }
}

pub(super) fn captured(session: Session) -> bool {
    session.mounted::<RangeDrag>().0.get_untracked().is_some_and(|drag| drag.started)
}

pub(super) fn release_alt(session: Session) {
    session.use_alt_for_pointer();
    session.mounted::<RangeDrag>().0.update(|drag| {
        if let Some(drag) = drag {
            drag.tab_hover = None;
        }
    });
}

pub(super) fn cancel_active(session: Session) -> bool {
    let drag = session.mounted::<RangeDrag>().0.try_update(Option::take).flatten();
    if let Some(drag) = drag {
        restore_origin(session, drag);
    }
    drag.is_some()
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
    let destination = || "Choose a worksheet destination.";
    let (from, to) = if invocation.args.is_object() {
        (
            Some(serde_json::from_value(invocation.args["from"].clone()).map_err(|_| destination())?),
            serde_json::from_value(invocation.args["to"].clone()).map_err(|_| destination())?,
        )
    } else {
        (None, serde_json::from_value(invocation.args.clone()).map_err(|_| destination())?)
    };
    let label = if copy { "Copy Cells" } else { "Move Cells" };
    let alert_before_overwriting = super::preferences::overwrite_alert(session).enabled();
    let batch = super::range_batch(session, label, "Select one worksheet range.", |selected| {
        let from = from.unwrap_or(selected);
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
    let from = invocation.args.get("from").cloned().map(serde_json::from_value).transpose()
        .map_err(|_| missing_destination())?;
    let label = if copy { "Insert Copied Cells" } else { "Insert Cut Cells" };
    let batch = super::range_batch(session, label, "Select one worksheet range.", |selected| {
        ModelChange::InsertRange { from: from.unwrap_or(selected), to, shift, copy }
    })?;
    session.submit(batch);
    Ok(())
}
