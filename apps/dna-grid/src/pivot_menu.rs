//! The right-click menu of a PivotTable's cells, which takes the place of the ordinary one, and the commands behind its
//! entries. Sort follows Microsoft's page "Sort data in a PivotTable or PivotChart".

use calc_skin::{FilterContent, ModelChange, PivotCell, query};
use dna_kit::commands::{PivotState, StateBinding};
use dna_kit::dialogs::{format_cells, pivot_sort, pivot_value};
use dna_kit::pivots::FieldListDisplay;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

use super::{model_batch, pivot_detail};

pub(super) const REFRESH: &str = "calc.refresh-pivot";
const FIELD_LIST: &str = "grid.pivot-field-list";
const DETAILS: &str = "grid.pivot-show-details";
const SETTINGS: &str = "grid.pivot-field-settings";
const ASCENDING: &str = "grid.pivot-sort-ascending";
const DESCENDING: &str = "grid.pivot-sort-descending";

/// The entries for `cell`. `sort` is the entry that opens the submenu of [`sorts`].
pub(super) fn items(session: Session, cell: &PivotCell, copy: &'static str, sort: &'static str) -> Vec<(&'static str, &'static str)> {
    let mut items = vec![(copy, "Copy"), (format_cells::OPEN, "Format Cells…"), (REFRESH, "Refresh"), (sort, "Sort")];
    if cell.value.is_some() {
        items.extend([(DETAILS, "Show Details"), (SETTINGS, "Value Field Settings…")]);
    }
    let shown = session.local::<FieldListDisplay>().beside(&session.view());
    items.push((FIELD_LIST, if shown { "Hide Field List" } else { "Show Field List" }));
    items
}

/// The two ways to sort from `cell`, named after what decides the order.
pub(super) fn sorts(cell: &PivotCell) -> Vec<(&'static str, &'static str)> {
    let content = cell.sort.map_or(FilterContent::Text, |sort| sort.content);
    let [(ascending, _), (descending, _)] = pivot_sort::orders(content);
    vec![(ASCENDING, ascending), (DESCENDING, descending)]
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let sort = |id: &'static str, label: &'static str, descending: bool| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let at = session.active().ok_or("Select a cell of a PivotTable.")?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            session.submit(model_batch(stamp, pivot_sort::LABEL, ModelChange::SortPivotFrom { at, descending }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    vec![
        sort(ASCENDING, "Sort PivotTable Ascending", false),
        sort(DESCENDING, "Sort PivotTable Descending", true),
        ViewCommand::new(view, DETAILS, "Show Details", &[], move |_| {
            pivot_detail::show(session, session.active().ok_or("Select a cell of a PivotTable.")?);
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        ViewCommand::new(view, SETTINGS, "Field Settings", &[], move |_| {
            let at = session.active().ok_or("Select a cell of a PivotTable.")?;
            session.ask_once(query::PivotCellAt { at }, move |answer| {
                let value = match answer {
                    Ok(answer) if session.stamp() == Some(answer.stamp) && session.active() == Some(at) => answer.body.and_then(|cell| cell.value),
                    Ok(_) => return,
                    Err(reason) => return session.refuse(reason),
                };
                let Some(value) = value else {
                    return session.refuse(calc_skin::Refusal::Invalid {
                        reason: "Select a value of the PivotTable. The settings of a row or column field are not offered yet.".into(),
                    });
                };
                session.local::<pivot_value::OpenValue>().0.set(Some(value as usize));
                let _ = session.command(pivot_value::VALUE);
            });
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
    ]
}
