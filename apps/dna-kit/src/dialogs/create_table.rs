//! Create Table (`Ctrl+T`, `Ctrl+L`): Excel asks whether the table has headers, then makes the table
//! over the selected range, or over the current region of a single cell.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::Session;
use calc_skin::address::{column_letters, parse_address};
use calc_skin::grid::{Area, Key};
use calc_skin::ModelChange;

pub const OPEN: &str = "classic.create-table";

const RANGE: FieldId = "create-table.range";
const HEADERS: FieldId = "create-table.headers";

pub static FAMILY: Family = Family {
    id: "create-table",
    command: OPEN,
    label: "Create Table",
    chords: &["Ctrl+T", "Ctrl+L"],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| Spec {
        id: "create-table",
        title: "Create Table",
        accept: "OK",
        tabs: vec![Tab {
            id: "create-table",
            label: "Create Table",
            fields: vec![
                Field::new(RANGE, "Where is the &data for your table?", Kind::Edit { max_length: 255 }),
                Field::new(HEADERS, "My table has &headers", Kind::Check),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |_, target, state| {
        state.set_text(RANGE, absolute(target.areas[0]));
        state.set_flag(HEADERS, true);
        crate::Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// Excel acts on one rectangle: several areas get its "multiple selections" refusal.
fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("This command cannot be used on multiple selections.".into());
    }
    Ok(target)
}

/// The range as Excel shows it in the dialog: `=$A$1:$B$3`.
fn absolute(area: Area) -> String {
    let cell = |at: Key| format!("${}${}", column_letters(at.3), at.2);
    if area.0 == area.1 { format!("={}", cell(area.0)) } else { format!("={}:{}", cell(area.0), cell(area.1)) }
}

/// A range typed in the dialog: `A1`, `$A$1:$B$3`, with or without a leading `=`, on the sheet the dialog opened over.
fn parse_range(text: &str, sheet: calc_skin::grid::Sheet) -> Option<Area> {
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    let (first, last) = text.split_once(':').unwrap_or((text, text));
    let (r1, c1) = parse_address(first)?;
    let (r2, c2) = parse_address(last)?;
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    Some(Area(key(r1.min(r2), c1.min(c2)), key(r1.max(r2), c1.max(c2))))
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let selected = parse_range(state.text(RANGE), target.sheet).ok_or("The reference is not valid.")?;
    let headers = state.flag(HEADERS) == Some(true);
    Ok(Commit::Edit(target.batch("Create Table", ModelChange::CreateTable { selected, headers })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(3),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 2, 2), Key(0, 1, 4, 3))],
            active: Key(0, 1, 2, 2),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn range_field_and_headers_choose_the_table() {
        let mut state = State::new((FAMILY.spec)(&target()), []);
        state.set_text(RANGE, absolute(target().areas[0]));
        state.set_flag(HEADERS, true);
        state.settle();
        assert_eq!(state.text(RANGE), "=$B$2:$C$4");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::CreateTable { selected: target().areas[0], headers: true })]
        );
        assert_eq!(batch.label.as_deref(), Some("Create Table"));
        // Unticked headers and a typed range, upside down and without the equals sign.
        state.set_flag(HEADERS, false);
        state.set_text(RANGE, "D6:$A$5");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::CreateTable {
                selected: Area(Key(0, 1, 5, 1), Key(0, 1, 6, 4)),
                headers: false
            })]
        );
        state.set_text(RANGE, "Sheet2!A1");
        assert!(commit(&state, &target()).is_err());
    }
}
