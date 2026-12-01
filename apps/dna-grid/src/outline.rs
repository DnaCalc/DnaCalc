//! Outline marks on row and column headings: each grouped band shows its level, and a group's
//! summary band carries the Hide Detail / Show Detail button (Excel's outline gutter, one cell wide).

use calc_skin::grid::Sheet;
use calc_skin::{Batch, Change, ModelChange, OutlineBand, WorksheetGeometry};
use dna_kit::Session;
use leptos::prelude::*;

/// The outline level of a band and the group whose summary it is, when it grouped or summarises.
fn marks(groups: &[OutlineBand], index: u32) -> (u8, Option<OutlineBand>) {
    let level = groups.iter().filter(|g| (g.first..=g.last).contains(&index)).map(|g| g.level).max().unwrap_or(0);
    let summary = groups.iter().filter(|g| g.summary == index).max_by_key(|g| g.level).copied();
    (level, summary)
}

/// Ctrl+8 hides the outline symbols (the level bars, the +/- buttons and the level buttons) of a worksheet view.
fn symbols(geometry: &Option<WorksheetGeometry>) -> bool {
    geometry.as_ref().is_none_or(|g| g.show_outline_symbols != Some(false))
}

pub(crate) fn heading_marks(
    session: Session,
    sheet: Sheet,
    geometry: &Option<WorksheetGeometry>,
    rows: bool,
    index: u32,
    editable: bool,
) -> impl IntoView {
    let groups = symbols(geometry).then(|| geometry.as_ref().map(|g| if rows { &g.row_groups } else { &g.column_groups })).flatten();
    let (level, summary) = groups.map_or((0, None), |groups| marks(groups, index));
    let axis = if rows { "row" } else { "column" };
    let toggle = summary.map(|group| {
        let show = group.collapsed;
        let label = if show { "Show detail" } else { "Hide detail" };
        view! {
            <button type="button" class="dna-outline-toggle" data-dnacalc="outline-toggle" data-axis=axis
                data-band=index data-level=group.level aria-label=label
                disabled=!editable
                on:pointerdown=move |event| event.stop_propagation()
                on:click=move |event| {
                    event.stop_propagation();
                    let Some(stamp) = session.stamp() else { return; };
                    session.submit(Batch {
                        id: String::new(),
                        workbook: Some(stamp.workbook),
                        base: Some(stamp.model),
                        expects: Vec::new(),
                        selection_seq: None,
                        label: Some(label.into()),
                        changes: vec![Change::Model(ModelChange::OutlineDetail {
                            sheet, rows, first: index, last: index, show,
                        })],
                    });
                }>
                {if show { "+" } else { "\u{2212}" }}
            </button>
        }
    });
    view! {
        {(level > 0).then(|| view! { <span class="dna-outline-level" data-axis=axis data-level=level aria-hidden="true"></span> })}
        {toggle}
    }
}

/// The level buttons in the corner: one set per axis that has groups, levels 1 through the deepest plus one.
pub(crate) fn level_buttons(
    session: Session,
    sheet: Sheet,
    geometry: &Option<WorksheetGeometry>,
    editable: bool,
) -> impl IntoView {
    let set = |rows: bool| {
        let groups = geometry.as_ref().filter(|_| symbols(geometry)).map(|g| if rows { &g.row_groups } else { &g.column_groups })?;
        let deepest = groups.iter().map(|g| g.level).max()?;
        let axis = if rows { "row" } else { "column" };
        let buttons = (1..=(deepest + 1).min(8)).map(|level| {
            let label = format!("Show {axis} outline level {level}");
            view! {
                <button type="button" class="dna-outline-level-button" data-dnacalc="outline-level"
                    data-axis=axis data-level=level aria-label=label.clone() disabled=!editable
                    on:pointerdown=move |event| event.stop_propagation()
                    on:click=move |event| {
                        event.stop_propagation();
                        let Some(stamp) = session.stamp() else { return; };
                        session.submit(Batch {
                            id: String::new(),
                            workbook: Some(stamp.workbook),
                            base: Some(stamp.model),
                            expects: Vec::new(),
                            selection_seq: None,
                            label: Some(label.clone()),
                            changes: vec![Change::Model(ModelChange::OutlineLevel { sheet, rows, level })],
                        });
                    }>
                    {level}
                </button>
            }
        }).collect_view();
        Some(view! { <span class="dna-outline-levels" data-axis=axis>{buttons}</span> })
    };
    view! { {set(true)} {set(false)} }
}
