//! One cell watch for the open worksheet dialog, pinned to its target revision.
use crate::{Live, Session, dialog::Target};
use calc_skin::{Coverage, Interest, Refusal, WorkbookCell, grid::Area, query};
use dna_skin_runtime::client::Watch;
use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::Cells>>>);

pub(super) fn begin(session: Session, target: &Target) {
    begin_areas(session, vec![Area(target.active, target.active)]);
}

pub(super) fn begin_areas(session: Session, areas: Vec<Area>) {
    let interest = Interest::Areas(areas);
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
    match cells(session, target) {
        Live::Ready(cells) => Live::Ready(cells.into_iter().find(|cell| cell.at == target.active)),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

pub(super) fn cells(session: Session, target: &Target) -> Live<Vec<WorkbookCell>> {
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
            Live::Ready(answer.body.cells)
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}
