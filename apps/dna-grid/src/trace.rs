//! Worksheet arrows from the workbook's typed dependency graph.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    Dependencies, DependencyDirection, DependencyGrouping, DependencyTarget, Evidence, Issues, SourceRef,
    WorkbookId, address, query,
};
use dna_kit::{Live, Session, ViewCommand};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default)]
struct Traces(RwSignal<Vec<Trace>>);

#[derive(Clone, Copy)]
struct Trace {
    workbook: WorkbookId,
    root: Key,
    direction: DependencyDirection,
    depth: u16,
    /// Only the way the error of the root came: arrows from cells with an error value.
    errors: bool,
}

/// How far back an error is followed.
const ERROR_DEPTH: u16 = 64;

fn sheet_of(at: Key) -> Sheet {
    Sheet(at.0, at.1)
}

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> [ViewCommand; 6] {
    let traces = session.mounted::<Traces>().0;
    let trace = |id, title, direction| {
        ViewCommand::new(view, id, title, &[], move |_| {
            let root = session
                .active()
                .ok_or("Choose a worksheet cell to trace.")?;
            let workbook = session
                .stamp()
                .ok_or("The workbook is unavailable.")?
                .workbook;
            traces.update(|traces| {
                traces.retain(|trace| trace.workbook == workbook);
                if let Some(trace) = traces
                    .iter_mut()
                    .find(|trace| trace.root == root && trace.direction == direction && !trace.errors)
                {
                    trace.depth = trace.depth.saturating_add(1);
                } else {
                    traces.push(Trace {
                        workbook,
                        root,
                        direction,
                        depth: 1,
                        errors: false,
                    });
                }
            });
            Ok(())
        })
        .when("mode:ready")
    };
    // The farthest arrows of the active cell go first, one level at a time.
    let remove = |id, title, direction| {
        ViewCommand::new(view, id, title, &[], move |_| {
            let root = session.active().ok_or("Choose a worksheet cell.")?;
            traces.update(|traces| traces.retain_mut(|trace| {
                if trace.root == root && trace.direction == direction && !trace.errors {
                    trace.depth -= 1;
                }
                trace.depth > 0
            }));
            Ok(())
        })
        .when("mode:ready")
    };
    [
        remove("grid.remove-precedent-arrows", "Remove Precedent Arrows", DependencyDirection::Precedents),
        remove("grid.remove-dependent-arrows", "Remove Dependent Arrows", DependencyDirection::Dependents),
        trace(
            "grid.trace-precedents",
            "Trace Precedents",
            DependencyDirection::Precedents,
        ),
        trace(
            "grid.trace-dependents",
            "Trace Dependents",
            DependencyDirection::Dependents,
        ),
        ViewCommand::new(view, "grid.trace-error", "Trace Error", &[], move |_| {
            let root = session.active().ok_or("Choose a worksheet cell to trace.")?;
            let workbook = session.stamp().ok_or("The workbook is unavailable.")?.workbook;
            session.ask_once(query::IssuesIn { scope: SourceRef::Sheet(sheet_of(root)) }, move |answer| {
                if !answer.is_ok_and(|answer| error_cells(answer.body).contains(&root)) {
                    return session.say("The active cell must show an error to trace it.");
                }
                traces.update(|traces| {
                    traces.retain(|trace| trace.workbook == workbook && !(trace.root == root && trace.errors));
                    traces.push(Trace { workbook, root, direction: DependencyDirection::Precedents, depth: ERROR_DEPTH, errors: true });
                });
            });
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(
            view,
            "grid.clear-traces",
            "Remove All Arrows",
            &[],
            move |_| {
                let Some(at) = session.active() else {
                    return Ok(());
                };
                traces.update(|traces| traces.retain(|trace| sheet_of(trace.root) != sheet_of(at)));
                Ok(())
            },
        )
        .when("mode:ready"),
    ]
}

pub(super) fn layer(
    session: Session,
    content: NodeRef<leptos::html::Div>,
    page: Memo<Option<Area>>,
) -> impl IntoView {
    let traces = session.mounted::<Traces>().0;
    view! {
        <div class="dna-sheet-traces">
            <For
                each=move || {
                    let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else {
                        return Vec::new();
                    };
                    traces.with(|traces| traces.iter().copied().filter(|trace| {
                        trace.workbook == stamp.workbook && sheet_of(trace.root) == sheet_of(at)
                    }).collect::<Vec<_>>())
                }
                key=|trace| (trace.workbook, trace.root, trace.direction == DependencyDirection::Precedents, trace.depth, trace.errors)
                children=move |trace| arrows(session, content, page, trace)
            />
        </div>
    }
}

fn error_cells(issues: Evidence<Issues>) -> BTreeSet<Key> {
    match issues {
        Evidence::Observed { body, .. } | Evidence::Derived { body, .. } => body.errors.iter().map(|error| error.at).collect(),
        Evidence::Unavailable { .. } => BTreeSet::new(),
    }
}

/// The steps by which an error reached `root`: from each cell with an error to a formula that reads it.
fn error_steps(graph: &Dependencies, errors: &BTreeSet<Key>, root: Key) -> BTreeSet<(Key, Key)> {
    let areas = |target: &DependencyTarget| match target {
        DependencyTarget::Source(SourceRef::Cells { areas, .. }) => areas.clone(),
        DependencyTarget::Source(SourceRef::Spill { anchor }) => vec![Area(*anchor, *anchor)],
        _ => Vec::new(),
    };
    let mut steps = BTreeSet::new();
    let (mut seen, mut next) = (BTreeSet::from([root]), vec![root]);
    while let Some(reader) = next.pop() {
        for edge in &graph.edges {
            if graph.nodes.get(edge.from).and_then(endpoint) != Some(reader) {
                continue;
            }
            for Area(first, last) in graph.nodes.get(edge.to).map(areas).unwrap_or_default() {
                for &error in errors.range(first..=last).filter(|at| (first.3..=last.3).contains(&at.3) && **at != reader) {
                    steps.insert((error, reader));
                    if seen.insert(error) {
                        next.push(error);
                    }
                }
            }
        }
    }
    steps
}

fn cell_address(at: Key) -> String {
    format!("{}{}", address::column_letters(at.3), at.2)
}

fn endpoint(target: &DependencyTarget) -> Option<Key> {
    match target {
        DependencyTarget::Source(SourceRef::Cells { areas, .. }) => {
            areas.first().map(|area| area.0)
        }
        DependencyTarget::Source(SourceRef::Spill { anchor }) => Some(*anchor),
        _ => None,
    }
}

#[derive(Clone)]
struct Line {
    from: Key,
    to: Key,
    x: f64,
    y: f64,
    length: f64,
    angle: f64,
    error: bool,
    worksheet: Option<(Key, Position)>,
}

#[derive(Clone, Copy)]
struct Position {
    x: f64,
    y: f64,
    error: bool,
}

fn arrows(
    session: Session,
    content: NodeRef<leptos::html::Div>,
    page: Memo<Option<Area>>,
    trace: Trace,
) -> impl IntoView {
    let deps = session.following::<query::Deps>();
    let issues = session.following::<query::IssuesIn>();
    let lines = RwSignal::new(Vec::<Line>::new());
    Effect::new(move |_| {
        let page_at_read = page.get();
        let stamp_at_read = session.stamp();
        session.mounted::<super::rows::Filled>().0.track();
        let sheet = sheet_of(trace.root);
        let graph = match deps.at(Some(query::Deps {
            of: SourceRef::Cells {
                sheet,
                areas: vec![Area(trace.root, trace.root)],
            },
            dir: trace.direction,
            depth: trace.depth,
            group: DependencyGrouping::Reference,
        })) {
            Live::Ready(answer) => match answer.body {
                Evidence::Observed { body, .. } | Evidence::Derived { body, .. } => body,
                Evidence::Unavailable { .. } => {
                    lines.set(Vec::new());
                    return;
                }
            },
            _ => {
                lines.set(Vec::new());
                return;
            }
        };
        let errors = trace.errors.then(|| match issues.at(Some(query::IssuesIn { scope: SourceRef::Sheet(sheet) })) {
            Live::Ready(answer) => error_cells(answer.body),
            _ => BTreeSet::new(),
        });
        let read = |edge: &calc_skin::DependencyEdge| {
            let left = graph.nodes.get(edge.from).and_then(endpoint)?;
            let right = graph.nodes.get(edge.to).and_then(endpoint)?;
            if left == right || (sheet_of(left) != sheet && sheet_of(right) != sheet) {
                return None;
            }
            Some(match trace.direction {
                DependencyDirection::Precedents => (right, left),
                DependencyDirection::Dependents => (left, right),
            })
        };
        let edges = match errors {
            Some(errors) => error_steps(&graph, &errors, trace.root),
            None => graph.edges.iter().filter_map(read).collect::<BTreeSet<_>>(),
        };
        request_animation_frame(move || {
            if page.try_get_untracked().is_none_or(|page| page != page_at_read) || session.stamp() != stamp_at_read {
                return;
            }
            let Some(content) = content.try_get_untracked().flatten() else {
                return;
            };
            let centre = |at| {
                if sheet_of(at) != sheet {
                    return None;
                }
                let selector = format!("[data-cell='{}']", cell_address(at));
                let element = content
                    .query_selector(&selector)
                    .ok()
                    .flatten()?
                    .dyn_into::<leptos::web_sys::HtmlElement>()
                    .ok()?;
                let error = element
                    .class_name()
                    .split_ascii_whitespace()
                    .any(|class| class == "dna-error");
                let (width, height) = (element.offset_width(), element.offset_height());
                let (left, top) = super::offset_within(element, &content)?;
                Some(Position {
                    x: left + f64::from(width) / 2.0,
                    y: top + f64::from(height) / 2.0,
                    error,
                })
            };
            let worksheet_icon = |cell: Position| {
                let dx = if cell.x + 42.0 < f64::from(content.offset_width()) {
                    34.0
                } else {
                    -34.0
                };
                let dy = if cell.y > 26.0 { -20.0 } else { 20.0 };
                Position {
                    x: cell.x + dx,
                    y: cell.y + dy,
                    error: false,
                }
            };
            let measured = edges
                .into_iter()
                .filter_map(|(from, to)| {
                    let (start, end, worksheet) = match (centre(from), centre(to)) {
                        (Some(start), Some(end)) => (start, end, None),
                        (Some(start), None) if sheet_of(to) != sheet => {
                            let icon = worksheet_icon(start);
                            (start, icon, Some((to, icon)))
                        }
                        (None, Some(end)) if sheet_of(from) != sheet => {
                            let icon = worksheet_icon(end);
                            (icon, end, Some((from, icon)))
                        }
                        _ => return None,
                    };
                    let (dx, dy) = (end.x - start.x, end.y - start.y);
                    Some(Line {
                        from,
                        to,
                        x: start.x,
                        y: start.y,
                        length: dx.hypot(dy),
                        angle: dy.atan2(dx).to_degrees(),
                        error: start.error || end.error,
                        worksheet,
                    })
                })
                .collect();
            let _ = lines.try_set(measured);
        });
    });
    move || {
        let summary = session.summary();
        lines
            .get()
            .into_iter()
            .map(|line| {
                let from = cell_address(line.from);
                let to = cell_address(line.to);
                let worksheet = line.worksheet.map(|(remote, position)| {
                    let sheet = summary.as_ref().and_then(|book| book.sheets.iter()
                        .find(|entry| entry.sheet == sheet_of(remote)))
                        .map_or_else(|| "Worksheet".into(), |entry| entry.name.clone());
                    let label = format!("{}!{}", address::quoted_sheet(&sheet), cell_address(remote));
                    view! {
                        <div class="dna-sheet-trace-worksheet" data-dnacalc="trace-worksheet"
                            role="img" aria-label=label.clone() title=label data-worksheet=sheet
                            style:left=format!("{}px", position.x) style:top=format!("{}px", position.y)
                            on:dblclick=move |_| session.navigate_cell(remote)>
                        </div>
                    }
                });
                view! {
                    <div class="dna-sheet-trace-arrow" data-dnacalc="trace-arrow"
                        role="img" aria-label=format!("{from} to {to}")
                        data-from=from data-to=to data-cross-sheet=line.worksheet.is_some().to_string()
                        data-error=line.error.to_string()
                        style:left=format!("{}px", line.x) style:top=format!("{}px", line.y)
                        style:width=format!("{}px", line.length)
                        style:transform=format!("rotate({}deg)", line.angle)>
                        <span class="dna-sheet-trace-hit"
                            on:dblclick=move |event: leptos::ev::MouseEvent| {
                                let other = line.worksheet.map(|(at, _)| at).unwrap_or_else(|| {
                                    if f64::from(event.offset_x()) < line.length / 4.0 { line.to } else { line.from }
                                });
                                session.navigate_cell(other);
                            }/>
                    </div>
                    {worksheet}
                }
            })
            .collect_view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::DependencyEdge;

    #[test]
    fn dc_sei2d__an_error_is_followed_back_through_the_cells_that_show_one() {
        let at = |row, column| Key(1, 1, row, column);
        let cells = |first, last| DependencyTarget::Source(SourceRef::Cells { sheet: Sheet(1, 1), areas: vec![Area(first, last)] });
        // C5 reads C4 and D1; C4 reads A1:A3, of which A2 shows an error; D1 shows none.
        let graph = Dependencies {
            nodes: vec![cells(at(5, 3), at(5, 3)), cells(at(4, 3), at(4, 3)), cells(at(1, 4), at(1, 4)), cells(at(1, 1), at(3, 1))],
            edges: [(0, 1), (0, 2), (1, 3)].map(|(from, to)| DependencyEdge { from, to, kind: calc_skin::DependencyKind::Placed }).to_vec(),
            ..Default::default()
        };
        let errors = BTreeSet::from([at(2, 1), at(4, 3), at(5, 3), at(9, 9)]);
        assert_eq!(
            error_steps(&graph, &errors, at(5, 3)),
            BTreeSet::from([(at(4, 3), at(5, 3)), (at(2, 1), at(4, 3))]),
        );
    }
}
