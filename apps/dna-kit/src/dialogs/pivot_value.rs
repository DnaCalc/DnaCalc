//! Value Field Settings of a PivotTable: a value field's name and how it sums up its records. The names are those of
//! Microsoft's page "Summarize values in a PivotTable". Its tab Show Values As and its number format are not offered.

use crate::dialog::piece::about;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::pivots::{ActivePivot, SUMMARIES, automatic_caption};
use crate::{Live, Session};
use calc_skin::{ModelChange, PivotFacts, PivotSummary};
use leptos::prelude::*;

pub const VALUE: &str = "classic.pivot-value-settings";

const SOURCE: FieldId = "pivot-value.source";
const NAME: FieldId = "pivot-value.name";
const SUMMARY: FieldId = "pivot-value.summary";
/// Never drawn: the PivotTable as it was when the window opened, and the place of the value field.
const HELD: FieldId = "pivot-value.held";

/// The value field the window works for, by its place among the values.
#[derive(Clone, Copy, Default)]
pub struct OpenValue(pub RwSignal<Option<usize>>);

pub static FAMILY: Family = Family {
    id: "pivot-value",
    command: VALUE,
    label: "Value Field Settings",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        chosen(session).ok_or("Choose this in the menu of a value field, in the PivotTable Fields pane.")?;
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
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some((facts, at)) = chosen(session) else { return Live::Loading };
        let value = &facts.arrangement.values[at];
        let automatic = automatic_caption(&facts, value.summary, value.field);
        state.set_text(NAME, if value.caption.is_empty() { automatic } else { value.caption.clone() });
        state.set_choice(SUMMARY, id(value.summary));
        state.set_text(HELD, serde_json::to_string(&(facts, at)).unwrap_or_default());
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |_, _| true,
    shown: |_, field| field != HELD,
    // A name that is Excel's own follows the way the field sums up.
    changed: |state, field| {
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
        let taken = facts.fields.iter().map(|field| &field.name)
            .chain(facts.arrangement.values.iter().enumerate().filter(|(other, _)| *other != at).map(|(_, value)| &value.caption))
            .any(|other| other.to_lowercase() == name.to_lowercase());
        if name.is_empty() || taken {
            return Err(if taken { "PivotTable field name already exists." } else { "Type a name for the field." }.into());
        }
        let mut arrangement = facts.arrangement.clone();
        let value = &mut arrangement.values[at];
        value.summary = summary;
        value.caption = if name == automatic_caption(&facts, summary, value.field) { String::new() } else { name.to_owned() };
        Ok(Commit::Edit(target.batch("Value Field Settings", ModelChange::ArrangePivot { at: facts.area.0, arrangement })))
    },
    done: Family::no_done,
    modal: true,
};

/// The field of the source whose values it sums up.
static ABOUT: Own = Own::drawn(|session| {
    let name = chosen(session).and_then(|(facts, at)| {
        facts.fields.get(facts.arrangement.values[at].field as usize).map(|field| field.name.clone())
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
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), fixed: None,
            fields: ["Region", "Amount"].map(|name| PivotFieldFacts { name: name.into(), numeric: name == "Amount", filtered: false }).to_vec(),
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
                [Change::Model(ModelChange::ArrangePivot { arrangement, .. })] => Ok(arrangement.values[0].clone()),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        let average = PivotValue { held: Some(0), field: 1, summary: PivotSummary::Average, caption: String::new() };
        assert_eq!(asked(&state), Ok(average.clone()));
        // A name of the person's own stays.
        state.set_text(NAME, "Typical");
        state.set_choice(SUMMARY, "max");
        (FAMILY.changed)(&mut state, SUMMARY);
        assert_eq!(asked(&state), Ok(PivotValue { summary: PivotSummary::Max, caption: "Typical".into(), ..average }));
        state.set_text(NAME, "amount");
        assert_eq!(asked(&state), Err::<_, String>("PivotTable field name already exists.".into()));
    }
}
