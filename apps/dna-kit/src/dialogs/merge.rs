//! Home > Merge & Center: Merge & Center, Merge Across, Merge Cells and Unmerge Cells (dc-971p.73).
//!
//! Each command reads the selection's merge state from the workbook first. A merge that would
//! clear a value outside the cell each merged area keeps asks first, as Excel's does, and OK
//! merges at the revision the command read. Merge & Center over a selection of merged cells
//! splits them, as Excel's toggle button does.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, open_with_target};
use crate::{InputMode, Session, ViewCommand};
use calc_skin::query::CellFormatFor;
use dna_skin_runtime::edits::{MERGE_WARNING, Merge, Plan, plan};

pub const CENTER: &str = "classic.merge-center";
pub const ACROSS: &str = "classic.merge-across";
pub const CELLS: &str = "classic.merge-cells";
pub const UNMERGE: &str = "classic.unmerge-cells";

const MESSAGE: FieldId = "merge.message";

fn question(merge: Merge) -> &'static Family {
    match merge {
        Merge::Across => &ACROSS_WARNING,
        Merge::Cells => &CELLS_WARNING,
        Merge::Center | Merge::Unmerge => &CENTER_WARNING,
    }
}

const fn warning(command: &'static str, commit: fn(&State, &Target) -> Result<Commit, String>) -> Family {
    Family {
        id: "merge-warning",
        command,
        label: "Merge Cells",
        chords: &[],
        when: "mode:ready && writable",
        target: Target::selection,
        spec: |_| Spec {
            id: "merge-warning",
            title: calc_identity::THIS.name,
            accept: "OK",
            tabs: vec![Tab {
                id: "merge-warning",
                label: "Merge Cells",
                fields: vec![Field::new(MESSAGE, MERGE_WARNING, Kind::Note)],
            }],
        },
        begin: Family::no_read,
        poll: Family::ready,
        end: Family::no_end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit,
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

fn commit(merge: Merge, target: &Target) -> Result<Commit, String> {
    Ok(Commit::Edit(target.batch(merge.label(), merge.change(target.areas.clone()))))
}

pub static CENTER_WARNING: Family = warning("classic.merge-center.confirm", |_, target| commit(Merge::Center, target));
pub static ACROSS_WARNING: Family = warning("classic.merge-across.confirm", |_, target| commit(Merge::Across, target));
pub static CELLS_WARNING: Family = warning("classic.merge-cells.confirm", |_, target| commit(Merge::Cells, target));

fn run(session: Session, merge: Merge) -> Result<(), String> {
    let target = Target::selection(session)?;
    let view = session.view();
    let request = CellFormatFor { areas: target.areas.clone(), active: target.active };
    session.ask_in_turn(request, move |result| {
        let current = Target::selection(session).ok();
        if current.as_ref() != Some(&target) || session.view() != view || session.mode() != InputMode::Ready {
            return;
        }
        let facts = match result {
            Ok(answer) if answer.stamp.workbook == target.workbook && answer.stamp.model == target.revision => answer.body,
            Ok(_) => return,
            Err(reason) => return session.refuse(reason),
        };
        match plan(merge, &facts) {
            Plan::Nothing => {}
            Plan::Apply(applied) => session.submit(target.batch(merge.label(), applied.change(target.areas.clone()))),
            Plan::Ask(asked) => {
                let family = question(asked);
                let opened = target.clone();
                if let Err(reason) = open_with_target(session, family, move || Ok(opened)) {
                    session.refuse(calc_skin::Refusal::Invalid { reason });
                }
            }
        }
    });
    Ok(())
}

pub fn commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    [CENTER, ACROSS, CELLS, UNMERGE]
        .into_iter()
        .map(|id| {
            let merge = dna_skin_runtime::edits::merge(id).expect("a merge command");
            ViewCommand::new(view, id, merge.label(), &[], move |_| run(session, merge)).when("mode:ready && writable")
        })
        .collect()
}
