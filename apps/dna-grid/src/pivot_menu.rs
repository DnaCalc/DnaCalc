//! The right-click menu of a PivotTable's cells, which takes the place of the ordinary one, and the commands behind its
//! entries. Sort follows Microsoft's page "Sort data in a PivotTable or PivotChart".

use std::sync::Arc;

use calc_skin::{FilterContent, ModelChange, PivotCell, PivotEdit, PivotFacts, PivotPlace, PivotSummary, query};
use dna_kit::commands::{PivotState, StateBinding};
use dna_kit::dialogs::{format_cells, pivot_sort, pivot_value};
use dna_kit::pivots::{ActivePivot, FieldArea, FieldListDisplay, Slot, automatic_caption, removed};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

use super::cell_menu::Entry;
use super::{contains_cell, model_batch, pivot_detail};

pub(super) const REFRESH: &str = "calc.refresh-pivot";
const FIELD_LIST: &str = "grid.pivot-field-list";
const NUMBER_FORMAT: &str = "grid.pivot-number-format";
const DETAILS: &str = "grid.pivot-show-details";
const SETTINGS: &str = "grid.pivot-field-settings";
const ASCENDING: &str = "grid.pivot-sort-ascending";
const DESCENDING: &str = "grid.pivot-sort-descending";
pub(super) const REMOVE: &str = "grid.pivot-remove-field";

/// The ways that Summarize Values By offers itself; More Options has the others.
const SUMMARIES: [(&str, &str, PivotSummary); 6] = [
    ("grid.pivot-summarize-sum", "Sum", PivotSummary::Sum),
    ("grid.pivot-summarize-count", "Count", PivotSummary::Count),
    ("grid.pivot-summarize-average", "Average", PivotSummary::Average),
    ("grid.pivot-summarize-max", "Max", PivotSummary::Max),
    ("grid.pivot-summarize-min", "Min", PivotSummary::Min),
    ("grid.pivot-summarize-product", "Product", PivotSummary::Product),
];

/// The PivotTable with the active cell.
fn table(session: Session) -> Option<Arc<PivotFacts>> {
    let at = session.active()?;
    session.local::<ActivePivot>().0.get().filter(|facts| contains_cell(&[facts.area], at))
}

/// The entry of the PivotTable's areas that `cell` shows, with its name.
fn shown(facts: &PivotFacts, cell: &PivotCell) -> Option<(Slot, String)> {
    let held = &facts.arrangement;
    if let Some(at) = cell.value {
        let value = held.values.get(at as usize)?;
        let name = if value.caption.is_empty() { automatic_caption(facts, value.summary, value.field) } else { value.caption.clone() };
        return Some((Slot { area: FieldArea::Values, at: at as usize }, name));
    }
    let field = cell.label?;
    let (area, at) = [(FieldArea::Rows, &held.rows), (FieldArea::Columns, &held.columns)].into_iter()
        .find_map(|(area, places)| Some((area, places.iter().position(|place| *place == PivotPlace::Field(field))?)))?;
    Some((Slot { area, at }, facts.fields.get(field as usize)?.name.clone()))
}

/// The entry of [`summaries`] that `cell`'s value field has now.
pub(super) fn summary(session: Session, cell: &PivotCell) -> Option<&'static str> {
    let now = table(session)?.arrangement.values.get(cell.value? as usize)?.summary;
    SUMMARIES.iter().find(|(.., own)| *own == now).map(|(id, ..)| *id)
}

/// The entries for `cell`. `sort` and `summarize` open the submenus of [`sorts`] and [`summaries`].
pub(super) fn items(session: Session, cell: &PivotCell, copy: &'static str, sort: &'static str, summarize: &'static str) -> Vec<Entry> {
    let mut items: Vec<Entry> = vec![(copy, "Copy".into()), (format_cells::OPEN, "Format Cells…".into())];
    if cell.value.is_some() {
        items.push((NUMBER_FORMAT, "Number Format…".into()));
    }
    items.extend([(REFRESH, "Refresh".into()), (sort, "Sort".into())]);
    if let Some((_, name)) = table(session).filter(|facts| facts.fixed.is_none()).and_then(|facts| shown(&facts, cell)) {
        items.push((REMOVE, format!("Remove \u{201c}{name}\u{201d}").into()));
    }
    if cell.value.is_some() {
        items.extend([(summarize, "Summarize Values By".into()), (DETAILS, "Show Details".into()), (SETTINGS, "Value Field Settings…".into())]);
    }
    let shown = session.local::<FieldListDisplay>().beside(&session.view());
    items.push((FIELD_LIST, if shown { "Hide Field List" } else { "Show Field List" }.into()));
    items
}

