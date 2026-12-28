//! What a press on a macro's button offers while nobody has decided about the macros of its workbook: to let them run at
//! Guarded, and then does what the person pressed for. The line above the sheet offers the same, and stays when this one
//! is closed.
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Spec, Tab, Target};
use crate::{Live, Session};
use calc_skin::{MacroSecurity, Operation, Refusal, WorkbookId};
use leptos::prelude::*;

const ABOUT: FieldId = "held-macro.about";
const REACH: FieldId = "held-macro.reach";

/// What Guarded macros can reach, for the line above the sheet and for this question.
pub const REACHES: &str = "Guarded lets them work on this workbook and reach nothing else: not your files, your settings, other programs or \
    the network.";

pub static FAMILY: Family = Family {
    id: "held-macro",
    command: "macro.run-held",
    label: "Run Guarded",
    chords: &[],
    when: "mode:ready",
    target: Target::sheet,
    spec: |_| Spec {
        id: "held-macro",
        title: "Run the macros of this workbook?",
        accept: "Run Guarded",
        tabs: vec![Tab {
            id: "held-macro",
            label: "Macros",
            fields: vec![
                Field::new(
                    ABOUT,
                    "The macros of this workbook are off. Somebody wrote them, and they run only when you say so. That also starts \
                     the macros that run by themselves, such as when the workbook opens or a cell changes.",
                    Kind::Note,
                ),
                Field::new(REACH, REACHES, Kind::Note),
            ],
        }],
    },
    begin: |session, _| {
        let local = session.local::<Local>();
        local.press.set(local.next.try_update(Option::take).flatten());
    },
    poll: |session, _, _| match session.summary().and_then(|book| book.file_macros) {
        Some(file) if file.offers_guarded() => Live::Ready(()),
        _ => Live::Refused(Refusal::Invalid { reason: "No macros wait for you in this workbook.".into() }),
    },
    end: Family::no_end,
    enabled: |_, _| true,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |_, _| Ok(Commit::Nothing),
    done: |session, target, _| {
        let press = session.local::<Local>().press.try_update(Option::take).flatten();
        run_guarded(session, target.workbook, move |started| {
            if let Some(press) = press.filter(|_| started) {
                session.operate(press, None);
            }
        });
    },
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Local {
    /// The press that waits for the person's answer.
    press: RwSignal<Option<Operation>>,
    /// The press that the question that opens next is about.
    next: RwSignal<Option<Operation>>,
    /// The macros were allowed and are being started, which takes seconds in a workbook with much code.
    starting: RwSignal<bool>,
}

/// Whether macros that the person allowed are being started.
pub fn starting(session: Session) -> bool {
    session.local::<Local>().starting.get()
}

/// Starts the macros of `workbook` at Guarded: the person's word on this one file. `then` hears whether they started.
pub fn run_guarded(session: Session, workbook: WorkbookId, then: impl FnOnce(bool) + 'static) {
    let level = Some(MacroSecurity::Guarded);
    let starting = session.local::<Local>().starting;
    starting.set(true);
    session.operate_then(Operation::SetWorkbookMacros { workbook, level, unblock: false }, None, move |result| {
        starting.set(false);
        let started = result.is_ok();
        if let Err(why) = result {
            session.refuse(why);
        }
        then(started);
    });
}

/// The press `operation` was refused with `why`. Where that is because the macros of the file wait for the person, asks
/// them, and presses again when they say yes.
pub fn offer(session: Session, operation: Operation, why: &Refusal) {
    let held = matches!(why, Refusal::Invalid { reason } if reason == calc_skin::MACRO_IS_OFF);
    let waits = session.summary().and_then(|book| book.file_macros).is_some_and(|file| file.offers_guarded());
    if held && waits {
        let next = session.local::<Local>().next;
        next.set(Some(operation));
        if dialog::open_with_target(session, &FAMILY, || Target::sheet(session)).is_err() {
            next.set(None);
        }
    }
}
