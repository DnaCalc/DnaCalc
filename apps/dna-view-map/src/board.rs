use super::*;
use crate::{add, commands::excerpt_at, detail, model};
use calc_skin::query::{self, SheetCensus};
use calc_skin::{
    Dependencies, DependencyAtlas, DependencyAtlasLink, DependencyDirection, DependencyGrouping,
    DependencyKind, DependencyTarget, FormulaRun, Interest, Structure, WorkbookCell,
};
use std::collections::BTreeMap;

const BOARD_COLUMNS: usize = 4;
const NODE_WIDTH: usize = 194;
const NODE_HEIGHT: usize = 80;
const X_STEP: usize = 226;
const Y_STEP: usize = 112;
const INSET: usize = 20;
const INVENTORY_PAGE: usize = 30;

#[derive(Clone)]
struct Node {
    label: String,
    /// What the cell shows, for a box that stands for one cell.
    value: Option<String>,
    detail: String,
    kind: &'static str,
    action: Action,
    selected: bool,
    area: Option<Area>,
    source: Option<SourceRef>,
}

#[derive(Clone)]
enum Action {
    Scope(Scope),
    Cell(Key),
    Inventory,
    /// Starts a line for a name that formulas read and the workbook does not have.
    Define(String),
}

#[derive(Clone, Copy)]
struct Wire {
    source: usize,
    reader: usize,
    dynamic: bool,
}

pub(super) fn mount(session: Session, state: MapState) -> impl IntoView {
    let scope = Memo::new(move |_| state.scope(session));
    let census = session.following_with_budget::<query::CensusOf>(SURVEY);
    let atlas = session.following_with_budget::<query::DependencyAtlasOf>(SURVEY);
    let structure = session.following_with_budget::<query::StructureOf>(SURVEY);
    let port_values = session.following::<query::Cells>();
    let dependencies = session.following::<query::Deps>();
    let connections = session.following_with_budget::<query::Deps>(SURVEY);
    let graph = Memo::new(move |_| {
        let active = session
            .active()
            .filter(|_| session.active_entry().is_some_and(|entry| entry.formula));
        let selected = active
            .filter(|at| state.listing.get() || scope.get().sheet() == Some(Sheet(at.0, at.1)));
        dependencies.at(selected.map(|at| query::Deps {
            of: cell_source(at),
            dir: DependencyDirection::Precedents,
            depth: 1,
            group: DependencyGrouping::Reference,
        }))
    });

    view! {
        <section class="dna-map" data-dnacalc="model-map" aria-label="Model map" tabindex="-1">
            <header class="dna-map-toolbar">
                <nav aria-label="Map scope" class="dna-map-crumbs">
                    {open_button(session, "Workbook", Scope::Book)}
                    {move || {
                        let current = scope.get();
                        let sheet = current.sheet()?;
                        Some(view! {
                            <span aria-hidden="true">"›"</span>
                            {open_button(session, sheet_name(session, sheet), Scope::Sheet(sheet))}
                            {match current {
                                Scope::Block(area) | Scope::Excerpt(area) => Some(view! {
                                    <span aria-hidden="true">"›"</span>
                                    <strong>{extent(area)}</strong>
                                }),
                                _ => None,
                            }}
                        })
                    }}
                </nav>
                <div class="dna-map-tools">
                    {button(session, "map.back", "Zoom out")}
                    {button(session, "map.drill", "Zoom in")}
                    {button(session, "map.inventory", "Sheets")}
                    {button(session, "map.connections", "Connections")}
                    {button(session, "map.companion", "Classic companion")}
                </div>
            </header>
            <div class="dna-map-body">
                <div class="dna-map-workbench" data-map-scope=move || match scope.get() {
                    Scope::Book => "workbook", Scope::Sheet(_) => "sheet",
                    Scope::Block(_) => "block", Scope::Excerpt(_) => "excerpt",
                }>
                    <Show when=move || session.offers_command("map.add")>{add::form(session, state)}</Show>
                    {move || {
                        let current = scope.get();
                        if state.inventory.get() {
                            return inventory(session, state).into_any();
                        }
                        match current {
                            Scope::Book => {
                                let stats = census.at(Some(query::CensusOf { scope: SourceRef::Workbook }));
                                let small = matches!(&stats, Live::Ready(answer)
                                    if answer.body.formulas <= model::SMALL_FORMULAS
                                        && answer.body.sheets.len() <= OVERVIEW_NODES);
                                let read = structure.at(small.then_some(query::StructureOf { scope: SourceRef::Workbook }));
                                let links = connections.at(small.then_some(query::Deps {
                                    of: SourceRef::Workbook,
                                    dir: DependencyDirection::Precedents,
                                    depth: 1,
                                    group: DependencyGrouping::Reference,
                                }));
                                match (read, links) {
                                    (Live::Ready(read), Live::Ready(links)) => {
                                        let whole = evidence(read.body).zip(evidence(links.body))
                                            .and_then(|(structure, graph)| Some((model::model(&structure, &graph)?, structure)))
                                            .filter(|(model, _)| !model.items.is_empty());
                                        if let Some((model, structure)) = whole {
                                            atlas.at(None);
                                            let areas: Vec<_> = model.items.iter().map(|item| item.area)
                                                .filter(|area| area.0 == area.1).collect();
                                            let cells = match port_values.at((!areas.is_empty()).then_some(query::Cells {
                                                interest: Interest::Areas(areas),
                                            })) {
                                                Live::Ready(cells) => cells.body.cells,
                                                _ => Vec::new(),
                                            };
                                            return whole_model(session, state, model, structure.formulas, cells).into_any();
                                        }
                                    }
                                    (Live::Refused(_), _) | (_, Live::Refused(_)) => {}
                                    _ if small => {
                                        return view! {
                                            <p class="dna-map-status" role="status" aria-busy="true">"Reading the workbook’s connections…"</p>
                                        }.into_any();
                                    }
                                    _ => {}
                                }
                                port_values.at(None);
                                let atlas = atlas.at(Some(query::DependencyAtlasOf));
                                overview(session, state, atlas, stats).into_any()
                            }
                            Scope::Sheet(_) | Scope::Block(_) => {
                                let sheet = current.sheet().expect("worksheet scope");
                                atlas.at(None);
                                connections.at(None);
                                let source = match current {
                                    Scope::Block(area) => area_source(area),
                                    _ => SourceRef::Sheet(sheet),
                                };
                                let read = structure.at(Some(query::StructureOf { scope: source.clone() }));
                                let stats = census.at(Some(query::CensusOf { scope: source }));
                                read_error(read, "Reading worksheet structure…", move |answer| {
                                    evidence(answer.body).map(|body| {
                                        let areas: Vec<_> = body.ports.iter().filter_map(|port|
                                            (port.area.0 == port.area.1).then_some(port.area)
                                        ).collect();
                                        let values = match port_values.at((!areas.is_empty()).then_some(query::Cells {
                                            interest: Interest::Areas(areas),
                                        })) {
                                            Live::Ready(values) if values.stamp.workbook == answer.stamp.workbook
                                                && values.stamp.model == answer.stamp.model => values.body.cells,
                                            _ => Vec::new(),
                                        };
                                        sheet_board(session, state, current, body, stats, graph.get(), values)
                                    })
                                })
                            }
                            Scope::Excerpt(area) => {
                                atlas.at(None);
                                connections.at(None);
                                structure.at(None);
                                census.at(None);
                                port_values.at(None);
                                detail::excerpt(session, area).into_any()
                            }
                        }
                    }}
                </div>
                <Show when=move || state.companion.get()>
                    <aside class="dna-map-companion" aria-label="Classic companion">
                        <h2>"Classic companion"</h2>
                        {dna_grid::picker(session)}
                    </aside>
                </Show>
                <aside class="dna-map-inspector" aria-label="Map selection">
                    {detail::selection(session, state, graph)}
                    {dna_kit::page::clock::authored_controls(session)}
                </aside>
            </div>
        </section>
    }
}

