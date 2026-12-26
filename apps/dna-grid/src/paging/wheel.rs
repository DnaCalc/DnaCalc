//! The wheel brings the rows first and moves the view then, so that no place is shown before it is drawn (dc-bh2hz).
//!
//! The browser would move the view by itself and at once, and the rows for it come up to 80 ms later: blank rows at a
//! fast wheel. It asks only at the first event of a movement whether the page takes it, so the page takes them all.
use super::*;
use leptos::wasm_bindgen::closure::Closure;
use leptos::web_sys::{Element, WheelEvent};

/// The movement that goes on.
#[derive(Clone, Copy, Default)]
struct Movement {
    going: StoredValue<Option<Going>>,
    /// Whether [`advance`] comes at the next frame.
    asked: StoredValue<bool>,
    /// When the wheel last turned, and when a key or a button was last pressed (ms).
    turned: StoredValue<f64>,
    pressed: StoredValue<f64>,
}

/// How long (ms) after a turn of the wheel a cell that becomes active does not bring the view back.
const AFTER_MS: f64 = 1000.0;

impl Movement {
    /// Has the next frame go on with it, once.
    fn go_on(self, session: Session) {
        if !self.asked.get_value() {
            self.asked.set_value(true);
            request_animation_frame(move || advance(session, self));
        }
    }
}

#[derive(Clone, Copy)]
struct Going {
    workbook: WorkbookId,
    sheet: Sheet,
    /// Where the wheel has asked to go, and where the view was put last (columns, rows).
    target: (f64, f64),
    at: (f64, f64),
    /// When the view was put there (ms).
    then: f64,
    /// A touchpad's small steps are smooth already.
    direct: bool,
}

/// The part of the way that is left after this time (ms) is about a third.
const EASE_MS: f64 = 35.0;
/// Steps up to this many pixels are a touchpad's.
const SMALL: f64 = 40.0;
/// What the browser scrolls for a line of the wheel.
const LINE: f64 = 100.0 / 3.0;

/// Where a movement stands after `passed` ms.
fn eased(at: f64, target: f64, passed: f64, direct: bool) -> f64 {
    let left = target - at;
    if direct || left.abs() < 2.0 { target } else { target - left * (-passed / EASE_MS).exp() }
}

/// Whether the wheel scrolls something that stands on the grid, a list for one, and not the sheet.
fn over_a_list(event: &WheelEvent, grid: &HtmlElement) -> bool {
    let mut element = event.target().and_then(|target| target.dyn_into::<Element>().ok());
    while let Some(inside) = element.filter(|inside| !inside.is_same_node(Some(grid))) {
        if inside.scroll_height() > inside.client_height() + 1
            && leptos::web_sys::window().and_then(|window| window.get_computed_style(&inside).ok().flatten())
                .and_then(|style| style.get_property_value("overflow-y").ok())
                .is_some_and(|overflow| matches!(overflow.as_str(), "auto" | "scroll"))
        {
            return true;
        }
        element = inside.parent_element();
    }
    false
}

/// Takes a wheel event for the sheet.
pub(in super::super) fn wheel(session: Session, event: &WheelEvent) {
    let Some(position) = Position::read(session) else { return };
    let Some(grid) = session.mounted::<super::super::autofit::GridElement>().0.get_untracked() else { return };
    if event.meta_key() || over_a_list(event, &grid) {
        return;
    }
    let step = |delta: f64, available: f64| match event.delta_mode() {
        WheelEvent::DOM_DELTA_LINE => delta * LINE,
        WheelEvent::DOM_DELTA_PAGE => delta * available,
        _ => delta,
    };
    let (mut x, mut y) = (step(event.delta_x(), position.columns.available), step(event.delta_y(), position.rows.available));
    if event.shift_key() && x == 0.0 {
        (x, y) = (y, 0.0);
    }
    if (x, y) == (0.0, 0.0) {
        return;
    }
    event.prevent_default();
    let movement = session.mounted::<Movement>();
    movement.turned.set_value(now());
    let sheet = Sheet(position.at.0, position.at.1);
    let before = movement.going.get_value().filter(|going| (going.workbook, going.sheet) == (position.workbook, sheet));
    let offset = (position.columns.offset, position.rows.offset);
    let mut going = before.unwrap_or(Going { workbook: position.workbook, sheet, target: offset, at: offset, then: now(), direct: false });
    going.target = on_sheet(&position, (going.target.0 + x, going.target.1 + y));
    going.direct = x.abs().max(y.abs()) <= SMALL;
    movement.going.set_value(Some(going));
    movement.go_on(session);
}

/// `target`, where the view can go (columns, rows).
fn on_sheet(position: &Position, target: (f64, f64)) -> (f64, f64) {
    let end = |start: f64, available: f64| (start - available).max(0.0);
    (
        target.0.clamp(0.0, end(position.column_start(super::super::LAST_COLUMN + 1), position.columns.available)),
        target.1.clamp(0.0, end(position.row_start(super::super::LAST_ROW + 1), position.rows.available)),
    )
}

