//! Two fingers on a touchpad zoom the sheet as far as they move, in single percents.
//!
//! A browser reports a pinch some sixty times a second. WebKit gives its scale since it began, in gesture events; the
//! others, and Windows, only turns of the wheel with Ctrl held, each a small part of it. A notch of a mouse's wheel is a
//! step of its own (`grid.zoom-in`).
//!
//! To draw the sheet at another zoom takes several frames' time. While the fingers move, the page therefore shows the
//! sheet as it is drawn, larger or smaller, and it is drawn at its new zoom when they rest. Only where that would leave
//! a part of the view empty, or show very large pixels, it is drawn on the way.
use super::*;
use calc_skin::Operation;
use dna_kit::dialogs::zoom::Fingers;
use leptos::web_sys::Event;
use leptos::wasm_bindgen::closure::Closure;

/// Turns of the wheel up to this many pixels are a touchpad's.
const SMALL: f64 = 40.0;
/// Fingers that have not moved for so long (ms) rest.
const REST_MS: f64 = 150.0;
/// How many frames to wait for the sheet to be drawn at the zoom asked for.
const PATIENCE: u32 = 300;
/// The most that the sheet as drawn is enlarged.
const LARGEST: f64 = 2.5;
/// Drawn on the way to a smaller zoom, the sheet is drawn this much smaller still, so that it lasts for a while.
const AHEAD: f64 = 0.6;
/// The mark on the grid while its picture is stretched.
const MARK: &str = "data-pinched";

#[derive(Clone, Copy, Default)]
struct Pinch {
    going: StoredValue<Option<Going>>,
    /// Whether [`advance`] comes at the next frame.
    asked: StoredValue<bool>,
    /// The picture of the cells, behind which the table's rows can wait.
    desk: StoredValue<Option<painted::Desk>>,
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
    /// The sheet is drawn where the fingers rest.
    rests: bool,
}

/// The zoom that the sheet in the page is drawn at, in percent.
fn drawn(content: &HtmlElement) -> f64 {
    content.style().get_property_value("--dna-worksheet-scale").ok().and_then(|scale| scale.parse::<f64>().ok())
        .filter(|scale| *scale > 0.0).unwrap_or(1.0) * 100.0
}

fn parts(session: Session) -> Option<(HtmlElement, HtmlElement)> {
    let grid = session.mounted::<autofit::GridElement>().0.try_get_untracked().flatten()?;
    let content = grid.query_selector(".dna-sheet-content").ok().flatten()?.dyn_into().ok()?;
    Some((grid.into(), content))
}

fn within(percent: f64) -> f64 {
    percent.clamp(10.0, 400.0)
}

/// The zoom after a touchpad's turn of the wheel by `delta` pixels, as browsers make it of a pinch.
fn turned(percent: f64, delta: f64) -> f64 {
    within(percent * (-delta / 100.0).exp())
}

/// What to draw the sheet at while the fingers still move, if the drawing at `drawn` percent no longer serves for `target`.
/// Shown at less than `least` times its size it leaves a part of the view empty.
fn on_the_way(drawn: f64, target: f64, least: f64) -> Option<u16> {
    let scale = target / drawn;
    let percent = if scale > LARGEST {
        target
    } else if scale < 1.0 && scale < least * 1.1 {
        within(target * AHEAD)
    } else {
        return None;
    };
    Some(percent.round() as u16).filter(|percent| f64::from(*percent) != drawn.round())
}

/// The pinch that goes on, or one that begins now.
fn current(session: Session, pinch: Pinch, begins: bool) -> Option<Going> {
    if session.mode() != InputMode::Ready || session.summary().is_some_and(|book| book.capabilities.read_only) {
        return None;
    }
    let at = session.active()?;
    let (workbook, sheet) = (session.stamp()?.workbook, Sheet(at.0, at.1));
    let now = paging::now();
    let going = pinch.going.get_value().filter(|going| !begins && (going.workbook, going.sheet) == (workbook, sheet));
    going.map(|going| Going { moved: now, rests: false, ..going }).or_else(|| {
        let zoom = drawn(&parts(session)?.1);
        Some(Going { workbook, sheet, start: zoom, target: zoom, sent: zoom.round() as u16, waited: 0, moved: now, rests: false })
    })
}

/// Takes a turn of the wheel with Ctrl held. False for a notch of a mouse's wheel.
pub(super) fn wheel(session: Session, event: &leptos::ev::WheelEvent) -> bool {
    if event.delta_mode() != leptos::web_sys::WheelEvent::DOM_DELTA_PIXEL || event.delta_y().abs() > SMALL {
        return false;
    }
    let pinch = session.mounted::<Pinch>();
    // The wheel does not say when a pinch begins.
    let begins = pinch.going.get_value().is_none_or(|going| going.rests);
    if let Some(mut going) = current(session, pinch, begins) {
        going.target = turned(going.target, event.delta_y());
        go_on(session, pinch, going);
    }
    true
}

