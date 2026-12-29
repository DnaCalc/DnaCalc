//! ActiveX controls on the sheet that work: each shows the picture its own code draws, and the mouse and the keys go
//! to that code.
//!
//! The pictures are drawn anew with every change, so nothing about a press or the keys stays with them. One text
//! field that is not seen has the page's focus while a control takes the keys, and the window's own events follow a
//! press to its end.

use calc_skin::grid::Sheet;
use calc_skin::{ControlInput, ControlMouse, LiveControl, OpenList, Operation, WorksheetObjects};
use dna_kit::Session;
use leptos::ev::{self, MouseEvent};
use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle, window_event_listener};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use std::time::Duration;

use super::objects::pixels;

/// The shortest time between two reports of a moving mouse, in ms.
const MOVE_EVERY: f64 = 50.0;
/// An arrow waits this many repeats before its first one.
const FIRST_REPEAT: u32 = 5;
const V: u16 = 86;

/// The control that a press or the keys went to.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    sheet: Sheet,
    name: String,
    /// The control's corner on the screen when the press began, and the size of a point there.
    corner: (f64, f64),
    point: (f64, f64),
}

impl Target {
    fn at(&self, event: &MouseEvent) -> (f64, f64) {
        (
            (f64::from(event.client_x()) - self.corner.0) / self.point.0,
            (f64::from(event.client_y()) - self.corner.1) / self.point.1,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Controls {
    /// The control under a pressed mouse button, that button, and where the mouse is.
    held: StoredValue<Option<(Target, u8, (f64, f64))>>,
    /// The control that takes the keys.
    keys: StoredValue<Option<Target>>,
    field: NodeRef<leptos::html::Textarea>,
    moved_at: StoredValue<f64>,
    /// What the workbook said last of the control with the keys.
    focused: StoredValue<Option<String>>,
    repeat: StoredValue<Option<u32>>,
    clock: StoredValue<Option<TimeoutHandle>>,
    copied: StoredValue<Option<u64>>,
    composing: StoredValue<bool>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            held: StoredValue::new(None),
            keys: StoredValue::new(None),
            field: NodeRef::new(),
            moved_at: StoredValue::new(0.0),
            focused: StoredValue::new(None),
            repeat: StoredValue::new(None),
            clock: StoredValue::new(None),
            copied: StoredValue::new(None),
            composing: StoredValue::new(false),
        }
    }
}

/// 1 for Shift, 2 for Ctrl, 4 for Alt.
fn shift(shift: bool, ctrl: bool, alt: bool) -> u8 {
    u8::from(shift) + 2 * u8::from(ctrl) + 4 * u8::from(alt)
}

fn send(session: Session, target: &Target, input: ControlInput) {
    send_then(session, target, input, || {});
}

fn send_then(session: Session, target: &Target, input: ControlInput, then: impl FnOnce() + 'static) {
    let Some(stamp) = session.stamp() else { return };
    let operation = Operation::ControlInput { workbook: stamp.workbook, sheet: target.sheet, control: target.name.clone(), input };
    session.operate_then(operation, None, move |answer| {
        if answer.is_ok() {
            then();
        }
    });
}

fn mouse(session: Session, target: &Target, action: ControlMouse, (x, y): (f64, f64), button: u8, shift: u8) {
    send(session, target, ControlInput::Mouse { action, x, y, button, shift });
}

/// VBA's number for the button of a press.
fn button(event: &MouseEvent) -> u8 {
    match event.button() {
        0 => 1,
        1 => 4,
        2 => 2,
        _ => 0,
    }
}

impl Controls {
    fn press(self, session: Session, target: Target, event: &MouseEvent) {
        event.prevent_default();
        event.stop_propagation();
        let (at, button) = (target.at(event), button(event));
        let action = if event.detail() % 2 == 0 && event.detail() > 0 { ControlMouse::DoubleClick } else { ControlMouse::Down };
        self.stop_repeats();
        self.held.set_value(Some((target.clone(), button, at)));
        self.take_keys(session, target.clone());
        let input = ControlInput::Mouse { action, x: at.0, y: at.1, button, shift: shift(event.shift_key(), event.ctrl_key() || event.meta_key(), event.alt_key()) };
        send_then(session, &target, input, move || self.wait_for_repeat(session, FIRST_REPEAT));
    }

