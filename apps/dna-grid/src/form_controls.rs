//! Excel's Forms controls on the sheet, and drawings with a macro: what a person's click means. The workbook changes the
//! value and runs the macro; the face drawn next shows it. [`calc_skin::control_markup`] names the parts of a face.

use calc_skin::grid::Sheet;
use calc_skin::{FormControlObject, ObjectUse, Operation};
use dna_kit::Session;
use leptos::ev::{self, MouseEvent, PointerEvent};
use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle, window_event_listener};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement, HtmlSelectElement};
use std::time::Duration;

/// How long an arrow is held before it repeats, and the time between two repeats, in ms.
const FIRST_REPEAT: u64 = 400;
const REPEAT: u64 = 60;

pub(super) fn send(session: Session, sheet: Sheet, object: u32, how: ObjectUse) {
    send_then(session, sheet, object, how, || {});
}

fn send_then(session: Session, sheet: Sheet, object: u32, how: ObjectUse, then: impl FnOnce() + 'static) {
    let Some(stamp) = session.stamp() else { return };
    let operation = Operation::UseObject { workbook: stamp.workbook, sheet, object, how };
    session.operate_then(operation.clone(), None, move |answer| match answer {
        Ok(_) => then(),
        Err(why) => dna_kit::dialogs::held_macro::offer(session, operation, &why),
    });
}

/// The part of a face that `event` hit, and its name.
fn part(event: &MouseEvent) -> Option<(Element, String)> {
    let part = event.target()?.dyn_into::<Element>().ok()?.closest("[data-act]").ok()??;
    let act = part.get_attribute("data-act")?;
    Some((part, act))
}

/// What a click on `control` does, or `None` where it selects the control as an object. The arrows and the bar of a
/// scroll bar answer the press itself ([`Bars::press`]).
pub(super) fn click(control: &FormControlObject, event: &MouseEvent) -> Option<Option<ObjectUse>> {
    match control.kind.as_str() {
        "Button" | "CheckBox" | "Radio" => Some(Some(ObjectUse::Press)),
        "List" => {
            let index = part(event).and_then(|(part, _)| part.get_attribute("data-index")?.parse::<u32>().ok());
            Some(index.map(|index| ObjectUse::Choose(index + 1)))
        }
        "Scroll" | "Spin" | "Drop" => Some(None),
        _ => control.has_macro.then_some(Some(ObjectUse::Press)),
    }
}

/// A thumb on its way.
#[derive(Clone)]
struct Drag {
    sheet: Sheet,
    object: u32,
    across: bool,
    from: f64,
    /// How far it can go to either side, in pixels, and its value there.
    ends: ((f64, i64), (f64, i64)),
}

impl Drag {
    fn moved(&self, event: &MouseEvent) -> f64 {
        let at = f64::from(if self.across { event.client_x() } else { event.client_y() });
        (at - self.from).clamp(self.ends.0.0, self.ends.1.0)
    }

    fn value(&self, moved: f64) -> i64 {
        let ((first, min), (last, max)) = self.ends;
        let share = if last > first { (moved - first) / (last - first) } else { 0.0 };
        min + (share * (max - min) as f64).round() as i64
    }
}

/// The scroll bar or the spinner under a pressed mouse button.
#[derive(Clone, Copy)]
pub(super) struct Bars {
    held: StoredValue<Option<(Sheet, u32, i8)>>,
    clock: StoredValue<Option<TimeoutHandle>>,
    drag: StoredValue<Option<Drag>>,
    thumb: StoredValue<Option<HtmlElement>, LocalStorage>,
}

impl Default for Bars {
    fn default() -> Self {
        Self { held: StoredValue::new(None), clock: StoredValue::new(None), drag: StoredValue::new(None), thumb: StoredValue::new_local(None) }
    }
}

