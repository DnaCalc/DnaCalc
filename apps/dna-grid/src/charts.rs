//! Insert > Charts: a new chart over the selected cells. The Chart Design tab: what it changes on the chart that is
//! selected alone.

use calc_skin::grid::{Key, Sheet};
use calc_skin::{
    ChartChoice, ChartEdit, ChartLines, ChartSide, DrawingKind, DrawingObject, ErrorBars, LabelPlace, LegendPlace, ModelChange, Selection,
    SourceRef, Trendline, TrendlineKind, WorksheetObjects,
};
use dna_kit::charts::{self, ActiveChart, AskedTrendline, SelectedChart};
use dna_kit::chart_parts;
use dna_kit::commands::{Args, ChartState, StateBinding};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;

use super::{model_batch, object_draw, paging, selected_areas};

/// Entries that set one thing.
const SETS: [(&str, &str, ChartState); 31] = [
    ("grid.chart-title-none", "None", ChartState::Title(false)),
    ("grid.chart-title-above", "Above Chart", ChartState::Title(true)),
    ("grid.chart-legend-none", "None", ChartState::Legend(None)),
    ("grid.chart-legend-right", "Right", ChartState::Legend(Some(LegendPlace::Right))),
    ("grid.chart-legend-top", "Top", ChartState::Legend(Some(LegendPlace::Top))),
    ("grid.chart-legend-left", "Left", ChartState::Legend(Some(LegendPlace::Left))),
    ("grid.chart-legend-bottom", "Bottom", ChartState::Legend(Some(LegendPlace::Bottom))),
    ("grid.chart-labels-none", "None", ChartState::Labels(None)),
    ("grid.chart-labels-show", "Show", ChartState::Labels(Some(LabelPlace::Automatic))),
    ("grid.chart-labels-center", "Center", ChartState::Labels(Some(LabelPlace::Center))),
    ("grid.chart-labels-left", "Left", ChartState::Labels(Some(LabelPlace::Left))),
    ("grid.chart-labels-right", "Right", ChartState::Labels(Some(LabelPlace::Right))),
    ("grid.chart-labels-above", "Above", ChartState::Labels(Some(LabelPlace::Above))),
    ("grid.chart-labels-below", "Below", ChartState::Labels(Some(LabelPlace::Below))),
    ("grid.chart-labels-inside-end", "Inside End", ChartState::Labels(Some(LabelPlace::InsideEnd))),
    ("grid.chart-labels-inside-base", "Inside Base", ChartState::Labels(Some(LabelPlace::InsideBase))),
    ("grid.chart-labels-outside-end", "Outside End", ChartState::Labels(Some(LabelPlace::OutsideEnd))),
    ("grid.chart-labels-best-fit", "Best Fit", ChartState::Labels(Some(LabelPlace::BestFit))),
    ("grid.chart-data-table-none", "None", ChartState::DataTable(None)),
    ("grid.chart-data-table-legend-keys", "With Legend Keys", ChartState::DataTable(Some(true))),
    ("grid.chart-data-table-no-legend-keys", "No Legend Keys", ChartState::DataTable(Some(false))),
    ("grid.chart-error-bars-none", "None", ChartState::ErrorBars(None)),
    ("grid.chart-error-bars-standard-error", "Standard Error", ChartState::ErrorBars(Some(ErrorBars::StandardError))),
    ("grid.chart-error-bars-percentage", "Percentage", ChartState::ErrorBars(Some(ErrorBars::Percentage))),
    ("grid.chart-error-bars-standard-deviation", "Standard Deviation", ChartState::ErrorBars(Some(ErrorBars::StandardDeviation))),
    ("grid.chart-lines-none", "None", ChartState::Lines(ChartLines::None)),
    ("grid.chart-lines-drop", "Drop Lines", ChartState::Lines(ChartLines::Drop)),
    ("grid.chart-lines-high-low", "High-Low Lines", ChartState::Lines(ChartLines::HighLow)),
    ("grid.chart-trendline-none", "None", ChartState::NoTrendline),
    ("grid.chart-up-down-bars-none", "None", ChartState::UpDownBars(false)),
    ("grid.chart-up-down-bars-show", "Up/Down Bars", ChartState::UpDownBars(true)),
];

/// Entries that add a trendline: each kind, and how many periods it goes on after the data.
const TRENDLINES: [(&str, &str, TrendlineKind, Option<&str>); 4] = [
    ("grid.chart-trendline-linear", "Linear", TrendlineKind::Linear, None),
    ("grid.chart-trendline-exponential", "Exponential", TrendlineKind::Exponential, None),
    ("grid.chart-trendline-forecast", "Linear Forecast", TrendlineKind::Linear, Some("2")),
    ("grid.chart-trendline-moving-average", "Moving Average", TrendlineKind::MovingAverage(2), None),
];

