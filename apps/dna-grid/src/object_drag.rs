//! Moving a chart, picture or shape with the mouse, changing its size by its handles, and deleting it.
//!
//! The worksheet notes where it draws each object. A press on an object or a handle that then moves draws the object
//! at its new place, and letting go sends the new frames to the workbook. Escape gives it up.

use calc_skin::grid::{Key, Sheet};
use calc_skin::metrics::GridMetrics;
use calc_skin::{ModelChange, ObjectCorner, ObjectFrame, ObjectRect, SourceRef};
use dna_kit::commands::{Args, CommandId};
use dna_kit::{InputMode, Invocation, Session, ViewCommand};
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

use super::model_batch;

pub(super) const ROWS: u32 = 1_048_576;
pub(super) const COLUMNS: u32 = 16_384;

/// How far the pointer goes before a press becomes a drag, in screen pixels.
pub(super) const SLACK: f64 = 3.0;

/// Where the worksheet drew its objects last: their frames before the shift to the grid line, on its scale.
#[derive(Clone, Copy)]
pub(super) struct Drawn(pub StoredValue<Placed>, RwSignal<u32>);

impl Default for Drawn {
    fn default() -> Self {
        Self(StoredValue::new(Placed::default()), RwSignal::new(0))
    }
}

impl Drawn {
    pub(super) fn put(&self, placed: Placed) {
        self.0.set_value(placed);
        self.1.update(|times| *times = times.wrapping_add(1));
    }

    /// The size of the selected objects, followed as they are drawn.
    pub(super) fn selected_size(&self, session: Session) -> Option<(Option<f64>, Option<f64>)> {
        self.1.track();
        let selection = session.selection()?;
        let (sheet, names) = selection.target.object_names()?;
        self.0.with_value(|drawn| drawn.size(sheet, names))
    }
}

/// The pixels of an inch on the sheet at 100%.
pub(super) const INCH: f64 = 96.0;

#[derive(Clone, Default)]
pub(super) struct Placed {
    sheet: Option<Sheet>,
    layout: GridMetrics,
    column_scale: f64,
    frames: Vec<(String, ObjectRect)>,
}

impl Placed {
    pub(super) fn new(sheet: Sheet, layout: &GridMetrics, column_scale: f64, frames: Vec<(String, ObjectRect)>) -> Self {
        Self { sheet: Some(sheet), layout: layout.clone(), column_scale, frames }
    }

    /// The objects of `sheet` that can be moved, from the lowest to the topmost, each with its frame.
    pub(super) fn frames(&self, sheet: Sheet) -> &[(String, ObjectRect)] {
        if self.sheet == Some(sheet) { &self.frames } else { &[] }
    }

    pub(super) fn rect(&self, sheet: Sheet, name: &str) -> Option<ObjectRect> {
        self.frames.iter().filter(|_| self.sheet == Some(sheet)).find(|(held, _)| held == name).map(|(_, rect)| *rect)
    }

    /// How large one pixel of the sheet is drawn.
    pub(super) fn scale(&self) -> f64 {
        self.layout.scale
    }

    /// The height and the width of these objects in inches, each where they all have the same.
    pub(super) fn size(&self, sheet: Sheet, names: &[String]) -> Option<(Option<f64>, Option<f64>)> {
        let rects: Vec<_> = names.iter().filter_map(|name| self.rect(sheet, name)).collect();
        let first = rects.first()?;
        let one = |of: fn(&ObjectRect) -> f64| {
            rects.iter().all(|rect| (of(rect) - of(first)).abs() < 0.01).then(|| of(first) / self.layout.scale / INCH)
        };
        Some((one(|rect| rect.height), one(|rect| rect.width)))
    }

    /// The frame as the workbook keeps it: its corners in the cells that hold them.
    pub(super) fn frame(&self, sheet: Sheet, rect: ObjectRect) -> ObjectFrame {
        let corner = |x: f64, y: f64| {
            let column = self.layout.col_at(x / self.column_scale, COLUMNS);
            let row = self.layout.row_at(y, ROWS);
            ObjectCorner {
                cell: Key(sheet.0, sheet.1, row, column),
                dx: (x - self.layout.col_start(column) * self.column_scale) / self.layout.scale,
                dy: (y - self.layout.row_start(row)) / self.layout.scale,
            }
        };
        ObjectFrame::Cells { from: corner(rect.x, rect.y), to: corner(rect.x + rect.width, rect.y + rect.height) }
    }

    /// `at` moved to the nearest edge of a column (or row).
    pub(super) fn snapped(&self, at: f64, columns: bool) -> f64 {
        let (start, next) = if columns {
            let column = self.layout.col_at(at / self.column_scale, COLUMNS);
            (self.layout.col_start(column) * self.column_scale, self.layout.col_start(column + 1) * self.column_scale)
        } else {
            let row = self.layout.row_at(at, ROWS);
            (self.layout.row_start(row), self.layout.row_start(row + 1))
        };
        if at - start < next - at { start } else { next }
    }
}

/// What the pointer took hold of: the object itself, or a handle by the edges it moves (left or right, top or bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grip {
    Move,
    /// -1 is the left or top edge, 1 the right or bottom one, 0 neither.
    Edges(i8, i8),
}

