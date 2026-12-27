//! The notes that stand open on the sheet: a box with its text and a line from the note's cell. They are drawn as the
//! objects are, by the place of their corners, so a box stays when its cell is scrolled away.
//!
//! A press on a box takes hold of it: it moves with the pointer, its handles change its size, the arrow keys move it, and
//! Delete removes the note.

use calc_skin::{
    ModelChange, NoteCorner, NoteLook, ObjectFrame, ObjectRect, OpenNote, ReviewChange, address,
    grid::{Area, Key, Sheet},
};
use dna_kit::{InputMode, Session, note_display::NoteDisplay};
use leptos::{ev, prelude::*, wasm_bindgen::JsCast};

use super::object_drag::{Grip, HANDLES, Placed, Pull, SLACK, pulled};
use super::objects::{Viewport, pane_axes, pane_place, pixels, still_handles};

/// How far an arrow key moves a box, in pixels of the sheet. With Ctrl it is one.
const STEP: f64 = 8.;

/// Where the box of an open note stands, in the pixels of whoever draws it.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct NotePlace {
    pub rect: ObjectRect,
    /// The top right corner of the note's cell, where the line to the box begins.
    pub corner: (f64, f64),
    pub scale: f64,
}

impl NotePlace {
    /// The length of the line to the box and its angle in degrees.
    fn line(&self) -> (f64, f64) {
        let Self { rect, corner, .. } = self;
        let to = corner.0.clamp(rect.x, rect.x + rect.width.max(0.));
        let (dx, dy) = (to - corner.0, rect.y - corner.1);
        (dx.hypot(dy), dy.atan2(dx).to_degrees())
    }
}

fn cell_name(at: Key) -> String {
    format!("{}{}", address::column_letters(at.3), at.2)
}

