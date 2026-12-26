//! Value Field Settings of a PivotTable: a value field's name, how it sums up its records and what its totals are shown
//! as. The names are those of Microsoft's pages "Summarize values in a PivotTable" and "Show different calculations in
//! PivotTable value fields". Excel opens Format Cells from a button Number Format; here its Number tab is a tab of the
//! window, so that one OK takes everything.

use crate::dialog::piece::about;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target, Value};
use super::format_cells;
use super::number_format::Choices;
use crate::pivots::{ActivePivot, SUMMARIES, automatic_caption};
use crate::{Live, Session, Watch};
use calc_skin::{
    ModelChange, PivotBase, PivotBaseField, PivotCalculation, PivotEdit, PivotFacts, PivotShown, PivotSummary, PivotValueFacts, Refusal, query,
};
use leptos::prelude::*;

/// The tab Show Values As.
pub const SHOW_TAB: &str = "show";
/// The tab with the number format.
pub const NUMBER_TAB: &str = "number";
pub const VALUE: &str = "classic.pivot-value-settings";

const SOURCE: FieldId = "pivot-value.source";
const NAME: FieldId = "pivot-value.name";
const SUMMARY: FieldId = "pivot-value.summary";
const SHOWN: FieldId = "pivot-value.shown";
const BASE_FIELD: FieldId = "pivot-value.base-field";
const BASE_ITEM: FieldId = "pivot-value.base-item";
/// Never drawn: the PivotTable as it was when the window opened, and the place of the value field.
const HELD: FieldId = "pivot-value.held";
/// Never drawn: Show Values As when the window opened, and the fields that can be a base.
const BASES: FieldId = "pivot-value.bases";

/// Each calculation with its id here and its name.
pub const CALCULATIONS: [(PivotCalculation, &str, &str); 15] = [
    (PivotCalculation::None, "none", "No Calculation"),
    (PivotCalculation::PercentOfTotal, "percent-of-total", "% of Grand Total"),
    (PivotCalculation::PercentOfColumn, "percent-of-column", "% of Column Total"),
    (PivotCalculation::PercentOfRow, "percent-of-row", "% of Row Total"),
    (PivotCalculation::PercentOf, "percent-of", "% Of"),
    (PivotCalculation::PercentOfParentRow, "percent-of-parent-row", "% of Parent Row Total"),
    (PivotCalculation::PercentOfParentColumn, "percent-of-parent-column", "% of Parent Column Total"),
    (PivotCalculation::PercentOfParent, "percent-of-parent", "% of Parent Total"),
    (PivotCalculation::Difference, "difference", "Difference From"),
    (PivotCalculation::PercentDifference, "percent-difference", "% Difference From"),
    (PivotCalculation::RunningTotal, "running-total", "Running Total In"),
    (PivotCalculation::PercentOfRunningTotal, "percent-of-running-total", "% Running Total In"),
    (PivotCalculation::RankAscending, "rank-ascending", "Rank Smallest to Largest"),
    (PivotCalculation::RankDescending, "rank-descending", "Rank Largest to Smallest"),
    (PivotCalculation::Index, "index", "Index"),
];
const PREVIOUS: &str = "previous";
const NEXT: &str = "next";

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PivotValueAt>>>, RwSignal<Option<Watch<query::CellFormatFor>>>);

/// The value field the window works for, by its place among the values.
#[derive(Clone, Copy, Default)]
pub struct OpenValue(pub RwSignal<Option<usize>>);

/// The calculation that the window starts with in place of the field's own, for the menu's entries that need a base.
#[derive(Clone, Copy, Default)]
pub struct OpenShown(pub RwSignal<Option<PivotCalculation>>);

