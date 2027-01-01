//! Which part of the workbook the canvas shows, and what it asks the workbook for that: all of a small workbook, the
//! worksheets of a large one, one worksheet, or a part of it.

use super::*;
use crate::model::{self, Level, Model, Page, Places};
use crate::{canvas, places};
use calc_skin::{Answer, Dependencies, DependencyAtlas, DependencyDirection, DependencyGrouping, InventoryItem, InventoryKind, NameScope, Structure};
use std::sync::Arc;

/// The most worksheets of a workbook that is drawn whole.
const SMALL_SHEETS: usize = 60;

/// What the canvas has to draw.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drawn {
    pub workbook: Option<WorkbookId>,
    pub model: Arc<Model>,
    /// The formulas in what is shown.
    pub formulas: u64,
    /// No cell of the workbook holds anything.
    pub bare: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Reading,
    Refused(String),
    Ready(Drawn),
}

pub(super) fn mount(session: Session, state: MapState) -> impl IntoView {
    let shown = follow(session, state);
    places::follow(session, state);
    let drawn = Memo::new(move |before: Option<&Option<Drawn>>| shown.with(|shown| match shown {
        Shown::Ready(drawn) => Some(drawn.clone()),
        // The picture stays until the next one is there.
        _ => before.cloned().flatten().filter(|drawn| drawn.workbook == session.stamp().map(|stamp| stamp.workbook)),
    }));
    let reading = canvas::read(session, state, drawn);
    let there = Memo::new(move |_| drawn.with(Option::is_some));
    let refused = Memo::new(move |_| shown.with(|shown| if let Shown::Refused(reason) = shown { Some(reason.clone()) } else { None }));
    view! {
        <section class="dna-map" data-dnacalc="model-map" aria-label="Model map" tabindex="-1">
            {path(session, state, drawn)}
            <div class="dna-map-body">
                <div class="dna-map-workbench" data-map-scope=move || match state.scope(session) {
                    Scope::Book => "workbook", Scope::Sheet(_) => "sheet", Scope::Block(_) => "block",
                }>
                    {move || match (refused.get(), there.get()) {
                        (Some(reason), _) => view! { <p class="dna-map-status" role="status">{reason}</p> }.into_any(),
                        (None, false) => view! { <p class="dna-map-status" role="status" aria-busy="true">"Reading the workbook’s connections…"</p> }.into_any(),
                        (None, true) => canvas::view(session, state, reading, drawn).into_any(),
                    }}
                </div>
                <Show when=move || state.companion.get()>
                    <aside class="dna-map-companion" aria-label="Grid companion">
                        <h2>"Grid companion"</h2>
                        {dna_grid::picker(session)}
                    </aside>
                </Show>
            </div>
        </section>
    }
}

/// The way from the workbook to what is shown. A workbook that is drawn whole needs none.
fn path(session: Session, state: MapState, drawn: Memo<Option<Drawn>>) -> impl IntoView {
    let whole = Memo::new(move |_| drawn.with(|drawn| drawn.as_ref().is_none_or(|drawn| drawn.model.level == Level::Whole)) && state.scope(session) == Scope::Book);
    view! {
        <header class="dna-map-toolbar" hidden=move || whole.get()>
            <nav aria-label="Map scope" class="dna-map-crumbs">
                {open_button(session, "Workbook", Scope::Book)}
                {move || {
                    let scope = drawn.with(|drawn| match drawn.as_ref()?.model.level {
                        Level::Part(area) => Some(area),
                        _ => None,
                    })?;
                    let sheet = Sheet(scope.0.0, scope.0.1);
                    Some(view! {
                        <span aria-hidden="true">"›"</span>
                        {open_button(session, sheet_name(session, sheet), Scope::Sheet(sheet))}
                        {(scope != model::whole_sheet(sheet)).then(|| view! { <span aria-hidden="true">"›"</span><strong>{extent(scope)}</strong> })}
                    })
                }}
            </nav>
            <p data-map-coverage="formulas">{move || drawn.with(|drawn| drawn.as_ref().map(|drawn| {
                let formulas = if drawn.formulas == 1 { "1 formula".into() } else { format!("{} formulas", model::grouped(drawn.formulas)) };
                match drawn.model.level {
                    Level::Sheets => format!("{} worksheets, {formulas}. Double-click one to open it.", drawn.model.items.len()),
                    _ => formulas,
                }
            }))}</p>
        </header>
    }
}