/// A small workbook, drawn whole: each input above the formulas that read it.
fn whole_model(
    session: Session,
    state: MapState,
    model: model::Model,
    formulas: u64,
    cells: Vec<WorkbookCell>,
) -> impl IntoView {
    let active = session.active();
    let worksheets: Vec<_> = session
        .summary()
        .map(|summary| summary.sheets)
        .unwrap_or_default()
        .into_iter()
        .filter(|sheet| sheet.worksheet)
        .collect();
    let several = worksheets.len() > 1;
    let place = |area: Area| {
        if several {
            format!("{}!{}", sheet_name(session, Sheet(area.0.0, area.0.1)), extent(area))
        } else {
            extent(area)
        }
    };
    let cells: BTreeMap<_, _> = cells.into_iter().map(|cell| (cell.at, cell)).collect();
    let missing = missing(&model, &cells);
    let undefined = missing.iter().map(|(name, _)| Node {
        label: name.clone(),
        value: None,
        detail: "Not in the workbook yet · Press to add it".into(),
        kind: "missing",
        action: Action::Define(name.clone()),
        selected: false,
        area: None,
        source: None,
    });
    let nodes: Vec<_> = undefined.chain(model
        .items
        .iter()
        .map(|item| {
            let single = item.area.0 == item.area.1;
            let at = item.name.is_some().then(|| place(item.area));
            let detail = match item.role {
                model::Role::Table => Some("Table".to_owned()),
                model::Role::Run => Some("Filled formula".to_owned()),
                _ if !single => Some("Range".to_owned()),
                _ => None,
            };
            let cell = cells.get(&item.area.0).filter(|_| single);
            let value = cell.map(|cell| if cell.text.is_empty() { "Empty".into() } else { cell.text.clone() });
            let formula = cell.filter(|_| item.role == model::Role::Formula).map(|cell| cell.input.clone());
            Node {
                label: item.name.clone().unwrap_or_else(|| place(item.area)),
                value,
                detail: [formula, detail, at].into_iter().flatten().collect::<Vec<_>>().join(" · "),
                kind: match item.role {
                    model::Role::Input if item.name.is_some() => "port",
                    model::Role::Input => "input",
                    model::Role::Formula => "formula",
                    model::Role::Run => "run",
                    model::Role::Table => "table",
                },
                action: match item.role {
                    model::Role::Run | model::Role::Table => Action::Scope(Scope::Block(item.area)),
                    _ => Action::Cell(item.area.0),
                },
                selected: active.is_some_and(|at| contains(item.area, at)),
                area: Some(item.area),
                source: None,
            }
        }))
        .collect();
    let labels: Vec<_> = nodes.iter().map(|node| node.label.clone()).collect();
    let connections = state.listing.get().then(|| {
        let entries = model.links.iter().map(|link| view! {
            <li>{labels[link.source + missing.len()].clone()}<span aria-label="feeds">" → "</span>{labels[link.reader + missing.len()].clone()}</li>
        }).collect_view();
        view! {
            <section class="dna-map-list" aria-label="Workbook connections">
                <h2>{format!("{} connections", model.links.len())}</h2>
                <ul>{entries}</ul>
            </section>
        }
    });
    let first = missing.len();
    let wires = model
        .links
        .iter()
        .map(|link| Wire {
            source: link.source + missing.len(),
            reader: link.reader + missing.len(),
            dynamic: link.dynamic,
        })
        .chain(missing.iter().enumerate().flat_map(|(source, (_, readers))| {
            readers.iter().map(move |reader| Wire { source, reader: reader + first, dynamic: true })
        }))
        .collect();
    // The names that are not there yet stand in a row of their own, above the rest.
    let rows: Vec<_> = missing.iter().map(|_| 0)
        .chain(model.rows.iter().map(|row| row + usize::from(!missing.is_empty())))
        .collect();
    let slots = slots(&rows);
    view! {
        <div class="dna-map-caption">
            <h2>"The whole workbook"</h2>
            <p data-map-coverage="model" data-map-formulas=formulas>
                {format!("Every formula and what it reads. Arrows point to the reader. {formulas} formulas.")}
            </p>
            {model.notes.into_iter().map(|note| view! { <p data-map-note>{note}</p> }).collect_view()}
            <div class="dna-map-tools">
                {worksheets.into_iter().map(|sheet| open_button(session, sheet.name, Scope::Sheet(sheet.sheet))).collect_view()}
            </div>
        </div>
        {diagram_at(session, nodes, wires, slots)}
        {connections}
    }
}