/// Hears WebKit's own events of a pinch over the sheet: its start at the window, as the sheet's element holds all the
/// attributes that one can, and what follows at the element where it started. WebKit gives them to that one until the
/// fingers are off, also when the sheet is drawn anew meanwhile and the element is no longer in the page.
pub(super) fn listen(session: Session, grid: NodeRef<leptos::html::Div>, desk: Option<painted::Desk>) {
    const FOLLOW: [&str; 2] = ["gesturechange", "gestureend"];
    session.mounted::<Pinch>().desk.set_value(desk);
    let follows = StoredValue::new_local(Closure::<dyn Fn(Event)>::new(move |event: Event| gesture(session, &event)));
    let at = StoredValue::new_local(None::<leptos::web_sys::EventTarget>);
    let leave = move || {
        let _ = follows.try_with_value(|follows| if let Some(Some(target)) = at.try_update_value(Option::take) {
            for name in FOLLOW {
                let _ = target.remove_event_listener_with_callback(name, follows.as_ref().unchecked_ref());
            }
        });
    };
    let heard = window_event_listener_untyped("gesturestart", move |event| {
        leave();
        let Some(target) = event.target() else { return };
        if !grid.get_untracked().is_some_and(|grid| grid.contains(target.dyn_ref::<leptos::web_sys::Node>())) {
            return;
        }
        follows.with_value(|follows| for name in FOLLOW {
            let _ = target.add_event_listener_with_callback(name, follows.as_ref().unchecked_ref());
        });
        at.set_value(Some(target));
        gesture(session, &event);
    });
    on_cleanup(move || {
        heard.remove();
        leave();
    });
}

/// Takes WebKit's events of a pinch. Taken, they give no turns of the wheel as well.
fn gesture(session: Session, event: &Event) {
    event.prevent_default();
    if axis_resize::active(session) {
        return;
    }
    let pinch = session.mounted::<Pinch>();
    if event.type_() == "gestureend" {
        // The fingers are off: the sheet need not wait for them to rest.
        pinch.going.update_value(|going| if let Some(going) = going { going.moved = f64::NEG_INFINITY });
        return;
    }
    let scale = js_sys::Reflect::get(event, &"scale".into()).ok().and_then(|scale| scale.as_f64()).filter(|scale| *scale > 0.0);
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

/// Shows the sheet as drawn, `scale` times as large, from the first cell in view.
fn stretch((grid, content): &(HtmlElement, HtmlElement), scale: f64) {
    let style = content.style();
    if !grid.has_attribute(MARK) {
        let _ = grid.set_attribute(MARK, "");
    }
    let _ = style.set_property("transform-origin", &format!("{}px {}px", grid.scroll_left(), grid.scroll_top()));
    let _ = style.set_property("transform", &format!("scale({scale})"));
}

/// The scale below which the drawn part of the sheet no longer fills the view, when it is shown `scale` times as large now.
fn least((grid, content): &(HtmlElement, HtmlElement), scale: f64) -> f64 {
    let Some(window) = content.query_selector(".dna-sheet-window").ok().flatten() else { return 0.0 };
    let (view, window) = (grid.get_bounding_client_rect(), window.get_bounding_client_rect());
    let part = |size: i32, reach: f64| if reach > 0.0 { f64::from(size) * scale / reach } else { 0.0 };
    part(grid.client_width(), window.right() - view.left()).max(part(grid.client_height(), window.bottom() - view.top())).min(1.0)
}

fn finish(session: Session, pinch: Pinch) {
    pinch.going.try_set_value(None);
    settle(session);
}

/// Shows the sheet as it is drawn.
fn settle(session: Session) {
    session.local::<Fingers>().show(None);
    if let Some((grid, content)) = parts(session) {
        let _ = grid.remove_attribute(MARK);
        let _ = content.style().remove_property("transform");
        let _ = content.style().remove_property("transform-origin");
    }
}

/// Shows the sheet at the zoom where the fingers are, and has it drawn there when they rest.
fn advance(session: Session, pinch: Pinch) {
    // Nothing is held any more when the view has closed meanwhile.
    pinch.asked.try_set_value(false);
    let Some(mut going) = pinch.going.try_get_value().flatten() else { return };
    let here = session.active().map(|at| Sheet(at.0, at.1)) == Some(going.sheet)
        && session.stamp().map(|stamp| stamp.workbook) == Some(going.workbook);
    let Some(parts) = parts(session).filter(|_| here) else { return finish(session, pinch) };
    let drawn = drawn(&parts.1);
    let percent = going.target.round() as u16;
    let waits = drawn.round() != f64::from(going.sent) && going.waited < PATIENCE;
    let resting = paging::now() - going.moved >= REST_MS;
    going.waited += u32::from(waits);
    if resting && !waits && (percent == going.sent || going.waited >= PATIENCE) {
        // A pinch that WebKit reports can go on from here.
        going.rests = true;
        going.waited = 0;
        pinch.going.set_value(Some(going));
        return settle(session);
    }
    let scale = if f64::from(percent) == drawn.round() { 1.0 } else { going.target / drawn };
    stretch(&parts, scale);
    let least = least(&parts, scale);
    if scale < least {
        stretch(&parts, least);
    }
    session.local::<Fingers>().show(Some(percent));
    if let Some(desk) = pinch.desk.get_value() {
        // As in a scroll: only the picture is made at once.
        desk.scrolled();
    }
    let next = if waits { None } else if resting { Some(percent) } else { on_the_way(drawn, going.target, least) };
    if let Some(percent) = next {
        going.sent = percent;
        going.waited = 0;
        paging::keep_place(session, percent);
        session.operate(Operation::SetWorksheetZoom { workbook: going.workbook, sheet: going.sheet, percent }, None);
    }
    go_on(session, pinch, going);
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

    #[test]
    fn the_sheet_is_drawn_on_the_way_only_when_its_picture_no_longer_serves() {
        assert_eq!([110.0, 240.0, 90.0].map(|target| on_the_way(100.0, target, 0.8)), [None; 3]);
        assert_eq!(on_the_way(100.0, 260.0, 0.8), Some(260));
        assert_eq!(on_the_way(100.0, 85.0, 0.8), Some(51));
        // There is no smaller zoom.
        assert_eq!(on_the_way(10.0, 10.0, 1.0), None);
        assert_eq!(on_the_way(12.0, 11.0, 1.0), Some(10));
    }
}