    /// The keys go to `target`; the control that had them learns that it lost them.
    fn take_keys(self, session: Session, target: Target) {
        let before = self.keys.get_value();
        if let Some(other) = before.filter(|other| other.sheet != target.sheet) {
            send(session, &other, ControlInput::Leave);
        }
        self.keys.set_value(Some(target));
        if let Some(field) = self.field.get_untracked() {
            let options = leptos::web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = field.focus_with_options(&options);
        }
    }

    fn moves(self, session: Session, event: &MouseEvent) {
        let held = self.held.get_value();
        let Some((target, button, _)) = held else { return };
        let at = target.at(event);
        self.held.set_value(Some((target.clone(), button, at)));
        self.tell_move(session, &target, at, button, event);
    }

    fn tell_move(self, session: Session, target: &Target, at: (f64, f64), button: u8, event: &MouseEvent) {
        let now = js_sys::Date::now();
        if now - self.moved_at.get_value() < MOVE_EVERY {
            return;
        }
        self.moved_at.set_value(now);
        mouse(session, target, ControlMouse::Move, at, button, shift(event.shift_key(), dna_kit::mac::control_held(&event), event.alt_key()));
    }

    fn release(self, session: Session, event: &MouseEvent) {
        let Some((target, button, _)) = self.held.get_value() else { return };
        self.held.set_value(None);
        self.stop_repeats();
        let at = target.at(event);
        // The way of a fast drag may end between two reports.
        mouse(session, &target, ControlMouse::Move, at, button, 0);
        mouse(session, &target, ControlMouse::Up, at, button, shift(event.shift_key(), dna_kit::mac::control_held(&event), event.alt_key()));
    }

    fn stop_repeats(self) {
        if let Some(clock) = self.clock.get_value() {
            clock.clear();
        }
        self.clock.set_value(None);
        self.repeat.set_value(None);
    }

    /// The next step of a held arrow, `times` its delay from now. It waits for the answer to the one before, so
    /// that they never pile up.
    fn wait_for_repeat(self, session: Session, times: u32) {
        if self.clock.get_value().is_some() || self.held.get_value().is_none() {
            return;
        }
        let Some(delay) = self.repeat.get_value() else { return };
        let clock = set_timeout_with_handle(
            move || {
                if self.clock.try_set_value(None).is_some() {
                    return;
                }
                let Some((target, button, (x, y))) = self.held.get_value() else { return };
                let input = ControlInput::Mouse { action: ControlMouse::Repeat, x, y, button, shift: 0 };
                send_then(session, &target, input, move || self.wait_for_repeat(session, 1));
            },
            Duration::from_millis(u64::from(delay * times)),
        );
        self.clock.set_value(clock.ok());
    }

    /// The controls of `sheet` as they are drawn now.
    pub(super) fn drawn(self, session: Session, sheet: Sheet, objects: &WorksheetObjects) {
        let live = objects.drawings.iter().filter_map(|drawing| Some((&drawing.name, drawing.control.as_deref()?)));
        let focused = live.clone().find(|(_, control)| control.focused);
        self.focused.set_value(focused.map(|(name, _)| name.clone()));
        let repeat = focused.and_then(|(_, control)| control.repeat);
        self.repeat.set_value(repeat);
        if repeat.is_some() {
            self.wait_for_repeat(session, FIRST_REPEAT);
        }
        let copied = focused.and_then(|(_, control)| control.copied.as_ref());
        if let Some((number, text)) = copied
            && self.copied.get_value() != Some(*number)
        {
            self.copied.set_value(Some(*number));
            if self.keys.get_value().is_some_and(|target| target.sheet == sheet) {
                write_clipboard(text);
            }
        }
    }
}

fn write_clipboard(text: &str) {
    let get = |of: &JsValue, name: &str| js_sys::Reflect::get(of, &name.into()).ok();
    let clipboard = get(&window(), "navigator").and_then(|navigator| get(&navigator, "clipboard"));
    let Some(clipboard) = clipboard.filter(|clipboard| clipboard.is_object()) else { return };
    let write = get(&clipboard, "writeText").and_then(|write| write.dyn_into::<js_sys::Function>().ok());
    let promise = write.and_then(|write| write.call1(&clipboard, &text.into()).ok());
    if let Some(promise) = promise.and_then(|promise| promise.dyn_into::<js_sys::Promise>().ok()) {
        // A page that may not write there keeps the text in the control.
        let refused = Closure::once_into_js(|_: JsValue| {});
        if let Ok(catch) = js_sys::Reflect::get(&promise, &"catch".into()).and_then(|catch| catch.dyn_into::<js_sys::Function>()) {
            let _ = catch.call1(&promise, &refused);
        }
    }
}

/// The browser's name for each MousePointer of VBA.
fn pointer(number: i32) -> &'static str {
    match number {
        2 => "crosshair",
        3 => "text",
        6 => "nesw-resize",
        7 => "ns-resize",
        8 => "nwse-resize",
        9 => "ew-resize",
        10 => "n-resize",
        11 => "wait",
        12 => "not-allowed",
        13 => "progress",
        14 => "help",
        15 => "move",
        _ => "default",
    }
}