pub static FAMILY: Family = Family {
    id: "pivot-value",
    command: VALUE,
    label: "Value Field Settings",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        chosen(session).ok_or("Select a value of a PivotTable, or choose this in the menu of a value field in the PivotTable Fields pane.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-value",
        title: "Value Field Settings",
        accept: "OK",
        tabs: vec![Tab {
            id: "summarize",
            label: "Summarize Values By",
            fields: vec![
                Field::new(SOURCE, "", Kind::Own(&ABOUT)),
                Field::new(NAME, "&Custom Name:", Kind::Edit { max_length: 255 }),
                Field::new(SUMMARY, "&Summarize value field by", Kind::List(
                    SUMMARIES.iter().map(|(_, id, label)| Choice::new(*id, *label)).collect(), 6)),
                Field::new(HELD, "", Kind::Edit { max_length: 0 }),
            ],
        }, Tab {
            id: SHOW_TAB,
            label: "Show Values As",
            fields: vec![
                Field::new(SHOWN, "Show v&alues as", Kind::DropDown(
                    CALCULATIONS.iter().map(|(_, id, label)| Choice::new(*id, *label)).collect())),
                Field::new(BASE_FIELD, "Base &field:", Kind::List(Vec::new(), 6)),
                Field::new(BASE_ITEM, "Base &item:", Kind::List(Vec::new(), 6)).beside(),
                Field::new(BASES, "", Kind::Edit { max_length: 0 }),
            ],
        }, Tab { id: NUMBER_TAB, label: "Number Format", ..format_cells::number_tab() }],
    },
    begin: |session, target| {
        if let Some((_, at)) = chosen(session) {
            let watch = session.watch(query::PivotValueAt { at: target.active, value: at as u32 });
            let format = session.watch(query::CellFormatFor { areas: vec![calc_skin::grid::Area(target.active, target.active)], active: target.active });
            let reading = session.local::<Reading>();
            reading.0.set(Some(watch));
            reading.1.set(Some(format));
        }
    },
    poll: |session, target, state| {
        let Some((facts, at)) = chosen(session) else { return Live::Loading };
        let Some(watch) = session.local::<Reading>().0.get() else { return Live::Loading };
        let shown = match session.read(watch) {
            Live::Ready(answer) if answer.stamp.model == target.revision => match answer.body {
                Some(shown) => shown,
                None => return Live::Refused(Refusal::Invalid { reason: "Select a value of a PivotTable.".into() }),
            },
            Live::Refused(reason) => return Live::Refused(reason),
            _ => return Live::Loading,
        };
        // The codes that the workbook has made, and the active cell's text for the sample.
        let Some(format) = session.local::<Reading>().1.get() else { return Live::Loading };
        match session.read(format) {
            Live::Ready(answer) if answer.stamp.model == target.revision => {
                state.set("meta.custom-formats", Value::Text(answer.body.custom_formats.join("\n")));
                state.set("meta.sample", Value::Text(answer.body.sample_text.clone()));
            }
            Live::Refused(reason) => return Live::Refused(reason),
            _ => return Live::Loading,
        }
        format_cells::show_number(state, &Choices::of(&shown.number_format), Some(&shown.number_format));
        let value = &facts.arrangement.values[at];
        let automatic = automatic_caption(&facts, value.summary, value.field);
        state.set_text(NAME, if value.caption.is_empty() { automatic } else { value.caption.clone() });
        state.set_choice(SUMMARY, id(value.summary));
        state.set_text(HELD, serde_json::to_string(&(facts, at)).unwrap_or_default());
        show(state, &shown);
        state.settle();
        if let Some(asked) = session.local::<OpenShown>().0.get_untracked() {
            state.set_choice(SHOWN, CALCULATIONS.iter().find(|(own, ..)| *own == asked).map(|(_, id, _)| *id).unwrap_or_default());
        }
        Live::Ready(())
    },
    end: |session| {
        session.local::<OpenShown>().0.set(None);
        let reading = session.local::<Reading>();
        if let Some(watch) = reading.0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
        if let Some(watch) = reading.1.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: |state, field| match field {
        BASE_FIELD => calculation(state).has_base_field(),
        BASE_ITEM => calculation(state).has_base_item(),
        _ => true,
    },
    shown: |state, field| field != HELD && field != BASES && format_cells::shown(state, field),
    // A name that is Excel's own follows the way the field sums up, and the base items are those of the base field.
    changed: |state, field| {
        if field.starts_with("number.") {
            return format_cells::changed(state, field);
        }
        if field == BASE_FIELD {
            let Some(shown) = bases(state) else { return };
            let base = shown.bases.iter().find(|base| Some(base.field.to_string().as_str()) == state.choice(BASE_FIELD));
            state.set_choices(BASE_ITEM, base.map(items).unwrap_or_default());
            state.set_choice(BASE_ITEM, PREVIOUS);
        }
        if field != SUMMARY {
            return;
        }
        let Some(((facts, at), summary)) = held(state).zip(summary(state)) else { return };
        let field = facts.arrangement.values[at].field;
        if SUMMARIES.iter().any(|(other, ..)| automatic_caption(&facts, *other, field) == state.text(NAME)) {
            state.set_text(NAME, automatic_caption(&facts, summary, field));
        }
    },
    press: Family::unlinked,
    act: Family::no_act,
    commit: |state, target| {
        let ((facts, at), summary) = held(state).zip(summary(state)).ok_or("Choose how to summarize the values.")?;
        let name = state.text(NAME).trim();
        // Excel refuses the name of a field of the source, whatever its case.
        let taken = facts.fields.iter().flat_map(|field| [field.name.as_str(), field.source_name()])
            .chain(facts.arrangement.values.iter().enumerate().filter(|(other, _)| *other != at).map(|(_, value)| value.caption.as_str()))
            .any(|other| other.to_lowercase() == name.to_lowercase());
        if name.is_empty() || taken {
            return Err(if taken { "PivotTable field name already exists." } else { "Type a name for the field." }.into());
        }
        let next = shown(state)?;
        let code = state.changed("number.code").then(|| state.text("number.code").to_owned());
        if code.as_ref().is_some_and(String::is_empty) {
            return Err("Enter a number format code in the Type box.".into());
        }
        let change = PivotEdit::Value {
            value: at as u32,
            summary: Some(summary),
            caption: Some(name.to_owned()),
            // What stays is not sent again.
            shown: Some(next).filter(|next| bases(state).is_none_or(|held| held.shown != *next)),
            number_format: code,
        };
        Ok(Commit::Edit(target.batch("Value Field Settings", ModelChange::ChangePivot { at: facts.area.0, change })))
    },
    done: Family::no_done,
    modal: true,
};

/// The field of the source whose values it sums up.
static ABOUT: Own = Own::drawn(|session| {
    let name = chosen(session).and_then(|(facts, at)| {
        facts.fields.get(facts.arrangement.values[at].field as usize).map(|field| field.source_name().to_owned())
    });
    about("Source Name:", &name.unwrap_or_default(), "pivot-value-source")
});

fn chosen(session: Session) -> Option<(PivotFacts, usize)> {
    let facts = session.local::<ActivePivot>().0.get()?;
    let at = session.local::<OpenValue>().0.get()?;
    (at < facts.arrangement.values.len() && facts.fixed.is_none()).then(|| ((*facts).clone(), at))
}

fn held(state: &State) -> Option<(PivotFacts, usize)> {
    serde_json::from_str(state.text(HELD)).ok()
}

fn bases(state: &State) -> Option<PivotValueFacts> {
    serde_json::from_str(state.text(BASES)).ok()
}

fn calculation(state: &State) -> PivotCalculation {
    CALCULATIONS.iter().find(|(_, id, _)| state.choice(SHOWN) == Some(id)).map(|(own, ..)| *own).unwrap_or_default()
}

fn items(base: &PivotBaseField) -> Vec<Choice> {
    let mut choices = vec![Choice::new(PREVIOUS, "(previous)"), Choice::new(NEXT, "(next)")];
    choices.extend(base.items.iter().map(|(item, label)| Choice::new(item.to_string(), label.clone())));
    choices
}

/// Fills the tab Show Values As.
fn show(state: &mut State, facts: &PivotValueFacts) {
    let PivotShown { calculation, field, item } = facts.shown;
    state.set_text(BASES, serde_json::to_string(facts).unwrap_or_default());
    state.set_choice(SHOWN, CALCULATIONS.iter().find(|(own, ..)| *own == calculation).map(|(_, id, _)| *id).unwrap_or_default());
    state.set_choices(BASE_FIELD, facts.bases.iter().map(|base| Choice::new(base.field.to_string(), base.name.clone())).collect());
    let base = facts.bases.iter().find(|base| Some(base.field) == field).or(facts.bases.first());
    let Some(base) = base else { return };
    state.set_choice(BASE_FIELD, base.field.to_string());
    state.set_choices(BASE_ITEM, items(base));
    state.set_choice(BASE_ITEM, match item {
        Some(PivotBase::Item(item)) => item.to_string(),
        Some(PivotBase::Next) => NEXT.into(),
        _ => PREVIOUS.into(),
    });
}

/// Show Values As as the tab asks for it.
fn shown(state: &State) -> Result<PivotShown, String> {
    let calculation = calculation(state);
    let number = |id: FieldId| state.choice(id).and_then(|value| value.parse::<u32>().ok());
    let field = calculation.has_base_field()
        .then(|| number(BASE_FIELD).ok_or("Put a field in the rows or columns first, and choose it as the base field."))
        .transpose()?;
    let item = calculation.has_base_item().then(|| match state.choice(BASE_ITEM) {
        Some(PREVIOUS) => Ok(PivotBase::Previous),
        Some(NEXT) => Ok(PivotBase::Next),
        _ => number(BASE_ITEM).map(PivotBase::Item).ok_or("Choose a base item."),
    }).transpose()?;
    Ok(PivotShown { calculation, field, item })
}

fn id(summary: PivotSummary) -> &'static str {
    SUMMARIES.iter().find(|(own, ..)| *own == summary).map(|(_, id, _)| *id).unwrap_or_default()
}

