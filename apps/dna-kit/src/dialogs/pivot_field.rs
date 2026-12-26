//! Field Settings of a PivotTable's row or column field: its name, its subtotals and how its items are laid out. The
//! names are those of Microsoft's pages "Subtotal and total fields in a PivotTable report" and "Design the layout and
//! format of a PivotTable". Page breaks after each item and new items in a manual filter are not offered: neither
//! printing nor the filter follows them.

use crate::dialog::piece::about;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::pivots::ActivePivot;
use crate::{Live, Session};
use calc_skin::{ModelChange, PivotEdit, PivotFacts, PivotFieldSettings, PivotFieldSubtotals, PivotForm, PivotSummary};
use leptos::prelude::*;

pub const FIELD: &str = "classic.pivot-field-settings";

const SOURCE: FieldId = "pivot-field.source";
const NAME: FieldId = "pivot-field.name";
const SUBTOTALS: FieldId = "pivot-field.subtotals";
const FORM: FieldId = "pivot-field.form";
const COMPACT: FieldId = "pivot-field.compact";
const TOP: FieldId = "pivot-field.top";
const REPEAT: FieldId = "pivot-field.repeat";
const BLANK: FieldId = "pivot-field.blank";
const EMPTY: FieldId = "pivot-field.empty";
/// Never drawn: the PivotTable as it was when the window opened, and the field.
const HELD: FieldId = "pivot-field.held";

const FUNCTIONS: [(PivotSummary, FieldId, &str); 11] = [
    (PivotSummary::Sum, "pivot-field.sum", "&Sum"),
    (PivotSummary::Count, "pivot-field.count", "&Count"),
    (PivotSummary::Average, "pivot-field.average", "A&verage"),
    (PivotSummary::Max, "pivot-field.max", "Ma&x"),
    (PivotSummary::Min, "pivot-field.min", "M&in"),
    (PivotSummary::Product, "pivot-field.product", "&Product"),
    (PivotSummary::CountNumbers, "pivot-field.count-numbers", "Count Num&bers"),
    (PivotSummary::StdDev, "pivot-field.stddev", "StdDev"),
    (PivotSummary::StdDevP, "pivot-field.stddevp", "StdDevp"),
    (PivotSummary::Var, "pivot-field.var", "Var"),
    (PivotSummary::VarP, "pivot-field.varp", "Varp"),
];

/// The field the window works for, by its place in the source.
#[derive(Clone, Copy, Default)]
pub struct OpenField(pub RwSignal<Option<u32>>);