/// The names that formulas read and the workbook does not have, each with the items that read it.
fn missing(model: &model::Model, cells: &BTreeMap<Key, WorkbookCell>) -> Vec<(String, Vec<usize>)> {
    let mut missing = Vec::<(String, Vec<usize>)>::new();
    for (reader, item) in model.items.iter().enumerate() {
        let Some(cell) = cells.get(&item.area.0).filter(|cell| {
            item.role == model::Role::Formula && matches!(cell.shown.value, calc_skin::RawValue::Error(_)) && cell.text == "#NAME?"
        }) else {
            continue;
        };
        for name in model::names_read(&cell.input) {
            if model.items.iter().any(|item| item.name.as_ref().is_some_and(|held| held.eq_ignore_ascii_case(&name))) {
                continue;
            }
            match missing.iter_mut().find(|(held, _)| held.eq_ignore_ascii_case(&name)) {
                Some((_, readers)) => readers.push(reader),
                None => missing.push((name, vec![reader])),
            }
        }
    }
    missing
}

/// Where each item stands on the board: a row of the picture takes as many lines as it needs.
fn slots(rows: &[usize]) -> Vec<usize> {
    let mut slots: Vec<usize> = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        let next = slots.last().map_or(0, |slot| slot + 1);
        slots.push(if at > 0 && rows[at - 1] != *row { next.next_multiple_of(BOARD_COLUMNS) } else { next });
    }
    slots
}

