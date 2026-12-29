//! A mini-App: a workbook that opens as its App and shows nothing else (docs/design/front-end/MINI_APPS.md).
//!
//! The workbook says so with an arrangement of its App alone. The window follows that when the workbook opens, without
//! asking, because it gives the file no rights: the person's settings stay as they are, and "Show the workbook" is
//! always in the menu. The lock on that way in is the workbook's own protection, as in Excel.

use calc_skin::query::ViewPartFacts;
use calc_skin::{Arrangement, Operation, ViewId, WorkbookId};
use dna_skin_runtime::suggestion::{self, Suggestion};
use leptos::prelude::*;

use super::*;
use crate::session::ViewCause;
use crate::{Seam, ViewCommand};

/// Shows the whole workbook in a window that shows only its App.
pub const SHOW_WORKBOOK: &str = "app.show-workbook";
/// Shows only the App again.
pub const APP_ONLY: &str = "app.only";

/// What the window made of the open workbook when it came: whether it shows the App alone.
#[derive(Clone, Copy, Default)]
struct Shown(RwSignal<Option<(WorkbookId, bool)>>);

fn alone() -> Suggestion {
    Suggestion { arrangement: Arrangement::app_only(), views: Vec::new(), missing: Vec::new() }
}

/// Whether a workbook says that it opens as its App alone.
pub fn stated(part: &ViewPartFacts) -> bool {
    let app = Arrangement::app_only();
    suggestion::read(part, &app).is_ok_and(|said| said.is_some_and(|said| {
        !said.arrangement.switch && said.arrangement.views == app.views && said.arrangement.tools.is_empty()
    }))
}

/// Whether the open workbook says so.
pub fn is_one(session: Session) -> bool {
    suggest::part(session).is_some_and(|(_, part)| stated(&part))
}

/// Whether the window shows the App alone now.
pub fn shows_only_app(session: Session) -> bool {
    session.local::<Shown>().0.get().is_some_and(|(_, alone)| alone)
}

/// Decides once for each workbook, as soon as its presentation is here. A workbook that is made into a mini-App stays
/// open as it is for the person who makes it.
pub(crate) fn follow(session: Session) {
    let shown = session.local::<Shown>().0;
    let Some(workbook) = untrack(|| session.stamp()).map(|stamp| stamp.workbook) else { return };
    let decided = shown.get_untracked();
    if decided.is_some_and(|(of, _)| of == workbook) {
        return;
    }
    let was_alone = decided.is_some_and(|(_, alone)| alone);
    let now = untrack(|| suggest::part(session)).map(|(_, part)| {
        let app = ViewId(Arrangement::APP.into());
        let readable = || untrack(|| session.find_view(&app)).is_some_and(|view| view.missing(&part).is_none());
        stated(&part) && amendable(session).is_ok() && readable()
    });
    match now {
        Some(alone) => {
            shown.set(Some((workbook, alone)));
            if alone || was_alone {
                turn(session, alone);
                session.show_alone();
            }
        }
        // The last workbook's App has nothing to do with this one, which is still being read.
        None if was_alone => {
            shown.set(None);
            turn(session, false);
            session.show_alone();
        }
        None => {}
    }
}

fn turn(session: Session, alone_now: bool) {
    session.local::<Arranging>().held.update_value(|held| {
        if let Some(held) = held {
            held.app = alone_now.then(alone);
        }
    });
    settle(session);
}

fn set(session: Session, alone_now: bool) {
    let Some(workbook) = untrack(|| session.stamp()).map(|stamp| stamp.workbook) else { return };
    session.local::<Shown>().0.set(Some((workbook, alone_now)));
    turn(session, alone_now);
}

fn ready(session: Session) -> Result<(), String> {
    match session.mode().editing() || !matches!(session.seam(), Seam::Idle) {
        true => Err("Finish the entry first.".into()),
        false => Ok(()),
    }
}

/// The person's way in. A protection with a password asks for it.
pub fn show_workbook(session: Session) -> Result<(), String> {
    ready(session)?;
    if !untrack(|| shows_only_app(session)) {
        return Err("The workbook is shown already.".into());
    }
    if untrack(|| needs_password(session)) {
        return crate::dialogs::protection::ask_to_look_inside(session);
    }
    look_inside(session);
    Ok(())
}

pub fn needs_password(session: Session) -> bool {
    session.summary().and_then(|book| book.structure).is_some_and(|held| held.password)
}

fn look_inside(session: Session) {
    set(session, false);
    let grid = untrack(|| super::grid::look(session));
    if session.request_view(grid, ViewCause::Person).is_err() {
        session.show_alone();
    }
}

/// The workbook opens for the person who knows its password. The protection stays.
pub(crate) fn give_password(session: Session, workbook: WorkbookId, password: String) {
    session.operate_with_secret_then(Some(password), move |credential| Operation::CheckStructurePassword {
        workbook,
        credential,
    }, move |answer| {
        if answer.is_ok() && untrack(|| session.stamp()).is_some_and(|stamp| stamp.workbook == workbook) {
            look_inside(session);
        }
    });
}

fn app_only(session: Session) -> Result<(), String> {
    ready(session)?;
    amend_ready(session)?;
    if !untrack(|| is_one(session)) {
        return Err("This workbook does not open as an App.".into());
    }
    set(session, true);
    Ok(())
}

pub fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(SHOW_WORKBOOK, "Show the workbook", &[], move |_| show_workbook(session)).when("!editing"),
        ViewCommand::global(APP_ONLY, "Show only the App", &[], move |_| app_only(session)).when("!editing"),
    ]
}

/// Makes the workbook open as its App alone. The window stays as it is.
pub fn state(session: Session) -> Result<(), String> {
    amend_ready(session)?;
    suggest::write(session, alone(), "Open as an App", || {})
}

/// Excel's Protect Workbook, or Unprotect Workbook where it is protected.
pub fn protect(session: Session) -> Result<(), String> {
    crate::dialogs::protection::protect_workbook(session)
}
