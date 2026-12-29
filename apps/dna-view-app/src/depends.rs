//! What the page's results are calculated from, for its author (dc-vaqcu, APP_AS_CALCULATION.md step 1).

use super::{rail, source_address};
use calc_skin::grid::{Area, Sheet};
use calc_skin::query::CalculationScopeOf;
use calc_skin::{
    Bound, Budget, CalculationNeed, CalculationNeedKind, CalculationObstacle, CalculationObstacleKind,
    CalculationScope, Page, PageNode, Refusal, ScopePort, SourceRef,
};
use dna_kit::{Live, Session, refusal_text};
use leptos::prelude::*;

/// A page can stand on a whole model, so this reads further than a control does.
const SCOPE_BUDGET: Budget =
    Budget { cells: 200_000, nodes: 200_000, edges: 400_000, bytes: 4 * 1024 * 1024, millis: 1000 };

/// A bound control: what the page calls it, and its source.
type Port = (String, Bound);

/// The page's inputs, and every other source it shows, in reading order. A source shown twice is one.
fn ports(page: &Page) -> (Vec<Port>, Vec<Port>) {
    fn visit(node: &PageNode, inputs: &mut Vec<Port>, outputs: &mut Vec<Port>) {
        let (id, component, bind, props) = match node {
            PageNode::Stack { children }
            | PageNode::Row { children }
            | PageNode::Grid { children, .. }
            | PageNode::Section { children, .. } => {
                return children.iter().for_each(|child| visit(child, inputs, outputs));
            }
            PageNode::Tabs { tabs } => {
                return tabs.iter().for_each(|tab| visit(&tab.body, inputs, outputs));
            }
            PageNode::Part { id, component, bind, props } => (id, component, bind, props),
        };
        let label = props.get("label").and_then(serde_json::Value::as_str).unwrap_or(id);
        // A form that adds rows shows no result.
        if component == "entry-form" {
            return;
        }
        for (slot, bound) in bind {
            let ports = if component == "input" && slot == "value" { &mut *inputs } else { &mut *outputs };
            if ports.iter().all(|(_, held)| held != bound) {
                ports.push((label.to_owned(), bound.clone()));
            }
        }
    }
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    visit(&page.root, &mut inputs, &mut outputs);
    outputs.retain(|(_, bound)| inputs.iter().all(|(_, held)| held != bound));
    (inputs, outputs)
}

pub(super) fn panel(session: Session, page: &Page) -> impl IntoView + use<> {
    let (inputs, outputs) = ports(page);
    let bounds = |ports: &[Port]| ports.iter().map(|(_, bound)| bound.clone()).collect::<Vec<_>>();
    let query = CalculationScopeOf { inputs: bounds(&inputs), outputs: bounds(&outputs) };
    let scope = session.following_with_budget::<CalculationScopeOf>(SCOPE_BUDGET);
    let names = |ports: Vec<Port>| ports.into_iter().map(|(label, _)| label).collect::<Vec<_>>();
    let (inputs, outputs) = (names(inputs), names(outputs));
    let open = RwSignal::new(true);
    let shows = !outputs.is_empty();
    view! {
        <details class="dna-page-card dna-page-scope" data-dnacalc="app-scope" open
            on:toggle=move |event| {
                use leptos::wasm_bindgen::JsCast;
                if let Some(details) = event.target()
                    .and_then(|target| target.dyn_into::<leptos::web_sys::HtmlDetailsElement>().ok())
                {
                    open.set(details.open());
                }
            }>
            <summary><h2>"What this app depends on"</h2></summary>
            {move || {
                if !shows {
                    return view! { <p>"Add a result to the page to see what it is calculated from."</p> }.into_any();
                }
                match scope.at(open.get().then(|| query.clone())) {
                    Live::Ready(answer) => report(session, answer.body, &inputs, &outputs),
                    Live::Refused(Refusal::OverBudget { .. }) => view! {
                        <p>"These results depend on more cells than can be listed here."</p>
                    }.into_any(),
                    Live::Refused(why) => view! { <p>{refusal_text(why)}</p> }.into_any(),
                    _ => view! { <p aria-busy="true">"Reading what the results depend on…"</p> }.into_any(),
                }
            }}
        </details>
    }
}

