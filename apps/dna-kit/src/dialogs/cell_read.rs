//! One active-cell watch for the open worksheet dialog, pinned to its target revision.
use crate::{Live, Session, dialog::Target};
use calc_skin::{Coverage, Interest, Refusal, WorkbookCell, grid::Area, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::Cells>>>);

pub(super) fn begin(session: Session, target: &Target) {
    let interest = Interest::Areas(vec![Area(target.active, target.active)]);
    session
        .local::<Reading>()
        .0
        .set(Some(session.watch(query::Cells { interest })));
}

pub(super) fn end(session: Session) {
    if let Some(watch) = session
        .local::<Reading>()
        .0
        .try_update(Option::take)
        .flatten()
    {
        session.unwatch(watch);
    }
}

pub(super) fn read(session: Session, target: &Target) -> Live<Option<WorkbookCell>> {
    let Some(watch) = session.local::<Reading>().0.get() else {
        return Live::Loading;
    };
    match session.read(watch) {
        Live::Ready(answer)
            if answer.stamp.workbook == target.workbook
                && answer.stamp.model == target.revision =>
        {
            if answer.coverage != Coverage::Complete {
                return Live::Refused(Refusal::Invalid {
                    reason: "Cannot read the selected cell.".into(),
                });
            }
            Live::Ready(answer.body.cells.iter().find(|cell| cell.at == target.active).cloned())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}
