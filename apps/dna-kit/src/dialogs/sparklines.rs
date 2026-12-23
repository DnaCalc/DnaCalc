//! Create Sparklines: the data range and the cells that get a sparkline each. Its three commands are the Insert tab's
//! Line, Column and Win/Loss.

use super::cell_read;
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{ModelChange, SparklineKind};

const DATA: FieldId = "create-sparklines.data";
const CELLS: FieldId = "create-sparklines.cells";

const COMMANDS: [(&str, &str, &str, SparklineKind); 3] = [
    ("create-line-sparklines", "classic.line-sparklines", "Line Sparklines", SparklineKind::Line),
    ("create-column-sparklines", "classic.column-sparklines", "Column Sparklines", SparklineKind::Column),
    ("create-win-loss-sparklines", "classic.win-loss-sparklines", "Win/Loss Sparklines", SparklineKind::WinLoss),
];

pub static FAMILIES: [Family; 3] = [family::<0>(), family::<1>(), family::<2>()];

const fn family<const N: usize>() -> Family {
    Family {
        id: COMMANDS[N].0,
        command: COMMANDS[N].1,
        label: COMMANDS[N].2,
        chords: &[],
        when: "mode:ready && writable",
        target: one_area,
        spec: |_| Spec {
            id: COMMANDS[N].0,
            title: "Create Sparklines",
            accept: "OK",
            tabs: vec![Tab {
                id: COMMANDS[N].0,
                label: "Create Sparklines",
                fields: vec![
                    Field::new(DATA, "&Data Range:", Kind::Edit { max_length: 255 })
                        .in_group("Choose the data that you want"),
                    Field::new(CELLS, "&Location Range:", Kind::Edit { max_length: 255 })
                        .in_group("Choose where you want the sparklines to be placed"),
                ],
            }],
        },
        begin: cell_read::begin,
        poll: defaults,
        end: cell_read::end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        custom: Family::no_custom,
        commit: |state, target| commit(state, target, COMMANDS[N].3),
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("Select one range of cells for sparklines.".into());
    }
    Ok(target)
}

/// Empty cells are the place of the sparklines; cells with something in them are their data.
fn defaults(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let cell = match cell_read::read(session, target) {
        Live::Ready(cell) => cell,
        Live::Refused(reason) => return Live::Refused(reason),
        _ => return Live::Loading,
    };
    let field = if cell.is_none_or(|cell| cell.text.is_empty()) { CELLS } else { DATA };
    state.set_text(field, super::absolute_area(target.areas[0]));
    Live::Ready(())
}

fn commit(state: &State, target: &Target, kind: SparklineKind) -> Result<Commit, String> {
    let range = |field, missing: &str| super::parse_range(state.text(field), target.sheet).ok_or(missing.to_owned());
    let data = range(DATA, "The data range is not valid.")?;
    let cells = range(CELLS, "The location reference is not valid.")?;
    Ok(Commit::Edit(target.batch("Insert Sparklines", ModelChange::InsertSparklines { data, cells, kind })))
}