impl Bars {
    pub(super) fn press(self, session: Session, sheet: Sheet, control: &FormControlObject, event: &PointerEvent) {
        if event.button() != 0 || dna_kit::mac::control_held(&event) || !matches!(control.kind.as_str(), "Scroll" | "Spin") {
            return;
        }
        let Some((part, act)) = part(event) else { return };
        let across = control.horizontal && control.kind == "Scroll";
        match act.as_str() {
            "inc" | "dec" => {
                let by = if act == "inc" { 1 } else { -1 };
                self.held.set_value(Some((sheet, control.id, by)));
                send_then(session, sheet, control.id, ObjectUse::Step(by), move || self.repeat(session, FIRST_REPEAT));
            }
            "track" => {
                let Some(thumb) = part.parent_element().and_then(|face| face.query_selector("[data-act=thumb]").ok()?) else { return };
                let place = thumb.get_bounding_client_rect();
                let before = if across { f64::from(event.client_x()) < place.left() } else { f64::from(event.client_y()) < place.top() };
                send(session, sheet, control.id, ObjectUse::Page(if before { -1 } else { 1 }));
            }
            "thumb" => {
                let Some(face) = part.parent_element() else { return };
                let side = |act: &str| Some(face.query_selector(&format!("[data-act={act}]")).ok()??.get_bounding_client_rect());
                let (Some(less), Some(more)) = (side("dec"), side("inc")) else { return };
                let place = part.get_bounding_client_rect();
                let (first, last, from) = if across {
                    (less.right() - place.left(), more.left() - place.right(), event.client_x())
                } else {
                    (less.bottom() - place.top(), more.top() - place.bottom(), event.client_y())
                };
                let ends = ((first, control.min.unwrap_or(0)), (last.max(first), control.max.unwrap_or(100)));
                self.drag.set_value(Some(Drag { sheet, object: control.id, across, from: f64::from(from), ends }));
                self.thumb.set_value(part.dyn_into().ok());
            }
            _ => {}
        }
    }

    /// The next step of a held arrow, which waits for the answer to the one before.
    fn repeat(self, session: Session, delay: u64) {
        if self.held.get_value().is_none() {
            return;
        }
        let next = move || {
            if let Some((sheet, object, by)) = self.held.get_value() {
                send_then(session, sheet, object, ObjectUse::Step(by), move || self.repeat(session, REPEAT));
            }
        };
        if let Some(clock) = self.clock.get_value() {
            clock.clear();
        }
        self.clock.set_value(set_timeout_with_handle(next, Duration::from_millis(delay)).ok());
    }

    fn moves(self, event: &MouseEvent) {
        let Some(drag) = self.drag.get_value() else { return };
        let moved = drag.moved(event);
        self.thumb.with_value(|thumb| {
            if let Some(thumb) = thumb {
                let way = if drag.across { "translateX" } else { "translateY" };
                let _ = thumb.style().set_property("transform", &format!("{way}({moved}px)"));
            }
        });
    }

    fn release(self, session: Session, event: &MouseEvent) {
        self.stop();
        if let Some(drag) = self.drag.get_value() {
            self.drag.set_value(None);
            self.thumb.set_value(None);
            send(session, drag.sheet, drag.object, ObjectUse::Value(drag.value(drag.moved(event))));
        }
    }

    fn stop(self) {
        self.held.set_value(None);
        if let Some(clock) = self.clock.get_value() {
            clock.clear();
        }
        self.clock.set_value(None);
    }
}

/// Follow a press on a scroll bar to its end, wherever the mouse goes.
pub(super) fn follow(session: Session) {
    let bars = session.mounted::<Bars>();
    let moved = window_event_listener(ev::mousemove, move |event| bars.moves(&event));
    let released = window_event_listener(ev::mouseup, move |event| bars.release(session, &event));
    on_cleanup(move || {
        moved.remove();
        released.remove();
        bars.stop();
    });
}

/// The browser's own list over a combo box's face, which it leaves to be seen. `place` is the box in its pane.
pub(super) fn choices(
    session: Session, sheet: Sheet, control: &FormControlObject, label: &str, place: [String; 4],
    select: impl Fn() + 'static, menu: impl Fn(MouseEvent) + 'static, done: impl Fn() + 'static,
) -> AnyView {
    let [left, top, width, height] = place;
    let (object, chosen) = (control.id, control.selected);
    view! {
        <select class="dna-sheet-choices" data-worksheet-choices=control.name.clone() aria-label=label.to_owned()
            style:left=left style:top=top style:width=width style:height=height
            on:mousedown=move |event| if dna_kit::mac::control_held(&event) { event.prevent_default(); select(); }
            on:keydown=move |event| event.stop_propagation()
            on:contextmenu=menu
            on:change=move |event| {
                let Some(list) = event.target().and_then(|list| list.dyn_into::<HtmlSelectElement>().ok()) else { return };
                if let Ok(item) = list.value().parse() {
                    send(session, sheet, object, ObjectUse::Choose(item));
                    done();
                }
            }>
            // Without it the browser takes the first item for the chosen one.
            {chosen.is_none().then(|| view! { <option hidden selected value=""></option> })}
            {control.items.iter().enumerate().map(|(index, item)| view! {
                <option value=(index + 1).to_string() selected=chosen == Some(index)>{item.clone()}</option>
            }).collect_view()}
        </select>
    }.into_any()
}
