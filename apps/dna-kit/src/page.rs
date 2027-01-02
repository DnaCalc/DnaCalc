//! Shared renderer for code-free workbook pages. Every part owns its typed watches.

use crate::commands::{CommandId, Invocation};
use crate::{Following, Live, Session};
use calc_skin::grid::Key;
use calc_skin::query;
use calc_skin::{
    AgentCell,
    BindingKind, BindingSnapshot, BindingValue, Bound, Budget, ChartImage, Coverage, DocId,
    ErrorOrigin, Evidence, Page, PageNode, PageTab, TablePart,
    PartialWhy, Provenance, RawValue, RowWindow, SourceRef, InventoryItem, InventoryKind, RowPage,
    WorkbookCell,
};
use leptos::prelude::*;

pub mod clock;
pub use dna_skin_runtime::skin::{Document, validate as validate_declaration, validate_page};
pub use dna_skin_runtime::blocks;
/// Preview a typed page in the installed App view.
pub const TRY_APP_PAGE: &str = "app.try-page";
pub const REVIEW_MACRO: &str = "macro.review";
/// Goes to the page of the App whose name is the argument.
pub const GO_TO_PAGE: &str = "app.go-to-page";
mod editor;
mod entry;
pub use entry::pending as form_pending;
pub mod input;
mod extension;
mod reader;
mod report;
pub use input::{PageAccess, PageInput, field_cell};
pub use reader::live_values;
pub use report::{PageReport, ReportCosts, capture as capture_report, costs as report_costs};

/// Selection actions for controls in the authoring surface.
#[derive(Clone, Copy)]
pub struct PageAuthor {
    document: DocId,
    select_command: &'static str,
    selected: fn(Session, DocId, &str) -> bool,
}

impl PageAuthor {
    /// Permission to author a page the open workbook holds. There is none for a workbook that cannot be
    /// changed, for a page that is not one of its documents, or while the documents are still being read.
    pub fn of(
        session: Session,
        document: DocId,
        select_command: &'static str,
        selected: fn(Session, DocId, &str) -> bool,
    ) -> Option<Self> {
        let Live::Ready(part) = session.view_part() else { return None };
        let writable = session.summary().is_some_and(|book| !book.capabilities.read_only);
        let held = session.stamp().is_some_and(|stamp| stamp.workbook == part.stamp.workbook)
            && !part.body.opaque
            && part.body.documents.iter().any(|known| known.id == document);
        (writable && held).then_some(Self { document, select_command, selected })
    }
}

#[derive(Clone, Copy)]
pub struct PageScenario {
    pub review: &'static str,
    pub save: &'static str,
}

/// Which page shows of a document whose root is `tabs`, and how to go to another one.
#[derive(Clone, Copy)]
pub struct PagesOpen {
    pub at: Signal<usize>,
    pub go: Callback<usize>,
}

impl PagesOpen {
    /// Pages that nothing outside the document asks about.
    fn own() -> Self {
        let at = RwSignal::new(0);
        Self { at: at.into(), go: Callback::new(move |to| at.set(to)) }
    }
}

#[derive(Clone, Copy)]
struct PageMode {
    input: Option<PageInput>,
    author: Option<PageAuthor>,
    scenario: Option<PageScenario>,
    compare: bool,
    report: Option<PageReport>,
    clock_document: Option<DocId>,
    snapshot: Option<StoredValue<BindingSnapshot>>,
    errors: Option<PageErrors>,
}

#[derive(Clone, Copy)]
struct PageErrors {
    issues: Following<query::IssuesIn>,
    history: Following<query::History>,
    visible: RwSignal<u32>,
}

impl PageErrors {
    fn new(session: Session) -> Self {
        Self {
            issues: session.following_with_budget(Budget {
                cells: 32_768,
                nodes: 65_536,
                edges: 65_536,
                bytes: 4 * 1024 * 1024,
                millis: 2_000,
            }),
            history: session.following(),
            visible: RwSignal::new(0),
        }
    }

    fn mounted(self) {
        self.visible.update(|visible| *visible += 1);
        on_cleanup(move || {
            let remaining = self.visible.try_update(|visible| {
                *visible -= 1;
                *visible
            });
            if remaining == Some(0) {
                self.issues.at(None);
            }
        });
    }
}

/// A page is shown with read-only controls unless it is given its input. The clock and the saved scenarios
/// change the workbook too, so they can be worked only where the input can.
#[component]
pub fn PageRenderer(
    session: Session,
    document: Page,
    #[prop(optional_no_strip)] input: Option<PageInput>,
    #[prop(optional_no_strip)] author: Option<PageAuthor>,
    #[prop(optional)] pages: Option<PagesOpen>,
    #[prop(optional)] scenario: Option<PageScenario>,
    #[prop(optional)] compare: bool,
    #[prop(optional)] report: Option<PageReport>,
    #[prop(optional)] clock_document: Option<DocId>,
    #[prop(optional)] snapshot: Option<StoredValue<BindingSnapshot>>,
    #[prop(optional)] report_footer: Option<String>,
) -> impl IntoView {
    let scenario = scenario.filter(|_| input.is_some());
    let clock_document = clock_document.filter(|_| input.is_some());
    let mode = PageMode {
        input, author, scenario, compare, report, clock_document, snapshot,
        errors: input.is_some().then(|| PageErrors::new(session)),
    };
    let schedules = report.zip(snapshot).map(|(report, snapshot)| {
        snapshot.with_value(|snapshot| report::schedules(&document, report, snapshot))
    });
    view! {
        <article class="dna-page" data-dnacalc="page">
            <h1>{document.title}</h1>
            {match document.root {
                PageNode::Tabs { tabs } => self::tabs(session, tabs, pages.unwrap_or_else(PagesOpen::own), mode, root),
                item => root(session, item, mode),
            }}
            {report_footer.map(|footer| view! { <footer><small>{footer}</small></footer> })}
            {schedules}
        </article>
    }
}

