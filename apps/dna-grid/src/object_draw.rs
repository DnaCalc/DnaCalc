//! Insert > Shapes, Text Box and Pictures: drawing a new object with the pointer, and writing in a shape.
//!
//! While something is to be drawn, a surface over every pane takes the pointer instead of the cells and objects. A
//! drag gives the new object its frame, and a click its usual size. Shift makes it as wide as it is high, or keeps a
//! line at eighths of a turn. Alt puts the corners on the gridlines. Escape gives it up.

use calc_skin::grid::{Area, Sheet};
use calc_skin::{
    DrawingEdit, DrawingKind, DrawingObject, ModelChange, NewDrawing, ObjectCorner, ObjectFrame, ObjectRect, SourceRef,
};
use dna_kit::commands::{Args, CommandId};
use dna_kit::shapes::{self, Drawing, ObjectPen};
use dna_kit::{Invocation, Session, ViewCommand};
use leptos::ev::PointerEvent;
use leptos::leptos_dom::helpers::request_animation_frame;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use serde_json::json;
use std::sync::Arc;

use super::object_drag::{Drawn, Placed};
use super::objects::{Viewport, pane_axes, pane_place, pixels};
use super::{charts, model_batch};

const INSERT: &str = "grid.insert-drawing";
const TEXT_BOX: &str = "grid.insert-text-box";
const EDIT_TEXT: &str = "grid.edit-shape-text";

/// The size that a click gives, in screen pixels at 100%: an inch.
const USUAL: f64 = 96.0;
/// How far the pointer goes before a press becomes a drag, in screen pixels.
const SLACK: f64 = 3.0;

/// From where to where the pointer has drawn, on the sheet's own scale.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    pointer: i32,
    from: (f64, f64),
    to: (f64, f64),
    /// The pointer has gone far enough for a drag.
    dragged: bool,
}

#[derive(Clone, Copy, Default)]
struct Pointer(RwSignal<Option<Stroke>>);

/// The shape, text box or picture that is selected alone.
#[derive(Clone, Copy, Default)]
pub(super) struct ActiveDrawing(pub RwSignal<Option<Arc<DrawingObject>>>);

/// The shape that is written in, and its text so far.
#[derive(Clone, PartialEq)]
struct Writing {
    sheet: Sheet,
    name: String,
    before: String,
}

#[derive(Clone, Copy, Default)]
struct ShapeText(RwSignal<Option<Writing>>);

/// The file chooser of Insert > Pictures.
#[derive(Clone, Copy, Default)]
struct PictureChooser(NodeRef<leptos::html::Input>);

fn is_line(object: &NewDrawing) -> bool {
    matches!(object, NewDrawing::Line { .. })
}

/// The end of the stroke with Shift: a square, or a line at an eighth of a turn.
fn steadied(from: (f64, f64), to: (f64, f64), line: bool) -> (f64, f64) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if !line {
        let side = dx.abs().max(dy.abs());
        return (from.0 + side.copysign(dx), from.1 + side.copysign(dy));
    }
    let eighth = std::f64::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / eighth).round() * eighth;
    let length = dx.hypot(dy);
    // Exactly level or upright where the angle says so.
    let part = |share: f64| if share.abs() < 1e-9 { 0.0 } else { share * length };
    (from.0 + part(angle.cos()), from.1 + part(angle.sin()))
}

/// The rectangle between two points, and whether they run to the left and up.
pub(super) fn between(from: (f64, f64), to: (f64, f64)) -> (ObjectRect, bool, bool) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    (ObjectRect { x: from.0.min(to.0), y: from.1.min(to.1), width: dx.abs(), height: dy.abs() }, dx < 0.0, dy < 0.0)
}

fn press(session: Session, at: (f64, f64), event: &PointerEvent) {
    if event.button() != 0 {
        return;
    }
    event.prevent_default();
    event.stop_propagation();
    let surface = event.current_target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok());
    if surface.is_some_and(|surface| surface.set_pointer_capture(event.pointer_id()).is_ok()) {
        let stroke = Stroke { pointer: event.pointer_id(), from: at, to: at, dragged: false };
        session.mounted::<Pointer>().0.set(Some(stroke));
    }
}

fn pull(session: Session, line: bool, at: (f64, f64), placed: &Placed, event: &PointerEvent) {
    let state = session.mounted::<Pointer>().0;
    let Some(stroke) = state.get_untracked().filter(|stroke| stroke.pointer == event.pointer_id()) else { return };
    let far = (at.0 - stroke.from.0).abs().max((at.1 - stroke.from.1).abs()) >= SLACK;
    if !stroke.dragged && !far {
        return;
    }
    let mut stroke = Stroke { to: (at.0.max(0.0), at.1.max(0.0)), dragged: true, ..stroke };
    if event.shift_key() {
        stroke.to = steadied(stroke.from, stroke.to, line);
    }
    if event.alt_key() {
        session.use_alt_for_pointer();
        let snap = |(x, y): (f64, f64)| (placed.snapped(x, true), placed.snapped(y, false));
        (stroke.from, stroke.to) = (snap(stroke.from), snap(stroke.to));
    }
    event.prevent_default();
    state.set(Some(stroke));
}

