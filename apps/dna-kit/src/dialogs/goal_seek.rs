//! Goal Seek: the number for one cell with which the formula in another gives the value asked for.

use super::goal_seek_status;
use crate::Session;
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Picks, Spec, State, Tab, Target, piece::Piece};
use calc_skin::{ModelChange, query};
use leptos::prelude::*;
use calc_skin::grid::{Area, Key};

const SET: FieldId = "goal-seek.set";
const GOAL: FieldId = "goal-seek.goal";
const CHANGING: FieldId = "goal-seek.changing";
const SPEED: FieldId = "goal-seek.speed";

/// Says for the chosen cells whether numbers can be tried without calculating the workbook, and if not, which formula
/// is the reason. It never keeps the person from OK.
static WAY: Own = Own {
    start: |session| {
        let said = session.local::<Said>().0;
        said.set(String::new());
        let cells = Memo::new(move |_| dialog::read(session, |state| {
            let sheet = dialog::target(session)?.sheet;
            let one = |field| super::parse_range(state.text(field), sheet).filter(|Area(first, last)| first == last).map(|area| area.0);
            one(SET).zip(one(CHANGING))
        }).flatten());
        Effect::new(move |_| {
            let asked = cells.get();
            let Some((seen, changing)) = asked else { return said.set(String::new()) };
            session.ask_once(query::FastCalcOf { inputs: vec![changing], results: vec![seen], calls: false }, move |answer| {
                if cells.try_get_untracked() != Some(asked) {
                    return;
                }
                said.set(match answer {
                    Ok(answer) => match answer.body.slower_goal_seek {
                        Some(slower) => format!("Slower: {}.", slower.text),
                        None => "Fast calculation".to_owned(),
                    },
                    Err(_) => String::new(),
                });
            });
        });
    },
    ..Own::drawn(|session| {
        let mut piece = Piece { width: 210., height: 36., ..Piece::default() };
        session.local::<Said>().0.with(|said| {
            piece.text("way", said, 0., 0., false, 210.).marks = dialog::piece::known("goal-seek-way");
        });
        piece
    })
};

#[derive(Clone, Copy, Default)]
struct Said(RwSignal<String>, RwSignal<u32>);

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
                Field::new(SPEED, "", Kind::Own(&WAY)),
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
    Ok(Commit::Seek(target.batch("Goal Seek", ModelChange::GoalSeek { target: seen, goal, changing, found: None })))
}

/// After OK. A search that calls macros or add-in functions beside the worksheet goes on in its window, because it can
/// take long. Any other is one edit: this dialog stays until a solution is entered.
pub(crate) fn proceed(session: Session, target: &Target, batch: calc_skin::Batch) -> Option<Commit> {
    let [calc_skin::Change::Model(ModelChange::GoalSeek { target: seen, goal, changing, .. })] = &batch.changes[..] else {
        return Some(Commit::Edit(batch));
    };
    let sought = goal_seek_status::Sought { target: *seen, goal: goal.clone(), changing: *changing };
    let (target, number) = (target.clone(), session.local::<Said>().1);
    number.update(|number| *number += 1);
    let asked = number.get_untracked();
    let question = query::FastCalcOf { inputs: vec![*changing], results: vec![*seen], calls: false };
    session.ask_in_turn(question, move |answer| {
        // The dialog was closed, or OK was pressed again.
        if number.try_get_untracked() != Some(asked) || dialog::open(session) != Some(FAMILY.id) {
            return;
        }
        let calls = answer.is_ok_and(|answer| answer.body.calls > 0 && answer.body.slower_goal_seek.is_none());
        let done = if calls { goal_seek_status::open(session, target, sought) } else { dialog::complete(session, Commit::Edit(batch)) };
        if let Err(why) = done {
            dialog::say(session, why);
        }
    });
    None
}

/// The dialog closes only when a solution was found and entered.
fn done(session: Session, _: &Target, commit: &Commit) {
    let Commit::Edit(batch) = commit else { return };
    if let [calc_skin::Change::Model(ModelChange::GoalSeek { target: Key(_, _, row, column), .. })] = batch.changes[..] {
        let cell = format!("{}{row}", calc_skin::address::column_letters(column));
        session.say(format!("Goal Seeking with Cell {cell} found a solution."));
    }
}
