//! Goal Seek Status: a search through macros and add-in functions, which can be slow. It goes on in short turns, so the
//! person sees how far it is and can pause or stop it. Nothing is entered before OK.

use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, Tab, Target, piece::{Piece, known}};
use crate::{Live, Session};
use calc_skin::grid::Key;
use calc_skin::{Budget, GoalSeekAnswer, GoalSeekEnd, ModelChange, query};
use dna_forms::{Event, Kind as Control};
use leptos::prelude::*;

const PROGRESS: FieldId = "goal-seek-status.progress";
/// One trial can take long, and its answer is never thrown away.
const BUDGET: Budget = Budget { cells: 2_000_000, nodes: 32_768, edges: 2_000_000, bytes: 1024 * 1024, millis: 600_000 };

/// What is sought.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sought {
    pub target: Key,
    pub goal: String,
    pub changing: Key,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Doing {
    #[default]
    Searching,
    Paused,
    Stopped,
    Ended,
}

#[derive(Clone, Copy, Default)]
struct Search {
    sought: RwSignal<Option<Sought>>,
    answer: RwSignal<Option<GoalSeekAnswer>>,
    doing: RwSignal<Doing>,
    /// A question is on its way.
    asked: RwSignal<bool>,
    /// Counts the searches: an answer for one that is over is left aside.
    number: RwSignal<u32>,
}

pub static FAMILY: Family = Family {
    id: "goal-seek-status",
    command: "classic.goal-seek-status",
    label: "Goal Seek Status",
    chords: &[],
    // Only Goal Seek opens it, so it is no command.
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "goal-seek-status",
        title: "Goal Seek Status",
        accept: "OK",
        tabs: vec![Tab { id: "goal-seek-status", label: "Goal Seek Status", fields: vec![Field::new(PROGRESS, "", Kind::Own(&SHOWS))] }],
    },
    begin: |session, _| {
        let search = session.local::<Search>();
        search.number.update(|number| *number += 1);
        search.answer.set(None);
        search.doing.set(Doing::Searching);
        search.asked.set(false);
        turn(session, search);
    },
    poll: |_, _, state| {
        state.accepts = false;
        Live::Ready(())
    },
    end: |session| session.local::<Search>().number.update(|number| *number += 1),
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |_, _| Ok(Commit::Found),
    done: Family::no_done,
    modal: true,
};

/// Starts the search in its window.
pub(super) fn open(session: Session, target: Target, sought: Sought) -> Result<(), String> {
    session.local::<Search>().sought.set(Some(sought));
    dialog::open_with_target(session, &FAMILY, || Ok(target))
}

/// Asks for the next trials, unless a question is on its way already.
fn turn(session: Session, search: Search) {
    let Some(sought) = search.sought.get_untracked().filter(|_| !search.asked.get_untracked()) else { return };
    let gave = search.answer.with_untracked(|answer| answer.as_ref().map(|answer| answer.gave.clone())).unwrap_or_default();
    let (number, stamp) = (search.number.get_untracked(), untrack(|| session.stamp()).map(|stamp| (stamp.workbook, stamp.model)));
    search.asked.set(true);
    let question = query::GoalSeekOf { target: sought.target, goal: sought.goal, changing: sought.changing, gave };
    session.ask_once_with_budget(question, BUDGET, move |answer| {
        if search.number.try_get_untracked() != Some(number) {
            return;
        }
        search.asked.set(false);
        let failed = |why: String| {
            search.doing.set(Doing::Ended);
            dialog::say(session, why);
        };
        match answer {
            Ok(answer) if Some((answer.stamp.workbook, answer.stamp.model)) != stamp => failed("The workbook changed. Start Goal Seek again.".into()),
            Ok(answer) => {
                let ended = answer.body.end.is_some();
                search.answer.set(Some(answer.body));
                if ended {
                    search.doing.set(Doing::Ended);
                }
                if search.doing.get_untracked() == Doing::Searching {
                    turn(session, search);
                } else {
                    dialog::allow(session, can_enter(search));
                }
            }
            Err(why) => failed(crate::refusal_text(why)),
        }
    });
}

/// Whether OK has a number to enter.
fn can_enter(search: Search) -> bool {
    let has = search.answer.with_untracked(|answer| answer.as_ref().is_some_and(|answer| {
        answer.best.is_some() && !matches!(answer.end, Some(GoalSeekEnd::InTheSheet(_)))
    }));
    has && matches!(search.doing.get_untracked(), Doing::Stopped | Doing::Ended)
}

fn seconds(millis: u64) -> String {
    match millis {
        0..1_000 => format!("{:.1} s", millis as f64 / 1000.),
        1_000..60_000 => format!("{} s", (millis + 500) / 1000),
        _ => format!("{} min", (millis + 30_000) / 60_000),
    }
}