/// Entries that show a part or take it away. A horizontal gridline starts at the axis that stands upright.
const SHOWS: [(&str, &str, ChartState); 8] = [
    ("grid.chart-axis-horizontal", "Primary Horizontal", ChartState::Axis(ChartSide::Horizontal)),
    ("grid.chart-axis-vertical", "Primary Vertical", ChartState::Axis(ChartSide::Vertical)),
    ("grid.chart-axis-title-horizontal", "Primary Horizontal", ChartState::AxisTitle(ChartSide::Horizontal)),
    ("grid.chart-axis-title-vertical", "Primary Vertical", ChartState::AxisTitle(ChartSide::Vertical)),
    ("grid.chart-gridlines-major-horizontal", "Primary Major Horizontal", ChartState::Gridlines { axis: ChartSide::Vertical, minor: false }),
    ("grid.chart-gridlines-major-vertical", "Primary Major Vertical", ChartState::Gridlines { axis: ChartSide::Horizontal, minor: false }),
    ("grid.chart-gridlines-minor-horizontal", "Primary Minor Horizontal", ChartState::Gridlines { axis: ChartSide::Vertical, minor: true }),
    ("grid.chart-gridlines-minor-vertical", "Primary Minor Vertical", ChartState::Gridlines { axis: ChartSide::Horizontal, minor: true }),
];

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::new(view, "grid.insert-chart", "Insert Chart", &[], move |invocation| {
            let chart = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose one of the charts.")?;
            insert(session, chart)
        })
        .when("mode:ready && writable")
        .args(Args::Schema(json!({ "type": "string", "minLength": 1 }))),
        // Excel's default chart, clustered columns.
        ViewCommand::new(view, "grid.insert-default-chart", "Create Chart of the Current Range", &["Alt+F1"], move |_| {
            insert(session, ChartChoice::Column)
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.insert-chart-sheet", "Create Chart on a New Sheet", &["F11"], move |_| {
            let areas = selected_areas(session);
            let [selected] = areas[..] else { return Err("Select one range of cells for the chart.".into()) };
            let stamp = session.stamp().ok_or("Select the cells for the chart.")?;
            session.submit(model_batch(stamp, "Insert Chart Sheet", ModelChange::InsertChartSheet { selected, chart: ChartChoice::Column }));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.chart-switch-rows", "Switch Row/Column", &[], move |_| {
            design(session, "Switch Row/Column", |_| ChartEdit::SwitchRowColumn)
        })
        .when("!editing && writable")
        .state(StateBinding::Chart(ChartState::Any)),
        ViewCommand::new(view, "grid.chart-layout", "Quick Layout", &[], move |invocation| {
            let layout = invocation.args.as_str().and_then(|layout| layout.parse().ok()).ok_or("Choose a layout.")?;
            design(session, "Chart Layout", |_| ChartEdit::Layout(layout))
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Chart(ChartState::Any)),
        ViewCommand::new(view, "grid.chart-style", "Chart Styles", &[], move |invocation| {
            let style = invocation.args.as_str().and_then(|style| style.parse().ok()).ok_or("Choose a chart style.")?;
            design(session, "Chart Style", |_| ChartEdit::Style(style))
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Chart(ChartState::Any)),
        ViewCommand::new(view, charts::PART, "Chart Elements", &[], move |invocation| {
            let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
            charts::choose_part(session, chart_parts::part(&chart.facts, invocation.args.as_str().unwrap_or_default())?);
            Ok(())
        })
        .when("!editing")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Chart(ChartState::Part)),
        ViewCommand::new(view, "grid.format-chart-part", "Format Selection", &[], move |invocation| {
            // A menu names the part to format; otherwise it is the chosen one.
            if let Some(wanted) = invocation.args.as_str() {
                let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
                charts::choose_part(session, chart_parts::first(&chart.facts, wanted)?);
            }
            let open = opened(untrack(|| dna_kit::charts::chosen_part(session))).ok_or("This part of a chart has no settings of its own.")?;
            session.command(open).map(|_| ()).map_err(|_| "There is nothing to format there.".into())
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": ["string", "null"] })))
        .state(StateBinding::Chart(ChartState::Any)),
        ViewCommand::new(view, "grid.chart-match-style", "Reset to Match Style", &[], move |_| {
            let part = untrack(|| dna_kit::charts::chosen_part(session));
            design(session, "Reset to Match Style", |_| ChartEdit::MatchStyle(part))
        })
        .when("!editing && writable")
        .state(StateBinding::Chart(ChartState::Any)),
        ViewCommand::new(view, "grid.chart-colors", "Change Colors", &[], move |invocation| {
            let colors = invocation.args.as_str().and_then(|colors| colors.parse().ok()).ok_or("Choose a palette.")?;
            design(session, "Change Colors", |_| ChartEdit::Colors(colors))
        })
        .when("!editing && writable")
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::Chart(ChartState::Any)),
    ];
    commands.extend(super::chart_buttons::commands(view, session));
    commands.extend(SETS.into_iter().chain(SHOWS).map(|(id, label, state)| {
        ViewCommand::new(view, id, label, &[], move |_| design(session, label, |chart| edit(state, chart)))
            .when("!editing && writable")
            .state(StateBinding::Chart(state))
    }));
    commands.extend(TRENDLINES.into_iter().map(|(id, label, kind, forward)| {
        ViewCommand::new(view, id, label, &[], move |_| trendline(session, label, kind, forward))
            .when("!editing && writable")
            .state(StateBinding::Chart(ChartState::Trendline))
    }));
    commands
}

