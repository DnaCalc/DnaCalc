//! The button beside the chart that is selected: a list of its elements, each shown or taken away with one click.

use calc_skin::{ChartEdit, ChartFacts, ChartLines, ChartSide, DataTableFacts, ErrorBarFacts, ErrorBars, LabelPlace, LegendPlace, ObjectRect, SourceRef, TrendlineKind};
use dna_kit::charts::ActiveChart;
use dna_kit::commands::{Args, CommandId, StateBinding};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::objects::pixels;

/// The elements in Excel's order, by the word of the command's argument.
const ELEMENTS: [(&str, &str); 11] = [
    ("axes", "Axes"),
    ("axis-titles", "Axis Titles"),
    ("title", "Chart Title"),
    ("labels", "Data Labels"),
    ("table", "Data Table"),
    ("error-bars", "Error Bars"),
    ("gridlines", "Gridlines"),
    ("legend", "Legend"),
    ("lines", "Lines"),
    ("trendline", "Trendline"),
    ("up-down-bars", "Up/Down Bars"),
];

/// The chart whose list is open.
#[derive(Clone, Copy, Default)]
struct OpenList(RwSignal<Option<SourceRef>>);

/// Whether the chart shows an element, or none where its kind has no such one.
fn shown(facts: &ChartFacts, element: &str) -> Option<bool> {
    let axes = || [&facts.horizontal, &facts.vertical].into_iter().flatten();
    let some = axes().next().is_some();
    match element {
        "axes" => some.then(|| axes().any(|axis| axis.shown)),
        "axis-titles" => some.then(|| axes().any(|axis| axis.title.is_some())),
        "title" => Some(facts.title.is_some()),
        "labels" => Some(facts.labels.is_some()),
        "table" => facts.data_table.map(|table| table != DataTableFacts::None),
        "error-bars" => facts.error_bars.as_ref().map(|bars| *bars != ErrorBarFacts::None),
        "gridlines" => some.then(|| axes().any(|axis| axis.major_gridlines || axis.minor_gridlines)),
        "legend" => Some(facts.legend.is_some()),
        "lines" => (facts.line_choices.len() > 1).then(|| facts.lines != Some(ChartLines::None)),
        "trendline" => {
            let mut lines = facts.series.iter().filter_map(|series| series.trendlines).peekable();
            lines.peek().is_some().then(|| lines.any(|count| count > 0))
        }
        "up-down-bars" => facts.up_down_bars,
        _ => None,
    }
}

/// The change that shows an element as Excel does first, or takes it away.
fn change(facts: &ChartFacts, element: &str, on: bool) -> Option<ChartEdit> {
    let title = |axis: &Option<calc_skin::ChartAxisFacts>| {
        axis.as_ref().filter(|axis| on && axis.shown).map(|axis| axis.title.clone().unwrap_or_else(|| "Axis Title".into()))
    };
    Some(match element {
        "axes" => ChartEdit::Axes(on),
        "axis-titles" => ChartEdit::Titles { title: facts.title.clone(), horizontal: title(&facts.horizontal), vertical: title(&facts.vertical) },
        "title" => ChartEdit::Title(on.then(|| "Chart Title".into())),
        "labels" => ChartEdit::Labels(on.then_some(LabelPlace::Automatic)),
        "table" => ChartEdit::DataTable(on.then_some(true)),
        "error-bars" => ChartEdit::ErrorBars(on.then_some(ErrorBars::StandardError)),
        "gridlines" => match on {
            true => ChartEdit::Gridlines { axis: if facts.vertical.is_some() { ChartSide::Vertical } else { ChartSide::Horizontal }, minor: false, shown: true },
            false => ChartEdit::NoGridlines,
        },
        "legend" => ChartEdit::Legend(on.then_some(LegendPlace::Right)),
        "lines" => ChartEdit::Lines(match on {
            true => *facts.line_choices.iter().find(|choice| **choice != ChartLines::None)?,
            false => ChartLines::None,
        }),
        "up-down-bars" => ChartEdit::UpDownBars(on),
        _ => return None,
    })
}

fn toggle(session: Session, element: &str) -> Result<(), String> {
    let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
    let (_, label) = ELEMENTS.iter().find(|(word, _)| *word == element).ok_or("Choose an element of the chart.")?;
    let on = !shown(&chart.facts, element).ok_or("This kind of chart has no such element.")?;
    if element == "trendline" {
        if on {
            return super::charts::trendline(session, label, TrendlineKind::Linear, None);
        }
        return super::charts::design(session, label, |_| ChartEdit::Trendline(None));
    }
    let change = change(&chart.facts, element, on).ok_or("Choose an element of the chart.")?;
    super::charts::design(session, label, |_| change)
}