fn overview(
    session: Session,
    state: MapState,
    atlas: Live<calc_skin::Answer<Evidence<DependencyAtlas>>>,
    census: Live<calc_skin::Answer<Census>>,
) -> impl IntoView {
    let active = session.active().map(|at| Sheet(at.0, at.1));
    let default = session
        .summary()
        .map(|summary| summary.sheets)
        .unwrap_or_default();
    let worksheets: Vec<_> = default.iter().filter(|sheet| sheet.worksheet).collect();
    let total_sheets = worksheets.len();
    let direct = if total_sheets > OVERVIEW_NODES {
        OVERVIEW_NODES - 1
    } else {
        total_sheets
    };
    let sheets = &worksheets[..direct];
    let stats: BTreeMap<_, _> = match census {
        Live::Ready(ref answer) => answer
            .body
            .sheets
            .iter()
            .map(|row| (row.sheet, row))
            .collect(),
        _ => BTreeMap::new(),
    };
    let (atlas, state_message) = match atlas {
        Live::Ready(answer) => (evidence(answer.body), None),
        Live::Refused(reason) => (None, Some(dna_kit::refusal_text(reason))),
        _ => (None, Some("Reading workbook connections…".into())),
    };
    let index: BTreeMap<_, _> = worksheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| (sheet.sheet, index.min(direct)))
        .collect();
    let names: BTreeMap<_, _> = worksheets
        .iter()
        .map(|sheet| (sheet.sheet, sheet.name.clone()))
        .collect();
    let counts: BTreeMap<_, _> = atlas
        .iter()
        .flat_map(|atlas| &atlas.sheets)
        .map(|sheet| (sheet.sheet, sheet.formulas))
        .collect();
    let mut nodes = sheets
        .iter()
        .map(|sheet| {
            let count = stats
                .get(&sheet.sheet)
                .map(|row| row.formulas)
                .or_else(|| counts.get(&sheet.sheet).copied());
            let count = count
                .map(|count| format!("{count} formulas"))
                .unwrap_or_default();
            let errors = error_text(stats.get(&sheet.sheet).copied());
            Node {
                label: sheet.name.clone(),
                value: None,
                detail: [
                    count,
                    if sheet.visible {
                        String::new()
                    } else {
                        "Hidden worksheet".into()
                    },
                    errors,
                ]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
                kind: "sheet",
                action: Action::Scope(Scope::Sheet(sheet.sheet)),
                selected: active == Some(sheet.sheet),
                area: None,
                source: Some(SourceRef::Sheet(sheet.sheet)),
            }
        })
        .collect::<Vec<_>>();
    if total_sheets > direct {
        let members = &worksheets[direct..];
        let errors: u64 = members
            .iter()
            .filter_map(|sheet| stats.get(&sheet.sheet))
            .flat_map(|row| row.errors.values())
            .sum();
        let mut detail = format!("{} worksheets in inventory", members.len());
        if errors > 0 {
            detail.push_str(&format!(" · {errors} errors"));
        }
        nodes.push(Node {
            label: "‹More worksheets›".into(),
            value: None,
            detail,
            kind: "group",
            action: Action::Inventory,
            selected: members.iter().any(|sheet| active == Some(sheet.sheet)),
            area: None,
            source: None,
        });
    }
    let links = atlas
        .as_ref()
        .map(|atlas| atlas.links.as_slice())
        .unwrap_or_default();
    let mut drawn_references = 0;
    let mut grouped_references = 0;
    let mut grouped = BTreeMap::<_, (u64, u64)>::new();
    for link in links {
        let Some((&source, &reader)) = index.get(&link.precedent).zip(index.get(&link.consumer))
        else {
            continue;
        };
        if source == reader {
            grouped_references += link.placed + link.dynamic;
        } else {
            let (placed, dynamic) = grouped.entry((source, reader)).or_default();
            *placed += link.placed;
            *dynamic += link.dynamic;
        }
    }
    let wires = grouped
        .into_iter()
        .take(MAX_EDGES)
        .map(|((source, reader), (placed, dynamic))| {
            drawn_references += placed + dynamic;
            Wire {
                source,
                reader,
                dynamic: placed == 0,
            }
        })
        .collect::<Vec<_>>();
    let formulas = atlas
        .as_ref()
        .map(|atlas| atlas.sheets.iter().map(|sheet| sheet.formulas).sum())
        .or_else(|| match census {
            Live::Ready(ref answer) => Some(answer.body.formulas),
            _ => None,
        });
    let refs = atlas.as_ref().map(|atlas| {
        let unbound: u64 = atlas.sheets.iter().map(|sheet| sheet.unbound).sum();
        let site_records = atlas.total_references;
        let accounted = drawn_references + grouped_references + atlas.local_references + atlas.unattributed_names;
        let summary = format!(
            "{accounted} of {site_records} references accounted for · {drawn_references} drawn · {} within sheets · {grouped_references} within groups · {} unattributed · {} cross-sheet records off canvas",
            atlas.local_references, atlas.unattributed_names, site_records.saturating_sub(accounted),
        );
        view! {
            <p data-map-coverage="references" data-map-reference-total=site_records>{summary}</p>
            {(unbound > 0).then(|| view! { <p>{format!("{unbound} formula anchors await binding.")}</p> })}
        }
    });
    let pages = links.len().div_ceil(INVENTORY_PAGE);
    let page = state.wire_page.get().min(pages.saturating_sub(1));
    let link_list = state
        .listing
        .get()
        .then(|| connection_list(session, page, links, &names));
    let canvases = diagram(session, nodes, wires);
    view! {
        <div class="dna-map-caption">
            <h2>"Workbook structure"</h2>
            <p data-map-coverage="sheets">{format!("{} of {total_sheets} worksheets drawn", sheets.len())}</p>
            {(total_sheets > direct).then(|| view! { <p>{format!("{} worksheets in the inventory group", total_sheets - direct)}</p> })}
            {formulas.map(|count| view! { <p data-map-formulas=count>{format!("{count} formula anchors")}</p> })}
            {formulas.filter(|count| *count > MAX_NODES as u64)
                .map(|count| expand_all(session, state, count))}
        </div>
        {canvases}
        <footer class="dna-map-footer">
            {state_message.map(|message| view! { <p class="dna-map-status" role="status">{message}</p> })}
            {refs}
        </footer>
        {link_list}
    }
}

