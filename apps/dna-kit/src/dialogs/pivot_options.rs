//! PivotTable Options: the name of a PivotTable and what is set for the whole of it. The names are those of Microsoft's
//! page "PivotTable options". What DNA Calc does not follow yet isn't offered: column widths and cell
//! formats on update, printing, the classic layout and the alternative text.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::pivots::ActivePivot;
use crate::{Live, Session};
use calc_skin::{ModelChange, PivotEdit, PivotFacts, PivotSettings};
use leptos::prelude::*;

pub const OPTIONS: &str = "classic.pivot-options";

const NAME: FieldId = "pivot-options.name";
const MERGE: FieldId = "pivot-options.merge";
const INDENT: FieldId = "pivot-options.indent";
const FILTERS: FieldId = "pivot-options.filters";
const LINE: FieldId = "pivot-options.per-line";
const ERRORS: FieldId = "pivot-options.errors";
const ERROR: FieldId = "pivot-options.error-text";
const EMPTIES: FieldId = "pivot-options.empty";
const EMPTY: FieldId = "pivot-options.empty-text";
const ROWS: FieldId = "pivot-options.row-totals";
const COLUMNS: FieldId = "pivot-options.column-totals";
const SEVERAL: FieldId = "pivot-options.several-filters";
const LISTS: FieldId = "pivot-options.custom-lists";
const HEADERS: FieldId = "pivot-options.field-headers";
const DETAILS: FieldId = "pivot-options.show-details";
const BUTTONS: FieldId = "pivot-options.buttons";
/// Never drawn: the PivotTable as it was when the window opened.
const AUTOFIT: FieldId = "pivot-options.autofit";
const HELD: FieldId = "pivot-options.held";

