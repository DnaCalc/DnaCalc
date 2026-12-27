//! Goal Seek: the number for one cell with which the formula in another gives the value asked for.

use crate::Session;
use crate::dialog::{Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use calc_skin::ModelChange;
use calc_skin::grid::{Area, Key};

const SET: FieldId = "goal-seek.set";
const GOAL: FieldId = "goal-seek.goal";
const CHANGING: FieldId = "goal-seek.changing";

pub static FAMILY: Family = Family {
    id: "goal-seek",
    command: "classic.goal-seek",
    label: "Goal Seek",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "goal-seek",
        title: "Goal Seek",
        accept: "OK",
        tabs: vec![Tab {
            id: "goal-seek",
            label: "Goal Seek",
            fields: vec![
                Field::new(SET, "S&et cell:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(GOAL, "To &value:", Kind::Edit { max_length: 255 }),
                Field::new(CHANGING, "By &changing cell:", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |_, target, state| {
        state.set_text(SET, super::absolute_area(Area(target.active, target.active)));
        crate::Live::Ready(())
    },
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit,
    act: Family::no_act,
    done,
    modal: true,
};

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let cell = |field| match super::parse_range(state.text(field), target.sheet) {
        Some(Area(first, last)) if first == last => Ok(first),
        Some(_) => Err("Reference must be to a single cell.".to_owned()),
        None => Err("Reference isn't valid.".to_owned()),
    };
    let (seen, changing) = (cell(SET)?, cell(CHANGING)?);
    let goal = state.text(GOAL).trim().to_owned();
    if goal.is_empty() {
        return Err("Enter a number for the value to reach.".into());
    }
    Ok(Commit::Edit(target.batch("Goal Seek", ModelChange::GoalSeek { target: seen, goal, changing })))
}

/// The dialog closes only when a solution was found and entered.
fn done(session: Session, _: &Target, commit: &Commit) {
    let Commit::Edit(batch) = commit else { return };
    if let [calc_skin::Change::Model(ModelChange::GoalSeek { target: Key(_, _, row, column), .. })] = batch.changes[..] {
        let cell = format!("{}{row}", calc_skin::address::column_letters(column));
        session.say(format!("Goal Seeking with Cell {cell} found a solution."));
    }
}
