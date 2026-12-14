//! dc-pim8w: navigation keys faster than the host's round trip. Each press moves the page's
//! selection at once; the host's answers confirm it; a click, typing, Escape or an edit in the
//! middle of a burst is never undone by a stale answer. The host is the real worker, held back
//! by `HeldTransport` so that a burst's answers arrive after all its presses.
use super::template_lifecycle_tests::HeldTransport;
use super::*;
use dna_calc_model::WorkbookTransport;
use std::rc::Rc;

fn controller(transport: &Rc<HeldTransport>) -> Controller {
    let controller = Controller::with_transport(transport.clone());
    layout(controller);
    controller
}

/// Feeds the controller the shown sheet's geometry as the grid does (merges, hidden axes).
fn layout(controller: Controller) {
    let sheet = controller.sheet.get_untracked().expect("a shown sheet");
    controller.ask(Request::Geometry(Sheet::of(sheet)), move |reply| {
        let Reply::Geometry(geometry) = reply else { panic!("expected sheet geometry") };
        controller.set_nav_layout(sheet, Some(&geometry.geometry()));
    });
}

/// Delivers every held request, then the queued input, as the browser's flusher would.
fn release(transport: &HeldTransport, controller: Controller) {
    transport.hold.set(false);
    loop {
        let pending = std::mem::take(&mut *transport.pending.borrow_mut());
        let queued = controller.deferred.with_value(|q| !q.is_empty());
        if pending.is_empty() && !queued {
            break;
        }
        for (r, b, a) in pending {
            transport.inner.call(r, b, a);
        }
        while let Some(action) = controller.deferred.try_update_value(|q| q.pop_front()).flatten() {
            controller.perform(action);
        }
    }
}

/// Delivers held requests, oldest first, until the host has answered one more navigation.
fn release_one(transport: &HeldTransport) {
    loop {
        let (r, b, a) = transport.pending.borrow_mut().remove(0);
        let inner = match &r {
            Request::Command(envelope) => envelope.request.as_ref(),
            _ => &r,
        };
        let navigation = matches!(inner, Request::Intent(wire::Intent::Navigate { .. }));
        transport.inner.call(r, b, a);
        if navigation {
            return;
        }
    }
}

fn key(nav: Navigation, extend: bool) -> (Navigation, bool) {
    (nav, extend)
}

fn press(controller: Controller, (nav, extend): (Navigation, bool)) {
    controller.navigate(nav, extend, 300);
}

fn selection(controller: Controller) -> (CellKey, Vec<GridArea>) {
    (controller.active_key_untracked().unwrap(), controller.areas.get_untracked())
}

/// The host's last answer.
fn confirmed(controller: Controller) -> (CellKey, Vec<GridArea>) {
    controller
        .model
        .with_untracked(|m| m.confirmed_selection.clone())
        .expect("a confirmed selection")
}

fn at(controller: Controller, row: u32, column: u32) -> CellKey {
    CellKey::new(controller.sheet.get_untracked().unwrap(), row, column).unwrap()
}

fn enter(controller: Controller, row: u32, column: u32, text: &str) {
    controller.dispatch(
        WorkbookCommand::EnterCell { at: cell_target(at(controller, row, column)), text: text.into() },
        |outcome| assert!(outcome.accepted, "{:?}", outcome.error),
    );
}

fn hide(controller: Controller, rows: bool, first: u32, count: u32) {
    let sheet = controller.sheet.get_untracked().unwrap();
    controller.dispatch(
        WorkbookCommand::AxisFormat {
            sheet: Target::Sheet(sheet),
            rows,
            first,
            count,
            size_bits: None,
            hidden: Some(true),
        },
        |outcome| assert!(outcome.accepted, "{:?}", outcome.error),
    );
}