/// The eight handles, clockwise from the top left.
pub(super) const HANDLES: [(i8, i8, &str); 8] = [
    (-1, -1, "nwse-resize"),
    (0, -1, "ns-resize"),
    (1, -1, "nesw-resize"),
    (1, 0, "ew-resize"),
    (1, 1, "nwse-resize"),
    (0, 1, "ns-resize"),
    (-1, 1, "nesw-resize"),
    (-1, 0, "ew-resize"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pull {
    pub dx: f64,
    pub dy: f64,
    /// Shift keeps the direction of a move and the proportions of an object. A picture keeps them by itself.
    pub steady: bool,
    /// Alt puts the edges on the gridlines.
    pub snap: bool,
}

#[derive(Clone, PartialEq)]
struct Drag {
    /// None once it is let go: the object stays where it was put until the sheet shows it there.
    pointer: Option<i32>,
    from: (f64, f64),
    grip: Grip,
    sheet: Sheet,
    name: String,
    /// The object keeps its proportions at its corners.
    locked: bool,
    pull: Option<Pull>,
}

#[derive(Clone, Copy, Default)]
struct ObjectDrag {
    drag: RwSignal<Option<Drag>>,
    /// The click that ends a drag selects nothing.
    ended: RwSignal<bool>,
}

/// The rectangle that a pull of `grip` makes of `rect`.
pub(super) fn pulled(rect: ObjectRect, grip: Grip, pull: Pull, locked: bool, snap: impl Fn(f64, bool) -> f64) -> ObjectRect {
    let Pull { mut dx, mut dy, steady, snap: snaps } = pull;
    let edge = |at: f64, columns: bool| if snaps { snap(at.max(0.0), columns) } else { at.max(0.0) };
    match grip {
        Grip::Move => {
            if steady {
                if dx.abs() >= dy.abs() { dy = 0.0 } else { dx = 0.0 }
            }
            ObjectRect { x: edge(rect.x + dx, true), y: edge(rect.y + dy, false), ..rect }
        }
        Grip::Edges(across, down) => {
            let (mut left, mut right) = (rect.x, rect.x + rect.width);
            let (mut top, mut bottom) = (rect.y, rect.y + rect.height);
            if across != 0 && down != 0 && steady != locked && rect.width > 0.0 && rect.height > 0.0 {
                // The larger pull leads.
                let wide = f64::from(across) * dx / rect.width;
                let high = f64::from(down) * dy / rect.height;
                let share = if wide.abs() >= high.abs() { wide } else { high }.max(-1.0);
                (dx, dy) = (f64::from(across) * share * rect.width, f64::from(down) * share * rect.height);
            }
            match across {
                -1 => left = edge(left + dx, true).min(right),
                1 => right = edge(right + dx, true).max(left),
                _ => {}
            }
            match down {
                -1 => top = edge(top + dy, false).min(bottom),
                1 => bottom = edge(bottom + dy, false).max(top),
                _ => {}
            }
            ObjectRect { x: left, y: top, width: right - left, height: bottom - top }
        }
    }
}

/// A press on an object or on one of its handles: whether a drag can go on from it.
pub(super) fn press(session: Session, target: &SourceRef, grip: Grip, locked: bool, event: &PointerEvent) -> bool {
    let state = session.mounted::<ObjectDrag>();
    state.ended.set(false);
    let SourceRef::Object { sheet, name } = target else { return false };
    let ready = matches!(session.mode(), InputMode::Ready | InputMode::Object);
    let allowed = || session.command_state(&CommandId::new(PLACE)).is_some_and(|state| state.enabled);
    if event.button() != 0 || dna_kit::mac::control_held(&event) || !ready || !allowed() {
        return false;
    }
    let element = event.current_target().and_then(|element| element.dyn_into::<leptos::web_sys::Element>().ok());
    if element.is_none_or(|element| element.set_pointer_capture(event.pointer_id()).is_err()) {
        return false;
    }
    state.drag.set(Some(Drag {
        pointer: Some(event.pointer_id()),
        from: (f64::from(event.client_x()), f64::from(event.client_y())),
        grip,
        sheet: *sheet,
        name: name.clone(),
        locked,
        pull: None,
    }));
    true
}

/// The button went down on an object: it is selected at once, as in Excel. One of several selected objects stays with the
/// others, because all of them may be about to move; the click selects it alone.
pub(super) fn take(session: Session, target: &SourceRef) {
    if let SourceRef::Object { sheet, name } = target && !holds(session, *sheet, name) {
        let _ = session.run(&Invocation { command: CommandId::new("grid.select-object"), args: serde_json::json!(target) });
    }
}

pub(super) fn pulls(session: Session, event: &PointerEvent) {
    let state = session.mounted::<ObjectDrag>().drag;
    let Some(mut drag) = state.get_untracked().filter(|drag| drag.pointer == Some(event.pointer_id())) else { return };
    let (dx, dy) = (f64::from(event.client_x()) - drag.from.0, f64::from(event.client_y()) - drag.from.1);
    if drag.pull.is_none() {
        if dx.abs().max(dy.abs()) < SLACK {
            return;
        }
        // The press has selected it, except a checkbox, which a click ticks.
        take(session, &SourceRef::Object { sheet: drag.sheet, name: drag.name.clone() });
    }
    drag.pull = Some(Pull { dx, dy, steady: event.shift_key(), snap: event.alt_key() });
    if event.alt_key() {
        session.use_alt_for_pointer();
    }
    event.prevent_default();
    state.set(Some(drag));
}

fn holds(session: Session, sheet: Sheet, name: &str) -> bool {
    session.selection().is_some_and(|selection| {
        selection.target.object_names().is_some_and(|(owner, names)| owner == sheet && names.iter().any(|held| held == name))
    })
}

/// Lets go: the workbook gets the new frames. All selected objects move and grow together.
pub(super) fn release(session: Session, event: &PointerEvent) {
    let state = session.mounted::<ObjectDrag>();
    let Some(drag) = state.drag.get_untracked().filter(|drag| drag.pointer == Some(event.pointer_id())) else { return };
    let Some(pull) = drag.pull else { return state.drag.set(None) };
    state.ended.set(true);
    let places: Vec<(String, ObjectFrame)> = session.mounted::<Drawn>().0.with_value(|drawn| {
        drawn.frames.iter().filter(|(name, _)| drawn.sheet == Some(drag.sheet) && holds(session, drag.sheet, name))
            .map(|(name, rect)| {
                let moved = pulled(*rect, drag.grip, pull, drag.locked, |at, columns| drawn.snapped(at, columns));
                (name.clone(), drawn.frame(drag.sheet, moved))
            }).collect()
    });
    let sent = !places.is_empty();
    let args = serde_json::json!((drag.sheet, places));
    state.drag.set(sent.then_some(Drag { pointer: None, ..drag }));
    if session.run(&Invocation { command: CommandId::new(PLACE), args }).is_err() {
        settle(session);
    }
}

/// Forgets a drag that was let go.
pub(super) fn settle(session: Session) {
    let state = session.mounted::<ObjectDrag>().drag;
    if state.with_untracked(|drag| drag.as_ref().is_some_and(|drag| drag.pointer.is_none())) {
        state.set(None);
    }
}

/// Whether a drag of an object was given up.
pub(super) fn cancel(session: Session) -> bool {
    let state = session.mounted::<ObjectDrag>();
    let held = state.drag.try_update(|drag| drag.take_if(|drag| drag.pointer.is_some())).flatten().is_some_and(|drag| drag.pull.is_some());
    if held {
        state.ended.set(true);
    }
    held
}

/// Whether this click only ended a drag.
pub(super) fn ends(session: Session) -> bool {
    session.mounted::<ObjectDrag>().ended.try_update(std::mem::take).unwrap_or(false)
}

/// What a drag makes of the object `name`, drawn at `rect`.
pub(super) fn shown(session: Session, sheet: Sheet, name: &str, rect: ObjectRect) -> Option<ObjectRect> {
    session.mounted::<ObjectDrag>().drag.with(|drag| {
        let drag = drag.as_ref().filter(|drag| drag.sheet == sheet)?;
        let pull = drag.pull?;
        holds(session, sheet, name).then(|| session.mounted::<Drawn>().0.with_value(|drawn| {
            pulled(rect, drag.grip, pull, drag.locked, |at, columns| drawn.snapped(at, columns))
        }))
    })
}

const PLACE: &str = "grid.place-objects";

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(view, PLACE, "Move or Resize Objects", &[], move |invocation| {
            let (sheet, places): (Sheet, Vec<(String, ObjectFrame)>) = serde_json::from_value(invocation.args.clone())
                .map_err(|_| "Choose objects and their new places.")?;
            let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
            if !places.is_empty() {
                session.submit(model_batch(stamp, "Move or Resize Objects", ModelChange::PlaceObjects { sheet, places }));
            }
            Ok(())
        })
        .when("!editing && writable")
        .args(Args::Any),
        ViewCommand::new(view, "grid.delete-objects", "Delete Objects", &["Delete"], move |_| {
            let selection = session.selection().ok_or("Select a worksheet object first.")?;
            let (sheet, names) = selection.target.object_names().ok_or("Select a worksheet object first.")?;
            if super::chart_parts::remove(session)? {
                return Ok(());
            }
            let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
            session.submit(model_batch(stamp, "Delete Objects", ModelChange::DeleteObjects { sheet, names: names.to_vec() }));
            Ok(())
        })
        .when("mode:object && writable"),
        ViewCommand::new(view, "grid.duplicate-objects", "Duplicate Objects", &["Ctrl+D"], move |_| {
            let selection = session.selection().ok_or("Select a worksheet object first.")?;
            let (sheet, names) = selection.target.object_names().ok_or("Select a worksheet object first.")?;
            let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
            dna_kit::charts::expect(session, sheet);
            session.submit(model_batch(stamp, "Duplicate", ModelChange::DuplicateObjects { sheet, names: names.to_vec() }));
            Ok(())
        })
        .when("mode:object && writable"),
    ]
}
