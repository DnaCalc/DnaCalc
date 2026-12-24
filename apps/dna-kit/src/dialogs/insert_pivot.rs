//! Insert > PivotTable > From Table/Range: asks for the records and for the place of the new PivotTable. The names of
//! the window and its fields are those of Microsoft's page "Create a PivotTable to analyze worksheet data". Its box for
//! the Data Model is not offered. PivotTable Analyze > Move PivotTable asks for the place alone,
//! and Change Data Source for the records alone.

use super::sheet_tabs::parse_sheet;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::pivots::ActivePivot;
use crate::{Live, Session, Watch};
use calc_skin::address::quoted_sheet;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{ModelChange, PivotEdit, WorkbookSummary, query};
use leptos::prelude::*;

const RANGE: FieldId = "insert-pivot.range";
const PLACE: FieldId = "insert-pivot.place";
const LOCATION: FieldId = "insert-pivot.location";
/// Never drawn: each worksheet's value and name, for the references that name one.
const SHEETS: FieldId = "insert-pivot.sheets";

const NEW: &str = "new";
const HERE: &str = "existing";

/// The cells around the active cell.
#[derive(Clone, Copy, Default)]
struct Around(RwSignal<Option<Watch<query::DuplicatesIn>>>);

fn unwatch(session: Session) {
    let around = session.local::<Around>().0;
    if let Some(watch) = around.get_untracked() {
        session.unwatch(watch);
    }
    around.set(None);
}