/// The lines of the window: what is happening, the goal, the nearest so far, and how long a trial takes.
fn lines(doing: Doing, cell: &str, goal: &str, answer: Option<&GoalSeekAnswer>) -> Vec<String> {
    let tried = answer.map_or(0, |answer| answer.gave.len());
    let end = answer.and_then(|answer| answer.end.as_ref());
    let first = match (doing, end) {
        (_, Some(GoalSeekEnd::Found)) => format!("Goal Seeking with Cell {cell} found a solution."),
        (_, Some(GoalSeekEnd::NotFound)) => format!("Goal Seeking with Cell {cell} may not have found a solution."),
        (_, Some(GoalSeekEnd::InTheSheet(note))) => format!("{}. Goal Seek can only go on in the worksheet, and can't be stopped there.", note.text),
        (Doing::Paused, _) => format!("Goal Seeking with Cell {cell} is paused after trial {tried}."),
        (Doing::Stopped, _) => format!("Goal Seeking with Cell {cell} was stopped after trial {tried}. OK enters the nearest number, Cancel leaves the first."),
        _ => format!("Goal Seeking with Cell {cell}, trial {}.", tried + 1),
    };
    let mut lines = vec![first, format!("Target value: {goal}")];
    if let Some(answer) = answer {
        if let Some((_, shown)) = &answer.best {
            lines.push(format!("{}: {shown}", if matches!(end, Some(GoalSeekEnd::Found)) { "Current value" } else { "Nearest value so far" }));
        }
        if end.is_none() && answer.millis >= 100 {
            lines.push(format!("Each trial takes about {}. There can be 101, and often it is far fewer.", seconds(answer.millis)));
        }
    }
    lines
}

static SHOWS: Own = Own {
    hear: |session, event| {
        let Event::Pressed { id } = event else { return };
        let search = session.local::<Search>();
        match (id.as_str(), search.doing.get_untracked()) {
            ("pause", Doing::Searching) => search.doing.set(Doing::Paused),
            ("pause", Doing::Paused) => {
                search.doing.set(Doing::Searching);
                turn(session, search);
            }
            ("stop", Doing::Searching | Doing::Paused) => {
                search.doing.set(Doing::Stopped);
                // The trial that is running may still bring something nearer: OK waits for it.
                if !search.asked.get_untracked() {
                    dialog::allow(session, can_enter(search));
                }
            }
            ("in-sheet", _) => {
                if let Some(sought) = search.sought.get_untracked() {
                    enter(session, &sought, None);
                }
            }
            _ => {}
        }
    },
    ..Own::drawn(|session| {
        const WIDTH: f64 = 250.;
        let mut piece = Piece { width: WIDTH, ..Piece::default() };
        let search = session.local::<Search>();
        let Some(sought) = search.sought.get() else { return piece };
        let Key(_, _, row, column) = sought.target;
        let cell = format!("{}{row}", calc_skin::address::column_letters(column));
        let (doing, answer) = (search.doing.get(), search.answer.get());
        let mut y = 0.;
        for (index, line) in lines(doing, &cell, &sought.goal, answer.as_ref()).iter().enumerate() {
            let text = piece.text(&format!("line-{index}"), line, 0., y, false, WIDTH);
            text.marks = known(&format!("goal-seek-line-{index}"));
            y += text.place.h + 3.;
        }
        let mut button = |id: &str, caption: &str, x: f64, enabled: bool| {
            let button = piece.put(id, Control::Button { default: false }, x, y + 3., 60., 18.);
            button.caption = caption.into();
            button.enabled = enabled;
            button.marks = known(&format!("goal-seek-{id}"));
        };
        if matches!(answer.as_ref().and_then(|answer| answer.end.as_ref()), Some(GoalSeekEnd::InTheSheet(_))) {
            button("in-sheet", "Go on there", 0., true);
        } else {
            let goes = matches!(doing, Doing::Searching | Doing::Paused);
            button("pause", if doing == Doing::Paused { "Continue" } else { "Pause" }, 0., goes);
            button("stop", "Stop", 66., goes);
        }
        piece
    })
};

/// Enters the number that was found, or has the host search in the worksheet.
fn enter(session: Session, sought: &Sought, found: Option<calc_skin::RawValue>) {
    let change = ModelChange::GoalSeek { target: sought.target, goal: sought.goal.clone(), changing: sought.changing, found };
    if let Some(batch) = dialog::target(session).map(|target| target.batch("Goal Seek", change)) {
        let _ = dialog::complete(session, Commit::Edit(batch));
    }
}

/// OK in this window.
pub(crate) fn accept(session: Session) -> Option<Commit> {
    let search = session.local::<Search>();
    let (sought, answer) = (search.sought.get_untracked()?, search.answer.get_untracked()?);
    let (found, _) = answer.best.filter(|_| can_enter(search))?;
    let target = dialog::target(session)?;
    let change = ModelChange::GoalSeek { target: sought.target, goal: sought.goal, changing: sought.changing, found: Some(found) };
    Some(Commit::Edit(target.batch("Goal Seek", change)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_k5ldq__the_window_says_how_far_a_goal_seek_is() {
        let answer = |end, millis| GoalSeekAnswer {
            gave: vec![calc_skin::RawValue::Blank; 4], best: Some((calc_skin::RawValue::Blank, "20.9".into())), millis, end,
        };
        assert_eq!(lines(Doing::Searching, "B1", "21", None), ["Goal Seeking with Cell B1, trial 1.", "Target value: 21"]);
        assert_eq!(lines(Doing::Searching, "B1", "21", Some(&answer(None, 1_240))), [
            "Goal Seeking with Cell B1, trial 5.", "Target value: 21", "Nearest value so far: 20.9",
            "Each trial takes about 1 s. There can be 101, and often it is far fewer.",
        ]);
        assert_eq!(lines(Doing::Ended, "B1", "21", Some(&answer(Some(GoalSeekEnd::Found), 900)))[0], "Goal Seeking with Cell B1 found a solution.");
        assert_eq!([250, 59_000, 90_000].map(seconds), ["0.2 s", "59 s", "2 min"]);
    }
}