/// The two ways to sort from `cell`, named after what decides the order.
pub(super) fn sorts(cell: &PivotCell) -> Vec<(&'static str, &'static str)> {
    let content = cell.sort.map_or(FilterContent::Text, |sort| sort.content);
    let [(ascending, _), (descending, _)] = pivot_sort::orders(content);
    vec![(ASCENDING, ascending), (DESCENDING, descending)]
}

/// The entries of Summarize Values By.
pub(super) fn summaries() -> Vec<(&'static str, &'static str)> {
    SUMMARIES.iter().map(|(id, label, _)| (*id, *label)).chain([(SETTINGS, "More Options…")]).collect()
}

/// Asks what the active cell shows, for a command that needs it.
fn with_cell(session: Session, then: impl FnOnce(PivotCell) + 'static) -> Result<(), String> {
    let at = session.active().ok_or("Select a cell of a PivotTable.")?;
    session.ask_once(query::PivotCellAt { at }, move |answer| match answer {
        Ok(answer) if session.stamp() == Some(answer.stamp) && session.active() == Some(at) => {
            then(answer.body.unwrap_or(PivotCell { value: None, label: None, sort: None }));
        }
        Ok(_) => {}
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

fn refuse(session: Session, reason: &str) {
    session.refuse(calc_skin::Refusal::Invalid { reason: reason.into() });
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
    // Value Field Settings, on `tab` where one is named.
    let settings = |id: &'static str, label: &'static str, tab: Option<&'static str>| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_cell(session, move |cell| {
                let Some(value) = cell.value else {
                    return refuse(session, "Select a value of the PivotTable. The settings of a row or column field are not offered yet.");
                };
                session.local::<pivot_value::OpenValue>().0.set(Some(value as usize));
                if session.command(pivot_value::VALUE).is_ok() && let Some(tab) = tab {
                    dna_kit::dialog::show(session, tab);
                }
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    let summarize = |(id, label, summary): (&'static str, &'static str, PivotSummary)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_cell(session, move |cell| {
                let Some((facts, value)) = table(session).zip(cell.value) else {
                    return refuse(session, "Select a value of the PivotTable.");
                };
                if facts.arrangement.values.get(value as usize).is_none_or(|held| held.summary == summary) {
                    return;
                }
                let change = PivotEdit::Value { value, summary: Some(summary), caption: None, shown: None, number_format: None };
                let Some(stamp) = session.stamp() else { return };
                session.submit(model_batch(stamp, "Summarize Values By", ModelChange::ChangePivot { at: facts.area.0, change }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    let mut commands = vec![
        sort(ASCENDING, "Sort PivotTable Ascending", false),
        sort(DESCENDING, "Sort PivotTable Descending", true),
        ViewCommand::new(view, DETAILS, "Show Details", &[], move |_| {
            pivot_detail::show(session, session.active().ok_or("Select a cell of a PivotTable.")?);
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        settings(SETTINGS, "Field Settings", None),
        settings(NUMBER_FORMAT, "Number Format", Some(pivot_value::NUMBER_TAB)),
        ViewCommand::new(view, REMOVE, "Remove Field", &[], move |_| {
            with_cell(session, move |cell| {
                let Some(facts) = table(session) else { return refuse(session, "Select a cell of a PivotTable.") };
                let Some((slot, _)) = shown(&facts, &cell) else {
                    return refuse(session, "Select a value or a label of the PivotTable.");
                };
                let (Some(arrangement), Some(stamp)) = (removed(&facts, slot), session.stamp()) else { return };
                session.submit(model_batch(stamp, "Remove Field", ModelChange::ArrangePivot { at: facts.area.0, arrangement }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
    ];
    commands.extend(SUMMARIES.map(summarize));
    commands
}