fn release(session: Session, sheet: Sheet, placed: &Placed, scale: f64, event: &PointerEvent) {
    let state = session.mounted::<Pointer>().0;
    let Some(mut stroke) = state.get_untracked().filter(|stroke| stroke.pointer == event.pointer_id()) else { return };
    state.set(None);
    event.stop_propagation();
    let Some(Drawing { mut object, .. }) = session.local::<ObjectPen>().0.try_update(Option::take).flatten() else { return };
    if !stroke.dragged {
        stroke.to = (stroke.from.0 + USUAL * scale, stroke.from.1 + USUAL * scale);
    }
    let (rect, left, up) = between(stroke.from, stroke.to);
    if let NewDrawing::Line { flip_horizontal, flip_vertical, .. } = &mut object {
        (*flip_horizontal, *flip_vertical) = (left, up);
    }
    let args = json!((sheet, object, placed.frame(sheet, rect)));
    let _ = session.run(&Invocation { command: CommandId::new(INSERT), args });
}

/// Puts the pen away, also in the middle of a stroke. Whether there was one.
pub(super) fn cancel(session: Session) -> bool {
    session.mounted::<Pointer>().0.set(None);
    let pen = session.local::<ObjectPen>().0;
    let held = pen.with_untracked(Option::is_some);
    if held {
        pen.set(None);
    }
    held
}

/// What lies over the cells and objects: the surface to draw on, or the shape that is written in.
pub(super) fn surface(session: Session, viewport: Viewport<'_>) -> Option<AnyView> {
    let Viewport { page, layout, column_scale, frozen_rows, frozen_columns, scroll, range } = viewport;
    let Area(first, last) = page;
    let sheet = Sheet(first.0, first.1);
    let pen = session.local::<ObjectPen>().0;
    let line = pen.with(|drawing| drawing.as_ref().map(|drawing| is_line(&drawing.object)));
    let writing = session.mounted::<ShapeText>().0.get().filter(|writing| writing.sheet == sheet && line.is_none());
    if line.is_none() && writing.is_none() {
        return None;
    }
    let place = writing.as_ref().and_then(|writing| session.mounted::<Drawn>().0.with_value(|drawn| drawn.rect(sheet, &writing.name)));
    let columns = pane_axes(first.3, last.3, frozen_columns, layout.header_w, |index| layout.col_start(index) * column_scale);
    let rows = pane_axes(first.2, last.2, frozen_rows, layout.header_h, |index| layout.row_start(index));
    let placed = StoredValue::new(Placed::new(sheet, layout, column_scale, Vec::new()));
    let scale = layout.scale;
    let mut writer = writing.clone();
    let mut panes = Vec::new();
    for row in rows {
        for &column in &columns {
            let inside = match line {
                Some(line) => {
                    let at = move |event: &PointerEvent| {
                        let bounds = event.current_target()
                            .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
                            .map(|surface| surface.get_bounding_client_rect());
                        let (left, top) = bounds.map_or((0.0, 0.0), |bounds| (bounds.left(), bounds.top()));
                        (f64::from(event.client_x()) - left + column.origin, f64::from(event.client_y()) - top + row.origin)
                    };
                    let stroke = session.mounted::<Pointer>().0;
                    view! {
                        <div class="dna-draw-surface" data-dnacalc="draw-surface"
                            on:pointerdown=move |event| press(session, at(&event), &event)
                            on:pointermove=move |event| placed.with_value(|placed| pull(session, line, at(&event), placed, &event))
                            on:pointerup=move |event| placed.with_value(|placed| release(session, sheet, placed, scale, &event))
                            on:pointercancel=move |_| stroke.set(None)>
                            {move || stroke.get().filter(|stroke| stroke.dragged).map(|stroke| {
                                let (rect, left, up) = between(stroke.from, stroke.to);
                                // A line runs from corner to corner; other shapes show the box they will fill.
                                let drawn = line.then(|| {
                                    let (from_x, to_x) = if left { (rect.width, 0.0) } else { (0.0, rect.width) };
                                    let (from_y, to_y) = if up { (rect.height, 0.0) } else { (0.0, rect.height) };
                                    view! { <svg><line x1=from_x y1=from_y x2=to_x y2=to_y></line></svg> }
                                });
                                view! {
                                    <div class=if line { "dna-draw-line" } else { "dna-object-outline" }
                                        style:left=pixels(rect.x - column.origin) style:top=pixels(rect.y - row.origin)
                                        style:width=pixels(rect.width) style:height=pixels(rect.height)>{drawn}</div>
                                }
                            })}
                        </div>
                    }.into_any()
                }
                None => {
                    // The pane that holds the shape's top left corner has the field.
                    let holds = |rect: &ObjectRect| (column.origin..column.origin + column.extent).contains(&rect.x)
                        && (row.origin..row.origin + row.extent).contains(&rect.y);
                    let Some((rect, writing)) = place.filter(holds).and_then(|rect| Some((rect, writer.take()?))) else { continue };
                    let at = ObjectRect { x: rect.x - column.origin, y: rect.y - row.origin, ..rect };
                    field(session, writing, at, scale)
                }
            };
            let (pane_left, pane_top) = pane_place(column, row, scroll, range);
            panes.push(view! {
                <div class="dna-sheet-objects" data-object-pane=row.pane(column) style:left=pane_left style:top=pane_top
                    style:width=pixels(column.extent) style:height=pixels(row.extent)>{inside}</div>
            });
        }
    }
    Some(panes.collect_view().into_any())
}