pub static FAMILY: Family = Family {
    id: "pivot-options",
    command: OPTIONS,
    label: "PivotTable Options",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        chosen(session).ok_or("Select a cell of a PivotTable.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-options",
        title: "PivotTable Options",
        accept: "OK",
        tabs: vec![Tab {
            id: "layout",
            label: "Layout && Format",
            fields: vec![
                Field::new(NAME, "PivotTable &Name:", Kind::Edit { max_length: 255 }),
                Field::new(MERGE, "&Merge and center cells with labels", Kind::Check).in_group("Layout"),
                Field::new(INDENT, "When in &compact form indent row labels, in characters:", Kind::Spin { min: 0, max: 127 }).in_group("Layout"),
                Field::new(FILTERS, "&Display fields in report filter area:", Kind::DropDown(vec![
                    Choice::new("down", "Down, Then Over"), Choice::new("over", "Over, Then Down"),
                ])).in_group("Layout"),
                Field::new(LINE, "Report filter &fields per column or row (0 for all):", Kind::Spin { min: 0, max: 255 }).in_group("Layout"),
                Field::new(ERRORS, "For &error values show:", Kind::Check).in_group("Format"),
                Field::new(ERROR, "Text for errors", Kind::Edit { max_length: 255 }).in_group("Format"),
                Field::new(EMPTIES, "For empty cells &show:", Kind::Check).in_group("Format"),
                Field::new(EMPTY, "Text for empty cells", Kind::Edit { max_length: 255 }).in_group("Format"),
                Field::new(AUTOFIT, "&Autofit column widths on update", Kind::Check).in_group("Format"),
                Field::new(HELD, "", Kind::Edit { max_length: 0 }),
            ],
        }, Tab {
            id: "totals",
            label: "Totals && Filters",
            fields: vec![
                Field::new(ROWS, "&Show grand totals for rows", Kind::Check).in_group("Grand Totals"),
                Field::new(COLUMNS, "Show &grand totals for columns", Kind::Check).in_group("Grand Totals"),
                Field::new(SEVERAL, "&Allow multiple filters per field", Kind::Check).in_group("Filters"),
                Field::new(LISTS, "Use Custom &Lists when sorting", Kind::Check).in_group("Sorting"),
            ],
        }, Tab {
            id: "display",
            label: "Display",
            fields: vec![
                Field::new(BUTTONS, "&Show expand/collapse buttons", Kind::Check).in_group("Display"),
                Field::new(HEADERS, "&Display field captions and filter drop downs", Kind::Check).in_group("Display"),
            ],
        }, Tab {
            id: "data",
            label: "Data",
            fields: vec![Field::new(DETAILS, "&Enable show details", Kind::Check).in_group("PivotTable Data")],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some(facts) = chosen(session) else { return Live::Loading };
        fill(state, &facts);
        Live::Ready(())
    },
    end: |_| {},
    enabled: |state, field| match field {
        ERROR => state.flag(ERRORS) == Some(true),
        EMPTY => state.flag(EMPTIES) == Some(true),
        _ => true,
    },
    shown: |_, field| field != HELD,
    changed: |_, _| {},
    press: Family::unlinked,
    act: Family::no_act,
    commit: |state, target| {
        let facts: PivotFacts = serde_json::from_str(state.text(HELD)).map_err(|_| "Select a cell of the PivotTable.")?;
        let (name, settings) = asked(state)?;
        if name == facts.name && settings == facts.settings {
            return Ok(Commit::Nothing);
        }
        let change = PivotEdit::Settings { name, settings };
        Ok(Commit::Edit(target.batch("PivotTable Options", ModelChange::ChangePivot { at: facts.area.0, change })))
    },
    done: Family::no_done,
    modal: true,
};

fn chosen(session: Session) -> Option<PivotFacts> {
    session.local::<ActivePivot>().0.get().filter(|facts| facts.fixed.is_none()).map(|facts| (*facts).clone())
}

fn fill(state: &mut State, facts: &PivotFacts) {
    let held = &facts.settings;
    state.set_text(NAME, facts.name.clone());
    state.set_text(INDENT, held.indent.to_string());
    state.set_choice(FILTERS, if held.filters_across { "over" } else { "down" });
    state.set_text(LINE, held.filters_per_line.to_string());
    for (check, text, value) in [(ERRORS, ERROR, &held.error), (EMPTIES, EMPTY, &held.empty)] {
        state.set_flag(check, value.is_some());
        state.set_text(text, value.clone().unwrap_or_default());
    }
    for (id, value) in [
        (MERGE, held.merge_labels), (ROWS, held.row_totals), (COLUMNS, held.column_totals), (SEVERAL, held.several_filters), (LISTS, held.custom_lists),
        (HEADERS, held.field_headers), (DETAILS, held.show_details), (BUTTONS, held.buttons), (AUTOFIT, held.autofit),
    ] {
        state.set_flag(id, value);
    }
    state.set_text(HELD, serde_json::to_string(facts).unwrap_or_default());
    state.settle();
}

fn asked(state: &State) -> Result<(String, PivotSettings), String> {
    let on = |id| state.flag(id) == Some(true);
    let number = |id, what: &str, most: u32| {
        state.text(id).trim().parse::<u32>().ok().filter(|number| *number <= most).ok_or_else(|| format!("{what} is a whole number from 0 to {most}."))
    };
    let name = state.text(NAME).trim().to_owned();
    if name.is_empty() {
        return Err("Type a name for the PivotTable.".into());
    }
    Ok((name, PivotSettings {
        indent: number(INDENT, "The indent", 127)?,
        merge_labels: on(MERGE),
        filters_across: state.choice(FILTERS) == Some("over"),
        filters_per_line: number(LINE, "The number of report filters", 255)?,
        error: on(ERRORS).then(|| state.text(ERROR).to_owned()),
        empty: on(EMPTIES).then(|| state.text(EMPTY).to_owned()),
        row_totals: on(ROWS),
        column_totals: on(COLUMNS),
        several_filters: on(SEVERAL),
        custom_lists: on(LISTS),
        field_headers: on(HEADERS),
        show_details: on(DETAILS),
        buttons: on(BUTTONS),
        autofit: on(AUTOFIT),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__pivottable_options_ask_for_what_was_changed() {
        let facts = PivotFacts {
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), fixed: None,
            fields: Vec::new(), arrangement: Default::default(), settings: Default::default(),
        };
        let target = Target {
            workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 4, 1), Key(0, 1, 4, 1))], active: Key(0, 1, 4, 1),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        fill(&mut state, &facts);
        let asked = |state: &State| match (FAMILY.commit)(state, &target)? {
            Commit::Nothing => Ok(None),
            Commit::Edit(batch) => match &batch.changes[..] {
                [Change::Model(ModelChange::ChangePivot { at: Key(0, 1, 3, 1), change: PivotEdit::Settings { name, settings } })] => Ok(Some((name.clone(), settings.clone()))),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(asked(&state), Ok(None));
        assert!((FAMILY.enabled)(&state, EMPTY) && !(FAMILY.enabled)(&state, ERROR));
        state.set_flag(EMPTIES, false);
        state.set_flag(ERRORS, true);
        state.set_text(ERROR, "none");
        state.set_choice(FILTERS, "over");
        state.set_text(LINE, "2");
        state.set_text(INDENT, "3");
        state.set_text(NAME, "Sales");
        let wanted = PivotSettings { empty: None, error: Some("none".into()), filters_across: true, filters_per_line: 2, indent: 3, ..Default::default() };
        assert_eq!(asked(&state), Ok(Some(("Sales".into(), wanted))));
        state.set_text(INDENT, "128");
        assert_eq!(asked(&state), Err::<_, String>("The indent is a whole number from 0 to 127.".into()));
    }
}
