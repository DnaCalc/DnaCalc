//! The right-click menu of a PivotTable's cells, which takes the place of the ordinary one, and the commands behind its
//! entries. Sort follows Microsoft's page "Sort data in a PivotTable or PivotChart".

use std::sync::Arc;

use calc_skin::{FilterContent, ModelChange, PivotCalculation, PivotCell, PivotEdit, PivotFacts, PivotFieldSettings, PivotFieldSubtotals, PivotPlace, PivotShown, PivotSummary, query};
use dna_kit::commands::{PivotState, StateBinding};
use dna_kit::dialogs::{format_cells, pivot_field, pivot_options, pivot_sort, pivot_value};
use dna_kit::pivots::{ActivePivot, FieldArea, FieldListDisplay, Slot, automatic_caption, removed};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

use super::cell_menu::Entry;
use super::{contains_cell, model_batch, pivot_detail};

pub(super) const REFRESH: &str = "calc.refresh-pivot";
const FORMULAS: &str = "grid.pivot-list-formulas";
const FIELD_LIST: &str = "grid.pivot-field-list";
const NUMBER_FORMAT: &str = "grid.pivot-number-format";
const DETAILS: &str = "grid.pivot-show-details";
const SETTINGS: &str = "grid.pivot-field-settings";
const SUBTOTAL: &str = "grid.pivot-subtotal-field";
const ASCENDING: &str = "grid.pivot-sort-ascending";
const DESCENDING: &str = "grid.pivot-sort-descending";
pub(super) const REMOVE: &str = "grid.pivot-remove-field";
pub(super) const REMOVE_VALUES: &str = "grid.pivot-remove-values";
pub(super) const DELETE: &str = "grid.pivot-delete";

/// The ways that Summarize Values By offers itself; More Options has the others.
const SUMMARIES: [(&str, &str, PivotSummary); 6] = [
    ("grid.pivot-summarize-sum", "Sum", PivotSummary::Sum),
    ("grid.pivot-summarize-count", "Count", PivotSummary::Count),
    ("grid.pivot-summarize-average", "Average", PivotSummary::Average),
    ("grid.pivot-summarize-max", "Max", PivotSummary::Max),
    ("grid.pivot-summarize-min", "Min", PivotSummary::Min),
    ("grid.pivot-summarize-product", "Product", PivotSummary::Product),
];

const SHOW_OPTIONS: &str = "grid.pivot-show-values-options";
/// The entries of Show Values As. Those with a base field open Value Field Settings with the calculation chosen.
const CALCULATIONS: [(&str, &str, PivotCalculation); 15] = [
    ("grid.pivot-show-none", "No Calculation", PivotCalculation::None),
    ("grid.pivot-show-percent-of-total", "% of Grand Total", PivotCalculation::PercentOfTotal),
    ("grid.pivot-show-percent-of-column", "% of Column Total", PivotCalculation::PercentOfColumn),
    ("grid.pivot-show-percent-of-row", "% of Row Total", PivotCalculation::PercentOfRow),
    ("grid.pivot-show-percent-of", "% Of…", PivotCalculation::PercentOf),
    ("grid.pivot-show-percent-of-parent-row", "% of Parent Row Total", PivotCalculation::PercentOfParentRow),
    ("grid.pivot-show-percent-of-parent-column", "% of Parent Column Total", PivotCalculation::PercentOfParentColumn),
    ("grid.pivot-show-percent-of-parent", "% of Parent Total…", PivotCalculation::PercentOfParent),
    ("grid.pivot-show-difference", "Difference From…", PivotCalculation::Difference),
    ("grid.pivot-show-percent-difference", "% Difference From…", PivotCalculation::PercentDifference),
    ("grid.pivot-show-running-total", "Running Total In…", PivotCalculation::RunningTotal),
    ("grid.pivot-show-percent-of-running-total", "% Running Total In…", PivotCalculation::PercentOfRunningTotal),
    ("grid.pivot-show-rank-ascending", "Rank Smallest to Largest…", PivotCalculation::RankAscending),
    ("grid.pivot-show-rank-descending", "Rank Largest to Smallest…", PivotCalculation::RankDescending),
    ("grid.pivot-show-index", "Index", PivotCalculation::Index),
];

/// The PivotTable with the active cell.
pub(super) fn table(session: Session) -> Option<Arc<PivotFacts>> {
    let at = session.active()?;
    session.local::<ActivePivot>().0.get().filter(|facts| contains_cell(&[facts.area], at))
}