/// An open note as the sheet and its printed page show it: a line from the cell to the box, and the text in the box. Text
/// that does not fit is cut at the edge.
pub(super) fn open_note<P>(at: Key, text: &str, look: &NoteLook, place: P) -> impl IntoView + use<P>
where
    P: Fn() -> NotePlace + Copy + Send + Sync + 'static,
{
    let cell = cell_name(at);
    let NotePlace { corner, scale, .. } = place();
    let fill = match look.fill.as_deref() {
        Some("none") => "transparent".to_owned(),
        fill => format!("#{}", fill.unwrap_or("FFFFE1")),
    };
    let pieces = look.pieces(text).into_iter().map(|(text, run)| match run {
        None => text.into_any(),
        Some(run) => {
            let lines = [(run.underline, "underline"), (run.strike, "line-through")];
            let lines: Vec<_> = lines.into_iter().filter_map(|(on, line)| on.then_some(line)).collect();
            view! {
                <span style:font-weight=run.bold.then_some("bold") style:font-style=run.italic.then_some("italic")
                    style:text-decoration=(!lines.is_empty()).then(|| lines.join(" "))
                    style:color=run.color.as_ref().map(|color| format!("#{color}"))
                    style:font-size=run.size.as_ref().map(|size| format!("calc({size}pt * {scale})"))>{text}</span>
            }.into_any()
        }
    }).collect_view();
    view! {
        <span class="dna-open-note-line" aria-hidden="true"
            style:left=pixels(corner.0) style:top=pixels(corner.1)
            style:width=move || pixels(place().line().0) style:transform=move || format!("rotate({}deg)", place().line().1)/>
        <div class="dna-open-note" role="note" data-dnacalc="open-note" data-note=cell.clone() aria-label=format!("Note on {cell}")
            style:left=move || pixels(place().rect.x) style:top=move || pixels(place().rect.y)
            style:width=move || pixels(place().rect.width) style:height=move || pixels(place().rect.height)
            style:background=fill style:font-size=format!("calc(9pt * {scale})")>{pieces}</div>
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    /// None once it is let go: the box stays where it was put until the sheet shows it there.
    pointer: Option<i32>,
    from: (f64, f64),
    grip: Grip,
    at: Key,
    pull: Option<Pull>,
}

/// The note that is held, and the drag of its box.
#[derive(Clone, Copy, Default)]
struct Held {
    note: RwSignal<Option<Key>>,
    drag: RwSignal<Option<Drag>>,
    placed: StoredValue<Placed>,
}

impl Held {
    fn shown(&self, at: Key, rect: ObjectRect) -> ObjectRect {
        self.drag.with(|drag| match drag {
            Some(Drag { at: held, grip, pull: Some(pull), .. }) if *held == at => {
                self.placed.with_value(|placed| pulled(rect, *grip, *pull, false, |at, columns| placed.snapped(at, columns)))
            }
            _ => rect,
        })
    }

    fn put(&self, session: Session, at: Key, rect: ObjectRect) {
        let frame = self.placed.with_value(|placed| placed.frame(Sheet(at.0, at.1), rect));
        let (ObjectFrame::Cells { from, to }, Some(stamp)) = (frame, session.stamp()) else { return };
        let corner = |corner: calc_skin::ObjectCorner| NoteCorner {
            cell: corner.cell,
            dx: corner.dx.round() as u32,
            dy: corner.dy.round() as u32,
        };
        let change = ReviewChange::PlaceNote { from: corner(from), to: corner(to) };
        session.submit(super::model_batch(stamp, "Move or Resize Note", ModelChange::ReviewCell { at, change }));
    }
}

/// Gives up the drag of a note's box.
pub(super) fn cancel(session: Session) -> bool {
    session.mounted::<Held>().drag.try_update(|drag| drag.take_if(|drag| drag.pointer.is_some())).flatten().is_some_and(|drag| drag.pull.is_some())
}

/// Forgets a drag that was let go.
pub(super) fn settle(session: Session) {
    let drag = session.mounted::<Held>().drag;
    if drag.with_untracked(|drag| drag.is_some_and(|drag| drag.pointer.is_none())) {
        drag.set(None);
    }
}

/// The open notes of a sheet: those the workbook keeps open, and under Show All Notes also the others in `window`, for a
/// workbook that cannot be changed.
pub(super) fn of_sheet(session: Session, kept: &[OpenNote], window: impl FnOnce() -> Vec<OpenNote>) -> Vec<OpenNote> {
    let mut notes = kept.to_vec();
    // Following the cells draws the sheet's objects again at each of their changes.
    if session.local::<NoteDisplay>().all.get() && session.context().read_only {
        for note in window() {
            if !notes.iter().any(|kept| kept.at == note.at) {
                notes.push(note);
            }
        }
    }
    notes
}

pub(super) fn layer(
    session: Session,
    grid: NodeRef<leptos::html::Div>,
    viewport: Viewport<'_>,
    merges: &[Area],
    notes: Vec<OpenNote>,
) -> AnyView {
    let Viewport { page: Area(first, last), layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    let held = session.mounted::<Held>();
    held.placed.set_value(Placed::new(Sheet(first.0, first.1), layout, column_scale, Vec::new()));
    let scale = layout.scale;
    let writable = !session.context().read_only;
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let notes: Vec<_> = notes.into_iter().map(|note| {
        let rect = note.look.frame().rect(layout, column_scale);
        let right = merges.iter().find(|merge| merge.0 == note.at).map_or(note.at.3, |merge| merge.1.3);
        let corner = (layout.col_start(right + 1) * column_scale, layout.row_start(note.at.2));
        (note, rect, corner)
    }).collect();
    let mut focusable = std::collections::BTreeSet::new();
    let mut panes = Vec::new();
    let several = rows.len() * columns.len() > 1;
    for row in rows {
        for &column in &columns {
            let drawn: Vec<_> = notes.iter().filter_map(|&(ref note, rect, corner)| {
                // The line counts too.
                let reaches = |low: f64, high: f64, pane: super::objects::PaneAxis| high > pane.origin && low < pane.origin + pane.extent;
                let inside = move |rect: ObjectRect| reaches(rect.x.min(corner.0), (rect.x + rect.width).max(corner.0), column)
                    && reaches(rect.y.min(corner.1), (rect.y + rect.height).max(corner.1), row);

                let at = note.at;
                let place = move || {
                    let rect = held.shown(at, rect);
                    NotePlace {
                        rect: ObjectRect { x: rect.x - column.origin, y: rect.y - row.origin, ..rect },
                        corner: (corner.0 - column.origin, corner.1 - row.origin),
                        scale,
                    }
                };
                if !inside(rect) {
                    // Frozen panes cut the sheet: a box that is dragged over the line shows on its other side too.
                    let here = (several && writable).then(|| Memo::new(move |_| inside(held.shown(at, rect))))?;
                    let note = note.clone();
                    return Some(view! {
                        {move || here.get().then(|| view! { {open_note(at, &note.text, &note.look, place)}{still_handles(move || place().rect)} })}
                    }.into_any());
                }
                let primary = focusable.insert(at);
                Some(view! {
                    {open_note(at, &note.text, &note.look, place)}
                    {writable.then(|| holder(session, grid, held, at, rect, place, primary))}
                }.into_any())
            }).collect();
            if drawn.is_empty() {
                continue;
            }
            let (left, top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-sheet-objects" data-note-pane=row.pane(column) data-object-pane=row.pane(column) contenteditable="false"
                    style:left=left style:top=top style:width=pixels(column.extent) style:height=pixels(row.extent)>
                    {drawn.collect_view()}
                </div>
            });
        }
    }
    panes.collect_view().into_any()
}

/// What takes the pointer and the keys over a note's box, with its handles while it is held.
fn holder(
    session: Session,
    grid: NodeRef<leptos::html::Div>,
    held: Held,
    at: Key,
    rect: ObjectRect,
    place: impl Fn() -> NotePlace + Copy + Send + Sync + 'static,
    primary: bool,
) -> impl IntoView {
    let field = NodeRef::<leptos::html::Div>::new();
    let focus = move || if let Some(field) = field.get_untracked() {
        // The browser would scroll a frozen pane to a box that it cuts off.
        let options = leptos::web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = field.focus_with_options(&options);
    };
    // The box is drawn anew after each change; it keeps the keys.
    Effect::new(move |_| {
        if primary && field.get().is_some() && held.note.get_untracked() == Some(at) {
            focus();
        }
    });
    let holds = move || held.note.get() == Some(at);
    let press = move |grip: Grip, event: &ev::PointerEvent| {
        if event.button() != 0 || !matches!(session.mode(), InputMode::Ready | InputMode::Object) {
            return;
        }
        let element = event.current_target().and_then(|element| element.dyn_into::<leptos::web_sys::Element>().ok());
        if element.is_none_or(|element| element.set_pointer_capture(event.pointer_id()).is_err()) {
            return;
        }
        event.prevent_default();
        held.note.set(Some(at));
        focus();
        let from = (f64::from(event.client_x()), f64::from(event.client_y()));
        held.drag.set(Some(Drag { pointer: Some(event.pointer_id()), from, grip, at, pull: None }));
    };
    let pull = move |event: ev::PointerEvent| {
        let Some(mut drag) = held.drag.get_untracked().filter(|drag| drag.pointer == Some(event.pointer_id())) else { return };
        let (dx, dy) = (f64::from(event.client_x()) - drag.from.0, f64::from(event.client_y()) - drag.from.1);
        if drag.pull.is_none() && dx.abs().max(dy.abs()) < SLACK {
            return;
        }
        drag.pull = Some(Pull { dx, dy, steady: event.shift_key(), snap: event.alt_key() });
        if event.alt_key() {
            session.use_alt_for_pointer();
        }
        event.prevent_default();
        held.drag.set(Some(drag));
    };
    let release = move |event: ev::PointerEvent| {
        let Some(drag) = held.drag.get_untracked().filter(|drag| drag.pointer == Some(event.pointer_id())) else { return };
        let to = held.shown(at, rect);
        let moved = to != rect && session.stamp().is_some();
        held.drag.set(moved.then_some(Drag { pointer: None, ..drag }));
        if moved {
            held.put(session, at, to);
        }
    };
    let leave = move || {
        held.note.set(None);
        if let Some(grid) = grid.get_untracked() {
            let _ = grid.focus();
        }
    };
    let edit = move || {
        session.navigate_cell(at);
        leave();
        let _ = session.command("classic.cell-note");
    };
    let key = move |event: ev::KeyboardEvent| {
        let scale = place().scale;
        let step = if event.ctrl_key() { scale } else { STEP * scale };
        let by = |dx: f64, dy: f64| {
            let to = ObjectRect { x: (rect.x + dx).max(0.), y: (rect.y + dy).max(0.), ..rect };
            if to != rect {
                held.put(session, at, to);
            }
        };
        match event.key().as_str() {
            "Escape" => if !cancel(session) { leave() },
            "ArrowLeft" => by(-step, 0.),
            "ArrowRight" => by(step, 0.),
            "ArrowUp" => by(0., -step),
            "ArrowDown" => by(0., step),
            "Delete" | "Backspace" => {
                leave();
                if let Some(stamp) = session.stamp() {
                    let change = ModelChange::Clear { areas: vec![Area(at, at)], what: calc_skin::ClearWhat::Notes };
                    session.submit(super::model_batch(stamp, "Delete Note", change));
                }
            }
            "Enter" | "F2" => edit(),
            "Shift" | "Control" | "Alt" | "Meta" => return,
            // Every other key is the sheet's, Undo among them.
            _ => return leave(),
        }
        event.prevent_default();
        event.stop_propagation();
    };
    // They are there all the time: drawn anew at a press, a handle would lose the pointer.
    let handles = HANDLES.map(|(x, y, cursor)| {
        let at = move |side: i8, start: f64, length: f64| pixels(start + length * (f64::from(side) + 1.) / 2.);
        view! {
            <span class="dna-object-handle" aria-hidden="true" data-note-handle=format!("{x},{y}") style:cursor=cursor style:display=move || (!holds()).then_some("none")
                style:left=move || at(x, place().rect.x, place().rect.width) style:top=move || at(y, place().rect.y, place().rect.height)
                on:pointerdown=move |event| press(Grip::Edges(x, y), &event)
                on:pointermove=pull on:pointerup=release on:pointercancel=move |_| { cancel(session); }></span>
        }
    });
    view! {
        <div node_ref=field class="dna-open-note-hold" data-note-hold=cell_name(at) data-held=move || holds().then_some("true") tabindex="-1"
            aria-label=format!("Note on {}", cell_name(at)) role="group"
            style:left=move || pixels(place().rect.x) style:top=move || pixels(place().rect.y)
            style:width=move || pixels(place().rect.width) style:height=move || pixels(place().rect.height)
            on:pointerdown=move |event| press(Grip::Move, &event)
            on:pointermove=pull on:pointerup=release on:pointercancel=move |_| { cancel(session); }
            on:dblclick=move |_| edit() on:keydown=key
            on:blur=move |event: ev::FocusEvent| {
                // The box that is drawn in place of this one takes the keys again, and so does its piece in another
                // frozen pane; elsewhere they leave the note.
                let to = event.related_target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok());
                let left = to.is_some_and(|to| to.get_attribute("data-note-hold").as_deref() != Some(cell_name(at).as_str()));
                if left && held.note.get_untracked() == Some(at) {
                    held.note.set(None);
                }
            }></div>
        {handles}
    }
}