pub static FAMILY: Family = Family {
    id: "insert-pivot",
    command: "classic.insert-pivot",
    label: "PivotTable from Table/Range",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "insert-pivot",
        title: "PivotTable from table or range",
        accept: "OK",
        tabs: vec![Tab {
            id: "insert-pivot",
            label: "PivotTable from table or range",
            fields: vec![
                Field::new(RANGE, "Select a table or range. &Table/Range:", Kind::Edit { max_length: 255 }),
                Field::new(PLACE, "Choose where you want the PivotTable to be placed", Kind::Options(vec![
                    Choice::new(NEW, "&New Worksheet"),
                    Choice::new(HERE, "&Existing Worksheet"),
                ])),
                Field::new(LOCATION, "&Location:", Kind::Edit { max_length: 255 }),
                Field::new(SHEETS, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: |session, target| {
        unwatch(session);
        let watch = session.watch(query::DuplicatesIn { selected: target.areas[0], columns: Vec::new(), header: Some(true) });
        session.local::<Around>().0.set(Some(watch));
    },
    poll: |session, target, state| {
        let Some(watch) = session.local::<Around>().0.get() else { return Live::Loading };
        let one = target.areas[0].0 == target.areas[0].1;
        let area = match session.read(watch) {
            Live::Ready(answer) => Some(answer.body.area).filter(|area| !one || area.0 != area.1),
            // The range can be typed.
            Live::Refused(_) => None,
            _ => return Live::Loading,
        };
        let Some(book) = session.summary() else { return Live::Loading };
        let sheets = sheets(&book);
        let name = sheets.iter().find(|(sheet, _)| *sheet == target.sheet).map(|(_, name)| quoted_sheet(name)).unwrap_or_default();
        // A range that was selected stays as it is, and a cell of a table gives the table's name.
        let area = if one { area } else { Some(target.areas[0]) };
        let table = super::table_design::selected_table(session).filter(|_| one);
        let range = || area.map(|area| format!("{name}!{}", super::absolute_area(area))).unwrap_or_default();
        state.set_text(RANGE, table.map_or_else(range, |table| table.name));
        state.set_choice(PLACE, NEW);
        state.set_text(SHEETS, listed(sheets));
        Live::Ready(())
    },
    end: unwatch,
    enabled: |state, field| field != LOCATION || state.choice(PLACE) == Some(HERE),
    shown: |_, field| field != SHEETS,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state, target| {
        let source = records(state, target)?;
        let to = place(state, target)?;
        let change = match source {
            Records::Cells(source) => ModelChange::InsertPivot { source, to },
            Records::Named(source) => ModelChange::InsertPivotFrom { source, at: target.active, to },
        };
        Ok(Commit::Edit(target.batch("PivotTable", change)))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// Move PivotTable, for the PivotTable at the active cell.
pub static MOVE: Family = Family {
    id: "move-pivot",
    command: "classic.move-pivot",
    label: "Move PivotTable",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        session.local::<ActivePivot>().0.with_untracked(Option::is_some).then_some(()).ok_or("Select a cell of a PivotTable.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "move-pivot",
        title: "Move PivotTable",
        accept: "OK",
        tabs: vec![Tab {
            id: "move-pivot",
            label: "Move PivotTable",
            fields: vec![
                Field::new(PLACE, "Choose where you want the PivotTable to be placed", Kind::Options(vec![
                    Choice::new(NEW, "&New Worksheet"),
                    Choice::new(HERE, "&Existing Worksheet"),
                ])),
                Field::new(LOCATION, "&Location:", Kind::Edit { max_length: 255 }),
                Field::new(SHEETS, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some((book, pivot)) = session.summary().zip(session.local::<ActivePivot>().0.get()) else { return Live::Loading };
        let sheets = sheets(&book);
        let first = pivot.area.0;
        let name = sheets.iter().find(|(sheet, _)| *sheet == Sheet(first.0, first.1)).map(|(_, name)| quoted_sheet(name)).unwrap_or_default();
        state.set_choice(PLACE, HERE);
        state.set_text(LOCATION, format!("{name}!{}", super::absolute_area(Area(first, first))));
        state.set_text(SHEETS, listed(sheets));
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, field| field != LOCATION || state.choice(PLACE) == Some(HERE),
    shown: |_, field| field != SHEETS,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state, target| {
        let change = match place(state, target)? {
            Some(to) => ModelChange::MovePivot { at: target.active, to },
            None => ModelChange::MovePivotToNewSheet { at: target.active },
        };
        Ok(Commit::Edit(target.batch("Move PivotTable", change)))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// Change Data Source, for the PivotTable at the active cell. A data model or another connection is not offered.
pub static SOURCE: Family = Family {
    id: "pivot-source",
    command: "classic.pivot-source",
    label: "Change Data Source",
    chords: &[],
    when: "mode:ready && writable",
    target: |session| {
        session.local::<ActivePivot>().0.with_untracked(Option::is_some).then_some(()).ok_or("Select a cell of a PivotTable.")?;
        Target::selection(session)
    },
    spec: |_| Spec {
        id: "pivot-source",
        title: "Change PivotTable Data Source",
        accept: "OK",
        tabs: vec![Tab {
            id: "pivot-source",
            label: "Change PivotTable Data Source",
            fields: vec![
                Field::new(RANGE, "Select a table or range. &Table/Range:", Kind::Edit { max_length: 255 }),
                Field::new(SHEETS, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let Some((book, pivot)) = session.summary().zip(session.local::<ActivePivot>().0.get()) else { return Live::Loading };
        state.set_text(RANGE, pivot.source.clone().unwrap_or_default());
        state.set_text(SHEETS, listed(sheets(&book)));
        state.settle();
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |_, _| true,
    shown: |_, field| field != SHEETS,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit: |state, target| {
        // The source may be a table or a name, which stays as it is.
        if !state.changed(RANGE) {
            return Ok(Commit::Nothing);
        }
        let change = match records(state, target)? {
            Records::Cells(source) => PivotEdit::Source(source),
            Records::Named(source) => PivotEdit::SourceText(source),
        };
        Ok(Commit::Edit(target.batch("Change Data Source", ModelChange::ChangePivot { at: target.active, change })))
    },
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// What the box Table/Range names.
enum Records {
    Cells(Area),
    /// A table or a defined name, which the workbook looks up.
    Named(String),
}

fn records(state: &State, target: &Target) -> Result<Records, String> {
    if let Some(area) = reference(state, RANGE, target.sheet) {
        return Ok(Records::Cells(area));
    }
    let text = state.text(RANGE).trim();
    if text.is_empty() {
        return Err("Data source reference is not valid.".into());
    }
    Ok(Records::Named(text.into()))
}

/// The cell of an existing worksheet that the place names, or nothing for a new worksheet.
fn place(state: &State, target: &Target) -> Result<Option<Key>, String> {
    if state.choice(PLACE) != Some(HERE) {
        return Ok(None);
    }
    let to = reference(state, LOCATION, target.sheet).filter(|area| area.0 == area.1);
    Ok(Some(to.ok_or("Reference isn't valid.")?.0))
}

fn sheets(book: &WorkbookSummary) -> Vec<(Sheet, String)> {
    book.sheets.iter().filter(|sheet| sheet.worksheet).map(|sheet| (sheet.sheet, sheet.name.clone())).collect()
}

fn listed(sheets: Vec<(Sheet, String)>) -> String {
    sheets.into_iter().map(|(sheet, name)| format!("{}\t{name}", sheet_value(sheet))).collect::<Vec<_>>().join("\n")
}

fn sheet_value(sheet: Sheet) -> String {
    format!("{}:{}", sheet.0, sheet.1)
}

/// The cells that a box names: on the worksheet named before the `!`, or on the one under the dialog.
fn reference(state: &State, field: FieldId, sheet: Sheet) -> Option<Area> {
    let text = state.text(field).trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    let Some((name, cells)) = text.rsplit_once('!') else { return super::parse_range(text, sheet) };
    let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).map_or_else(|| name.to_owned(), |name| name.replace("''", "'"));
    let value = state.text(SHEETS).lines().filter_map(|line| line.split_once('\t')).find(|(_, own)| own.to_lowercase() == name.to_lowercase())?.0;
    super::parse_range(cells, parse_sheet(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{Change, Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__the_dialog_names_the_records_and_the_place_on_any_worksheet() {
        let target = Target {
            workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 2, 2), Key(0, 1, 2, 2))], active: Key(0, 1, 2, 2),
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        state.set_text(SHEETS, format!("{}\tData\n{}\tBob's place", sheet_value(Sheet(0, 1)), sheet_value(Sheet(1, 1))));
        state.set_text(RANGE, "Data!$A$1:$C$9");
        state.set_choice(PLACE, NEW);
        let asked = |state: &State| match (FAMILY.commit)(state, &target)? {
            Commit::Edit(batch) => match &batch.changes[..] {
                [Change::Model(ModelChange::InsertPivot { source, to })] => Ok((*source, *to)),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        let source = Area(Key(0, 1, 1, 1), Key(0, 1, 9, 3));
        assert_eq!(asked(&state), Ok((source, None)));
        state.set_choice(PLACE, HERE);
        assert_eq!(asked(&state), Err::<_, String>("Reference isn't valid.".into()));
        state.set_text(LOCATION, "'bob''s place'!$E$3");
        assert_eq!(asked(&state), Ok((source, Some(Key(1, 1, 3, 5)))));
        state.set_text(LOCATION, "E3:F4");
        assert_eq!(asked(&state), Err::<_, String>("Reference isn't valid.".into()));
        state.set_text(RANGE, "");
        assert_eq!(asked(&state), Err::<_, String>("Data source reference is not valid.".into()));
        // A table's name goes to the workbook, which knows it.
        state.set_text(RANGE, " Sales ");
        state.set_choice(PLACE, NEW);
        let Ok(Commit::Edit(batch)) = (FAMILY.commit)(&state, &target) else { panic!() };
        assert!(matches!(&batch.changes[..], [Change::Model(ModelChange::InsertPivotFrom { source, at: Key(0, 1, 2, 2), to: None })] if source == "Sales"));
        // Move PivotTable.
        let mut state = State::new((MOVE.spec)(&target), []);
        state.set_text(SHEETS, format!("{}\tData", sheet_value(Sheet(0, 1))));
        state.set_choice(PLACE, HERE);
        state.set_text(LOCATION, "Data!$H$3");
        let moved = |state: &State| match (MOVE.commit)(state, &target) {
            Ok(Commit::Edit(batch)) => batch.changes,
            other => panic!("{other:?}"),
        };
        assert!(matches!(moved(&state)[..], [Change::Model(ModelChange::MovePivot { at: Key(0, 1, 2, 2), to: Key(0, 1, 3, 8) })]));
        state.set_choice(PLACE, NEW);
        assert!(matches!(moved(&state)[..], [Change::Model(ModelChange::MovePivotToNewSheet { at: Key(0, 1, 2, 2) })]));
    }
}