/// The text of a shape while it is written. Escape, or a click elsewhere, keeps what is written, as in Excel.
fn field(session: Session, writing: Writing, rect: ObjectRect, scale: f64) -> AnyView {
    let input = NodeRef::<leptos::html::Textarea>::new();
    let Writing { sheet, name, before } = writing;
    let text = before.clone();
    let done = move || {
        // Leaving the field and taking it away both end here; only the first one counts.
        if session.mounted::<ShapeText>().0.try_update(Option::take).flatten().is_none() {
            return;
        }
        let Some(written) = input.get_untracked().map(|field| field.value()).filter(|written| *written != before) else { return };
        if let Some(stamp) = session.stamp() {
            let change = ModelChange::ChangeDrawings { sheet, names: vec![name.clone()], change: DrawingEdit::Text(written) };
            session.submit(model_batch(stamp, "Edit Text", change));
        }
    };
    let (left, finished) = (done.clone(), done);
    Effect::new(move |_| {
        if let Some(field) = input.get() {
            request_animation_frame(move || {
                let _ = field.focus();
                field.select();
            });
        }
    });
    view! {
        <textarea node_ref=input class="dna-shape-entry" data-dnacalc="shape-text" aria-label="Text of the shape" prop:value=text
            style:left=pixels(rect.x) style:top=pixels(rect.y) style:width=pixels(rect.width) style:height=pixels(rect.height)
            style:font-size=pixels(11.0 * 96.0 / 72.0 * scale)
            on:pointerdown=move |event| event.stop_propagation()
            on:blur=move |_| left()
            on:keydown=move |event| {
                event.stop_propagation();
                if event.key() == "Escape" {
                    event.prevent_default();
                    finished();
                    if let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
                        let _ = grid.focus();
                    }
                }
            }></textarea>
    }.into_any()
}

/// Whether a shape of this kind can be written in.
pub(super) fn takes_text(object: &DrawingObject) -> bool {
    matches!(object.kind, DrawingKind::Shape | DrawingKind::TextBox)
}

pub(super) fn write_in(session: Session, sheet: Sheet, object: &DrawingObject) {
    let before = object.text.as_ref().map(|lines| lines.join("\n")).unwrap_or_default();
    session.mounted::<ShapeText>().0.set(Some(Writing { sheet, name: object.name.clone(), before }));
}

