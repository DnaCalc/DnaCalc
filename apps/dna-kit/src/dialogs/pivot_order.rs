//! Calculated Item Solve Order: the order in which a PivotTable works out its calculated items. The last one decides a cell that
//! several of them are for. Show Report Filter Pages: a worksheet for each item of a report filter.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::{Batch, Change, ModelChange, PivotCalculatedField, PivotPages, Refusal, Stamp, query};
use leptos::prelude::*;

pub const SOLVE_ORDER: &str = "classic.pivot-solve-order";
pub const FILTER_PAGES: &str = "classic.pivot-filter-pages";
const LABEL: &str = "Solve Order";
const PAGES_LABEL: &str = "Show Report Filter Pages";

const ITEMS: FieldId = "pivot-order.items";
const UP: FieldId = "pivot-order.up";
const DOWN: FieldId = "pivot-order.down";
const DELETE: FieldId = "pivot-order.delete";

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PivotItemFormulasAt>>>);

pub(super) static ORDER: Family = Family {
    id: "pivot-solve-order",
    command: SOLVE_ORDER,
    label: "Calculated Item Solve Order",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "pivot-solve-order",
        title: "Calculated Item Solve Order",
        accept: "OK",
        tabs: vec![Tab {
            id: "solve-order",
            label: "Solve Order",
            fields: vec![
                Field::new(ITEMS, "&Solve order:", Kind::List(Vec::new(), 8)),
                Field::new(UP, "Move &Up", Kind::Button).beside(),
                Field::new(DOWN, "Move &Down", Kind::Button),
                Field::new(DELETE, "D&elete", Kind::Button),
            ],
        }],
    },
    begin: |session, target| {
        session.local::<Reading>().0.set(Some(session.watch(query::PivotItemFormulasAt { at: target.active })));
    },
    poll: |session, target, state| {
        let Some(watch) = session.local::<Reading>().0.get() else { return Live::Loading };
        match session.read(watch) {
            Live::Ready(answer) if answer.stamp.model == target.revision => {
                let order = answer.body.map(|held| held.order).unwrap_or_default();
                if order.is_empty() {
                    return Live::Refused(Refusal::Invalid { reason: "The PivotTable has no calculated items.".into() });
                }
                fill(&order, state);
                Live::Ready(())
            }
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    },
    end: |session| {
        if let Some(watch) = session.local::<Reading>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: |state, field| {
        let (at, count) = (place(state), state.list_choices(ITEMS).len());
        match field {
            UP => at.is_some_and(|at| at > 0),
            DOWN => at.is_some_and(|at| at + 1 < count),
            DELETE => at.is_some(),
            _ => true,
        }
    },
    shown: Family::always,
    changed: Family::unlinked,
    press,
    act: Family::no_act,
    commit: |state, target| {
        let order: Vec<u32> = state.list_choices(ITEMS).iter().filter_map(|item| item.value.parse().ok()).collect();
        if !state.list_changed(ITEMS) {
            return Ok(Commit::Nothing);
        }
        Ok(Commit::Edit(target.batch(LABEL, ModelChange::OrderPivotFormulas { at: target.active, order })))
    },
    done: Family::no_done,
    modal: true,
};

fn fill(order: &[PivotCalculatedField], state: &mut State) {
    let choices = order.iter().enumerate()
        .map(|(at, item)| Choice::new(at.to_string(), format!("{} ={}", item.name, item.formula.as_deref().unwrap_or_default()))).collect();
    state.set_choices(ITEMS, choices);
    state.set_choice(ITEMS, "0");
    state.settle();
}

fn place(state: &State) -> Option<usize> {
    let chosen = state.choice(ITEMS)?;
    state.list_choices(ITEMS).iter().position(|item| item.value == chosen)
}

fn press(state: &mut State, button: FieldId) {
    let Some(at) = place(state) else { return };
    let mut items = state.list_choices(ITEMS).to_vec();
    let next = match button {
        UP if at > 0 => at - 1,
        DOWN if at + 1 < items.len() => at + 1,
        DELETE => {
            items.remove(at);
            let next = items.get(at.min(items.len().saturating_sub(1))).map(|item| item.value.clone());
            state.set_choices(ITEMS, items);
            state.set_choice(ITEMS, next.unwrap_or_default());
            return;
        }
        _ => return,
    };
    items.swap(at, next);
    state.set_choices(ITEMS, items);
}

const FILTER: FieldId = "pivot-pages.filter";

#[derive(Clone, Copy, Default)]
struct Pages {
    watch: RwSignal<Option<Watch<query::PivotPagesAt>>>,
    held: RwSignal<Vec<PivotPages>>,
}

pub(super) static PAGES: Family = Family {
    id: "pivot-filter-pages",
    command: FILTER_PAGES,
    label: "Show Report Filter Pages",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "pivot-filter-pages",
        title: "Show Report Filter Pages",
        accept: "OK",
        tabs: vec![Tab {
            id: "filter-pages",
            label: "Report Filters",
            fields: vec![Field::new(FILTER, "&Show all report filter pages of:", Kind::List(Vec::new(), 7)).accepts()],
        }],
    },
    begin: |session, target| {
        session.local::<Pages>().watch.set(Some(session.watch(query::PivotPagesAt { at: target.active })));
    },
    poll: |session, target, state| {
        let local = session.local::<Pages>();
        let Some(watch) = local.watch.get() else { return Live::Loading };
        match session.read(watch) {
            Live::Ready(answer) if answer.stamp.model == target.revision => {
                let Some(first) = answer.body.first() else {
                    return Live::Refused(Refusal::Invalid { reason: "The PivotTable has no report filter.".into() });
                };
                let first = first.field.to_string();
                state.set_choices(FILTER, answer.body.iter().map(|page| Choice::new(page.field.to_string(), &page.name)).collect());
                state.set_choice(FILTER, first);
                state.settle();
                local.held.set(answer.body);
                Live::Ready(())
            }
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    },
    end: |session| {
        if let Some(watch) = session.local::<Pages>().watch.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: |session, state, button| {
        if button != MAKE {
            return;
        }
        let field = state.choice(FILTER).and_then(|field| field.parse::<u32>().ok());
        let held = session.local::<Pages>().held.get_untracked();
        let (Some(target), Some(stamp), Some(page)) = (crate::dialog::target(session), session.stamp(), held.into_iter().find(|page| Some(page.field) == field)) else { return };
        if let Err(reason) = crate::dialog::complete(session, Commit::Nothing) {
            return crate::dialog::say(session, reason);
        }
        make(session, stamp, target, page);
    },
    commit: |_, _| Ok(Commit::Press(MAKE)),
    done: Family::no_done,
    modal: true,
};

const MAKE: FieldId = "pivot-pages.make";

/// The page of the last item first, each left of the one before it, so that they stand in the order of the items.
fn make(session: Session, stamp: Stamp, target: Target, mut page: PivotPages) {
    let Some(item) = page.items.pop() else { return };
    let batch = Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(PAGES_LABEL.into()),
        changes: vec![Change::Model(ModelChange::ShowPivotPage { at: target.active, field: page.field, item })],
    };
    session.submit_then_with_stamp(batch, move |stamp| make(session, stamp, target, page));
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_order_names_the_places_from_before_and_leaves_out_what_goes() {
        let at = Key(0, 1, 7, 1);
        let target = Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(at, at)], active: at };
        let mut state = State::new((ORDER.spec)(&target), []);
        let item = |name: &str| PivotCalculatedField { name: name.into(), formula: Some("East".into()) };
        fill(&[item("First"), item("Second"), item("Third")], &mut state);
        let sent = |state: &State| match (ORDER.commit)(state, &target) {
            Ok(Commit::Edit(batch)) => match &batch.changes[..] {
                [Change::Model(ModelChange::OrderPivotFormulas { order, .. })] => Some(order.clone()),
                _ => panic!("an order"),
            },
            Ok(Commit::Nothing) => None,
            _ => panic!("an edit"),
        };
        assert_eq!(sent(&state), None);
        assert!(!(ORDER.enabled)(&state, UP) && (ORDER.enabled)(&state, DOWN));
        press(&mut state, DOWN);
        assert_eq!(sent(&state), Some(vec![1, 0, 2]));
        state.set_choice(ITEMS, "2");
        press(&mut state, DELETE);
        assert_eq!(sent(&state), Some(vec![1, 0]));
        press(&mut state, UP);
        assert_eq!((state.choice(ITEMS), sent(&state)), (Some("0"), Some(vec![0, 1])));
    }
}