/// What a person sets stands beside what follows from it, where a page is a plain list with both. A page with a
/// layout of its own, and one that is printed, keeps its order.
fn root(session: Session, item: PageNode, mode: PageMode) -> AnyView {
    let part = |item: &PageNode| match item {
        PageNode::Part { component, .. } => Some(component.clone()),
        _ => None,
    };
    let set = |item: &PageNode| part(item).is_some_and(|component| {
        matches!(component.as_str(), "input" | "entry-form" | "scenario-picker" | "clock" | "action-button")
    });
    match item {
        PageNode::Stack { children: items } if mode.report.is_none()
            && items.iter().all(|item| part(item).is_some())
            && items.iter().any(|item| matches!(part(item).as_deref(), Some("input" | "entry-form")))
            && items.iter().any(|item| matches!(part(item).as_deref(), Some("value" | "chart" | "range-chart" | "data-frame"))) =>
        {
            let lead = items.iter().take_while(|item| part(item).as_deref() == Some("rich-prose")).count();
            let mut words = items;
            let (links, rest): (Vec<_>, Vec<_>) = words.split_off(lead).into_iter()
                .partition(|item| part(item).as_deref() == Some("page-link"));
            let (fields, results): (Vec<_>, Vec<_>) = rest.into_iter().partition(set);
            view! {
                <div class="dna-page-stack">
                    {children(session, words, mode)}
                    <div class="dna-page-sides">
                        <div class="dna-page-side" data-page-side="inputs">{children(session, fields, mode)}</div>
                        <div class="dna-page-side" data-page-side="results">{children(session, results, mode)}</div>
                    </div>
                    {(!links.is_empty()).then(|| view! { <div class="dna-page-tools">{children(session, links, mode)}</div> })}
                </div>
            }.into_any()
        }
        item => node(session, item, mode),
    }
}

/// Pages with their menu: a row of names, and one list on a narrow screen. Only the page that shows is there, so
/// only what it needs is asked of the workbook. On paper every page follows the one before it.
fn tabs(session: Session, tabs: Vec<PageTab>, open: PagesOpen, mode: PageMode, body: fn(Session, PageNode, PageMode) -> AnyView) -> AnyView {
    if mode.report.is_some() {
        return tabs.into_iter().map(|tab| view! {
            <section><h2>{tab.label}</h2>{body(session, tab.body, mode)}</section>
        }).collect_view().into_any();
    }
    let Some(last) = tabs.len().checked_sub(1) else { return ().into_any() };
    let at = Memo::new(move |_| open.at.get().min(last));
    let (names, bodies): (Vec<_>, Vec<_>) = tabs.into_iter().map(|tab| (tab.label, tab.body)).unzip();
    let bodies = StoredValue::new(bodies);
    view! {
        <nav class="dna-page-menu" aria-label="Pages" data-dnacalc="page-menu">
            {names.iter().cloned().enumerate().map(|(index, name)| view! {
                <button type="button" data-page-tab=index aria-current=move || (at.get() == index).then_some("page")
                    on:click=move |_| open.go.run(index)>{name}</button>
            }).collect_view()}
            <select aria-label="Page" prop:value=move || at.get().to_string()
                on:change=move |event| if let Ok(index) = event_target_value(&event).parse() { open.go.run(index) }>
                {names.iter().cloned().enumerate().map(|(index, name)| view! {
                    <option value=index.to_string() selected=move || at.get() == index>{name}</option>
                }).collect_view()}
            </select>
        </nav>
        {move || { let item = bodies.with_value(|bodies| bodies[at.get()].clone()); body(session, item, mode) }}
    }.into_any()
}

fn children(session: Session, items: Vec<PageNode>, mode: PageMode) -> Vec<AnyView> {
    items
        .into_iter()
        .map(|item| node(session, item, mode))
        .collect()
}

fn node(session: Session, item: PageNode, mode: PageMode) -> AnyView {
    match item {
        PageNode::Stack { children: items } => view! {
            <div class="dna-page-stack">{children(session, items, mode)}</div>
        }.into_any(),
        PageNode::Row { children: items } => view! {
            <div class="dna-page-row">{children(session, items, mode)}</div>
        }.into_any(),
        PageNode::Grid { columns, children: items } => view! {
            <div class="dna-page-grid" data-columns=columns.get()>{children(session, items, mode)}</div>
        }.into_any(),
        PageNode::Section { title, folded, children: items } => view! {
            <details class="dna-page-section" open={mode.report.is_some() || !folded}>
                <summary>{title}</summary>
                {children(session, items, mode)}
            </details>
        }.into_any(),
        PageNode::Tabs { tabs: items } => tabs(session, items, PagesOpen::own(), mode, node),
        PageNode::Part { id, component, bind, props } => {
            if mode.report.is_some() && (matches!(component.as_str(), "scenario-picker" | "data-frame" | "clock")
                || dna_ext_sdk::is_extension_id(&component)) {
                return ().into_any();
            }
            let label = props.get("label").and_then(|value| value.as_str()).unwrap_or(&id).to_owned();
            let part = PagePart { session, id: id.clone(), label: label.clone(), component, bind, props, mode };
            let body = if let Some((_, mount)) = PARTS.iter().find(|(name, _)| *name == part.component) {
                mount(part)
            } else if let Some(mount) = session.block_mount(&part.component) {
                mount(crate::view::PartContext {
                    session, id: part.id, label: part.label, bind: part.bind, props: part.props,
                })
            } else if dna_ext_sdk::is_extension_id(&part.component) {
                extension::part(session, part.id, part.component, part.bind)
            } else {
                unavailable(&part.label)
            };
            if let Some(author) = mode.author {
                author_control(session, author, id, label, body)
            } else {
                body
            }
        }
    }
}

