//! Two fingers on a touchpad zoom the sheet as far as they move, in single percents.
//!
//! A browser reports a pinch some sixty times a second. WebKit gives its scale since it began, in gesture events; the
//! others, and Windows, only turns of the wheel with Ctrl held, each a small part of it. A notch of a mouse's wheel is a
//! step of its own (`grid.zoom-in`).
use super::*;
use calc_skin::Operation;
use leptos::web_sys::Event;

/// Turns of the wheel up to this many pixels are a touchpad's.
const SMALL: f64 = 40.0;
/// A pinch that says nothing for so long (ms) has ended.
const PAUSE_MS: f64 = 400.0;
/// How many frames to wait for the sheet to be drawn at the zoom asked for before asking for another.
const PATIENCE: u32 = 30;

#[derive(Clone, Copy, Default)]
struct Pinch {
    going: StoredValue<Option<Going>>,
    /// Whether [`advance`] comes at the next frame.
    asked: StoredValue<bool>,
}

#[derive(Clone, Copy)]
struct Going {
    workbook: WorkbookId,
    sheet: Sheet,
    /// The zoom when it began, where the fingers have it now, and what was asked for last, all in percent.
    start: f64,
    target: f64,
    sent: u16,
    /// Frames since then in which the sheet still had another zoom.
    waited: u32,
    /// When the fingers last moved (ms).
    moved: f64,
}

fn shown(session: Session) -> Option<u16> {
    match untrack(|| session.worksheet_geometry()) {
        Live::Ready(answer) => Some(if answer.body.zoom == 0 { 100 } else { answer.body.zoom }),
        _ => None,
    }
}

fn within(percent: f64) -> f64 {
    percent.clamp(10.0, 400.0)
}

/// The zoom after a touchpad's turn of the wheel by `delta` pixels, as browsers make it of a pinch.
fn turned(percent: f64, delta: f64) -> f64 {
    within(percent * (-delta / 100.0).exp())
}

/// The pinch that goes on, or one that begins now.
fn current(session: Session, pinch: Pinch, begins: bool) -> Option<Going> {
    if session.mode() != InputMode::Ready || session.summary().is_some_and(|book| book.capabilities.read_only) {
        return None;
    }
    let at = session.active()?;
    let (workbook, sheet) = (session.stamp()?.workbook, Sheet(at.0, at.1));
    let now = paging::now();
    let going = pinch.going.get_value()
        .filter(|going| !begins && (going.workbook, going.sheet) == (workbook, sheet) && now - going.moved < PAUSE_MS);
    going.map(|going| Going { moved: now, ..going }).or_else(|| {
        let zoom = shown(session)?;
        Some(Going { workbook, sheet, start: zoom.into(), target: zoom.into(), sent: zoom, waited: 0, moved: now })
    })
}

/// Takes a turn of the wheel with Ctrl held. False for a notch of a mouse's wheel.
pub(super) fn wheel(session: Session, event: &leptos::ev::WheelEvent) -> bool {
    if event.delta_mode() != leptos::web_sys::WheelEvent::DOM_DELTA_PIXEL || event.delta_y().abs() > SMALL {
        return false;
    }
    let pinch = session.mounted::<Pinch>();
    if let Some(mut going) = current(session, pinch, false) {
        going.target = turned(going.target, event.delta_y());
        go_on(session, pinch, going);
    }
    true
}

/// Hears WebKit's own events of a pinch over the sheet, at the window: the sheet's element holds all the attributes that
/// one can.
pub(super) fn listen(session: Session, grid: NodeRef<leptos::html::Div>) {
    for name in ["gesturestart", "gesturechange"] {
        let heard = window_event_listener_untyped(name, move |event| {
            let over = event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Node>().ok());
            if grid.get_untracked().is_some_and(|grid| grid.contains(over.as_ref())) {
                gesture(session, &event);
            }
        });
        on_cleanup(move || heard.remove());
    }
}

/// Takes `gesturestart` and `gesturechange`. Taken, they give no turns of the wheel as well.
fn gesture(session: Session, event: &Event) {
    event.prevent_default();
    if axis_resize::active(session) {
        return;
    }
    let scale = js_sys::Reflect::get(event, &"scale".into()).ok().and_then(|scale| scale.as_f64()).filter(|scale| *scale > 0.0);
    let pinch = session.mounted::<Pinch>();
    if let (Some(scale), Some(mut going)) = (scale, current(session, pinch, event.type_() == "gesturestart")) {
        going.target = within(going.start * scale);
        go_on(session, pinch, going);
    }
}

fn go_on(session: Session, pinch: Pinch, going: Going) {
    pinch.going.set_value(Some(going));
    if !pinch.asked.get_value() {
        pinch.asked.set_value(true);
        request_animation_frame(move || advance(session, pinch));
    }
}

/// Asks for the zoom where the fingers are, once the sheet is drawn at the one before.
fn advance(session: Session, pinch: Pinch) {
    // Nothing is held any more when the view has closed meanwhile.
    pinch.asked.try_set_value(false);
    let Some(mut going) = pinch.going.try_get_value().flatten() else { return };
    if session.active().map(|at| Sheet(at.0, at.1)) != Some(going.sheet)
        || session.stamp().map(|stamp| stamp.workbook) != Some(going.workbook)
    {
        pinch.going.set_value(None);
        return;
    }
    let percent = going.target.round() as u16;
    if shown(session) != Some(going.sent) && going.waited < PATIENCE {
        going.waited += 1;
        go_on(session, pinch, going);
    } else if percent != going.sent {
        going.sent = percent;
        going.waited = 0;
        session.operate(Operation::SetWorksheetZoom { workbook: going.workbook, sheet: going.sheet, percent }, None);
        go_on(session, pinch, going);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinch_zooms_as_far_as_the_fingers_move() {
        // Small parts add up to the same as the whole, and the way back ends where it began.
        let parts = (0..20).fold(100.0, |zoom, _| turned(zoom, -2.0));
        assert!((parts - turned(100.0, -40.0)).abs() < 1e-9);
        assert_eq!(parts.round(), 149.0);
        assert_eq!((0..20).fold(parts, |zoom, _| turned(zoom, 2.0)).round(), 100.0);
        assert_eq!((turned(390.0, -40.0), turned(11.0, 40.0)), (400.0, 10.0));
    }
}