fn sheet_board(
    session: Session,
    state: MapState,
    scope: Scope,
    structure: Structure,
    census: Live<calc_skin::Answer<Census>>,
    graph: Live<calc_skin::Answer<Evidence<Dependencies>>>,
    ports: Vec<WorkbookCell>,
) -> impl IntoView {
    let sheet = scope.sheet().expect("sheet scope");
    let active = session.active();
    let folded: u64 = structure
        .runs
        .iter()
        .flat_map(|run| &run.members)
        .filter_map(|part| part.area())
        .map(|part| part.cell_count())
        .sum();
    let exceptions: usize = structure.runs.iter().map(|run| run.exceptions.len()).sum();
    let formulas = structure.formulas;
    let standalone = formulas.saturating_sub(folded);
    let mut nodes: Vec<_> = structure
        .runs
        .iter()
        .map(|run| run_node(run, active, scope))
        .collect();
    nodes.extend(structure.tables.iter().map(|table| Node {
        label: table.name.clone(),
        value: None,
        detail: format!("Table · {}", extent(table.area)),
        kind: "table",
        action: Action::Scope(Scope::Block(table.area)),
        selected: active.is_some_and(|at| contains(table.area, at)),
        area: Some(table.area),
        source: None,
    }));
    let readings: BTreeMap<_, _> = ports.into_iter().map(|cell| (cell.at, cell)).collect();
    nodes.extend(structure.ports.iter().map(|port| Node {
        label: port.name.clone(),
        value: None,
        detail: match readings.get(&port.area.0) {
            Some(cell) if port.area.0 == port.area.1 => format!(
                "{} · {} · {}",
                extent(port.area),
                cell.text,
                detail::provenance(&cell.shown.provenance),
            ),
            _ => format!("Defined Name · {}", extent(port.area)),
        },
        kind: "port",
        action: Action::Cell(port.area.0),
        selected: active == Some(port.area.0),
        area: Some(port.area),
        source: Some(SourceRef::Name {
            scope: port.scope.clone(),
            name: port.name.clone(),
        }),
    }));
    nodes.extend(structure.standalone.iter().map(|at| Node {
        label: a1(*at),
        value: None,
        detail: "Formula".into(),
        kind: "formula",
        action: Action::Cell(*at),
        selected: active == Some(*at),
        area: Some(Area(*at, *at)),
        source: None,
    }));
    let returned = nodes.len();
    let total = u64::try_from(structure.runs.len() + structure.tables.len()).unwrap_or_default()
        + standalone
        + structure.port_count;
    let page = state
        .node_page
        .get()
        .min(returned.div_ceil(MAX_NODES).saturating_sub(1));
    let mut shown = nodes
        .into_iter()
        .skip(page * MAX_NODES)
        .take(MAX_NODES)
        .collect::<Vec<_>>();
    let shown_count = shown.len();
    let no_nodes = shown.is_empty();
    let status = match census {
        Live::Ready(answer) => error_text(answer.body.sheets.iter().find(|row| row.sheet == sheet)),
        Live::Refused(reason) => dna_kit::refusal_text(reason),
        _ => String::new(),
    };
    let excerpt = active
        .filter(|at| Sheet(at.0, at.1) == sheet)
        .map(excerpt_at)
        .or_else(|| structure.runs.first().map(|run| excerpt_at(run.extent.0)));
    let heading = match scope {
        Scope::Block(area) => format!("{} · {}", sheet_name(session, sheet), extent(area)),
        _ => sheet_name(session, sheet),
    };
    let mut wire_count = None;
    let wires = match (active, graph) {
        (Some(at), Live::Ready(answer)) => evidence(answer.body).map_or_else(Vec::new, |graph| {
            let wires = local_wires(session, &mut shown, at, &graph);
            wire_count = Some((wires.len(), graph.edges.len()));
            wires
        }),
        _ => Vec::new(),
    };
    let diagram = diagram(session, shown, wires);
    let runs = structure.runs.len();
    let run_label = if runs == 1 { "run" } else { "runs" };
    view! {
        <div class="dna-map-caption">
            <h2>{heading}</h2>
            <p data-map-coverage="formulas" data-map-formulas=formulas>
                {format!("{folded} of {formulas} formulas in {runs} {run_label} · {standalone} outside runs · {exceptions} occupied exceptions")}
            </p>
            {(!status.is_empty()).then(|| view! { <p class="dna-map-anomaly">{status}</p> })}
            <div class="dna-map-tools">
                {excerpt.map(|area| open_button(session, "Sheet excerpt", Scope::Excerpt(area)))}
                {button(session, "view.inspector", "Inspector")}
            </div>
        </div>
        {no_nodes.then(|| view! { <p class="dna-map-status">"No tables, stable names or formulas in this scope."</p> })}
        {diagram}
        <footer class="dna-map-footer">
            <p data-map-coverage="nodes">{format!("{shown_count} of {total} map items drawn")}</p>
            {wire_count.map(|(drawn, count)| view! {
                <p data-map-coverage="direct">{format!("{drawn} of {count} direct connection records drawn for the selected formula.")}</p>
            })}
            {(total > returned as u64).then(|| view! {
                <p>{format!("{} individual items are outside the returned inventory. Use the sheet excerpt or Classic.", total - returned as u64)}</p>
            })}
            {pagination(session, "map.node-page", page, returned.div_ceil(MAX_NODES))}
        </footer>
    }
}