pub static FAMILY: Family = Family {
    id: "pivot-field",
    command: FIELD,
    label: "PivotTable Field Settings",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        chosen(session).ok_or("Select a label of a PivotTable's rows or columns.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-field",
        title: "Field Settings",
        accept: "OK",
        tabs: vec![Tab {
            id: "subtotals",
            label: "Subtotals && Filters",
            fields: [
                Field::new(SOURCE, "", Kind::Own(&ABOUT)),
                Field::new(NAME, "Custom Na&me:", Kind::Edit { max_length: 255 }),
                Field::new(SUBTOTALS, "Subtotals", Kind::Options(vec![
                    Choice::new("automatic", "&Automatic"), Choice::new("none", "N&one"), Choice::new("custom", "C&ustom"),
                ])),
            ].into_iter().chain(FUNCTIONS.iter().enumerate().map(|(at, (_, id, label))| {
                let field = Field::new(id, label, Kind::Check).in_group("Select one or more functions");
                if at == 6 { field.beside() } else { field }
            })).chain([Field::new(HELD, "", Kind::Edit { max_length: 0 })]).collect(),
        }, Tab {
            id: "layout",
            label: "Layout && Print",
            fields: vec![
                Field::new(FORM, "Layout", Kind::Options(vec![
                    Choice::new("outline", "&Show item labels in outline form"),
                    Choice::new("tabular", "Show &item labels in tabular form"),
                ])),
                Field::new(COMPACT, "&Display labels from the next field in the same column (compact form)", Kind::Check).in_group("Outline form"),
                Field::new(TOP, "Display subtotals at the top of each &group", Kind::Check).in_group("Outline form"),
                Field::new(REPEAT, "&Repeat item labels", Kind::Check).in_group("Items"),
                Field::new(BLANK, "Insert &blank line after each item label", Kind::Check).in_group("Items"),
                Field::new(EMPTY, "Sho&w items with no data", Kind::Check).in_group("Items"),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some((facts, field)) = chosen(session) else { return Live::Loading };
        fill(state, &facts.fields[field as usize].settings);
        state.set_text(HELD, serde_json::to_string(&(facts, field)).unwrap_or_default());
        state.settle();
        Live::Ready(())
    },
    end: |_| {},
    enabled: |state, field| match field {
        COMPACT | TOP => state.choice(FORM) == Some("outline"),
        _ => FUNCTIONS.iter().all(|(_, id, _)| *id != field) || state.choice(SUBTOTALS) == Some("custom"),
    },
    shown: |_, field| field != HELD,
    changed: |_, _| {},
    press: Family::unlinked,
    act: Family::no_act,
    commit: |state, target| {
        let (facts, field) = serde_json::from_str::<(PivotFacts, u32)>(state.text(HELD)).map_err(|_| "Select a label of the PivotTable.")?;
        let settings = asked(state)?;
        let taken = facts.fields.iter().enumerate().filter(|(other, _)| *other != field as usize)
            .flat_map(|(_, other)| [other.name.as_str(), other.source_name()])
            .chain(facts.arrangement.values.iter().map(|value| value.caption.as_str()))
            .any(|other| other.to_lowercase() == settings.caption.to_lowercase());
        if taken {
            return Err("PivotTable field name already exists.".into());
        }
        let change = PivotEdit::Field { field, settings };
        Ok(Commit::Edit(target.batch("Field Settings", ModelChange::ChangePivot { at: facts.area.0, change })))
    },
    done: Family::no_done,
    modal: true,
};

static ABOUT: Own = Own::drawn(|session| {
    let name = chosen(session).map(|(facts, field)| facts.fields[field as usize].source_name().to_owned());
    about("Source Name:", &name.unwrap_or_default(), "pivot-field-source")
});

fn chosen(session: Session) -> Option<(PivotFacts, u32)> {
    let facts = session.local::<ActivePivot>().0.get()?;
    let field = session.local::<OpenField>().0.get()?;
    (facts.fields.len() > field as usize && facts.fixed.is_none()).then(|| ((*facts).clone(), field))
}

fn fill(state: &mut State, held: &PivotFieldSettings) {
    state.set_text(NAME, held.caption.clone());
    state.set_choice(SUBTOTALS, match held.subtotals {
        PivotFieldSubtotals::Automatic => "automatic",
        PivotFieldSubtotals::None => "none",
        PivotFieldSubtotals::Custom(_) => "custom",
    });
    for (summary, id, _) in FUNCTIONS {
        state.set_flag(id, matches!(&held.subtotals, PivotFieldSubtotals::Custom(chosen) if chosen.contains(&summary)));
    }
    state.set_choice(FORM, if held.form == PivotForm::Tabular { "tabular" } else { "outline" });
    state.set_flag(COMPACT, held.form == PivotForm::Compact);
    state.set_flag(TOP, held.subtotals_on_top);
    state.set_flag(REPEAT, held.repeat_labels);
    state.set_flag(BLANK, held.blank_rows);
    state.set_flag(EMPTY, held.show_empty);
}

fn asked(state: &State) -> Result<PivotFieldSettings, String> {
    let on = |id| state.flag(id) == Some(true);
    let caption = state.text(NAME).trim().to_owned();
    if caption.is_empty() {
        return Err("Type a name for the field.".into());
    }
    let subtotals = match state.choice(SUBTOTALS) {
        Some("none") => PivotFieldSubtotals::None,
        Some("custom") => {
            let chosen: Vec<_> = FUNCTIONS.iter().filter(|(_, id, _)| on(id)).map(|(summary, ..)| *summary).collect();
            if chosen.is_empty() {
                return Err("Choose at least one function for the subtotals.".into());
            }
            PivotFieldSubtotals::Custom(chosen)
        }
        _ => PivotFieldSubtotals::Automatic,
    };
    Ok(PivotFieldSettings {
        caption,
        subtotals,
        form: match (state.choice(FORM), on(COMPACT)) {
            (Some("tabular"), _) => PivotForm::Tabular,
            (_, true) => PivotForm::Compact,
            _ => PivotForm::Outline,
        },
        subtotals_on_top: on(TOP),
        repeat_labels: on(REPEAT),
        blank_rows: on(BLANK),
        show_empty: on(EMPTY),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, PivotArrangement, PivotFieldFacts, PivotPlace, Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__field_settings_ask_for_chosen_subtotals_a_layout_and_a_free_name() {
        let held = |name: &str| PivotFieldSettings { caption: name.into(), subtotals_on_top: true, ..Default::default() };
        let facts = PivotFacts {
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), settings: Default::default(), fixed: None,
            fields: ["Region", "Town"].map(|name| PivotFieldFacts { name: name.into(), numeric: false, filtered: false, source: None, formula: None, settings: held(name) }).to_vec(),
            arrangement: PivotArrangement { rows: vec![PivotPlace::Field(0), PivotPlace::Field(1)], ..Default::default() },
        };
        let target = Target {
            workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 4, 1), Key(0, 1, 4, 1))], active: Key(0, 1, 4, 1),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        fill(&mut state, &held("Region"));
        state.set_text(HELD, serde_json::to_string(&(facts, 0u32)).unwrap());
        let asked = |state: &State| match (FAMILY.commit)(state, &target)? {
            Commit::Edit(batch) => match &batch.changes[..] {
                [Change::Model(ModelChange::ChangePivot { at: Key(0, 1, 3, 1), change: PivotEdit::Field { field: 0, settings } })] => Ok(settings.clone()),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(asked(&state), Ok(held("Region")));
        assert!(!(FAMILY.enabled)(&state, "pivot-field.max"));
        state.set_choice(SUBTOTALS, "custom");
        assert!((FAMILY.enabled)(&state, "pivot-field.max"));
        assert_eq!(asked(&state), Err::<_, String>("Choose at least one function for the subtotals.".into()));
        state.set_flag("pivot-field.sum", true);
        state.set_flag("pivot-field.max", true);
        state.set_choice(FORM, "tabular");
        state.set_text(NAME, "Area");
        let wanted = PivotFieldSettings {
            subtotals: PivotFieldSubtotals::Custom(vec![PivotSummary::Sum, PivotSummary::Max]), form: PivotForm::Tabular, ..held("Area")
        };
        assert_eq!(asked(&state), Ok(wanted));
        state.set_text(NAME, "town");
        assert_eq!(asked(&state), Err::<_, String>("PivotTable field name already exists.".into()));
    }
}