fn scenarios(session: Session, label: String, actions: Option<PageScenario>) -> AnyView {
    let records = session.following::<query::Inventory>();
    view! {
        <section class="dna-page-card">
            <h2>{label}</h2>
            {actions.map(|actions| {
                let name = NodeRef::<leptos::html::Input>::new();
                view! {
                    <form class="dna-page-tools" on:submit=move |event: leptos::ev::SubmitEvent| {
                        event.prevent_default();
                        if let Some(name) = name.get() {
                            let _ = session.run(&Invocation {
                                command: CommandId::new(actions.save),
                                args: serde_json::Value::String(name.value()),
                            });
                        }
                    }>
                        <label>"Scenario name " <input node_ref=name required/></label>
                        <button type="submit" data-command=actions.save>"Review and save…"</button>
                    </form>
                }
            })}
            {move || match records.at(Some(query::Inventory { kinds: vec![InventoryKind::Scenarios] })) {
                Live::Ready(answer) if answer.coverage == Coverage::Complete => {
                    let items = answer.body.into_iter().filter_map(|item| {
                        if let InventoryItem::Scenario(record) = item { Some(record) } else { None }
                    }).collect::<Vec<_>>();
                    if items.is_empty() {
                        return view! { <p>"No saved Excel scenarios."</p> }.into_any();
                    }
                    let workbook = session.summary();
                    view! {
                        <ul>
                            {items.into_iter().map(|record| {
                                let sheet = workbook.as_ref().and_then(|book| {
                                    book.sheets.iter().find(|sheet| sheet.sheet == record.sheet)
                                });
                                let label = sheet.map_or_else(
                                    || record.name.clone(),
                                    |sheet| format!("{} · {}", record.name, sheet.name),
                                );
                                let args = serde_json::to_value(record.scenario()).expect("scenario identity");
                                view! {
                                    <li>
                                        {actions.map(|actions| actions.review).map_or_else(
                                            || label.clone().into_any(),
                                            |command| view! {
                                                <button type="button" data-command=command on:click=move |_| {
                                                    let _ = session.run(&Invocation {
                                                        command: CommandId::new(command), args: args.clone(),
                                                    });
                                                }>{label.clone()}</button>
                                            }.into_any(),
                                        )}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
                Live::Ready(_) | Live::Refused(_) => view! { <p>"Excel scenarios are unavailable."</p> }.into_any(),
                Live::Loading => view! { <p aria-busy="true">"Reading Excel scenarios…"</p> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }.into_any()
}

fn author_control(
    session: Session,
    author: PageAuthor,
    id: String,
    label: String,
    body: AnyView,
) -> AnyView {
    let args = id.clone();
    let selected = Memo::new(move |_| (author.selected)(session, author.document, &id));
    view! {
        <div class="dna-page-control" class:dna-page-control-selected=move || selected.get()>
            <button type="button" data-command=author.select_command
                aria-pressed=move || selected.get().to_string()
                on:click=move |_| {
                    let _ = session.run(&Invocation {
                        command: CommandId::new(author.select_command),
                        args: serde_json::Value::String(args.clone()),
                    });
                }>{format!("Select {label}")}</button>
            {body}
        </div>
    }
    .into_any()
}

/// One part of a page as its document wrote it, with the mode the page is shown in.
struct PagePart {
    session: Session,
    id: String,
    label: String,
    component: String,
    bind: std::collections::BTreeMap<String, Bound>,
    props: std::collections::BTreeMap<String, serde_json::Value>,
    mode: PageMode,
}

/// The renderer of each published page block, by the identifier of its descriptor in
/// [`dna_skin_runtime::blocks::Blocks::standard`].
const PARTS: &[(&str, fn(PagePart) -> AnyView)] = &[
    ("value", bound_part),
    ("input", bound_part),
    ("data-frame", bound_part),
    ("notebook-excerpt", bound_part),
    ("chart", bound_part),
    ("range-chart", bound_part),
    ("rich-prose", prose_part),
    ("scenario-picker", |part| scenarios(part.session, part.label, part.mode.scenario)),
    ("action-button", action_part),
    ("page-link", link_part),
    ("entry-form", entry::form),
    ("clock", |part| {
        clock::clock_controls(part.session, part.id, part.label, &part.bind, part.mode.clock_document).into_any()
    }),
    (crate::live_tree::ID, |part| extension::part(part.session, part.id, part.component, part.bind)),
];

/// The identifiers of the page blocks this kit renders.
pub fn rendered_blocks() -> impl Iterator<Item = &'static str> {
    PARTS.iter().map(|(id, _)| *id)
}

fn bound_part(mut part: PagePart) -> AnyView {
    let slot = match part.component.as_str() {
        "chart" => "object",
        "value" | "input" => "value",
        _ => "rows",
    };
    match part.bind.remove(slot) {
        Some(bound) if part.component == "range-chart" => {
            let bars = part.props.get("as").and_then(|kind| kind.as_str()) == Some("bar");
            let (session, label) = (part.session, part.label);
            let contents = match part.mode.snapshot {
                Some(snapshot) => snapshot.with_value(|snapshot| match snapshot.get(&bound, RANGE_CHART) {
                    Some(BindingValue::Rows(page)) => range_lines(page.clone(), bars, label.clone(), RwSignal::new(false)),
                    _ => missing(),
                }),
                None => range_chart(session, bound, bars, label.clone()),
            };
            view! { <section class="dna-page-card dna-range-chart" data-page-part=part.id><h2>{label}</h2>{contents}</section> }.into_any()
        }
        Some(bound) => {
            let summary = if part.component == "data-frame" { part.bind.remove("summary") } else { None };
            self::part(part.session, part.id, part.label, part.component, bound, summary, part.mode)
        }
        None => missing(),
    }
}

/// The rows one question brings, and the most that a chart of cells draws with its heading.
const RANGE_WINDOW: u32 = 200;
const RANGE_ROWS: u32 = 3 * RANGE_WINDOW;
const RANGE_CHART: BindingKind = BindingKind::Rows { limit: Some(RANGE_ROWS) };

/// A chart of cells, which needs no chart on a sheet. The first column holds the labels, and each other column is a line.
fn range_chart(session: Session, bound: Bound, bars: bool, label: String) -> AnyView {
    let source = resolve_bound(session, bound);
    let windows: [_; (RANGE_ROWS / RANGE_WINDOW) as usize] =
        std::array::from_fn(|_| session.following_with_budget::<query::Rows>(crate::DRAWING_BUDGET));
    let open = RwSignal::new(false);
    let reading = Memo::new(move |_| {
        let source = match source.get() {
            // A table has its headings above the rows, and its totals are no points.
            Live::Ready(SourceRef::Table { name, part: TablePart::All }) => SourceRef::Table { name, part: TablePart::Data },
            Live::Ready(source) => source,
            Live::Refused(reason) => return Live::Refused(reason),
            _ => return Live::Loading,
        };
        let mut all: Option<RowPage> = None;
        for (rows, offset) in windows.into_iter().zip((0..).step_by(RANGE_WINDOW as usize)) {
            let wanted = all.as_ref().is_none_or(|page| page.matched_rows > offset);
            let window = RowWindow { offset, limit: RANGE_WINDOW };
            match (rows.at(wanted.then(|| query::Rows { source: source.clone(), filter: Vec::new(), sort: Vec::new(), window })), &mut all) {
                _ if !wanted => break,
                (Live::Ready(answer), Some(all)) => all.rows.extend(answer.body.rows),
                (Live::Ready(answer), all) => *all = Some(answer.body),
                (Live::Refused(reason), _) => return Live::Refused(reason),
                _ => return Live::Loading,
            }
        }
        all.map_or(Live::Loading, Live::Ready)
    });
    (move || match reading.get() {
        Live::Ready(page) => range_lines(page, bars, label.clone(), open),
        Live::Refused(_) => missing(),
        _ => view! { <p aria-busy="true">"Reading source…"</p> }.into_any(),
    }).into_any()
}

fn range_lines(page: RowPage, bars: bool, label: String, open: RwSignal<bool>) -> AnyView {
    let more = page.matched_rows > RANGE_ROWS;
    let first = page.bounds.0;
    let heads = page.headers.map(|heads| heads.into_iter().map(|text| AgentCell { text, number: None }).collect::<Vec<_>>());
    let rows = heads.into_iter().chain(page.rows.into_iter().map(|row| row.cells.into_iter().map(|cell| AgentCell {
        number: match cell.shown.value { RawValue::Number { bits } => Some(f64::from_bits(bits)), _ => None },
        text: cell.text.trim().into(),
    }).collect())).collect();
    match calc_skin::chart_lines(first, rows) {
        Some((labels, lines)) => view! {
            {crate::agent_page::chart_body(bars, labels, lines, label, open)}
            {more.then(|| view! { <p>"More rows follow in the workbook."</p> })}
        }.into_any(),
        None => view! { <p>"These cells hold no numbers to draw. The first column is for the labels."</p> }.into_any(),
    }
}

fn prose_part(part: PagePart) -> AnyView {
    let text = part.props.get("text").and_then(|value| value.as_str()).unwrap_or_default();
    view! {
        <section class="dna-page-card" data-page-part=part.id.clone()>
            {reader::prose(part.session, text, &part.bind, part.mode.snapshot)}
        </section>
    }.into_any()
}

/// A button for a reviewed procedure. Where the page takes no input (a preview or a report) it has no
/// macro to offer and says so.
fn action_part(part: PagePart) -> AnyView {
    if part.mode.report.is_some() || part.mode.input.is_none() {
        return unavailable(&part.label);
    }
    let session = part.session;
    match part.props.get("procedure").and_then(|value| value.as_str()) {
        Some(procedure) => {
            let command = Invocation {
                command: CommandId::new(REVIEW_MACRO),
                args: procedure.to_owned().into(),
            };
            view! {
                <button type="button" data-command=REVIEW_MACRO
                    on:click=move |_| { let _ = session.run(&command); }>{part.label}</button>
            }.into_any()
        }
        None => missing(),
    }
}

/// A button that goes to another page of the App.
fn link_part(part: PagePart) -> AnyView {
    let session = part.session;
    let Some(page) = part.props.get("page").and_then(|page| page.as_str()) else { return missing() };
    let command = Invocation { command: CommandId::new(GO_TO_PAGE), args: page.to_owned().into() };
    view! {
        <button type="button" class="dna-page-link" data-command=GO_TO_PAGE data-page-part=part.id
            on:click=move |_| { let _ = session.run(&command); }>{part.label}</button>
    }.into_any()
}

fn unavailable(label: &str) -> AnyView {
    view! { <p class="dna-page-card">{label.to_owned()} " · Component unavailable"</p> }.into_any()
}

fn missing() -> AnyView {
    view! { <span class="dna-page-missing">"Source missing"</span> }.into_any()
}

/// What a part is bound to, wherever it stands now.
pub fn resolve_bound(session: Session, bound: Bound) -> Memo<Live<SourceRef>> {
    let source = session.following::<query::ResolveBound>();
    let query = query::ResolveBound { bound };
    Memo::new(move |_| match source.at(Some(query.clone())) {
        Live::Ready(answer) if answer.coverage == Coverage::Complete => Live::Ready(answer.body),
        Live::Ready(_) => Live::Refused(calc_skin::Refusal::Invalid {
            reason: "Source missing".into(),
        }),
        Live::Refused(reason) => Live::Refused(reason),
        Live::Loading | Live::Idle | Live::Outdated => Live::Loading,
    })
}

fn part(
    session: Session,
    id: String,
    label: String,
    component: String,
    bound: Bound,
    summary: Option<Bound>,
    mode: PageMode,
) -> AnyView {
    let contents = if let Some(snapshot) = mode.snapshot {
        snapshot.with_value(|snapshot| frozen_part(snapshot, &component, label, &bound, mode.compare))
    } else {
        let resolved = resolve_bound(session, bound.clone());
        (move || match resolved.get() {
            Live::Ready(source) => {
                if component == "chart" {
                    chart_image(session, source, mode.compare.then(|| bound.clone()))
                } else if matches!(component.as_str(), "data-frame" | "notebook-excerpt") {
                    // A table has its headings above the rows and its totals under them.
                    let source = match source {
                        SourceRef::Table { name, part: TablePart::All } => SourceRef::Table { name, part: TablePart::Data },
                        source => source,
                    };
                    schedule(session, source, summary.clone())
                } else {
                    scalar(
                        session,
                        source,
                        label.clone(),
                        bound.clone(),
                        if component == "input" { mode.input } else { None },
                        mode.compare && component == "value",
                        mode.errors.filter(|_| component == "value"),
                    )
                }
            }
            Live::Refused(_) => missing(),
            _ => view! { <p aria-busy="true">"Reading source…"</p> }.into_any(),
        }).into_any()
    };
    view! { <section class="dna-page-card" data-page-part=id>{contents}</section> }.into_any()
}

fn frozen_part(
    snapshot: &BindingSnapshot,
    component: &str,
    label: String,
    bound: &Bound,
    compare: bool,
) -> AnyView {
    let kind = match component {
        "chart" => BindingKind::Chart { comparison: compare },
        "notebook-excerpt" => BindingKind::Rows { limit: Some(12) },
        _ => BindingKind::Value,
    };
    match snapshot.get(bound, kind) {
        Some(BindingValue::Cell(cell)) => {
            let delta = match snapshot.get(bound, BindingKind::Comparison) {
                Some(BindingValue::Comparison(Some(reading))) if component == "value" && compare => {
                    render_comparison(reading)
                }
                _ => None,
            };
            view! {
                <div class="dna-page-value">
                    <strong>{label}</strong>
                    {shown_value(cell.clone(), None)}
                    {delta}
                </div>
            }.into_any()
        }
        Some(BindingValue::Name(value)) => view! {
            <div class="dna-page-value">
                <strong>{label}</strong>
                {shown_name_value(value, None)}
            </div>
        }.into_any(),
        Some(BindingValue::Chart(chart)) => render_chart(chart.clone()),
        Some(BindingValue::Rows(page)) => rows_table(page.clone(), report::print_caption(page)).into_any(),
        _ => missing(),
    }
}

fn chart_image(session: Session, object: SourceRef, comparison: Option<Bound>) -> AnyView {
    let watch = session.following_with_budget::<query::ChartImageOf>(crate::DRAWING_BUDGET);
    let query = query::ChartImageOf { object, comparison };
    (move || match watch.at(Some(query.clone())) {
        Live::Ready(answer) if answer.coverage == Coverage::Complete => render_chart(answer.body),
        Live::Ready(_) | Live::Refused(_) => missing(),
        _ => view! { <p aria-busy="true">"Reading chart…"</p> }.into_any(),
    }).into_any()
}

/// Render the workbook chart that both identities of a saved binding designate.
pub fn bound_chart(session: Session, bound: Bound) -> impl IntoView {
    let resolved = resolve_bound(session, bound);
    move || match resolved.get() {
        Live::Ready(source) => chart_image(session, source, None),
        Live::Refused(_) => missing(),
        _ => view! { <p aria-busy="true">"Reading chart…"</p> }.into_any(),
    }
}

/// The current entry and write permission for a view's control of one bound cell.
pub fn bound_input(
    session: Session,
    bound: Bound,
    label: String,
    control: impl Fn(Memo<String>, Signal<bool>) -> AnyView + 'static,
) -> impl IntoView {
    let watch = session.following::<query::BoundInput>();
    let query = query::BoundInput { bound };
    let facts = Memo::new(move |_| match watch.at(Some(query.clone())) {
        Live::Ready(answer) if answer.coverage == Coverage::Complete => Live::Ready(answer.body),
        Live::Ready(_) => Live::Refused(calc_skin::Refusal::Invalid { reason: "Source missing".into() }),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    });
    let available = Memo::new(move |_| facts.with(|facts| match facts {
        Live::Ready(_) => Some(true),
        Live::Refused(_) => Some(false),
        _ => None,
    }));
    let control = StoredValue::new_local(control);
    move || match available.get() {
        Some(true) => {
            let value = Memo::new(move |_| facts.with(|facts| match facts {
                Live::Ready(facts) => facts.input.clone(),
                _ => String::new(),
            }));
            let can_write = Signal::derive(move || facts.with(|facts| matches!(facts, Live::Ready(facts) if facts.writable)));
            let input = control.with_value(|control| control(value, can_write));
            let label = label.clone();
            let control_name = label.clone();
            view! {
                <label class="dna-page-card" data-page-control=control_name><strong>{label}</strong>{input}</label>
            }.into_any()
        }
        Some(false) => missing(),
        None => view! { <p aria-busy="true">"Reading input…"</p> }.into_any(),
    }
}

/// Renders a chart image from the workbook along with its data provenance.
pub fn render_chart(chart: ChartImage) -> AnyView {
    view! {
        <figure class="dna-page-chart-frame">
            <img class="dna-page-chart" src=chart.data_url alt=chart.label/>
            {chart.uses_saved_values.then(|| view! { <figcaption>"Uses saved chart data"</figcaption> })}
            {chart.compares_baseline.then(|| view! { <figcaption>"Dotted baseline · Solid current"</figcaption> })}
        </figure>
    }.into_any()
}

fn comparison(session: Session, bound: Bound) -> impl IntoView {
    let values = session.following::<query::NumericComparisonOf>();
    let query = query::NumericComparisonOf { bound };
    move || {
        let Live::Ready(answer) = values.at(Some(query.clone())) else { return None; };
        render_comparison(&answer.body?)
    }
}

fn render_comparison(reading: &query::NumericComparison) -> Option<AnyView> {
    let baseline = f64::from_bits(reading.baseline);
    let delta = f64::from_bits(reading.current) - baseline;
    if !delta.is_finite() {
        return None;
    }
    let relative = (baseline != 0.0).then(|| delta / baseline.abs() * 100.0);
    let relative = relative.filter(|value| value.is_finite())
        .map(|percent| format!(" ({percent:+.2}%)")).unwrap_or_default();
    Some(view! {
        <small data-dnacalc="app-baseline-delta">{format!("{delta:+}{relative} vs baseline")}</small>
    }.into_any())
}

fn single_cell(source: &SourceRef) -> Option<Key> {
    if let SourceRef::Cells { areas, .. } = source
        && let [area] = areas.as_slice()
        && area.0 == area.1
    {
        return Some(area.0);
    }
    None
}

fn first_cell(session: Session, source: SourceRef) -> Memo<Option<WorkbookCell>> {
    let rows = session.following::<query::Rows>();
    Memo::new(move |_| {
        match rows.at(Some(query::Rows {
            source: source.clone(),
            filter: Vec::new(),
            sort: Vec::new(),
            window: RowWindow {
                offset: 0,
                limit: 1,
            },
        })) {
            Live::Ready(answer) if answer.coverage == Coverage::Complete => answer
                .body
                .rows
                .into_iter()
                .flat_map(|row| row.cells)
                .next(),
            _ => None,
        }
    })
}

fn shown_value(cell: WorkbookCell, label: Option<String>) -> impl IntoView {
    let error = matches!(cell.shown.value, RawValue::Error(_));
    let status = match cell.shown.provenance {
        Provenance::AsSaved => Some("Saved value"),
        Provenance::Stale { .. } => Some("Previous calculation"),
        Provenance::Refused { .. } => Some("Calculation refused"),
        _ => None,
    };
    view! {
        <output class:dna-page-error=error aria-label=label>{cell.text}</output>
        {status.map(|status| view! { <small>{status}</small> })}
    }
}

fn error_explanation(session: Session, at: Key, errors: PageErrors) -> impl IntoView {
    const UNAVAILABLE: &str = "The source of this error is unavailable";
    errors.mounted();
    let label = move |at: Key| {
        let a1 = format!("{}{}", calc_skin::address::column_letters(at.3), at.2);
        let sheet = session
            .summary()?
            .sheets
            .into_iter()
            .find(|sheet| sheet.sheet == calc_skin::grid::Sheet(at.0, at.1))?;
        Some(format!("{}!{a1}", calc_skin::address::quoted_sheet(&sheet.name)))
    };
    view! {
        <div class="dna-page-error-detail">
            <p data-dnacalc="app-error-explanation">{move || {
                let answer = match errors.issues.at(Some(query::IssuesIn { scope: SourceRef::Workbook })) {
                    Live::Ready(answer) if answer.coverage == Coverage::Complete => answer,
                    Live::Ready(_) | Live::Refused(_) => return UNAVAILABLE.into(),
                    _ => return "Looking for the source of this error".into(),
                };
                if !session.stamp().is_some_and(|stamp| {
                    stamp.workbook == answer.stamp.workbook
                        && stamp.model == answer.stamp.model
                        && stamp.calc == answer.stamp.calc
                }) {
                    return "Looking for the source of this error".into();
                }
                let (Evidence::Observed { body, .. } | Evidence::Derived { body, .. }) = answer.body else {
                    return UNAVAILABLE.into();
                };
                let Some(issue) = body.errors.into_iter().find(|issue| issue.at == at) else {
                    return UNAVAILABLE.into();
                };
                if let Some(source) = issue.exact_root.and_then(label) {
                    return if issue.exact_root == Some(at) {
                        format!("{source} returned {}", issue.code)
                    } else {
                        format!("The error came from {source}")
                    };
                }
                match issue.origin {
                    ErrorOrigin::CandidatePropagation { roots } => {
                        let sources = roots.into_iter().filter_map(label).collect::<Vec<_>>().join(", ");
                        if sources.is_empty() {
                            UNAVAILABLE.into()
                        } else {
                            format!("The trace points to a possible source at {sources}")
                        }
                    }
                    ErrorOrigin::RootCandidate => label(at)
                        .map_or_else(|| UNAVAILABLE.into(),
                            |source| format!("{source} returned {}", issue.code)),
                    _ => UNAVAILABLE.into(),
                }
            }}</p>
            <button type="button" data-command="edit.undo"
                hidden=move || !matches!(errors.history.at(Some(query::History)), Live::Ready(steps) if steps.body.undo_depth > 0)
                disabled=move || session.context().read_only || !matches!(session.seam(), crate::Seam::Idle)
                on:click=move |_| { let _ = session.command("edit.undo"); }>
                "Undo my last change"
            </button>
        </div>
    }
}

fn scalar(
    session: Session,
    source: SourceRef,
    label: String,
    bound: Bound,
    input: Option<PageInput>,
    compare: bool,
    errors: Option<PageErrors>,
) -> AnyView {
    let Some(at) = single_cell(&source) else {
        return match source {
            SourceRef::Name { .. } => named_scalar(session, source, label, bound, input),
            _ => missing(),
        };
    };
    let read = first_cell(session, source);
    let Some(input) = input else {
        let has_error = Memo::new(move |_| read.with(|cell| cell.as_ref().is_some_and(|cell| {
            matches!(cell.shown.value, RawValue::Error(_))
                && matches!(cell.shown.provenance, Provenance::Calculated { .. } | Provenance::Literal)
        })));
        return view! {
            <div class="dna-page-value">
                <strong>{label}</strong>
                {move || read.get().map(|cell| shown_value(cell, None))}
                {errors.map(|errors| {
                    view! {
                        <Show when=move || has_error.get()>
                            {error_explanation(session, at, errors)}
                        </Show>
                    }
                })}
                {compare.then(|| comparison(session, bound))}
            </div>
        }
        .into_any();
    };
    editor::mount(session, label, bound, at, read, input)
}

/// A value or an input bound to a defined name. A name that stands for no cell shows what it calculates to,
/// and a constant can be typed over. A name for one cell is that cell.
fn named_scalar(session: Session, source: SourceRef, label: String, bound: Bound, input: Option<PageInput>) -> AnyView {
    let Some(input) = input else {
        return view! {
            <div class="dna-page-value">
                <strong>{label}</strong>
                {named_value(session, source, None)}
            </div>
        }.into_any();
    };
    let own = name_value(session, &source);
    let read = first_cell(session, source);
    let at = Memo::new(move |_| read.with(|cell| cell.as_ref().map(|cell| cell.at)));
    let has_no_cell = Memo::new(move |_| own.with(|own| matches!(own, Live::Ready(_))));
    (move || {
        if has_no_cell.get() {
            return editor::mount_name(session, label.clone(), bound.clone(), input);
        }
        at.get().map(|at| editor::mount(session, label.clone(), bound.clone(), at, read, input)).into_any()
    }).into_any()
}

fn name_value(session: Session, source: &SourceRef) -> Memo<Live<calc_skin::DefinedNameValue>> {
    let values = session.following::<query::NameValue>();
    let query = match source {
        SourceRef::Name { scope, name } => Some(query::NameValue { scope: scope.clone(), name: name.clone(), at: None }),
        _ => None,
    };
    Memo::new(move |_| match values.at(query.clone()) {
        Live::Ready(answer) => Live::Ready(answer.body),
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    })
}

/// What a defined name shows on a page: its own value where it stands for no cell, or else its first cell.
fn named_value(session: Session, source: SourceRef, label: Option<String>) -> AnyView {
    let own = name_value(session, &source);
    let read = first_cell(session, source);
    (move || match own.get() {
        Live::Ready(value) => shown_name_value(&value, label.clone()),
        Live::Refused(_) => read.get().map(|cell| shown_value(cell, label.clone())).into_any(),
        _ => view! { <small aria-busy="true">"Reading value…"</small> }.into_any(),
    }).into_any()
}

/// One value as text, or an array as a small table by rows. A name has no cell, so no number format.
fn shown_name_value(value: &calc_skin::DefinedNameValue, label: Option<String>) -> AnyView {
    let text = calc_skin::clipboard::value_text;
    if let [one] = value.values.as_slice() {
        let error = matches!(one, RawValue::Error(_));
        return view! { <output class:dna-page-error=error aria-label=label>{text(one)}</output> }.into_any();
    }
    let rows = value.values.chunks(value.columns.max(1) as usize).map(|row| view! {
        <tr>{row.iter().map(|cell| view! { <td>{text(cell)}</td> }).collect_view()}</tr>
    }).collect_view();
    view! {
        <table class="dna-page-name-values" aria-label=label><tbody>{rows}</tbody></table>
        {(!value.complete).then(|| view! { <small>{format!("The first {} of {} values", value.values.len(), value.rows * value.columns)}</small> })}
    }.into_any()
}

fn schedule(session: Session, source: SourceRef, summary: Option<Bound>) -> AnyView {
    const PAGE: u32 = 12;
    let rows = session.following::<query::Rows>();
    let offset = RwSignal::new(0u32);
    let grouped = RwSignal::new(false);
    let expanded = RwSignal::new(false);
    let summary = summary.map(|bound| resolve_bound(session, bound));
    let source = Memo::new(move |_| {
        if grouped.get() {
            let Some(Live::Ready(summary)) = summary.map(|summary| summary.get()) else {
                return None;
            };
            Some(summary)
        } else {
            Some(source.clone())
        }
    });
    let reading = Memo::new(move |_| {
        let read = source.get().map(|source| query::Rows {
            source,
            filter: Vec::new(),
            sort: Vec::new(),
            window: RowWindow { offset: offset.get(), limit: PAGE },
        });
        match rows.at(read) {
            Live::Ready(answer) if matches!(answer.coverage, Coverage::Complete
                | Coverage::Partial { why: PartialWhy::Window, .. }) => Live::Ready(answer.body),
            Live::Ready(_) => Live::Outdated,
            Live::Refused(reason) => Live::Refused(reason),
            _ => Live::Loading,
        }
    });
    let size = Memo::new(move |_| match reading.get() {
        Live::Ready(page) => Some((page.matched_rows, page.columns)),
        _ => None,
    });
    view! {
        <div class="dna-page-schedule">
        {summary.map(|summary| view! {
            <button type="button" aria-pressed=move || grouped.get().to_string()
                disabled=move || !matches!(summary.get(), Live::Ready(_))
                on:click=move |_| {
                    expanded.set(false);
                    offset.set(0);
                    grouped.update(|grouped| *grouped = !*grouped);
                }>"Group by Year (display rollup)"</button>
        })}
        {move || {
            if grouped.get() && summary.is_some_and(|summary| matches!(summary.get(), Live::Refused(_))) {
                return missing();
            }
            if expanded.get()
                && let (Some(source), Some((total, columns))) = (source.get(), size.get())
                && u64::from(total) * u64::from(columns) <= crate::PAGE_BUDGET.cells
            {
                let parts = report::schedule_windows(session, source, total, columns)
                    .map(move |read| move || match read.get() {
                        Live::Ready(page) => {
                            let caption = row_caption(&page);
                            rows_table(page, caption).into_any()
                        }
                        Live::Refused(reason) => view! { <p role="status">{crate::refusal_text(reason)}</p> }.into_any(),
                        _ => view! { <p aria-busy="true">"Reading rows…"</p> }.into_any(),
                    })
                    .collect_view();
                return view! {
                    <button type="button" data-page-action="collapse-rows"
                        on:click=move |_| expanded.set(false)>"Collapse"</button>
                    {parts}
                }.into_any();
            }
            match reading.get() {
                // Rows went away: the last page that is left.
                Live::Ready(page) if page.rows.is_empty() && page.matched_rows > 0 => {
                    let last = (page.matched_rows - 1) / PAGE * PAGE;
                    leptos::task::spawn_local(async move { offset.try_set(last); });
                    view! { <p aria-busy="true">"Reading rows…"</p> }.into_any()
                }
                Live::Ready(page) => {
                    let start = page.offset;
                    let end = start + page.rows.len() as u32;
                    let total = page.matched_rows;
                    let can_expand = total > PAGE
                        && u64::from(total) * u64::from(page.columns) <= crate::PAGE_BUDGET.cells;
                    let caption = row_caption(&page);
                    view! {
                        {rows_table(page, caption)}
                        {(start > 0 || end < total).then(|| view! {
                            <button type="button" data-page-action="previous-rows" disabled={start == 0}
                                on:click=move |_| offset.set(start.saturating_sub(PAGE))>"Previous rows"</button>
                            <button type="button" data-page-action="next-rows" disabled={end >= total}
                                on:click=move |_| offset.set(end)>"Next rows"</button>
                        })}
                        {can_expand.then(|| view! {
                            <button type="button" data-page-action="expand-rows"
                                on:click=move |_| expanded.set(true)>"Expand all"</button>
                        })}
                    }.into_any()
                }
                Live::Outdated | Live::Refused(_) => view! { <p>"Rows unavailable"</p> }.into_any(),
                _ => view! { <p aria-busy="true">"Reading rows…"</p> }.into_any(),
            }
        }}
        </div>
    }.into_any()
}

fn row_caption(page: &RowPage) -> String {
    if page.rows.is_empty() {
        return "No rows".into();
    }
    let start = page.offset + 1;
    let end = page.offset + page.rows.len() as u32;
    let rows = format!("Rows {start}–{end} of {}", page.matched_rows);
    match page.hidden_rows {
        0 => rows,
        hidden => format!("{rows}. The worksheet hides {hidden} of them, shown here in gray. A total can leave them out."),
    }
}

fn rows_table(page: RowPage, caption: String) -> impl IntoView {
    // A column of words begins at the left, as in a worksheet; one with a number in it ends at the right.
    let words: Vec<bool> = (0..page.columns as usize).map(|column| {
        page.rows.iter().filter_map(|row| row.cells.get(column)).all(|cell| {
            cell.text.is_empty() || matches!(cell.shown.value, RawValue::Text(_))
        })
    }).collect();
    let word = move |column: usize| words.get(column).copied().unwrap_or_default();
    let headings = page.headers.map(|labels| view! {
        <thead><tr>{labels.into_iter().enumerate().map(|(column, label)| view! {
            <th scope="col" class:dna-page-words=word(column)>{label}</th>
        }).collect_view()}</tr></thead>
    });
    let totals = page.totals.map(|cells| view! {
        <tfoot><tr>{cells.into_iter().enumerate().map(|(column, cell)| view! {
            <td class:dna-page-words=word(column)>{cell.text}</td>
        }).collect_view()}</tr></tfoot>
    });
    view! {
        <table>
            <caption>{caption}</caption>
            {headings}
            <tbody>{page.rows.into_iter().map(|row| view! {
                <tr class:dna-page-hidden-row=row.hidden>{row.cells.into_iter().enumerate().map(|(column, cell)| view! {
                    <td class:dna-page-words=word(column)>{cell.text}</td>
                }).collect_view()}</tr>
            }).collect_view()}</tbody>
            {totals}
        </table>
    }
}