fn count(number: u64, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

fn report(session: Session, scope: CalculationScope, inputs: &[String], outputs: &[String]) -> AnyView {
    let CalculationScope { inputs: from, outputs: to, formulas, fixed, empty, needs, obstacles } = scope;
    let total = format!(
        "{} from {}, through {}.",
        count(to.len() as u64, "result", "results"),
        count(from.len() as u64, "input", "inputs"),
        count(formulas, "formula", "formulas"),
    );
    view! {
        <p>{total}</p>
        <section data-scope="obstacles">
            <h3>"What prevents it standing alone"</h3>
            {if obstacles.is_empty() {
                view! { <p>"Nothing. The results can be calculated from what is listed here."</p> }.into_any()
            } else {
                view! { <ul>{obstacles.into_iter().map(|found| obstacle(session, found)).collect_view()}</ul> }.into_any()
            }}
        </section>
        <section data-scope="inputs">
            <h3>"Inputs"</h3>
            {ports_list(session, inputs, from, "No input on this page.", "No result depends on it.")}
        </section>
        <section data-scope="outputs">
            <h3>"Results"</h3>
            {ports_list(session, outputs, to, "", "No input changes it.")}
        </section>
        <section data-scope="fixed">
            <h3>"Other cells read"</h3>
            {if fixed.is_empty() && empty.is_empty() {
                view! { <p>"None. The results read inputs and formulas only."</p> }.into_any()
            } else {
                view! {
                    <p>"Results also depend on these cells, which are not inputs of the page."</p>
                    <ul>
                        {fixed.into_iter().map(|area| view! { <li>{cells(session, area)}</li> }).collect_view()}
                        {empty.into_iter().map(|area| view! { <li>{cells(session, area)}" (empty)"</li> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <section data-scope="needs">
            <h3>"What it needs besides the workbook"</h3>
            {if needs.is_empty() {
                view! { <p>"Nothing beyond ordinary worksheet functions."</p> }.into_any()
            } else {
                view! { <ul>{needs.into_iter().map(|asked| need(session, asked)).collect_view()}</ul> }.into_any()
            }}
        </section>
    }.into_any()
}

fn ports_list(
    session: Session,
    labels: &[String],
    ports: Vec<ScopePort>,
    none: &'static str,
    apart: &'static str,
) -> AnyView {
    if ports.is_empty() {
        return view! { <p>{none}</p> }.into_any();
    }
    let rows = labels.iter().cloned().zip(ports).map(|(label, port)| {
        let note = (port.source.is_some() && !port.linked).then(|| view! { <small>{apart}</small> });
        let place = match port.source {
            None => view! { <strong>"Its cells are missing"</strong> }.into_any(),
            Some(SourceRef::Cells { areas, .. }) => {
                areas.into_iter().map(|area| cells(session, area)).collect_view().into_any()
            }
            Some(source) => source_address(session, &source).into_any(),
        };
        view! { <li><span>{label}</span>" " {place} " " {note}</li> }
    }).collect_view();
    view! { <ul>{rows}</ul> }.into_any()
}

fn need(session: Session, asked: CalculationNeed) -> impl IntoView {
    use CalculationNeedKind as Kind;
    let what = match asked.kind {
        Kind::Clock => "The date and time",
        Kind::RandomNumbers => "Random numbers",
        Kind::AddIn => "An add-in function",
        Kind::MacroFunction => "A macro function",
        Kind::UnknownFunction => "A function that is not available here",
        Kind::OtherWorkbook => "Another workbook",
        Kind::LiveData => "Live data",
        Kind::Network => "The network",
        Kind::Files => "A file",
        Kind::Computer => "Facts about the computer",
        Kind::DataConnection => "A data connection",
        Kind::OnlineService => "An online service",
        Kind::NativeCode => "Native code",
    };
    let name = (!asked.name.is_empty()).then(|| view! { ": "<strong>{asked.name}</strong> });
    let origin = asked.origin.map(|origin| view! { " "<small>{origin}</small> });
    let missing = (!asked.available && asked.kind != Kind::UnknownFunction).then_some(" (not loaded here)");
    view! { <li>{what}{name}{origin}{missing}" in "{all(session, asked.cells)}</li> }
}

fn obstacle(session: Session, found: CalculationObstacle) -> impl IntoView {
    let what = match found.kind {
        CalculationObstacleKind::Circle => "These formulas depend on each other in a circle: ",
        CalculationObstacleKind::ChosenByInput =>
            "An input decides which cells these formulas read, so other values may read other cells: ",
        CalculationObstacleKind::NotBound => "What these formulas read is not known: ",
        CalculationObstacleKind::WhatIfTable => "A what-if data table calculates these cells: ",
    };
    view! { <li>{what}{all(session, found.cells)}</li> }
}

fn all(session: Session, areas: Vec<Area>) -> impl IntoView {
    areas.into_iter().map(|area| view! { {cells(session, area)}" " }).collect_view()
}

/// An address that selects its first cell.
fn cells(session: Session, area: Area) -> impl IntoView {
    let source = SourceRef::Cells { sheet: Sheet(area.0.0, area.0.1), areas: vec![area] };
    rail::pick_button(session, area.0, source_address(session, &source))
}
