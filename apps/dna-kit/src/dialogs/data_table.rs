//! Data Table: the cells into which the values beside and above a what-if data table go.

use crate::Session;
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use calc_skin::ModelChange;
use calc_skin::grid::{Area, Key};

const ROW: FieldId = "data-table.row";
const COLUMN: FieldId = "data-table.column";

pub(super) static FAMILY: Family = Family {
    id: "data-table",
    command: "classic.data-table",
    label: "Data Table",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "data-table",
        title: "Data Table",
        accept: "OK",
        tabs: vec![Tab {
            id: "data-table",
            label: "Data Table",
            fields: vec![
                Field::new(ROW, "&Row input cell:", Kind::Edit { max_length: 255 }),
                Field::new(COLUMN, "&Column input cell:", Kind::Edit { max_length: 255 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |_, target, _| match target.areas.as_slice() {
        [Area(Key(_, _, top, left), Key(_, _, bottom, right))] if top < bottom && left < right => crate::Live::Ready(()),
        _ => crate::Live::Refused(calc_skin::Refusal::Excel {
            reason: "Select the cells that hold the formulas and the values, and the cells to fill.".into(),
        }),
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

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let cell = |field| match state.text(field).trim() {
        "" => Ok(None),
        text => match super::parse_range(text, target.sheet) {
            Some(Area(first, last)) if first == last => Ok(Some(first)),
            _ => Err("Input cell reference is not valid.".to_owned()),
        },
    };
    let (row_input, column_input) = (cell(ROW)?, cell(COLUMN)?);
    if row_input.is_none() && column_input.is_none() {
        return Err("Input cell reference is not valid.".into());
    }
    let [area] = target.areas[..] else { return Err("Select one range of cells.".into()) };
    Ok(Commit::Edit(target.batch("Data Table", ModelChange::DataTable { area, row_input, column_input })))
}
