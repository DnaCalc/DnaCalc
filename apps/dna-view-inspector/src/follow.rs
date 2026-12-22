//! What the selected cell reads and which formulas read it, side by side above every instrument, so that a
//! calculation can be followed cell by cell in both directions.

use crate::{INSTRUMENT_BUDGET, cell_label, coverage, dependency_tree::source_cell, evidence, invoke, result, reveal, status};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Dependencies, DependencyDirection, DependencyGrouping, DependencyTarget, Evidence, Interest, Provenance,
    SourceRef, WorkbookCell, query,
};
use dna_kit::{Live, Session};
use leptos::prelude::*;

/// How many cells a side shows. The Precedents and Dependents instruments show them all.
const SHOWN: usize = 12;

/// The functions whose choice of rows the host can trace. Asking about any other formula would take one of
/// the window's 32 watches for nothing.
const TRACED: [&str; 5] = ["COUNTIFS(", "SUMIFS(", "AVERAGEIFS(", "FILTER(", "XLOOKUP("];

/// The targets one step from the cell, in the graph's order and without repeats.
fn direct(graph: &Dependencies) -> Vec<DependencyTarget> {
    let mut found: Vec<DependencyTarget> = Vec::new();
    for edge in graph.edges.iter().filter(|edge| graph.roots.contains(&edge.from)) {
        if let Some(target) = graph.nodes.get(edge.to)
            && !found.contains(target)
        {
            found.push(target.clone());
        }
    }
    found
}

/// The cell a target is, when it is one cell.
fn single(target: &DependencyTarget) -> Option<Key> {
    let DependencyTarget::Source(SourceRef::Cells { areas, .. }) = target else { return None };
    match areas[..] {
        [Area(first, last)] if first == last => Some(first),
        _ => None,
    }
}

/// The value as the sheet shows it, and what kept it from being a current result.
fn value(cell: Option<&WorkbookCell>) -> String {
    let Some(cell) = cell else { return "empty".into() };
    let note = match cell.shown.provenance {
        Provenance::Empty => return "empty".into(),
        Provenance::AsSaved => " (as saved)",
        Provenance::Stale { .. } => " (previous calculation)",
        Provenance::Refused { .. } => " (calculation refused)",
        Provenance::Literal | Provenance::Calculated { .. } | Provenance::External { .. } => "",
    };
    format!("{}{note}", cell.text)
}