/// Where `field` stands among the rows and the columns.
pub(super) fn slot(facts: &PivotFacts, field: PivotPlace) -> Option<Slot> {
    let held = &facts.arrangement;
    [(FieldArea::Rows, &held.rows), (FieldArea::Columns, &held.columns)].into_iter()
        .find_map(|(area, places)| Some(Slot { area, at: places.iter().position(|place| *place == field)? }))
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
    Some((slot(facts, PivotPlace::Field(field))?, facts.fields.get(field as usize)?.name.clone()))
}

/// Whether the entry `command` has a tick for `cell`: how its value field sums up and what its totals are shown as, or
/// that its field has subtotals.
pub(super) fn ticked(session: Session, cell: &PivotCell, command: &str) -> bool {
    if let Some((.., own)) = CALCULATIONS.iter().find(|(id, ..)| *id == command) {
        return cell.shown == Some(*own);
    }
    current(session, cell) == Some(command)
}

fn current(session: Session, cell: &PivotCell) -> Option<&'static str> {
    let facts = table(session)?;
    if let Some(field) = cell.label.filter(|_| cell.value.is_none()) {
        let subtotals = &facts.fields.get(field as usize)?.settings.subtotals;
        return (*subtotals != PivotFieldSubtotals::None).then_some(SUBTOTAL);
    }
    let now = facts.arrangement.values.get(cell.value? as usize)?.summary;
    SUMMARIES.iter().find(|(.., own)| *own == now).map(|(id, ..)| *id)
}