fn follow(session: Session, state: MapState) -> Memo<Shown> {
    let census = session.following_with_budget::<query::CensusOf>(SURVEY);
    let atlas = session.following_with_budget::<query::DependencyAtlasOf>(SURVEY);
    let (structure, links) = (session.following_with_budget::<query::StructureOf>(SURVEY), session.following_with_budget::<query::Deps>(SURVEY));
    let (part_structure, part_links) = (session.following_with_budget::<query::StructureOf>(SURVEY), session.following_with_budget::<query::Deps>(SURVEY));
    let names = session.following_with_budget::<query::Inventory>(SURVEY);
    let workbook = move || session.stamp().map(|stamp| stamp.workbook);
    let reads = |of: SourceRef| query::Deps { of, dir: DependencyDirection::Precedents, depth: 1, group: DependencyGrouping::Reference };

    // Each of these keeps its answer while the next one is on its way, so nothing is drawn anew without a reason.
    let counted = Memo::new(move |before: Option<&(Option<WorkbookId>, Option<Result<Census, String>>)>| {
        let own = workbook();
        let counted = match census.at(Some(query::CensusOf { scope: SourceRef::Workbook })) {
            Live::Ready(answer) => Some(Ok(answer.body)),
            Live::Refused(reason) => Some(Err(dna_kit::refusal_text(reason))),
            _ => before.filter(|(held, _)| *held == own).and_then(|(_, counted)| counted.clone()),
        };
        (own, counted)
    });
    let small = Memo::new(move |_| counted.with(|(_, counted)| match counted {
        Some(Ok(census)) => Some(census.formulas <= model::SMALL_FORMULAS && census.sheets.len() <= SMALL_SHEETS),
        Some(Err(_)) => Some(false),
        None => None,
    }));
    // All of a small workbook. `Some(None)` is one with too much to read at once.
    type Whole = Option<Option<(Arc<Model>, u64)>>;
    let whole = Memo::new(move |before: Option<&(Option<WorkbookId>, Whole)>| {
        let own = workbook();
        let asks = small.get() == Some(true) && state.scope(session) == Scope::Book;
        let read = structure.at(asks.then_some(query::StructureOf { scope: SourceRef::Workbook }));
        let links = links.at(asks.then(|| reads(SourceRef::Workbook)));
        let whole = match (small.get(), read, links) {
            (Some(false), ..) => Some(None),
            (_, Live::Ready(read), Live::Ready(links)) => Some(evidence(read.body).zip(evidence(links.body))
                .and_then(|(structure, graph)| Some((Arc::new(model::model(&structure, &graph)?), structure.formulas)))),
            (_, Live::Refused(_), _) | (_, _, Live::Refused(_)) => Some(None),
            _ => before.filter(|(held, _)| *held == own).and_then(|(_, whole)| whole.clone()),
        };
        (own, whole)
    });
    // The part of a worksheet that is shown. A large workbook with one worksheet in use opens at that one.
    let area = Memo::new(move |_| match state.scope(session) {
        Scope::Sheet(sheet) => Some(model::whole_sheet(sheet)),
        Scope::Block(area) => Some(area),
        Scope::Book if whole.with(|(_, whole)| matches!(whole, Some(None))) => counted.with(|(_, counted)| {
            let census = counted.as_ref()?.as_ref().ok()?;
            let mut used = census.sheets.iter().filter(|page| page.formulas + page.literals > 0);
            used.next().filter(|_| used.next().is_none()).map(|page| model::whole_sheet(page.sheet))
        }),
        Scope::Book => None,
    });
    let source = |area: Area| {
        let sheet = Sheet(area.0.0, area.0.1);
        if area == model::whole_sheet(sheet) { SourceRef::Sheet(sheet) } else { area_source(area) }
    };
    let held = Memo::new(move |_| match part_structure.at(area.get().map(|area| query::StructureOf { scope: source(area) })) {
        Live::Ready(answer) => Some(evidence(answer.body).map(Arc::new).ok_or_else(|| "The worksheet can't be read now.".to_owned())),
        Live::Refused(reason) => Some(Err(dna_kit::refusal_text(reason))),
        _ => None,
    });
    let part = Memo::new(move |_| {
        let (Some(area), Some(structure)) = (area.get(), held.get()) else {
            (part_links.at(None), names.at(None));
            return Shown::Reading;
        };
        let structure: Arc<Structure> = match structure {
            Ok(structure) => structure,
            Err(reason) => return Shown::Refused(reason),
        };
        let cells = model::readers(&structure);
        let sheet = Sheet(area.0.0, area.0.1);
        let graph = if cells.is_empty() {
            part_links.at(None);
            Dependencies::default()
        } else {
            match part_links.at(Some(reads(SourceRef::Cells { sheet, areas: cells }))) {
                Live::Ready(answer) => evidence(answer.body).unwrap_or_default(),
                Live::Refused(reason) => return Shown::Refused(dna_kit::refusal_text(reason)),
                _ => return Shown::Reading,
            }
        };
        let names: Vec<(NameScope, String, Area)> = match names.at(Some(query::Inventory { kinds: vec![InventoryKind::NamedRanges] })) {
            Live::Ready(answer) => answer.body.into_iter().filter_map(|item| match item {
                InventoryItem::Name { scope, name, source: Some(area), .. } => Some((scope, name, area)),
                _ => None,
            }).collect(),
            Live::Refused(_) => Vec::new(),
            _ => return Shown::Reading,
        };
        let model = model::part(&structure, &graph, area, &Places { names: &names, sheet: &|sheet| sheet_name(session, sheet) });
        Shown::Ready(Drawn { workbook: workbook(), model: Arc::new(model), formulas: structure.formulas, bare: false })
    });
    let atlas = move |asks: bool| -> Live<Answer<Evidence<DependencyAtlas>>> { atlas.at(asks.then_some(query::DependencyAtlasOf)) };
    Memo::new(move |_| {
        if let Some(area) = area.get() {
            let Shown::Ready(mut drawn) = part.get() else {
                atlas(true);
                return part.get();
            };
            // Who reads this worksheet stands on other ones, which this picture doesn't draw.
            let sheet = Sheet(area.0.0, area.0.1);
            if let Live::Ready(answer) = atlas(true) && let Some(atlas) = evidence(answer.body) && area == model::whole_sheet(sheet) {
                let readers: Vec<_> = atlas.links.iter().filter(|link| link.precedent == sheet && link.consumer != sheet).map(|link| sheet_name(session, link.consumer)).collect();
                if !readers.is_empty() {
                    Arc::make_mut(&mut drawn.model).notes.insert(0, format!("Formulas on these worksheets read this one: {}.", readers.join(", ")));
                }
            }
            return Shown::Ready(drawn);
        }
        let (_, whole) = whole.get();
        match whole {
            None => {
                atlas(false);
                Shown::Reading
            }
            Some(Some((model, formulas))) => {
                atlas(false);
                let bare = counted.with(|(_, counted)| matches!(counted, Some(Ok(census)) if census.literals == 0));
                Shown::Ready(Drawn { workbook: workbook(), model, formulas, bare })
            }
            Some(None) => {
                let census = match counted.get().1 {
                    Some(Ok(census)) => census,
                    Some(Err(reason)) => return Shown::Refused(reason),
                    None => return Shown::Reading,
                };
                let links = match atlas(true) {
                    Live::Ready(answer) => evidence(answer.body).map(|atlas| atlas.links).unwrap_or_default(),
                    Live::Refused(_) => Vec::new(),
                    _ => return Shown::Reading,
                };
                let pages: Vec<Page> = session.summary().map(|summary| summary.sheets).unwrap_or_default().into_iter().filter(|entry| entry.worksheet).map(|entry| {
                    let row = census.sheets.iter().find(|row| row.sheet == entry.sheet);
                    Page {
                        sheet: entry.sheet,
                        name: entry.name,
                        hidden: !entry.visible,
                        formulas: row.map_or(0, |row| row.formulas),
                        errors: row.map(|row| row.errors.iter().map(|(name, count)| (name.clone(), *count)).collect()).unwrap_or_default(),
                    }
                }).collect();
                let links: Vec<_> = links.iter().map(|link| (link.precedent, link.consumer, link.placed == 0)).collect();
                Shown::Ready(Drawn { workbook: workbook(), model: Arc::new(model::sheets(&pages, &links)), formulas: census.formulas, bare: false })
            }
        }
    })
}

pub(super) fn button(session: Session, command: &'static str, label: &'static str) -> impl IntoView {
    view! {
        <button type="button" data-command=command hidden=move || !session.offers_command(command)
            on:click=move |_| { let _ = session.command(command); }>{label}</button>
    }
}

pub(super) fn open_button(session: Session, label: impl Into<String>, scope: Scope) -> impl IntoView {
    let kind = match scope {
        Scope::Book => "workbook",
        Scope::Sheet(_) => "sheet",
        Scope::Block(_) => "block",
    };
    view! {
        <button type="button" data-command="map.open" data-map-open=kind on:click=move |_| invoke(session, "map.open", scope)>{label.into()}</button>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "reviewed.rs"]
mod reviewed;
