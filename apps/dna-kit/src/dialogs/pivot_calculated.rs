//! Insert Calculated Field: value fields of a PivotTable whose formula uses the sums of other fields. Insert Calculated
//! Item: items of a field whose formula uses the field's other items. Add, Modify and Delete change the window's own list,
//! and OK sends all of it as one edit.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::pivots::ActivePivot;
use crate::{Live, Session, Watch};
use calc_skin::{ModelChange, PivotCalculatedField, PivotFacts, PivotItemFormulas, Refusal, query};
use leptos::prelude::*;

pub const CALCULATED: &str = "classic.pivot-calculated-field";
/// The entry in the Undo list.
const LABEL: &str = "Calculated Field";
pub const CALCULATED_ITEM: &str = "classic.pivot-calculated-item";
const ITEM_LABEL: &str = "Calculated Item";

const NAME: FieldId = "pivot-calculated.name";
const FORMULA: FieldId = "pivot-calculated.formula";
const ADD: FieldId = "pivot-calculated.add";
const MODIFY: FieldId = "pivot-calculated.modify";
const DELETE: FieldId = "pivot-calculated.delete";
const FIELDS: FieldId = "pivot-calculated.fields";
const INSERT: FieldId = "pivot-calculated.insert";
/// The calculated fields that the PivotTable has, and those that the window would leave. Neither list is drawn.
const HELD: FieldId = "pivot-calculated.held";
const WANTED: FieldId = "pivot-calculated.wanted";

/// The field whose items the window is for, by its place in the source.
const OF: FieldId = "pivot-calculated.of";

const EMPTY: &str = "= 0";