fn take_up(session: Session, drawing: Drawing) {
    super::object_select::cancel(session);
    // The same choice again puts the pen away.
    session.local::<ObjectPen>().0.update(|pen| *pen = (pen.as_ref() != Some(&drawing)).then_some(drawing));
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(view, shapes::DRAW, "Shapes", &[], move |invocation| {
            let drawing = invocation.args.as_str().and_then(shapes::drawing).ok_or("Choose one of the shapes.")?;
            take_up(session, drawing);
            Ok(())
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string", "minLength": 1 }))),
        ViewCommand::new(view, TEXT_BOX, "Text Box", &[], move |_| {
            take_up(session, Drawing { caption: "Text Box", object: NewDrawing::TextBox });
            Ok(())
        })
        .when("!editing && writable"),
        ViewCommand::new(view, "grid.insert-picture", "Insert Picture", &[], move |_| {
            session.mounted::<PictureChooser>().0.get_untracked().ok_or("Open the worksheet first.")?.click();
            Ok(())
        })
        .when("!editing && writable"),
        ViewCommand::new(view, INSERT, "Insert Object", &[], move |invocation| {
            let (sheet, drawing, frame): (Sheet, NewDrawing, ObjectFrame) = serde_json::from_value(invocation.args.clone())
                .map_err(|_| "Choose an object and its place.")?;
            let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
            dna_kit::charts::expect(session, sheet);
            session.submit(model_batch(stamp, "Insert Object", ModelChange::InsertDrawing { sheet, drawing, frame }));
            Ok(())
        })
        .when("!editing && writable")
        .args(Args::Any),
        ViewCommand::new(view, EDIT_TEXT, "Edit Text", &["F2"], move |_| {
            let object = session.mounted::<ActiveDrawing>().0.get_untracked().filter(|object| takes_text(object))
                .ok_or("Select one shape or text box.")?;
            let sheet = session.selection().and_then(|selection| Some(selection.target.object_names()?.0))
                .ok_or("Select one shape or text box.")?;
            write_in(session, sheet, &object);
            Ok(())
        })
        .when("mode:object && writable"),
    ]
}

/// A double click on a shape writes in it.
pub(super) fn double_click(session: Session, target: &SourceRef) {
    let drawing = session.mounted::<ActiveDrawing>().0.get_untracked();
    if matches!((target, drawing), (SourceRef::Object { name, .. }, Some(object)) if object.name == *name && takes_text(&object)) {
        let _ = session.command(EDIT_TEXT);
    }
}

/// The file chooser of Insert > Pictures, out of sight.
pub(super) fn chooser(session: Session) -> impl IntoView {
    let input = session.mounted::<PictureChooser>().0;
    view! {
        <input type="file" hidden=true accept="image/png,image/jpeg,image/gif,image/bmp,image/webp,image/svg+xml" data-dnacalc="insert-picture"
            node_ref=input on:change=move |event| read_picture(&event, move |url, width, height| {
                let Some(at) = session.active() else { return };
                let frame = ObjectFrame::Sized { from: ObjectCorner { cell: at, dx: 0.0, dy: 0.0 }, width, height };
                let picture = NewDrawing::Picture { data_url: url, description: None };
                let args = json!((Sheet(at.0, at.1), picture, frame));
                let _ = session.run(&Invocation { command: CommandId::new(INSERT), args });
            }, move || session.say("The file is not a picture this browser can show."))/>
    }
}

/// Reads the chosen picture and hands on its data URL and its own size in pixels.
#[cfg(target_arch = "wasm32")]
fn read_picture(event: &leptos::ev::Event, take: impl FnOnce(String, f64, f64) + 'static, refuse: impl FnOnce() + Clone + 'static) {
    use leptos::wasm_bindgen::closure::Closure;
    let input: web_sys::HtmlInputElement = event_target(event);
    let Some(file) = input.files().and_then(|files| files.item(0)) else { return };
    // The same file can be chosen again.
    input.set_value("");
    let Ok(reader) = web_sys::FileReader::new() else { return };
    let done = reader.clone();
    let read = Closure::once_into_js(move || {
        let url = done.result().ok().and_then(|url| url.as_string()).unwrap_or_default();
        let Ok(image) = web_sys::HtmlImageElement::new() else { return };
        let shown = image.clone();
        let (source, refused) = (url.clone(), refuse.clone());
        let loaded = Closure::once_into_js(move || {
            let (width, height) = (f64::from(shown.natural_width()), f64::from(shown.natural_height()));
            if width > 0.0 && height > 0.0 { take(url, width, height) } else { refused() }
        });
        let failed = Closure::once_into_js(refuse);
        image.set_onload(Some(loaded.unchecked_ref()));
        image.set_onerror(Some(failed.unchecked_ref()));
        image.set_src(&source);
    });
    reader.set_onloadend(Some(read.unchecked_ref()));
    let _ = reader.read_as_data_url(&file);
}

#[cfg(not(target_arch = "wasm32"))]
fn read_picture(_: &leptos::ev::Event, _: impl FnOnce(String, f64, f64) + 'static, _: impl FnOnce() + Clone + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__shift_squares_a_shape_and_keeps_a_line_at_eighths_of_a_turn() {
        assert_eq!(steadied((10.0, 10.0), (40.0, 0.0), false), (40.0, -20.0));
        assert_eq!(steadied((0.0, 0.0), (100.0, 8.0), true).1, 0.0);
        let (x, y) = steadied((0.0, 0.0), (-50.0, 45.0), true);
        assert!((x + y).abs() < 1e-9 && x < 0.0);
        assert_eq!(between((30.0, 5.0), (10.0, 25.0)), (ObjectRect { x: 10.0, y: 5.0, width: 20.0, height: 20.0 }, true, false));
    }
}