/// The entries for `cell`. The names are those of Copy and of the entries that open a submenu.
pub(super) fn items(session: Session, cell: &PivotCell, [copy, sort, summarize, show, filter, detail, shift]: [&'static str; 7]) -> Vec<Entry> {
    let mut items: Vec<Entry> = vec![(copy, "Copy".into()), (format_cells::OPEN, "Format Cells…".into())];
    if cell.value.is_some() {
        items.push((NUMBER_FORMAT, "Number Format…".into()));
    }
    items.extend([(REFRESH, "Refresh".into()), (DELETE, "Delete PivotTable".into())]);
    // The heading over the labels has nothing to sort in this menu (Excel 16.0.20625, dc-2y7n7).
    if cell.value.is_some() || cell.label.is_some() {
        items.push((sort, "Sort".into()));
    }
    if cell.item.is_some() {
        items.push((filter, "Filter".into()));
    }
    if let Some((slot, name)) = table(session).filter(|facts| facts.fixed.is_none()).and_then(|facts| shown(&facts, cell)) {
        let label = slot.area != FieldArea::Values;
        if label {
            items.push((SUBTOTAL, format!("Subtotal \u{201c}{name}\u{201d}").into()));
            if cell.item.is_some() {
                items.push((detail, "Expand/Collapse".into()));
                items.extend(super::pivot_item_menu::groups());
                items.push((shift, "Move".into()));
            }
        }
        items.push((REMOVE, format!("Remove \u{201c}{name}\u{201d}").into()));
        if cell.heading && table(session).is_some_and(|facts| facts.arrangement.values.len() > 1) {
            items.push((REMOVE_VALUES, "Remove Values".into()));
        }
        if label {
            items.push((SETTINGS, "Field Settings…".into()));
        }
    }
    if cell.value.is_some() {
        items.extend([(summarize, "Summarize Values By".into()), (show, "Show Values As".into())]);
        if !cell.heading {
            items.push((DETAILS, "Show Details".into()));
        }
        items.push((SETTINGS, "Value Field Settings…".into()));
    }
    items.push((pivot_options::OPTIONS, "PivotTable Options…".into()));
    let shown = session.local::<FieldListDisplay>().beside(&session.view());
    items.push((FIELD_LIST, if shown { "Hide Field List" } else { "Show Field List" }.into()));
    items
}

/// The ways to sort from `cell`, named after what decides the order.
pub(super) fn sorts(cell: &PivotCell) -> Vec<Entry> {
    let content = cell.sort.map_or(FilterContent::Text, |sort| sort.content);
    let [(ascending, _), (descending, _)] = pivot_sort::orders(content);
    vec![(ASCENDING, ascending.into()), (DESCENDING, descending.into()), super::pivot_item_menu::more_sort()]
}

/// The entries of Summarize Values By.
pub(super) fn summaries() -> Vec<(&'static str, &'static str)> {
    SUMMARIES.iter().map(|(id, label, _)| (*id, *label)).chain([(SETTINGS, "More Options…")]).collect()
}

/// The entries of Show Values As.
pub(super) fn shows() -> Vec<(&'static str, &'static str)> {
    CALCULATIONS.iter().map(|(id, label, _)| (*id, *label)).chain([(SHOW_OPTIONS, "More Options…")]).collect()
}

/// Asks what the active cell shows, for a command that needs it.
pub(super) fn with_cell(session: Session, then: impl FnOnce(PivotCell) + 'static) -> Result<(), String> {
    let at = session.active().ok_or("Select a cell of a PivotTable.")?;
    session.ask_once(query::PivotCellAt { at }, move |answer| match answer {
        Ok(answer) if session.stamp() == Some(answer.stamp) && session.active() == Some(at) => {
            then(answer.body.unwrap_or_default());
        }
        Ok(_) => {}
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

pub(super) fn refuse(session: Session, reason: &str) {
    session.refuse(calc_skin::Refusal::Invalid { reason: reason.into() });
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let sort = |id: &'static str, label: &'static str, descending: bool| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let at = session.active().ok_or("Select a cell of a PivotTable.")?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            session.submit(model_batch(stamp, pivot_sort::LABEL, ModelChange::SortPivotFrom { at, descending, across: false }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any))
    };
    // Value Field Settings, on `tab` where one is named, or Field Settings of a row or column field.
    let settings = |id: &'static str, label: &'static str, tab: Option<&'static str>| {
        ViewCommand::new(view, id, label, &[], move |_| {
            with_cell(session, move |cell| {
                let Some(value) = cell.value else {
                    return match cell.label.filter(|_| tab.is_none()) {
                        Some(field) => {
                            session.local::<pivot_field::OpenField>().0.set(Some(field));
                            let _ = session.command(pivot_field::FIELD);
                        }
                        None if tab.is_none() => refuse(session, "Select a value or a label of the PivotTable."),
                        None => refuse(session, "Select a value of the PivotTable."),
                    };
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
    let show = |(id, label, calculation): (&'static str, &'static str, PivotCalculation)| {
        ViewCommand::new(view, id, label.trim_end_matches('…'), &[], move |_| {
            with_cell(session, move |cell| {
                let Some((facts, value)) = table(session).zip(cell.value) else {
                    return refuse(session, "Select a value of the PivotTable.");
                };
                if calculation.has_base_field() {
                    session.local::<pivot_value::OpenValue>().0.set(Some(value as usize));
                    session.local::<pivot_value::OpenShown>().0.set(Some(calculation));
                    if session.command(pivot_value::VALUE).is_ok() {
                        dna_kit::dialog::show(session, pivot_value::SHOW_TAB);
                    }
                    return;
                }
                if cell.shown == Some(calculation) {
                    return;
                }
                let shown = Some(PivotShown { calculation, field: None, item: None });
                let change = PivotEdit::Value { value, summary: None, caption: None, shown, number_format: None };
                let Some(stamp) = session.stamp() else { return };
                session.submit(model_batch(stamp, "Show Values As", ModelChange::ChangePivot { at: facts.area.0, change }));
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
        ViewCommand::new(view, SUBTOTAL, "Subtotal Field", &[], move |_| {
            with_cell(session, move |cell| {
                let Some((facts, field)) = table(session).zip(cell.label) else {
                    return refuse(session, "Select a label of the PivotTable.");
                };
                let Some((held, stamp)) = facts.fields.get(field as usize).map(|field| &field.settings).zip(session.stamp()) else { return };
                let subtotals = if held.subtotals == PivotFieldSubtotals::None { PivotFieldSubtotals::Automatic } else { PivotFieldSubtotals::None };
                let change = PivotEdit::Field { field, settings: PivotFieldSettings { subtotals, ..held.clone() } };
                session.submit(model_batch(stamp, "Subtotal Field", ModelChange::ChangePivot { at: facts.area.0, change }));
            })
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        ViewCommand::new(view, DELETE, "Delete PivotTable", &[], move |_| {
            let facts = table(session).ok_or("Select a cell of a PivotTable.")?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            session.submit(model_batch(stamp, "Delete PivotTable", ModelChange::DeletePivot { at: facts.area.0 }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        ViewCommand::new(view, FORMULAS, "List Formulas", &[], move |_| {
            let facts = table(session).ok_or("Select a cell of a PivotTable.")?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            session.submit(model_batch(stamp, "List Formulas", ModelChange::ListPivotFormulas { at: facts.area.0 }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        ViewCommand::new(view, REMOVE_VALUES, "Remove Values", &[], move |_| {
            let facts = table(session).ok_or("Select a cell of a PivotTable.")?;
            let arrangement = slot(&facts, PivotPlace::Values).and_then(|slot| removed(&facts, slot)).ok_or("The PivotTable has one value field at most.")?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            session.submit(model_batch(stamp, "Remove Field", ModelChange::ArrangePivot { at: facts.area.0, arrangement }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
        settings(SETTINGS, "Field Settings", None),
        settings(SHOW_OPTIONS, "Show Values As Options", Some(pivot_value::SHOW_TAB)),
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
    commands.extend(CALCULATIONS.map(show));
    commands.extend(super::pivot_item_menu::commands(view, session));
    commands
}