pub static FAMILY: Family = Family {
    id: "pivot-calculated-field",
    command: CALCULATED,
    label: "Insert Calculated Field",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        table(session).ok_or("Select a cell of a PivotTable whose records are in the workbook.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-calculated-field",
        title: "Insert Calculated Field",
        accept: "OK",
        tabs: vec![Tab {
            id: "calculated-field",
            label: "Calculated Field",
            fields: vec![
                Field::new(NAME, "&Name:", Kind::Combo(Vec::new())),
                Field::new(FORMULA, "For&mula:", Kind::Edit { max_length: 8_192 }),
                Field::new(ADD, "&Add", Kind::Button).beside(),
                Field::new(MODIFY, "&Modify", Kind::Button),
                Field::new(DELETE, "&Delete", Kind::Button),
                Field::new(FIELDS, "&Fields:", Kind::List(Vec::new(), 8)).below(),
                Field::new(INSERT, "Ins&ert Field", Kind::Button),
                Field::new(HELD, "", Kind::List(Vec::new(), 1)),
                Field::new(WANTED, "", Kind::List(Vec::new(), 1)),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some(facts) = table(session) else { return Live::Loading };
        fill(&facts, state);
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: usable,
    shown: |state, field| match field {
        HELD | WANTED => false,
        ADD => named(state).is_none(),
        MODIFY => named(state).is_some(),
        _ => true,
    },
    changed: follow,
    press,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

pub static ITEM: Family = Family {
    id: "pivot-calculated-item",
    command: CALCULATED_ITEM,
    label: "Insert Calculated Item",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        table(session).ok_or("Select a cell of a PivotTable whose records are in the workbook.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-calculated-item",
        title: "Insert Calculated Item",
        accept: "OK",
        tabs: vec![Tab {
            id: "calculated-item",
            label: "Calculated Item",
            fields: vec![
                Field::new(NAME, "&Name:", Kind::Combo(Vec::new())),
                Field::new(FORMULA, "For&mula:", Kind::Edit { max_length: 8_192 }),
                Field::new(ADD, "&Add", Kind::Button).beside(),
                Field::new(MODIFY, "&Modify", Kind::Button),
                Field::new(DELETE, "&Delete", Kind::Button),
                Field::new(FIELDS, "&Items:", Kind::List(Vec::new(), 8)).below(),
                Field::new(INSERT, "Inser&t Item", Kind::Button),
                Field::new(HELD, "", Kind::List(Vec::new(), 1)),
                Field::new(WANTED, "", Kind::List(Vec::new(), 1)),
                Field::new(OF, "", Kind::Edit { max_length: 16 }),
            ],
        }],
    },
    begin: |session, target| {
        session.local::<Reading>().0.set(Some(session.watch(query::PivotItemFormulasAt { at: target.active })));
    },
    poll: |session, target, state| {
        let Some(watch) = session.local::<Reading>().0.get() else { return Live::Loading };
        match session.read(watch) {
            Live::Ready(answer) if answer.stamp.model == target.revision => match answer.body {
                Some(held) if held.field.is_some() => {
                    fill_items(&held, state);
                    Live::Ready(())
                }
                _ => Live::Refused(Refusal::Invalid { reason: "Select the label of an item in the rows or the columns of the PivotTable.".into() }),
            },
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    },
    end: |session| {
        if let Some(watch) = session.local::<Reading>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    shown: |state, field| field != OF && (FAMILY.shown)(state, field),
    commit: |state, target| {
        let field = state.text(OF).parse().map_err(|_| "The window has no field.")?;
        let items = asked(state);
        if items.is_empty() {
            return Ok(Commit::Nothing);
        }
        Ok(Commit::Edit(target.batch(ITEM_LABEL, ModelChange::CalculatePivotItems { at: target.active, field, items })))
    },
    enabled: usable,
    changed: follow,
    press,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PivotItemFormulasAt>>>);

fn fill_items(held: &PivotItemFormulas, state: &mut State) {
    let formulas = held.items.iter().filter_map(|item| Some(Choice::new(&item.name, format!("={}", item.formula.as_ref()?)))).collect();
    begin_with(state, "Formula", held.items.iter().map(|item| item.name.as_str()).collect(), formulas);
    state.set_text(OF, held.field.unwrap_or_default().to_string());
    state.settle();
}

fn table(session: Session) -> Option<std::sync::Arc<PivotFacts>> {
    session.local::<ActivePivot>().0.get().filter(|facts| facts.fixed.is_none())
}

fn fill(facts: &PivotFacts, state: &mut State) {
    let held = facts.fields.iter().filter_map(|field| Some(Choice::new(field.source_name(), format!("={}", field.formula.as_ref()?)))).collect();
    begin_with(state, "Field", facts.fields.iter().map(|field| field.source_name()).collect(), held);
    state.settle();
}

/// `names` are those that a formula can use, and `held` the calculated ones with their formulas. A new one is called `free`
/// with the first free number.
fn begin_with(state: &mut State, free: &str, names: Vec<&str>, held: Vec<Choice>) {
    let free = (1..).map(|number| format!("{free}{number}")).find(|name| !names.iter().any(|taken| same(taken, name))).unwrap_or_default();
    state.set_choices(NAME, held.iter().map(|field| Choice::new(&field.value, &field.value)).collect());
    state.set_choices(HELD, held.clone());
    state.set_choices(WANTED, held);
    state.set_choices(FIELDS, Choice::plain(&names));
    state.set_text(NAME, free);
    state.set_text(FORMULA, EMPTY);
}

fn usable(state: &State, field: FieldId) -> bool {
    match field {
        DELETE => named(state).is_some(),
        INSERT => state.choice(FIELDS).is_some(),
        _ => true,
    }
}

/// The name of a calculated field or item brings its formula.
fn follow(state: &mut State, field: FieldId) {
    if let Some(formula) = (field == NAME).then(|| named(state).map(|field| field.label.clone())).flatten() {
        state.set_text(FORMULA, formula);
    }
}

fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The calculated field whose name is in the window.
fn named(state: &State) -> Option<&Choice> {
    let name = state.text(NAME);
    state.list_choices(WANTED).iter().find(|field| same(&field.value, name))
}

fn want(state: &mut State, wanted: Vec<Choice>) {
    state.set_choices(NAME, wanted.iter().map(|field| Choice::new(&field.value, &field.value)).collect());
    state.set_choices(WANTED, wanted);
}

/// Puts the name and the formula of the window in its list.
fn keep(state: &mut State) {
    let name = named(state).map_or_else(|| state.text(NAME).to_owned(), |field| field.value.clone());
    let formula = state.text(FORMULA).to_owned();
    let mut wanted = state.list_choices(WANTED).to_vec();
    match wanted.iter_mut().find(|field| field.value == name) {
        Some(field) => field.label = formula,
        None => wanted.push(Choice::new(name, formula)),
    }
    want(state, wanted);
}

fn press(state: &mut State, button: FieldId) {
    match button {
        ADD | MODIFY if state.text(NAME).is_empty() => state.message = Some("Enter a name.".into()),
        ADD | MODIFY => keep(state),
        DELETE => {
            let Some(name) = named(state).map(|field| field.value.clone()) else { return };
            let wanted = state.list_choices(WANTED).iter().filter(|field| field.value != name).cloned().collect();
            want(state, wanted);
            state.set_text(NAME, "");
            state.set_text(FORMULA, EMPTY);
        }
        INSERT => {
            let Some(field) = state.choice(FIELDS).map(in_formula) else { return };
            let formula = state.text(FORMULA);
            // The zero that the window starts with gives way.
            let formula = if formula.trim() == EMPTY { "=" } else { formula };
            state.set_text(FORMULA, format!("{formula}{field}"));
        }
        _ => {}
    }
}

/// A field's name as a formula writes it.
fn in_formula(name: &str) -> String {
    let plain = name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if plain { name.into() } else { format!("'{}'", name.replace('\'', "''")) }
}

/// The window's list against the fields that the PivotTable has: the new and changed ones, then those to delete.
fn changes(state: &State) -> Vec<PivotCalculatedField> {
    let (held, wanted) = (state.list_choices(HELD), state.list_choices(WANTED));
    let changed = wanted.iter().filter(|field| !held.contains(field))
        .map(|field| PivotCalculatedField { name: field.value.clone(), formula: Some(field.label.clone()) });
    let gone = held.iter().filter(|field| !wanted.iter().any(|other| same(&other.value, &field.value)))
        .map(|field| PivotCalculatedField { name: field.value.clone(), formula: None });
    changed.chain(gone).collect()
}

/// What OK asks for. It also adds what the window holds, unless one was deleted last.
fn asked(state: &State) -> Vec<PivotCalculatedField> {
    let mut state = state.clone();
    if !state.text(NAME).is_empty() {
        keep(&mut state);
    }
    changes(&state)
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let fields = asked(state);
    if fields.is_empty() {
        return Ok(Commit::Nothing);
    }
    Ok(Commit::Edit(target.batch(LABEL, ModelChange::CalculatePivotFields { at: target.active, fields })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, PivotArrangement, PivotFieldFacts, PivotSettings, Revision, WorkbookId};

    fn target() -> Target {
        Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), areas: vec![Area(Key(0, 1, 7, 1), Key(0, 1, 7, 1))], active: Key(0, 1, 7, 1) }
    }

    fn opened() -> State {
        let field = |name: &str, formula: Option<&str>| PivotFieldFacts {
            name: name.into(), source: None, formula: formula.map(str::to_owned), numeric: true, filtered: false, settings: Default::default(),
        };
        let facts = PivotFacts {
            name: "PivotTable1".into(), area: target().areas[0], source: None, style: None, options: Vec::new(), settings: PivotSettings::default(), fixed: None,
            fields: vec![field("Amount", None), field("Net Cost", None), field("Field1", Some("Amount*2"))],
            arrangement: PivotArrangement { rows: Vec::new(), columns: Vec::new(), filters: Vec::new(), values: Vec::new() },
        };
        let mut state = State::new((FAMILY.spec)(&target()), []);
        fill(&facts, &mut state);
        state
    }

    fn sent(state: &State) -> Vec<(String, Option<String>)> {
        match commit(state, &target()) {
            Ok(Commit::Edit(batch)) => match &batch.changes[..] {
                [Change::Model(ModelChange::CalculatePivotFields { fields, .. })] => fields.iter().map(|field| (field.name.clone(), field.formula.clone())).collect(),
                _ => panic!("calculated fields"),
            },
            Ok(_) => Vec::new(),
            Err(why) => panic!("{why}"),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_window_adds_changes_and_deletes_in_one_edit() {
        let mut state = opened();
        assert_eq!((state.text(NAME), state.text(FORMULA)), ("Field2", "= 0"));
        assert_eq!(sent(&state), [("Field2".into(), Some("= 0".into()))]);
        state.set_text(NAME, "Margin");
        for field in ["Amount", "Net Cost"] {
            state.set_choice(FIELDS, field);
            press(&mut state, INSERT);
            if field == "Amount" {
                let formula = format!("{}-", state.text(FORMULA));
                state.set_text(FORMULA, formula);
            }
        }
        assert_eq!(state.text(FORMULA), "=Amount-'Net Cost'");
        press(&mut state, ADD);
        assert!((FAMILY.shown)(&state, MODIFY) && !(FAMILY.shown)(&state, ADD));
        // The name of a field that is there brings its formula, and Delete takes the field away.
        state.set_text(NAME, "field1");
        (FAMILY.changed)(&mut state, NAME);
        assert_eq!(state.text(FORMULA), "=Amount*2");
        let mut other = state.clone();
        press(&mut state, DELETE);
        assert_eq!(sent(&state), [("Margin".into(), Some("=Amount-'Net Cost'".into())), ("Field1".into(), None)]);
        other.set_text(FORMULA, "=Amount*3");
        assert_eq!(sent(&other), [("Field1".into(), Some("=Amount*3".into())), ("Margin".into(), Some("=Amount-'Net Cost'".into()))]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_window_for_items_sends_the_field_with_them() {
        let item = |name: &str, formula: Option<&str>| PivotCalculatedField { name: name.into(), formula: formula.map(str::to_owned) };
        let held = PivotItemFormulas { field: Some(4), items: vec![item("East", None), item("Far West", None), item("Both", Some("East+'Far West'"))], order: Vec::new() };
        let mut state = State::new((ITEM.spec)(&target()), []);
        fill_items(&held, &mut state);
        assert_eq!((state.text(NAME), state.text(FORMULA)), ("Formula1", "= 0"));
        assert!((ITEM.shown)(&state, INSERT) && !(ITEM.shown)(&state, OF));
        state.set_choice(FIELDS, "Far West");
        press(&mut state, INSERT);
        let sent = |state: &State| match (ITEM.commit)(state, &target()) {
            Ok(Commit::Edit(batch)) => match &batch.changes[..] {
                [Change::Model(ModelChange::CalculatePivotItems { field, items, .. })] => (*field, items.clone()),
                _ => panic!("calculated items"),
            },
            _ => panic!("an edit"),
        };
        assert_eq!(sent(&state), (4, vec![item("Formula1", Some("='Far West'"))]));
        state.set_text(NAME, "Both");
        follow(&mut state, NAME);
        assert_eq!(state.text(FORMULA), "=East+'Far West'");
        press(&mut state, DELETE);
        assert_eq!(sent(&state), (4, vec![item("Both", None)]));
    }
}