/// Where a control is drawn in its pane, in screen pixels.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// Whether this is the control's one place for the keyboard and for a screen reader.
    pub primary: bool,
}

/// The control `name` with the list it holds open.
pub(super) fn face(session: Session, sheet: Sheet, name: &str, label: &str, control: &LiveControl, face: Face) -> AnyView {
    let Face { left, top, width, height, primary } = face;
    let points = control.size.map(|size| (size as f64 / 1000.0).max(1.0));
    // An object is drawn into its frame, whatever size its code gave the control.
    let point = (width / points[0], height / points[1]);
    let controls = session.mounted::<Controls>();
    let owner = name.to_owned();
    let target = move |event: &MouseEvent, offset: (f64, f64)| {
        let element = event.current_target()?.dyn_into::<leptos::web_sys::Element>().ok()?;
        let place = element.get_bounding_client_rect();
        Some(Target { sheet, name: owner.clone(), corner: (place.left() - offset.0 * point.0, place.top() - offset.1 * point.1), point })
    };
    let (pressed, hovered, clicked) = (target.clone(), target.clone(), target.clone());
    let focused = control.focused;
    let list = control.list.clone().map(|OpenList { picture, left: x, top: y, width: w, height: h }| {
        let [x, y, w, h] = [x, y, w, h].map(|part| part as f64 / 1000.0);
        let (pressed, hovered) = (target.clone(), target.clone());
        view! {
            <img class="dna-live-control-list" data-live-control-list=name.to_owned() src=picture alt="" draggable="false"
                style:left=pixels(left + x * point.0) style:top=pixels(top + y * point.1)
                style:width=pixels(w * point.0) style:height=pixels(h * point.1)
                on:mousedown=move |event| if let Some(target) = pressed(&event, (x, y)) { controls.press(session, target, &event) }
                on:mousemove=move |event| if controls.held.with_value(Option::is_none) && let Some(target) = hovered(&event, (x, y)) {
                    controls.tell_move(session, &target, target.at(&event), 0, &event);
                }/>
        }
    });
    view! {
        <button type="button" class="dna-sheet-object dna-live-control" data-live-control=name.to_owned()
            aria-label=label.to_owned() aria-hidden=(!primary).then_some("true") tabindex=(!primary).then_some("-1")
            style:left=pixels(left) style:top=pixels(top) style:width=pixels(width) style:height=pixels(height)
            style:cursor=control.pointer_picture.clone().unwrap_or_else(|| pointer(control.pointer).to_owned())
            on:mousedown=move |event| if let Some(target) = pressed(&event, (0.0, 0.0)) { controls.press(session, target, &event) }
            on:mousemove=move |event| if focused && controls.held.with_value(Option::is_none) && let Some(target) = hovered(&event, (0.0, 0.0)) {
                controls.tell_move(session, &target, target.at(&event), 0, &event);
            }
            on:contextmenu=move |event| { event.prevent_default(); event.stop_propagation(); }
            on:click=move |event: MouseEvent| {
                event.stop_propagation();
                // The keyboard's or a screen reader's press; the mouse's has come and gone.
                if event.detail() == 0 && let Some(target) = clicked(&event, (0.0, 0.0)) {
                    let middle = (points[0] / 2.0, points[1] / 2.0);
                    controls.take_keys(session, target.clone());
                    mouse(session, &target, ControlMouse::Down, middle, 1, 0);
                    mouse(session, &target, ControlMouse::Up, middle, 1, 0);
                }
            }>
            <img src=control.picture.clone() alt="" draggable="false" style:width="100%" style:height="100%"/>
        </button>
        {list}
    }.into_any()
}