/// What the entry does to the chart as it is now.
fn edit(state: ChartState, chart: &SelectedChart) -> ChartEdit {
    let facts = &chart.facts;
    let on = |side: ChartSide| match side {
        ChartSide::Horizontal => facts.horizontal.clone(),
        ChartSide::Vertical => facts.vertical.clone(),
    }.unwrap_or_default();
    match state {
        ChartState::Any | ChartState::Part => ChartEdit::SwitchRowColumn,
        ChartState::Title(shown) => ChartEdit::Title(shown.then(|| facts.title.clone().unwrap_or_else(|| "Chart Title".into()))),
        ChartState::Axis(axis) => ChartEdit::Axis { axis, shown: !on(axis).shown },
        ChartState::AxisTitle(axis) => ChartEdit::AxisTitle { axis, title: on(axis).title.is_none().then(|| "Axis Title".into()) },
        ChartState::Gridlines { axis, minor } => {
            let now = if minor { on(axis).minor_gridlines } else { on(axis).major_gridlines };
            ChartEdit::Gridlines { axis, minor, shown: !now }
        }
        ChartState::Legend(place) => ChartEdit::Legend(place),
        ChartState::Labels(place) => ChartEdit::Labels(place),
        ChartState::Lines(lines) => ChartEdit::Lines(lines),
        ChartState::DataTable(keys) => ChartEdit::DataTable(keys),
        ChartState::UpDownBars(shown) => ChartEdit::UpDownBars(shown),
        ChartState::ErrorBars(bars) => ChartEdit::ErrorBars(bars),
        ChartState::NoTrendline | ChartState::Trendline => ChartEdit::Trendline(None),
    }
}

/// Adds a trendline to the only series that can have one. Of several the dialog asks for one.
pub(super) fn trendline(session: Session, label: &str, kind: TrendlineKind, forward: Option<&str>) -> Result<(), String> {
    let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
    let mut can = chart.facts.series.iter().enumerate().filter(|(_, series)| series.trendlines.is_some()).map(|(at, _)| at);
    let series = can.next().ok_or("This kind of chart has no trendlines.")?;
    if can.next().is_some() {
        session.local::<AskedTrendline>().0.set(Some((kind, forward.map(str::to_owned))));
        return session.command("classic.chart-trendline").map(|_| ()).map_err(|_| "Add Trendline is not available now.".into());
    }
    let line = Trendline { series: series as u32, kind, forward: forward.map(str::to_owned), backward: None, intercept: None };
    design(session, label, |_| ChartEdit::Trendline(Some(line)))
}

/// The dialog of the parts that have none of their own.
pub(super) const PART_WINDOW: &str = "classic.format-chart-part";

/// What the menu of the selected chart calls that dialog.
pub(super) fn part_entry(part: Option<calc_skin::ChartPart>) -> &'static str {
    use calc_skin::ChartPart as Part;
    match part {
        Some(Part::Title) => "Format Chart Title...",
        Some(Part::Legend) => "Format Legend...",
        Some(Part::PlotArea) => "Format Plot Area...",
        Some(Part::DataTable) => "Format Data Table...",
        Some(Part::AxisTitle(_)) => "Format Axis Title...",
        Some(Part::Gridlines { .. }) => "Format Gridlines...",
        Some(Part::DropLines) => "Format Drop Lines...",
        Some(Part::HighLowLines) => "Format High-Low Lines...",
        Some(Part::UpDownBars) => "Format Up/Down Bars...",
        _ => "Format Chart Area...",
    }
}