fn run_node(run: &FormulaRun, active: Option<Key>, scope: Scope) -> Node {
    let count: u64 = run
        .members
        .iter()
        .filter_map(|area| area.area())
        .map(|area| area.cell_count())
        .sum();
    Node {
        label: format!("‹{}›", extent(run.extent)),
        value: None,
        detail: format!(
            "{count} formulas · {} exceptions · {}",
            run.exceptions.len(),
            run.r1c1
        ),
        kind: "run",
        action: Action::Scope(match scope {
            Scope::Block(_) => Scope::Excerpt(excerpt_at(run.extent.0)),
            _ => Scope::Block(run.extent),
        }),
        selected: active.is_some_and(|at| contains(run.extent, at)),
        area: Some(run.extent),
        source: None,
    }
}

fn local_wires(
    session: Session,
    nodes: &mut Vec<Node>,
    at: Key,
    graph: &Dependencies,
) -> Vec<Wire> {
    let Some(reader) = nodes
        .iter()
        .position(|node| node.area.is_some_and(|area| contains(area, at)))
    else {
        return Vec::new();
    };
    graph
        .edges
        .iter()
        .filter_map(|edge| {
            let target = graph.nodes.get(edge.to)?;
            let DependencyTarget::Source(source) = target else {
                return None;
            };
            let area = match source {
                SourceRef::Cells { areas, .. } if areas.len() == 1 => Some(areas[0]),
                SourceRef::Spill { anchor } => Some(Area(*anchor, *anchor)),
                _ => None,
            };
            let existing = nodes.iter().position(|node| {
                node.source.as_ref() == Some(source)
                    || area.zip(node.area).is_some_and(|(source, extent)| {
                        contains(extent, source.0) && contains(extent, source.1)
                    })
            });
            let source = existing.or_else(|| {
                let area = area?;
                if nodes.len() == MAX_NODES {
                    return None;
                }
                let label = format!(
                    "{}!{}",
                    sheet_name(session, Sheet(area.0.0, area.0.1)),
                    extent(area)
                );
                let index = nodes.len();
                nodes.push(Node {
                    label,
                    value: None,
                    detail: "Referenced range".into(),
                    kind: "boundary",
                    action: Action::Cell(area.0),
                    selected: false,
                    area: Some(area),
                    source: Some(source.clone()),
                });
                Some(index)
            })?;
            // An internal read in a folded run does not establish feedback.
            if source == reader && area != Some(Area(at, at)) {
                return None;
            }
            Some(Wire {
                source,
                reader,
                dynamic: edge.kind == DependencyKind::Dynamic,
            })
        })
        .take(MAX_EDGES)
        .collect()
}