/// Escape closes the list.
pub(super) fn cancel(session: Session) -> bool {
    let open = session.mounted::<OpenList>().0;
    let was = open.with_untracked(Option::is_some);
    if was {
        open.set(None);
    }
    was
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(view, "grid.chart-element", "Chart Elements", &[], move |invocation| {
            toggle(session, invocation.args.as_str().ok_or("Choose an element of the chart.")?)
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string", "enum": ELEMENTS.map(|(word, _)| word) })))
        .state(StateBinding::Chart(dna_kit::commands::ChartState::Any)),
        ViewCommand::new(view, "grid.chart-formula", "Chart Formula", &[], move |invocation| {
            let formula = invocation.args.as_str().ok_or("Write the formula of a series, or the cell that a title shows.")?.to_owned();
            let part = untrack(|| dna_kit::charts::formula_part(session)).ok_or("Choose a series or a title of the chart.")?;
            super::charts::design(session, "Edit Chart", |_| ChartEdit::Formula { part, formula })
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Chart(dna_kit::commands::ChartState::Any)),
    ]
}

/// The button at the right of the chart at `at`, and its list while that is open.
pub(super) fn beside(session: Session, chart: SourceRef, at: impl Fn() -> ObjectRect + Clone + Send + Sync + 'static) -> AnyView {
    button(session, chart, move || Some(at()))
}

/// The same in the corner of a chart that has a sheet of its own.
pub(super) fn within(session: Session, chart: SourceRef) -> AnyView {
    button(session, chart, || None)
}

fn button(session: Session, chart: SourceRef, at: impl Fn() -> Option<ObjectRect> + Clone + Send + Sync + 'static) -> AnyView {
    let open = session.mounted::<OpenList>().0;
    let active = session.local::<ActiveChart>().0;
    let writable = Memo::new(move |_| session.command_state(&CommandId::new("grid.chart-element")).is_some_and(|state| state.enabled));
    let own = chart.clone();
    let listed = Memo::new(move |_| open.with(|open| open.as_ref() == Some(&own)));
    // Where the window has no room beside the chart, the button stands in its corner.
    let own = NodeRef::<leptos::html::Div>::new();
    let crowded = RwSignal::new(false);
    let place = at.clone();
    Effect::new(move |_| {
        let (Some(at), Some(own)) = (place(), own.get()) else { return };
        request_animation_frame(move || {
            let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() else { return };
            let whole = own.offset_parent().map(|parent| parent.get_bounding_client_rect().left()).unwrap_or_default();
            crowded.set(whole + at.x + at.width + 8. + 26. > grid.get_bounding_client_rect().right());
        });
    });
    let (left, top) = (at.clone(), at.clone());
    view! {
        <Show when=move || writable.get()>
            <div node_ref=own class="dna-chart-buttons" data-dnacalc="chart-buttons" class:dna-chart-buttons-crowded=move || crowded.get() class:dna-chart-buttons-within={ let at = at.clone(); move || at().is_none() }
                style:left={ let left = left.clone(); move || left().map(|at| pixels(at.x + at.width + if crowded.get() { -6. } else { 8. })) }
                style:top={ let top = top.clone(); move || top().map(|at| pixels(at.y + if crowded.get() { 6. } else { 0. })) }
                // The sheet keeps the keys and the selection.
                on:pointerdown=|event| { event.stop_propagation(); event.prevent_default(); }
                on:mousedown=|event| { event.stop_propagation(); event.prevent_default(); }
                on:click=|event| event.stop_propagation()
                on:contextmenu=|event| { event.stop_propagation(); event.prevent_default(); }>
                <button type="button" tabindex="-1" class="dna-chart-button" title="Chart Elements" aria-label="Chart Elements" aria-haspopup="menu"
                    aria-expanded=move || listed.get().to_string()
                    on:click={ let chart = chart.clone(); move |_| open.set(if listed.get_untracked() { None } else { Some(chart.clone()) }) }>"+"</button>
                {move || listed.get().then(|| view! {
                    <div class="dna-chart-elements" role="menu" aria-label="Chart Elements">
                        {ELEMENTS.into_iter().map(|(element, label)| {
                            let state = Memo::new(move |_| active.with(|chart| chart.as_ref().and_then(|chart| shown(&chart.facts, element))));
                            view! {
                                <Show when=move || state.get().is_some()>
                                    <button type="button" tabindex="-1" role="menuitemcheckbox" data-element=element
                                        aria-checked=move || (state.get() == Some(true)).to_string()
                                        on:click=move |_| { let _ = session.run(&dna_kit::Invocation { command: CommandId::new("grid.chart-element"), args: json!(element) }); }>
                                        <span class="dna-chart-check" aria-hidden="true">{move || if state.get() == Some(true) { "\u{2713}" } else { "" }}</span>
                                        {label}
                                    </button>
                                </Show>
                            }
                        }).collect_view()}
                    </div>
                })}
            </div>
        </Show>
    }.into_any()
}