const DOWN: Navigation = Navigation::Step(NavAction::Down);
const RIGHT: Navigation = Navigation::Step(NavAction::Right);
const UP: Navigation = Navigation::Step(NavAction::Up);
const LEFT: Navigation = Navigation::Step(NavAction::Left);

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_burst_of_arrows_moves_at_every_press_and_the_host_confirms_the_last() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        transport.hold.set(true);
        let mut seen = vec![controller.active.get_untracked()];
        for nav in std::iter::repeat_n(DOWN, 20).chain(std::iter::repeat_n(RIGHT, 20)) {
            press(controller, key(nav, false));
            seen.push(controller.active.get_untracked());
        }
        // Every press painted a new cell before any answer came (the page keeps one request in
        // flight; the rest wait in its outbox).
        assert_eq!(confirmed(controller).0, at(controller, 1, 1));
        // The page's input queue (the input adapter) lets the next key through at once.
        assert!(!controller.waiting_input());
        seen.dedup();
        assert_eq!(seen.len(), 41);
        assert_eq!(*seen.last().unwrap(), (21, 21));
        release(&transport, controller);
        assert_eq!(selection(controller), confirmed(controller));
        assert_eq!(controller.active.get_untracked(), (21, 21));
    });
}

/// Every predicted step equals the host's answer for it, over merges, hidden rows and columns,
/// Shift extensions, walks inside a range, page keys and Home.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn each_predicted_move_is_the_host_answer_over_merges_and_hidden_axes() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = Controller::with_transport(transport.clone());
        controller.open(
            "features.xlsx",
            include_bytes!("../../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx").to_vec(),
            |ok| assert!(ok),
        );
        hide(controller, true, 4, 2);
        hide(controller, false, 4, 1);
        layout(controller);
        let merges = controller.nav_layout.with_value(|l| l.as_ref().unwrap().merges.clone());
        assert!(merges.contains(&GridArea::new(at(controller, 1, 8), at(controller, 1, 9)).unwrap()));
        controller.select(1, 6);
        let walk = |horizontal, reverse| Navigation::Walk { horizontal, reverse };
        let mut keys = vec![
            key(RIGHT, false), // G1
            key(RIGHT, false), // the merge H1:I1
            key(RIGHT, false), // J1, past the merge
            key(LEFT, false),  // back onto the merge
            key(DOWN, false),  // H2
            key(UP, false),    // the merge again
            key(walk(true, false), false),
            key(walk(true, true), false),
            key(Navigation::Step(NavAction::RowStart), false),
            key(DOWN, false),  // A2
            key(DOWN, false),  // A3
            key(DOWN, false),  // A6, past hidden rows 4 and 5
            key(UP, false),    // A3
            key(RIGHT, false), // B3
            key(RIGHT, false), // C3
            key(RIGHT, false), // E3, past hidden column D
            key(DOWN, true),
            key(DOWN, true),
            key(RIGHT, true),
            key(LEFT, true),
            key(LEFT, true),
            key(walk(false, false), false),
            key(walk(false, false), false),
            key(walk(true, false), false),
            key(walk(true, true), false),
            key(walk(false, true), false),
            key(Navigation::Page { down: true }, false),
            key(Navigation::Page { down: true }, true),
            key(Navigation::Page { down: false }, false),
            key(Navigation::PageAcross { right: true }, false),
            key(Navigation::PageAcross { right: false }, false),
            key(Navigation::Step(NavAction::GridStart), false),
        ];
        // From the merge, Shift+arrows extend around its footprint.
        keys.extend([key(RIGHT, false), key(RIGHT, false), key(RIGHT, true), key(DOWN, true), key(LEFT, true)]);
        keys.extend([key(walk(true, false), false), key(walk(true, false), false)]);
        for (step, key) in keys.into_iter().enumerate() {
            transport.hold.set(true);
            press(controller, key);
            let predicted = selection(controller);
            assert_eq!(transport.pending.borrow().len(), 1, "step {step}: one request");
            release(&transport, controller);
            assert_eq!(confirmed(controller), predicted, "step {step}: {key:?}");
            assert_eq!(selection(controller), predicted, "step {step}: {key:?}");
        }
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ctrl_arrows_wait_for_the_host_and_apply_in_order() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        for row in [1, 2, 3, 10, 11] {
            enter(controller, row, 1, "x");
        }
        controller.select(1, 1);
        transport.hold.set(true);
        let edge = Navigation::Edge(NavAction::Down);
        press(controller, key(edge, false));
        press(controller, key(edge, false));
        press(controller, key(DOWN, false));
        // No cell data on the page: nothing moved yet, and the plain arrow waits behind them;
        // so does any other key (the input adapter queues it until the answers are in).
        assert_eq!(controller.active.get_untracked(), (1, 1));
        assert!(controller.waiting_input());
        let mut seen = Vec::new();
        for _ in 0..3 {
            release_one(&transport);
            seen.push(controller.active.get_untracked());
        }
        assert_eq!(seen, [(3, 1), (10, 1), (11, 1)]);
        assert_eq!(selection(controller), confirmed(controller));
        // With nothing outstanding the next arrow moves at once again.
        transport.hold.set(true);
        press(controller, key(DOWN, false));
        assert_eq!(controller.active.get_untracked(), (12, 1));
        release(&transport, controller);
        assert_eq!(selection(controller), confirmed(controller));
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_click_during_a_burst_is_where_the_selection_stays() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        for row in [1, 5] {
            enter(controller, row, 1, "x");
        }
        controller.select(1, 1);
        transport.hold.set(true);
        for _ in 0..5 {
            press(controller, key(DOWN, false));
        }
        press(controller, key(Navigation::Edge(NavAction::Down), false));
        controller.select(2, 7);
        release(&transport, controller);
        assert_eq!(controller.active.get_untracked(), (2, 7));
        assert_eq!(selection(controller), confirmed(controller));
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn typing_during_a_burst_edits_the_cell_the_keys_reached() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        transport.hold.set(true);
        for _ in 0..3 {
            press(controller, key(DOWN, false));
        }
        controller.begin_edit(EditOrigin::Cell, Some("7".into()));
        // A key typed behind the typed character keeps its place in the queue.
        press(controller, key(RIGHT, false));
        release(&transport, controller);
        assert_eq!(controller.edit_target.get_untracked(), Some(at(controller, 4, 1)));
        assert_eq!(controller.active.get_untracked().0, 4);
        controller.finish_edit(NavAction::CommitDown);
        release(&transport, controller);
        assert!(controller.editing.get_untracked().is_none());
        assert_eq!(controller.active.get_untracked().0, 5);
        assert_eq!(selection(controller), confirmed(controller));
        controller.select(4, 1);
        let text = controller.with_active_cell_mirror(at(controller, 4, 1), |m| {
            m.cell(at(controller, 4, 1)).map(|c| c.input.clone())
        });
        assert_eq!(text.as_deref(), Some("7"));
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn escape_during_a_burst_leaves_the_selection_on_the_reached_cell() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        transport.hold.set(true);
        for _ in 0..4 {
            press(controller, key(DOWN, false));
        }
        controller.begin_edit(EditOrigin::Cell, Some("x".into()));
        release(&transport, controller);
        assert_eq!(controller.edit_target.get_untracked(), Some(at(controller, 5, 1)));
        // Escape ends the edit; its Select and the arrows after it are answered late.
        transport.hold.set(true);
        controller.cancel_edit();
        for _ in 0..2 {
            press(controller, key(RIGHT, false));
        }
        assert_eq!(controller.active.get_untracked(), (5, 3));
        release(&transport, controller);
        assert!(controller.editing.get_untracked().is_none());
        assert_eq!(controller.active.get_untracked(), (5, 3));
        assert_eq!(selection(controller), confirmed(controller));
    });
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edit_during_a_burst_neither_moves_the_selection_back_nor_loses_keys() {
    let root = Owner::new();
    root.with(|| {
        let transport = Rc::new(HeldTransport::default());
        let controller = controller(&transport);
        for row in 1..=8 {
            enter(controller, row, 1, "x");
        }
        controller.select(1, 1);
        transport.hold.set(true);
        for _ in 0..3 {
            press(controller, key(DOWN, false));
        }
        controller.clear_active();
        for _ in 0..2 {
            press(controller, key(DOWN, false));
        }
        release(&transport, controller);
        assert_eq!(controller.active.get_untracked(), (6, 1));
        assert_eq!(selection(controller), confirmed(controller));
        controller.undo();
        release(&transport, controller);
        // Excel's undo restores the selection of the edit it undoes.
        assert_eq!(controller.active.get_untracked(), (4, 1));
        assert_eq!(selection(controller), confirmed(controller));
    });
}