/// Moves the view on by so many pixels (columns, rows) for a drag past its edge. While rows are still on their way it
/// waits for them, so that the view never runs ahead of the pointer.
pub(in super::super) fn push(session: Session, by: (f64, f64)) {
    let Some(position) = Position::read(session) else {
        // Another sheet stands in the grid, to point at: the browser scrolls what is drawn of it.
        if let Some(grid) = session.mounted::<super::super::autofit::GridElement>().0.get_untracked() {
            grid.scroll_by_with_x_and_y(by.0, by.1);
        }
        return;
    };
    let movement = session.mounted::<Movement>();
    movement.turned.set_value(now());
    if session.mounted::<Paging>().pending.get_untracked().is_some_and(|page| !page.follow) {
        return;
    }
    let sheet = Sheet(position.at.0, position.at.1);
    let offset = (position.columns.offset, position.rows.offset);
    // The view stands on whole pixels; the fraction that is left counts for the next frame.
    let at = movement.going.get_value()
        .filter(|going| (going.workbook, going.sheet) == (position.workbook, sheet)
            && (going.at.0 - offset.0).abs() <= 1.0 && (going.at.1 - offset.1).abs() <= 1.0)
        .map_or(offset, |going| going.at);
    let target = on_sheet(&position, (at.0 + by.0, at.1 + by.1));
    movement.going.set_value(Some(Going { workbook: position.workbook, sheet, target, at, then: now(), direct: true }));
    movement.go_on(session);
}

/// Whether a movement goes on.
pub(super) fn moves(session: Session) -> bool {
    session.mounted::<Movement>().going.with_value(Option::is_some)
}

/// Notes when a key or a button is pressed, wherever that is on the page and whoever takes it, while its owner lives.
pub(in super::super) fn watch_presses(session: Session) {
    if !cfg!(target_arch = "wasm32") {
        return;
    }
    let pressed = session.mounted::<Movement>().pressed;
    let listener = Closure::<dyn Fn()>::new(move || { pressed.try_set_value(now()); });
    const PRESSES: [&str; 2] = ["keydown", "pointerdown"];
    for name in PRESSES {
        let _ = window().add_event_listener_with_callback_and_bool(name, listener.as_ref().unchecked_ref(), true);
    }
    let listener = StoredValue::new_local(listener);
    on_cleanup(move || {
        if let Some(listener) = listener.try_read_value() {
            for name in PRESSES {
                let _ = window().remove_event_listener_with_callback_and_bool(name, listener.as_ref().unchecked_ref(), true);
            }
        }
    });
}

/// Whether the person has turned the wheel just now and pressed nothing since: the view stays where the wheel takes it.
/// The cell that an entry goes on to can become active after that.
pub(in super::super) fn has_the_view(session: Session) -> bool {
    let movement = session.mounted::<Movement>();
    let turned = movement.turned.get_value();
    turned > movement.pressed.get_value() && now() - turned < AFTER_MS
}

/// The view was moved by so many pixels (columns, rows) to show a cell: a wheel turned since goes on from there.
pub(in super::super) fn shifted(session: Session, by: (f64, f64)) {
    if !has_the_view(session) {
        return stop(session);
    }
    session.mounted::<Movement>().going.update_value(|going| if let Some(going) = going {
        for place in [&mut going.target, &mut going.at] {
            *place = ((place.0 + by.0).max(0.0), (place.1 + by.1).max(0.0));
        }
    });
}

/// Ends the movement: something else has a place for the view.
pub(super) fn stop(session: Session) {
    session.mounted::<Movement>().going.set_value(None);
}

/// One frame of the movement: on over what is drawn, and past that once it is there.
fn advance(session: Session, movement: Movement) {
    // Nothing is held any more when the view has closed meanwhile.
    movement.asked.try_set_value(false);
    let Some(mut going) = movement.going.try_get_value().flatten() else { return };
    let position = Position::read(session)
        .filter(|position| (position.workbook, Sheet(position.at.0, position.at.1)) == (going.workbook, going.sheet));
    let grid = session.mounted::<super::super::autofit::GridElement>().0.get_untracked();
    let (Some(position), Some(grid)) = (position, grid) else {
        movement.going.set_value(None);
        return;
    };
    let model = session.mounted::<Paging>();
    let offset = (position.columns.offset, position.rows.offset);
    let time = now();
    let pending = model.pending.get_untracked();
    if pending.is_none() || pending.is_some_and(|page| page.follow) {
        // A key, a scroll bar or another command has moved the view.
        if (offset.0 - going.at.0).abs() > 2.0 || (offset.1 - going.at.1).abs() > 2.0 {
            if !has_the_view(session) {
                movement.going.set_value(None);
                return;
            }
            // The browser has: it keeps what has the keys in view, an entry that closes for one.
            going.at = offset;
        }
        let passed = (time - going.then).clamp(1.0, 250.0);
        let next = (eased(going.at.0, going.target.0, passed, going.direct), eased(going.at.1, going.target.1, passed, going.direct));
        if position.holds(next) {
            let by = (next.0.round() - offset.0.round(), next.1.round() - offset.1.round());
            if by.0 != 0.0 {
                grid.set_scroll_left(grid.scroll_left() + by.0 as i32);
            }
            if by.1 != 0.0 {
                grid.set_scroll_top(grid.scroll_top() + by.1 as i32);
            }
            going.at = next;
        } else if pending.is_none() {
            scroll_both(session, &position, going.target);
            going.at = going.target;
        }
        going.then = time;
    }
    let there = going.at == going.target && model.pending.get_untracked().is_none_or(|page| page.follow);
    movement.going.set_value((!there).then_some(going));
    if !there {
        movement.go_on(session);
    }
}

/// The view goes to `target` with the rows for it, as a scroll bar takes it there.
fn scroll_both(session: Session, position: &Position, target: (f64, f64)) {
    position.measure(session);
    session.mounted::<Paging>().offset.set(target);
    position.jump(session, target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_a_wheel_movement_comes_to_rest_at_its_target() {
        let mut at = 0.0;
        let mut frames = 0;
        while at != 100.0 {
            let next = eased(at, 100.0, 1000.0 / 60.0, false);
            assert!(next > at && next <= 100.0);
            (at, frames) = (next, frames + 1);
        }
        assert!((6..=15).contains(&frames), "{frames}");
        assert_eq!(eased(0.0, 12.0, 16.0, true), 12.0);
    }
}