fn error_text(census: Option<&SheetCensus>) -> String {
    census
        .into_iter()
        .flat_map(|row| &row.errors)
        .map(|(name, count)| format!("{count} × {name}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn expand_all(session: Session, state: MapState, formulas: u64) -> impl IntoView {
    view! {
        {button(session, "map.expand-all", "Expand all formulas")}
        {move || state.expanded.get().then(|| view! {
            <div class="dna-map-decline" data-map-decline role="status">
                <p>{format!("{formulas} formulas exceed the map limit of {MAX_NODES} nodes and {MAX_EDGES} wires.")}</p>
                <div class="dna-map-tools">
                    {button(session, "map.inventory", "Choose a sheet submap")}
                    {button(session, "map.connections", "Open connections list")}
                    {button(session, "view.classic", "Open Classic")}
                </div>
            </div>
        })}
    }
}

fn inventory(session: Session, state: MapState) -> impl IntoView {
    let sheets = session
        .summary()
        .map_or_else(Vec::new, |summary| summary.sheets);
    let pages = sheets.len().div_ceil(INVENTORY_PAGE);
    let page = state.node_page.get().min(pages.saturating_sub(1));
    let count = sheets.len();
    let entries = sheets
        .into_iter()
        .skip(page * INVENTORY_PAGE)
        .take(INVENTORY_PAGE)
        .map(|sheet| {
            view! {
                <li>
                    {if sheet.worksheet {
                        open_button(session, sheet.name, Scope::Sheet(sheet.sheet)).into_any()
                    } else {
                        view! { <span>{sheet.name}" · non-worksheet"</span> }.into_any()
                    }}
                    {(!sheet.visible).then_some(" · hidden")}
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="dna-map-list" aria-label="Sheet inventory">
            <h2>"Sheet inventory"</h2>
            <p>{format!("{}–{} of {count} sheets", usize::from(count > 0) + page * INVENTORY_PAGE, count.min((page + 1) * INVENTORY_PAGE))}</p>
            <ul>{entries}</ul>
            {pagination(session, "map.node-page", page, pages)}
        </div>
    }
}

fn connection_list(
    session: Session,
    page: usize,
    links: &[DependencyAtlasLink],
    names: &BTreeMap<Sheet, String>,
) -> impl IntoView + use<> {
    let total = links.len();
    let entries = links
        .iter()
        .skip(page * INVENTORY_PAGE)
        .take(INVENTORY_PAGE)
        .map(|link| {
            let source = names.get(&link.precedent).cloned().unwrap_or_default();
            let reader = names.get(&link.consumer).cloned().unwrap_or_default();
            let count = link.placed + link.dynamic;
            view! {
                <li>
                    {open_button(session, source, Scope::Sheet(link.precedent))}
                    <span aria-label="feeds">" → "</span>
                    {open_button(session, reader, Scope::Sheet(link.consumer))}
                    <span>{format!(" · {count} reference records")}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="dna-map-list" aria-label="Cross-sheet connections">
            <h2>{format!("{total} cross-sheet connections")}</h2>
            <ul>{entries}</ul>
            {pagination(session, "map.wire-page", page, total.div_ceil(INVENTORY_PAGE))}
        </section>
    }
}

fn pagination(session: Session, command: &'static str, page: usize, pages: usize) -> impl IntoView {
    (pages > 1).then(|| view! {
        <nav class="dna-map-tools" aria-label="Pages">
            <button type="button" disabled=page == 0 data-command=command
                on:click=move |_| invoke(session, command, page.saturating_sub(1))>"Previous"</button>
            <span>{format!("Page {} of {pages}", page + 1)}</span>
            <button type="button" disabled=page + 1 == pages data-command=command
                on:click=move |_| invoke(session, command, page + 1)>"Next"</button>
        </nav>
    })
}

pub(super) fn button(session: Session, id: &'static str, title: &'static str) -> impl IntoView {
    view! { <button type="button" data-command=id hidden=move || !session.offers_command(id)
        on:click=move |_| { let _ = session.command(id); }>{title}</button> }
}

pub(super) fn open_button(
    session: Session,
    title: impl Into<String>,
    scope: Scope,
) -> impl IntoView {
    let title = title.into();
    let target = match scope {
        Scope::Book => "workbook",
        Scope::Sheet(_) => "sheet",
        Scope::Block(_) => "block",
        Scope::Excerpt(_) => "excerpt",
    };
    view! {
        <button type="button" data-command="map.open" data-map-open=target
            on:click=move |_| invoke(session, "map.open", scope)>{title}</button>
    }
}

fn diagram(session: Session, nodes: Vec<Node>, wires: Vec<Wire>) -> impl IntoView {
    let slots = (0..nodes.len()).collect();
    diagram_at(session, nodes, wires, slots)
}

fn diagram_at(session: Session, nodes: Vec<Node>, wires: Vec<Wire>, slots: Vec<usize>) -> impl IntoView {
    let node_count = nodes.len();
    let edge_count = wires.len();
    let height =
        INSET * 2 + slots.last().map_or(0, |slot| slot / BOARD_COLUMNS) * Y_STEP + NODE_HEIGHT;
    let width = INSET * 2 + (BOARD_COLUMNS - 1) * X_STEP + NODE_WIDTH;
    let canvas = NodeRef::<leptos::html::Canvas>::new();
    paint(canvas, wires, slots.clone());
    let items = nodes.into_iter().zip(slots).map(|(node, slot)| {
        let command = match &node.action {
            Action::Scope(_) => "map.open",
            Action::Cell(_) => "map.select",
            Action::Inventory => "map.inventory",
            Action::Define(_) => "map.define",
        };
        let label = node.label;
        let detail = node.detail;
        let name = label.clone();
        let node_title = label.clone();
        let detail_title = detail.clone();
        view! {
            <li class="dna-map-node" style:grid-row=(slot / BOARD_COLUMNS + 1).to_string()
                style:grid-column=(slot % BOARD_COLUMNS + 1).to_string()>
                <button type="button" data-command=command data-map-node=node.kind data-map-name=name aria-pressed=node.selected.to_string()
                    on:click=move |_| match &node.action {
                        Action::Scope(scope) => invoke(session, command, *scope),
                        Action::Cell(at) => invoke(session, command, *at),
                        Action::Define(name) => invoke(session, command, name),
                        Action::Inventory => { let _ = session.command(command); },
                    }>
                    <strong title=node_title>{label}</strong>
                    {node.value.map(|value| view! { <b class="dna-map-value" title=value.clone()>{value.clone()}</b> })}
                    <span title=detail_title>{detail}</span>
                </button>
            </li>
        }
    }).collect_view();
    view! {
        <div class="dna-map-viewport" tabindex="0" aria-label="Map schematic"
            on:wheel=move |event| {
                if event.ctrl_key() && event.delta_y() != 0.0 {
                    event.prevent_default();
                    let _ = session.command(if event.delta_y() < 0.0 { "map.drill" } else { "map.back" });
                }
            }>
            <div class="dna-map-diagram" data-map-node-count=node_count data-map-edge-count=edge_count>
                <canvas aria-hidden="true" width=width as u32 height=height as u32 node_ref=canvas></canvas>
                <ul aria-label="Map nodes">{items}</ul>
            </div>
        </div>
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn paint(_: NodeRef<leptos::html::Canvas>, _: Vec<Wire>, _: Vec<usize>) {}

#[cfg(target_arch = "wasm32")]
fn paint(canvas: NodeRef<leptos::html::Canvas>, wires: Vec<Wire>, slots: Vec<usize>) {
    use wasm_bindgen::JsCast;
    use web_sys::CanvasRenderingContext2d;

    fn origin(index: usize) -> (f64, f64) {
        (
            (INSET + index % BOARD_COLUMNS * X_STEP) as f64,
            (INSET + index / BOARD_COLUMNS * Y_STEP) as f64,
        )
    }

    Effect::new(move |_| {
        let Some(canvas) = canvas.get() else {
            return;
        };
        let Ok(Some(context)) = canvas.get_context("2d") else {
            return;
        };
        let Ok(context) = context.dyn_into::<CanvasRenderingContext2d>() else {
            return;
        };
        context.clear_rect(
            0.0,
            0.0,
            f64::from(canvas.width()),
            f64::from(canvas.height()),
        );
        context.set_line_width(1.75);
        context.set_stroke_style_str("#4b9191");
        context.set_fill_style_str("#4b9191");
        for wire in &wires {
            let (sx, sy) = origin(slots[wire.source]);
            let (rx, ry) = origin(slots[wire.reader]);
            let dash = js_dash(wire.dynamic);
            let _ = context.set_line_dash(&dash);
            if wire.source == wire.reader {
                let edge = sx + NODE_WIDTH as f64;
                context.begin_path();
                context.move_to(edge, sy + 57.0);
                context.bezier_curve_to(
                    edge + 28.0,
                    sy + 65.0,
                    edge + 28.0,
                    sy + 14.0,
                    edge,
                    sy + 23.0,
                );
                context.stroke();
                context.begin_path();
                context.move_to(edge, sy + 23.0);
                context.line_to(edge + 7.0, sy + 18.0);
                context.line_to(edge + 7.0, sy + 25.0);
                context.fill();
                continue;
            }
            let (width, height) = (NODE_WIDTH as f64, NODE_HEIGHT as f64);
            let (from, to) = (sx + width / 2.0, rx + width / 2.0);
            let gap = (Y_STEP - NODE_HEIGHT) as f64 / 2.0;
            // The arrow's point, and which way it goes: 1 is down onto the top edge.
            let (point, way) = if sy == ry && sx < rx { (ry + height, -1.0) } else { (ry, 1.0) };
            context.begin_path();
            if sy == ry {
                // Neighbors that read each other: one arrow goes below them and one above.
                let edge = if sx < rx { sy + height } else { sy };
                let bend = edge - way * gap * 1.2;
                context.move_to(from, edge);
                context.bezier_curve_to(from, bend, to, bend, to, point - way * 4.0);
            } else if ry - sy == Y_STEP as f64 {
                let bend = (sy + height + ry) / 2.0;
                context.move_to(from, sy + height);
                context.bezier_curve_to(from, bend + 16.0, to, bend - 16.0, to, ry - 4.0);
            } else {
                // Past other rows it runs beside the boxes, never behind them.
                let beside = rx + width + (X_STEP - NODE_WIDTH) as f64 / 2.0;
                context.move_to(from, sy + height);
                context.line_to(from, sy + height + gap);
                context.line_to(beside, sy + height + gap);
                context.line_to(beside, ry - gap);
                context.line_to(to, ry - gap);
                context.line_to(to, ry - 4.0);
            }
            context.stroke();
            context.begin_path();
            context.move_to(to, point);
            context.line_to(to - 4.0, point - way * 7.0);
            context.line_to(to + 4.0, point - way * 7.0);
            context.fill();
        }
    });

    fn js_dash(dynamic: bool) -> wasm_bindgen::JsValue {
        let values = leptos::web_sys::js_sys::Array::new();
        if dynamic {
            values.push(&4.into());
            values.push(&3.into());
        }
        values.into()
    }
}
