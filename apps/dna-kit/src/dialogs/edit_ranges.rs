//! Review > Allow Edit Ranges (dc-x8cb5): the ranges of a sheet that may be changed while it is protected, and the
//! question for the password of one of them. The names of the windows and their fields are those of Microsoft's page
//! "Lock or unlock specific areas of a protected worksheet". Each change is made at once, so the list has Close where
//! Excel has OK, Cancel and Apply. The Windows users who need no password (Permissions) are not offered.

use super::protection::Password;
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, open_with_target};
use crate::{Live, Session};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{EditRange, EditRangeChange, Operation, PASSWORD_LIMIT, Refusal, SheetSummary, SourceRef, Stamp};
use leptos::prelude::*;

pub const OPEN: &str = "classic.edit-ranges";

const RANGES: FieldId = "edit-ranges.ranges";
const NEW: FieldId = "edit-ranges.new";
const MODIFY: FieldId = "edit-ranges.modify";
const DELETE: FieldId = "edit-ranges.delete";
const PROTECT: FieldId = "edit-ranges.protect";
const TITLE: FieldId = "edit-range.title";
const CELLS: FieldId = "edit-range.cells";
const PASSWORD: FieldId = "edit-range.password";
const AGAIN: FieldId = "edit-range.again";
/// Whether the range has a password now, and the titles of the others. Neither is drawn.
const HELD: FieldId = "edit-range.held";
const OTHERS: FieldId = "edit-range.others";
const NOTE: FieldId = "edit-range.note";

const EDIT: Kind = Kind::Edit { max_length: 255 };
const SECRET: Kind = Kind::Password { max_length: PASSWORD_LIMIT as u16 };

/// What an OK of these dialogs asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Change(Plan),
    /// The password typed a second time.
    Confirm(Password),
    Unlock(Password),
}

/// A range as its dialog holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    to: EditRangeChange,
    password: Password,
}

#[derive(Clone, Copy)]
struct Held {
    /// The range that Modify changes, or whose password is asked for.
    name: StoredValue<Option<String>, LocalStorage>,
    /// The change whose password is being confirmed.
    plan: StoredValue<Option<Plan>, LocalStorage>,
    /// The change of the workbook that the list has to show.
    changed: StoredValue<Option<Stamp>, LocalStorage>,
}

impl Default for Held {
    fn default() -> Self {
        Self { name: StoredValue::new_local(None), plan: StoredValue::new_local(None), changed: StoredValue::new_local(None) }
    }
}

fn held(session: Session) -> Held {
    session.local::<Held>()
}

/// The change an open confirmation is about. The frame takes it before the dialog closes, which forgets it.
pub(crate) fn confirmed(session: Session) -> Option<Plan> {
    held(session).plan.try_update_value(Option::take).flatten()
}

fn sheet_of(session: Session, sheet: Sheet) -> Option<SheetSummary> {
    session.summary()?.sheets.into_iter().find(|entry| entry.sheet == sheet)
}

fn ranges(session: Session, sheet: Sheet) -> Vec<EditRange> {
    untrack(|| sheet_of(session, sheet)).map(|sheet| sheet.edit_ranges).unwrap_or_default()
}

fn cells(range: &EditRange) -> String {
    format!("={}", range.areas.iter().map(|area| super::absolute_area(*area)).collect::<Vec<_>>().join(","))
}