/// The field that has the page's focus while a control takes the keys. `grid` gets it back.
pub(super) fn keys(session: Session, grid: NodeRef<leptos::html::Div>) -> impl IntoView {
    let controls = session.mounted::<Controls>();
    let moved = window_event_listener(ev::mousemove, move |event| controls.moves(session, &event));
    let released = window_event_listener(ev::mouseup, move |event| controls.release(session, &event));
    on_cleanup(move || {
        moved.remove();
        released.remove();
        controls.stop_repeats();
    });
    let to_target = move |input: ControlInput| {
        if let Some(target) = controls.keys.get_value() {
            send(session, &target, input);
        }
    };
    let take_text = move || {
        let Some(field) = controls.field.get_untracked() else { return };
        let text = field.value();
        field.set_value("");
        if !text.is_empty() {
            to_target(ControlInput::Text(text.replace('\n', "")));
        }
    };
    let chord = |event: &ev::KeyboardEvent| {
        // AltGr types a letter: it is not Ctrl and Alt, as which Windows reports it.
        let typing = event.get_modifier_state("AltGraph");
        shift(event.shift_key(), !typing && (event.ctrl_key() || event.meta_key()), !typing && event.alt_key())
    };
    view! {
        <textarea node_ref=controls.field class="dna-control-keys" data-dnacalc="control-keys" tabindex="-1" rows="1"
            autocomplete="off" spellcheck="false" aria-label="Control on the sheet"
            on:keydown=move |event: ev::KeyboardEvent| {
                event.stop_propagation();
                if event.is_composing() || event.key_code() == 229 || event.key() == "Dead" {
                    return;
                }
                if controls.focused.with_value(Option::is_none) {
                    // A button that takes no focus, or a control that has gone: the sheet has the keys.
                    if !matches!(event.key().as_str(), "Shift" | "Control" | "Alt" | "Meta") && let Some(grid) = grid.get_untracked() {
                        let _ = grid.focus();
                    }
                    return;
                }
                let (code, shift) = (event.key_code() as u16, chord(&event));
                // The browser answers Ctrl+V with `paste`, which carries the text.
                if shift & 6 == 2 && code == V || shift & 1 == 1 && event.key() == "Insert" {
                    return;
                }
                to_target(ControlInput::Key { down: true, code, shift });
                // A letter comes with `input`.
                if event.key().chars().count() != 1 || shift & 6 != 0 {
                    event.prevent_default();
                }
            }
            on:keyup=move |event: ev::KeyboardEvent| {
                event.stop_propagation();
                if !event.is_composing() && event.key_code() != 229 && controls.focused.with_value(Option::is_some) {
                    to_target(ControlInput::Key { down: false, code: event.key_code() as u16, shift: chord(&event) });
                }
            }
            on:input=move |event| {
                event.stop_propagation();
                if !controls.composing.get_value() {
                    take_text();
                }
            }
            on:beforeinput=move |event| event.stop_propagation()
            on:compositionstart=move |_| controls.composing.set_value(true)
            on:compositionend=move |event| {
                event.stop_propagation();
                controls.composing.set_value(false);
                take_text();
            }
            on:paste=move |event| {
                let event: leptos::web_sys::Event = event.into();
                event.prevent_default();
                event.stop_propagation();
                let data = js_sys::Reflect::get(&event, &"clipboardData".into()).ok()
                    .and_then(|data| data.dyn_into::<leptos::web_sys::DataTransfer>().ok());
                if let Some(text) = data.and_then(|data| data.get_data("text/plain").ok()) {
                    to_target(ControlInput::Clipboard(text));
                    to_target(ControlInput::Key { down: true, code: V, shift: 2 });
                }
            }
            on:blur=move |_| {
                // The page as a whole may have lost the focus: the control keeps it then, as in Windows.
                if document().has_focus().unwrap_or(true) && let Some(target) = controls.keys.get_value() {
                    controls.keys.set_value(None);
                    send(session, &target, ControlInput::Leave);
                }
            }></textarea>
    }
}