/// The dialog for the settings of a part, or of the chart itself.
pub(super) fn opened(part: Option<calc_skin::ChartPart>) -> Option<&'static str> {
    use calc_skin::ChartPart as Part;
    let Some(part) = part else { return Some(PART_WINDOW) };
    match part {
        Part::Axis(_) => Some("classic.format-axis"),
        Part::Series(_) | Part::Point { .. } => Some("classic.format-series"),
        Part::Labels(_) | Part::Label { .. } => Some("classic.format-labels"),
        Part::Trendline { .. } => Some("classic.format-trendline"),
        Part::ErrorBars(_) => Some("classic.format-error-bars"),
        Part::LegendEntry(_) => None,
        Part::Title | Part::Legend | Part::PlotArea | Part::DataTable | Part::AxisTitle(_) | Part::Gridlines { .. }
        | Part::DropLines | Part::HighLowLines | Part::UpDownBars => Some(PART_WINDOW),
    }
}

pub(super) fn design(session: Session, label: &str, change: impl FnOnce(&SelectedChart) -> ChartEdit) -> Result<(), String> {
    let chart = session.local::<ActiveChart>().0.get_untracked().ok_or("Select one chart.")?;
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let change = ModelChange::ChangeChart { sheet: chart.sheet, name: chart.name.clone(), change: change(&chart) };
    session.submit(model_batch(stamp, label, change));
    Ok(())
}

fn names(objects: &WorksheetObjects) -> impl Iterator<Item = &String> {
    let charts = objects.charts.iter().filter_map(|chart| match &chart.source {
        SourceRef::Object { name, .. } => Some(name),
        _ => None,
    });
    let drawings = objects.drawings.iter().filter(|drawing| !drawing.hidden && drawing.frame.is_some());
    charts.chain(drawings.map(|drawing| &drawing.name))
}

fn insert(session: Session, chart: ChartChoice) -> Result<(), String> {
    let areas = selected_areas(session);
    let [selected] = areas[..] else { return Err("Select one range of cells for the chart.".into()) };
    let stamp = session.stamp().ok_or("Select the cells for the chart.")?;
    let shown = paging::in_view(session).ok_or("The worksheet is still loading.")?;
    charts::expect(session, Sheet(selected.0.0, selected.0.1));
    session.submit(model_batch(stamp, "Insert Chart", ModelChange::InsertChart { selected, chart, shown, by_rows: None }));
    Ok(())
}

/// Notes the objects the sheet has, as they are drawn.
pub(super) fn note(session: Session, sheet: Sheet, objects: &WorksheetObjects) {
    charts::note(session, sheet, names(objects).cloned().collect());
}

/// Takes in what the sheet draws now: the objects that were just inserted are selected, as in Excel, unless the person
/// went on to something else.
pub(super) fn drawn(session: Session, sheet: Sheet, objects: &WorksheetObjects) {
    let Some(awaited) = charts::awaited(session).filter(|awaited| awaited.sheet == sheet) else { return };
    let new: Vec<String> = names(objects).filter(|name| !awaited.before.contains(*name)).cloned().collect();
    let Some(name) = new.first().cloned() else { return };
    let charts::NewObjects { sheet: own, selected: from, active, .. } = awaited;
    charts::arrived(session);
    // Objects that became one group are gone, and their selection with them: the cell is active that was before.
    let gone = from.object_names().is_some_and(|(_, held)| held.iter().any(|held| names(objects).all(|name| name != held)));
    if let Some(selection) = session.selection().filter(|now| now.target == from || (gone && now.active == active)) {
        session.select(Selection {
            seq: 0,
            target: if new.len() == 1 { SourceRef::Object { sheet: own, name: name.clone() } } else { SourceRef::Objects { sheet: own, names: new } },
            active: selection.active,
            grouped: Vec::new(),
            item: None,
        });
        // A new text box waits for its text.
        let empty = |drawing: &&DrawingObject| drawing.name == name && drawing.kind == DrawingKind::TextBox && drawing.text.is_none();
        if let Some(drawing) = objects.drawings.iter().find(empty) {
            object_draw::write_in(session, own, drawing);
        }
    }
}

/// The chart of a chart sheet, which its commands act on while the sheet is shown.
pub(super) fn of_chart_sheet(objects: &WorksheetObjects, sheet: Sheet) -> Option<SelectedChart> {
    let name = objects.charts.iter().find_map(|chart| match &chart.source {
        SourceRef::Object { name, .. } => Some(name.clone()),
        _ => None,
    })?;
    selected(objects, sheet, &[name])
}

/// The chart that is selected alone, with what the Chart Design tab shows of it.
pub(super) fn selected(objects: &WorksheetObjects, sheet: Sheet, names: &[String]) -> Option<SelectedChart> {
    let [name] = names else { return None };
    let held = objects.charts.iter().find(|chart| matches!(&chart.source, SourceRef::Object { name: held, .. } if held == name))?;
    Some(SelectedChart { sheet, name: name.clone(), facts: held.design.as_deref()?.clone() })
}