const fn family(
    id: &'static str,
    label: &'static str,
    spec: fn(&Target) -> Spec,
    poll: fn(Session, &Target, &mut State) -> Live<()>,
    commit: fn(&State, &Target) -> Result<Commit, String>,
) -> Family {
    Family {
        id,
        command: "",
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: Target::selection,
        spec,
        begin: Family::no_read,
        poll,
        end: Family::no_end,
        enabled: Family::always,
        shown: |_, id| !matches!(id, HELD | OTHERS),
        changed: Family::unlinked,
        press: Family::unlinked,
        custom: Family::no_custom,
        commit,
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn spec(id: &'static str, title: &'static str, accept: &'static str, fields: Vec<Field>) -> Spec {
    Spec { id, title, accept, tabs: vec![Tab { id, label: title, fields }] }
}

pub static FAMILY: Family = {
    let mut family = family(
        "edit-ranges",
        "Allow Edit Ranges",
        |_| spec("edit-ranges", "Allow Users to Edit Ranges", "", vec![
            Field::new(RANGES, "Ranges unlocked by a password when sheet is p&rotected:", Kind::List(Vec::new(), 6)),
            Field::new(NEW, "&New...", Kind::Button),
            Field::new(MODIFY, "&Modify...", Kind::Button),
            Field::new(DELETE, "&Delete", Kind::Button),
            Field::new(PROTECT, "Pr&otect Sheet...", Kind::Button),
        ]),
        |session, target, state| {
            let (now, changed) = (session.summary_stamp(), held(session).changed.get_value());
            let late = |now: Stamp| changed.is_some_and(|changed| {
                changed.workbook == now.workbook && (now.model < changed.model || now.view < changed.view)
            });
            if now.is_none_or(late) {
                return Live::Loading;
            }
            held(session).name.set_value(None);
            let ranges = ranges(session, target.sheet);
            state.set_choices(RANGES, ranges.iter().map(|range| Choice::new(range.name.clone(), format!("{}  {}", range.name, cells(range)))).collect());
            if let Some(first) = ranges.first() {
                state.set_choice(RANGES, first.name.clone());
            }
            Live::Ready(())
        },
        |_, _| Ok(Commit::Nothing),
    );
    family.command = OPEN;
    family.enabled = |state, id| !matches!(id, MODIFY | DELETE) || state.choice(RANGES).is_some();
    family.act = |session, state, id| {
        let chosen = state.choice(RANGES).map(str::to_owned);
        let Some(target) = dialog::target(session) else { return };
        let opened = match id {
            NEW | MODIFY => {
                held(session).name.set_value(chosen.filter(|_| id == MODIFY));
                open_with_target(session, if id == NEW { &NEW_RANGE } else { &MODIFY_RANGE }, || Ok(target))
            }
            DELETE => {
                run(session, target, chosen, None, None);
                Ok(())
            }
            PROTECT => {
                dialog::close(session);
                session.command(super::protection::SHEET).map_err(|_| "Protect Sheet is not available now.".to_owned())
            }
            _ => Ok(()),
        };
        if let Err(message) = opened {
            dialog::say(session, message);
        }
    };
    family
};

fn range_fields() -> Vec<Field> {
    vec![
        Field::new(TITLE, "&Title:", EDIT),
        Field::new(CELLS, "&Refers to cells:", EDIT),
        Field::new(PASSWORD, "Range &password:", SECRET),
        Field::new(NOTE, "", Kind::Note),
        Field::new(HELD, "", Kind::Check),
        Field::new(OTHERS, "", EDIT),
    ]
}

static NEW_RANGE: Family = family("new-range", "New Range", |_| spec("new-range", "New Range", "OK", range_fields()), read_range, change);

static MODIFY_RANGE: Family =
    family("modify-range", "Modify Range", |_| spec("modify-range", "Modify Range", "OK", range_fields()), read_range, change);

fn read_range(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let name = held(session).name.get_value();
    let (own, others): (Vec<_>, Vec<_>) = ranges(session, target.sheet).into_iter().partition(|range| Some(&range.name) == name.as_ref());
    state.set_flag(HELD, own.first().is_some_and(|range| range.password));
    state.set_text(OTHERS, others.iter().map(|range| range.name.to_lowercase()).collect::<Vec<_>>().join("\n"));
    match own.first() {
        Some(range) => {
            state.set_text(TITLE, range.name.clone());
            state.set_text(CELLS, cells(range));
            if range.password {
                state.set_text(NOTE, "The range keeps its password when you leave the box empty.");
            }
        }
        None => {
            let taken = |name: &str| others.iter().any(|range| range.name.eq_ignore_ascii_case(name));
            state.set_text(TITLE, (1..).map(|number| format!("Range{number}")).find(|name| !taken(name)).unwrap_or_default());
            state.set_text(CELLS, format!("={}", target.areas.iter().map(|area| super::absolute_area(*area)).collect::<Vec<_>>().join(",")));
        }
    }
    Live::Ready(())
}

fn change(state: &State, target: &Target) -> Result<Commit, String> {
    let name = state.text(TITLE).trim().to_owned();
    if name.is_empty() {
        return Err("Type a title for the range.".into());
    }
    if state.text(OTHERS).lines().any(|other| other == name.to_lowercase()) {
        return Err("Another range has this title.".into());
    }
    let text = state.text(CELLS).trim();
    let areas: Option<Vec<Area>> = text.strip_prefix('=').unwrap_or(text).split(',').map(|part| super::parse_range(part, target.sheet)).collect();
    let areas = areas.ok_or("Reference isn't valid.")?;
    let password = Password::new(state.text(PASSWORD));
    let keep_password = password.is_empty() && state.flag(HELD) == Some(true);
    Ok(Commit::EditRange(Step::Change(Plan { to: EditRangeChange { name, areas, keep_password }, password })))
}

static CONFIRM: Family = {
    let mut family = family(
        "confirm-range-password",
        "Confirm Password",
        |_| spec("confirm-range-password", "Confirm Password", "OK", vec![Field::new(AGAIN, "&Reenter password to proceed.", SECRET)]),
        Family::ready,
        |state, _| Ok(Commit::EditRange(Step::Confirm(Password::new(state.text(AGAIN))))),
    );
    family.end = |session| {
        confirmed(session);
    };
    family
};

static UNLOCK: Family = family(
    "unlock-range",
    "Unlock Range",
    |_| spec("unlock-range", "Unlock Range", "OK", vec![
        Field::new(NOTE, "A cell you are trying to change is password protected.", Kind::Note),
        Field::new(PASSWORD, "Enter the &password to change this cell:", SECRET),
    ]),
    Family::ready,
    |state, _| Ok(Commit::EditRange(Step::Unlock(Password::new(state.text(PASSWORD))))),
);

/// What follows the OK of one of these dialogs, which has closed. `confirmed` is what [`confirmed`] gave.
pub(crate) fn proceed(session: Session, target: Target, step: Step, confirmed: Option<Plan>) -> Result<(), String> {
    let name = held(session).name.get_value();
    match (step, confirmed) {
        (Step::Change(plan), _) if plan.password.is_empty() => run(session, target, name, Some(plan.to), None),
        (Step::Change(plan), _) => {
            open_with_target(session, &CONFIRM, || Ok(target))?;
            held(session).plan.set_value(Some(plan));
        }
        (Step::Confirm(again), Some(plan)) if again == plan.password => run(session, target, name, Some(plan.to), Some(again)),
        (Step::Confirm(_), _) => {
            open_with_target(session, if name.is_some() { &MODIFY_RANGE } else { &NEW_RANGE }, || Ok(target))?;
            dialog::say(session, super::protection::NOT_IDENTICAL.into());
        }
        (Step::Unlock(password), _) => {
            let range = name.ok_or("The range is not there any more.")?;
            session.operate_with_secret(Some(password.take()), move |credential| Operation::UnlockRange {
                workbook: target.workbook,
                sheet: target.sheet,
                range,
                credential: credential.expect("a password was given"),
            });
        }
    }
    Ok(())
}

/// Makes the change and shows the list again.
fn run(session: Session, target: Target, range: Option<String>, to: Option<EditRangeChange>, password: Option<Password>) {
    let (workbook, sheet) = (target.workbook, target.sheet);
    let make = move |credential| Operation::ChangeEditRange { workbook, sheet, range, to, credential };
    session.operate_with_secret_then(password.map(Password::take), make, move |done| {
        if let Ok(stamp) = done {
            held(session).changed.set_value(Some(stamp));
            let _ = open_with_target(session, &FAMILY, || Ok(target));
        }
    });
}

/// The range that asks for a password before `at` can be changed.
fn guard(session: Session, at: Key) -> Option<String> {
    let sheet = untrack(|| sheet_of(session, Sheet(at.0, at.1)))?;
    sheet.protection?;
    let holds = |range: &&EditRange| range.areas.iter().any(|Area(first, last)| {
        (first.2..=last.2).contains(&at.2) && (first.3..=last.3).contains(&at.3)
    });
    let around: Vec<_> = sheet.edit_ranges.iter().filter(holds).collect();
    if around.iter().any(|range| range.open) {
        return None;
    }
    around.first().map(|range| range.name.clone())
}

/// Asks for the password of the range that guards `at`. `false` when none does.
pub(crate) fn ask(session: Session, at: Key) -> bool {
    let Some(name) = guard(session, at) else { return false };
    let opened = untrack(|| open_with_target(session, &UNLOCK, || Target::selection(session))).is_ok();
    if opened {
        held(session).name.set_value(Some(name));
    }
    opened
}

/// Asks for a range's password when an edit was refused for want of it. The shell mounts it once.
pub(crate) fn follow_refusals(session: Session) {
    Effect::new(move |_| {
        let Some(Refusal::Protected(SourceRef::Cells { areas, .. })) = session.last_refusal() else { return };
        // The refusal is over with the question, so the next one asks again.
        if areas.first().is_some_and(|area| ask(session, area.0)) {
            untrack(|| session.say(""));
        }
    });
}