pub(crate) fn mount(session: Session) -> impl IntoView {
    let reads = session.following::<query::Deps>();
    let readers = session.following::<query::Deps>();
    let cells = session.following::<query::Cells>();
    let contributions = session.following_with_budget::<query::ContributionsAt>(INSTRUMENT_BUDGET);
    let one_step = |at: Key, dir| query::Deps {
        of: SourceRef::Cells { sheet: Sheet(at.0, at.1), areas: vec![Area(at, at)] },
        dir, depth: 1, group: DependencyGrouping::Reference,
    };
    let side = move |live: Live<calc_skin::Answer<Evidence<Dependencies>>>| {
        result(live, "").and_then(|answer| {
            let limit = coverage(answer.coverage);
            evidence(answer.body).map(|graph| (direct(&graph), limit))
        })
    };
    move || {
        let at = session.active();
        let sides = [
            ("reads", "Reads", "inspector.precedents", reads.at(at.map(|at| one_step(at, DependencyDirection::Precedents)))),
            ("readers", "Read by", "inspector.dependents", readers.at(at.map(|at| one_step(at, DependencyDirection::Dependents)))),
        ].map(|(id, title, all, live)| (id, title, all, side(live)));
        let mut wanted: Vec<Key> = sides.iter()
            .filter_map(|(.., found)| found.as_ref().ok())
            .flat_map(|(found, _)| found.iter().take(SHOWN).filter_map(single))
            .chain(at)
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let wanted: Vec<Area> = wanted.into_iter().map(|at| Area(at, at)).collect();
        let values = cells.at((!wanted.is_empty()).then(|| query::Cells { interest: Interest::Areas(wanted) }));
        let values = result(values, "").map(|answer| answer.body.cells);
        let shown = |at: Key| match &values {
            Ok(cells) => Some(value(cells.iter().find(|cell| cell.at == at))),
            Err(_) => None,
        };
        let entry = values.as_ref().ok()
            .and_then(|cells| cells.iter().find(|cell| Some(cell.at) == at))
            .map(|cell| cell.input.clone())
            .filter(|entry| entry.starts_with('='));
        let traced = entry.as_ref().is_some_and(|entry| {
            let entry = entry.to_uppercase();
            TRACED.iter().any(|name| entry.contains(name))
        });
        let trace = contributions.at(at.filter(|_| traced).map(|at| query::ContributionsAt { at }));
        let at = at?;
        let columns = sides.into_iter().map(|(id, title, all, found)| {
            let body = match found {
                Ok((found, limit)) => {
                    let more = found.len().saturating_sub(SHOWN);
                    let rows = found.iter().take(SHOWN).map(|target| {
                        let text = single(target).and_then(shown);
                        let place = match source_cell(target) {
                            Some(first) if single(target).is_some() => reveal(session, first).into_any(),
                            Some(first) => invoke(session, "inspector.reveal", serde_json::json!(first),
                                crate::audit::target_label(session, target)).into_any(),
                            None => crate::audit::target_label(session, target).into_any(),
                        };
                        view! { <li>{place}{text.map(|text| view! { <span>{text}</span> })}</li> }
                    }).collect_view();
                    view! {
                        {if found.is_empty() {
                            view! { <p>"No cells"</p> }.into_any()
                        } else {
                            view! { <ul>{rows}</ul> }.into_any()
                        }}
                        {(more > 0).then(|| invoke(session, all, serde_json::Value::Null, format!("{more} more")))}
                        {limit.map(status)}
                    }.into_any()
                }
                Err(message) => status(message),
            };
            view! { <section data-inspector=id><h3>{title}</h3>{body}</section> }
        }).collect_view();
        let trace = result(trace, "").ok().and_then(|answer| evidence(answer.body).ok()).map(|found| view! {
            <p data-inspector="follow-trace">
                {format!("{} · {} of {} match ", found.function, found.matching_count, found.inspected)}
                {crate::button(session, "inspector.trace", "Trace contributions")}
            </p>
        });
        Some(view! {
            <section class="dna-inspector-follow" data-inspector="follow" aria-label="Direct dependencies of the selected cell">
                <p>
                    <strong>{cell_label(session, at)}</strong>" "
                    <span data-inspector="follow-value">{shown(at)}</span>" "
                    {entry.map(|entry| view! { <code>{entry}</code> })}
                </p>
                <div class="dna-inspector-columns">{columns}</div>
                {trace}
            </section>
        })
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;
    use calc_skin::{DependencyEdge, DependencyKind};

    #[test]
    fn dc_t8a64__one_step_leaves_out_farther_cells_and_repeats() {
        let cell = |row, last| DependencyTarget::Source(SourceRef::Cells {
            sheet: Sheet(1, 1), areas: vec![Area(Key(1, 1, row, 1), Key(1, 1, last, 1))],
        });
        let edge = |from, to| DependencyEdge { from, to, kind: DependencyKind::Placed };
        let graph = Dependencies {
            roots: vec![0],
            nodes: vec![cell(3, 3), cell(1, 1), cell(5, 9), cell(2, 2)],
            edges: vec![edge(0, 1), edge(0, 2), edge(0, 1), edge(1, 3)],
            ..Dependencies::default()
        };
        let found = direct(&graph);
        assert_eq!(found, [cell(1, 1), cell(5, 9)]);
        assert_eq!(found.iter().map(single).collect::<Vec<_>>(), [Some(Key(1, 1, 1, 1)), None]);
    }
}