fn summary(state: &State) -> Option<PivotSummary> {
    let chosen = state.choice(SUMMARY)?;
    SUMMARIES.iter().find(|(_, id, _)| *id == chosen).map(|(summary, ..)| *summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, PivotArrangement, PivotFieldFacts, PivotPlace, PivotValue, Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_value_fields_own_name_follows_its_summary() {
        let facts = PivotFacts {
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), settings: Default::default(), fixed: None,
            fields: ["Region", "Amount"].map(|name| PivotFieldFacts { name: name.into(), numeric: name == "Amount", filtered: false, source: None, formula: None, settings: Default::default() }).to_vec(),
            arrangement: PivotArrangement {
                rows: vec![PivotPlace::Field(0)],
                values: vec![PivotValue { held: Some(0), field: 1, summary: PivotSummary::Sum, caption: "Sum of Amount".into() }],
                ..Default::default()
            },
        };
        let target = Target {
            workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 4, 1), Key(0, 1, 4, 1))], active: Key(0, 1, 4, 1),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        state.set_text(HELD, serde_json::to_string(&(facts, 0usize)).unwrap());
        state.set_text(NAME, "Sum of Amount");
        state.set_choice(SUMMARY, "average");
        (FAMILY.changed)(&mut state, SUMMARY);
        assert_eq!(state.text(NAME), "Average of Amount");
        let asked = |state: &State| match (FAMILY.commit)(state, &target)? {
            Commit::Edit(batch) => match &batch.changes[..] {
                [Change::Model(ModelChange::ChangePivot { at: Key(0, 1, 3, 1), change })] => Ok(change.clone()),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        let wanted = |summary, caption: &str, shown| PivotEdit::Value { value: 0, summary: Some(summary), caption: Some(caption.into()), shown, number_format: None };
        let plain = Some(PivotShown::default());
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Average, "Average of Amount", plain)));
        // A name of the person's own stays.
        state.set_text(NAME, "Typical");
        state.set_choice(SUMMARY, "max");
        (FAMILY.changed)(&mut state, SUMMARY);
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Max, "Typical", plain)));
        // Show Values As: what stays is not sent, a calculation takes its base field, and its items follow that field.
        let held = PivotShown { calculation: PivotCalculation::RunningTotal, field: Some(0), item: None };
        let base = |field, name: &str, items: &[&str]| PivotBaseField {
            field, name: name.into(), items: (0..).zip(items).map(|(at, item)| (at, item.to_string())).collect(),
        };
        show(&mut state, &PivotValueFacts { shown: held, bases: vec![base(0, "Region", &["East", "West"]), base(2, "Quarter", &["Q1"])], number_format: String::new() });
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Max, "Typical", None)));
        state.set_choice(SHOWN, "difference");
        state.set_choice(BASE_ITEM, "1");
        let difference = |field, item| Some(PivotShown { calculation: PivotCalculation::Difference, field: Some(field), item: Some(item) });
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Max, "Typical", difference(0, PivotBase::Item(1)))));
        state.set_choice(BASE_FIELD, "2");
        (FAMILY.changed)(&mut state, BASE_FIELD);
        assert_eq!(state.list_choices(BASE_ITEM).iter().map(|choice| choice.label.as_str()).collect::<Vec<_>>(), ["(previous)", "(next)", "Q1"]);
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Max, "Typical", difference(2, PivotBase::Previous))));
        state.set_choice(SHOWN, "none");
        assert_eq!(asked(&state), Ok(wanted(PivotSummary::Max, "Typical", plain)));
        // The number format goes along when it is another one.
        state.set_choice("number.category", "Percentage");
        (FAMILY.changed)(&mut state, "number.category");
        assert!(matches!(asked(&state), Ok(PivotEdit::Value { number_format: Some(code), .. }) if code == "0.00%"));
        state.set_text(NAME, "amount");
        assert_eq!(asked(&state), Err::<_, String>("PivotTable field name already exists.".into()));
    }
}
