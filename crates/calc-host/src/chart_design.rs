//! The changes the page makes to a selected chart (the Chart Design tab) and to selected drawing objects: deleting
//! them, moving them and changing their size. The chart changes go through the preparations the object model uses.

use calc_doc_model::{Chart, ChartLabels};
use calc_value::{GridArea, SheetId};

use crate::chart::SourceShape;
use crate::chart_source::source_layout;
use crate::{CellEdit, HostSession, HostState, Points, ShapeChange, chart, shapes};

/// One change of the Chart Design tab.
#[derive(Clone, Debug, PartialEq)]
pub enum ChartDesign {
    /// Change Chart Type: a kind by the name Insert > Charts gives it (`column`, `bar-stacked`, `combo`).
    Kind(String),
    /// Switch Row/Column.
    SwitchRowColumn,
    /// Select Data: the cells the chart is drawn from.
    Source(GridArea),
    /// The chart's title, or none.
    Title(Option<String>),
    /// The title of the vertical or the horizontal primary axis, or none.
    AxisTitle {
        /// The axis that stands upright.
        vertical: bool,
        /// Its title.
        title: Option<String>,
    },
    /// The chart's title and those of its primary axes, all at once.
    Titles {
        /// The chart's title.
        title: Option<String>,
        /// The title of the axis that lies flat.
        horizontal: Option<String>,
        /// The title of the axis that stands upright.
        vertical: Option<String>,
    },
    /// Shows or hides a primary axis.
    Axis {
        /// The axis that stands upright.
        vertical: bool,
        /// Whether it is drawn.
        shown: bool,
    },
    /// Shows or hides the gridlines that start at a primary axis.
    Gridlines {
        /// The axis that stands upright, whose gridlines are horizontal.
        vertical: bool,
        /// The minor gridlines and not the major ones.
        minor: bool,
        /// Whether they are drawn.
        shown: bool,
    },
    /// The legend's place (`r`, `t`, `l`, `b`, `tr`), or no legend.
    Legend(Option<String>),
    /// The values beside the points: none, or shown at a place of [`label_places`] or at the chart's own.
    Labels(Option<Option<String>>),
}

/// Where Excel offers the data labels of a plot. A plot of another kind shows them at one place only.
pub fn label_places(kind: &str, grouping: Option<&str>) -> &'static [&'static str] {
    match kind {
        "barChart" if matches!(grouping, Some("stacked" | "percentStacked")) => &["ctr", "inEnd", "inBase"],
        "barChart" => &["ctr", "inEnd", "inBase", "outEnd"],
        "lineChart" | "scatterChart" => &["ctr", "l", "r", "t", "b"],
        "pieChart" => &["ctr", "inEnd", "outEnd", "bestFit"],
        _ => &[],
    }
}

/// The primary axis of `chart` that stands upright, or the one that lies flat. A pie has none.
pub fn primary_axis(chart: &Chart, vertical: bool) -> Option<&calc_doc_model::ChartAxis> {
    let ids = &chart.plots.first()?.axis_ids;
    // A combination keeps its plots in the order of their kinds: the primary axes are at the left and the bottom.
    let on = |own: bool| {
        chart.axes.iter().find(|axis| {
            let upright = matches!(axis.position.as_deref(), Some("l" | "r"));
            upright == vertical && !axis.deleted == own && (chart.plots.len() > 1 || ids.contains(&axis.id))
                && (chart.plots.len() == 1 || matches!(axis.position.as_deref(), Some("l" | "b")))
        })
    };
    on(true).or_else(|| on(false))
}

/// Labels at a place the plot does not offer go to its own place. Excel does not open a file that names another.
fn fit_labels(chart: &mut Chart) {
    for plot in &mut chart.plots {
        let places = label_places(&plot.kind, plot.grouping.as_deref());
        for labels in plot.series.iter_mut().filter_map(|series| series.labels.as_mut()) {
            let points = labels.points.iter_mut().map(|(_, labels)| &mut labels.position);
            for position in points.chain([&mut labels.position]) {
                if position.as_deref().is_some_and(|at| !places.contains(&at)) {
                    *position = None;
                }
            }
        }
    }
}

/// `chart` in place of the one with its part, checked as the saver writes it.
fn replaced(host: &HostState, sheet: SheetId, chart: Chart) -> Result<Vec<CellEdit>, String> {
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let held = charts.iter_mut().find(|held| held.part == chart.part).ok_or("The chart no longer exists.")?;
    if *held == chart {
        return Ok(Vec::new());
    }
    *held = chart;
    host.loaded()
        .check_chart_set_on(sheet, &charts, chart::is_chart_sheet(host, sheet))
        .map_err(|error| error.to_string())?;
    Ok(vec![CellEdit::Charts { sheet, charts }])
}

/// The chart drawn from `area`, its series along rows when `rows` says so. The kind, title and looks stay. A series
/// that stays in its place keeps its look.
fn plotted(host: &HostState, sheet: SheetId, chart: &Chart, area: GridArea, rows: Option<bool>) -> Result<Chart, String> {
    let mut layout = source_layout(host, area, rows, None);
    let kind = chart.plots.first().map_or("", |plot| plot.kind.as_str());
    let shape = SourceShape::of(kind);
    if own_shape(kind) {
        return Err("The data of this kind of chart cannot be replaced yet (dc-sei2d).".into());
    }
    chart::with_x_values(shape, area, &mut layout);
    if shape == SourceShape::Points && layout.categories == 0 {
        return Err("Select X values beside the Y values for a scatter chart.".into());
    }
    let fail = |reason: &str| reason.to_owned();
    let fresh = chart::make_series(host, area, shape, layout.rows, layout.headers, layout.categories, &fail)?;
    let [_] = chart.plots.as_slice() else {
        return Err("The data of a combination chart cannot be replaced yet (dc-sei2d).".into());
    };
    if !host.axis_edits.is_empty() && chart::file_held(host, &chart.part) {
        return Err("Save and reopen before changing the chart's data after inserting or deleting rows or columns (dc-zjsg)".into());
    }
    let mut changed = chart.clone();
    // An index the file holds keeps its meaning; a series that comes in takes the next one.
    let stored = host.loaded().model().definitions().charts(sheet);
    let mut index = stored.iter().filter(|held| held.part == chart.part).chain([chart])
        .flat_map(|held| held.plots.iter().flat_map(|plot| plot.series.iter()))
        .map(|series| series.index + 1).max().unwrap_or(0);
    let old = std::mem::take(&mut changed.plots[0].series);
    let mut unique = changed.unique_next;
    let own = changed.drawing_id.is_some();
    changed.plots[0].series = fresh.into_iter().enumerate().map(|(at, series)| match old.get(at) {
        Some(held) => calc_doc_model::ChartSeries {
            name: series.name,
            categories: series.categories,
            values: series.values,
            outer_levels: Vec::new(),
            ..held.clone()
        },
        None => {
            let last = old.last();
            let made = calc_doc_model::ChartSeries {
                index,
                unique_id: own.then_some(unique),
                smooth: last.is_some_and(|last| last.smooth),
                marker: last.and_then(|last| last.marker.clone()).filter(|marker| marker.symbol.as_deref() == Some("none")),
                ..series
            };
            index += 1;
            unique += 1;
            made
        }
    }).collect();
    if own {
        changed.unique_next = unique;
    }
    Ok(changed)
}

/// Whether charts of this kind, by its name in the file or on the page, read their data in a way of their own.
fn own_shape(kind: &str) -> bool {
    kind.starts_with("cx:")
        || matches!(kind, "stockChart" | "stock" | "bubbleChart" | "bubble" | "treemap" | "sunburst" | "histogram" | "pareto"
            | "box-whisker" | "waterfall" | "funnel")
}

/// The chart as another kind. The interface makes the plots and axes anew for a chart of this session. One the file
/// holds changes as far as the saver can rewrite it.
fn as_kind(host: &HostState, sheet: SheetId, held: &Chart, kind: &str) -> Result<Vec<CellEdit>, String> {
    if own_shape(kind) || held.plots.iter().any(|plot| own_shape(&plot.kind)) {
        return Err("Insert a new chart of that kind: a chart cannot change to or from it yet (dc-sei2d).".into());
    }
    if chart::file_held(host, &held.part) {
        let (kind, stacked) = match kind.rsplit_once('-') {
            Some((kind, "stacked")) => (kind, true),
            Some(_) => return Err("A chart the file holds cannot change to this kind yet (dc-zjsg)".into()),
            None => (kind, false),
        };
        let edits = chart::prepare_type(host, sheet, host.revision().get(), &held.part, 0, kind, stacked)?;
        let Some(CellEdit::Charts { charts, .. }) = edits.into_iter().next() else { return Ok(Vec::new()) };
        let mut changed = charts.into_iter().find(|chart| chart.part == held.part).ok_or("The chart no longer exists.")?;
        fit_labels(&mut changed);
        return replaced(host, sheet, changed);
    }
    let scatter = |chart: &Chart| chart.plots.iter().any(|plot| plot.kind == "scatterChart");
    let mut series: Vec<_> = held.plots.iter().flat_map(|plot| plot.series.iter().cloned()).collect();
    series.sort_by_key(|series| series.index);
    if scatter(held) != (kind == "scatter") && !series.is_empty() {
        // A scatter chart reads its first cells as X values and not as names.
        let (rows, area) = host.chart_source_of(sheet, held).ok_or("Select the chart's data before you choose this kind.")?;
        let mut layout = source_layout(host, area, Some(rows), None);
        chart::with_x_values(SourceShape::of(kind), area, &mut layout);
        if layout.categories == 0 && kind == "scatter" {
            return Err("Select X values beside the Y values for a scatter chart.".into());
        }
        let fail = |reason: &str| reason.to_owned();
        let fresh = chart::make_series(host, area, SourceShape::of(kind), layout.rows, layout.headers, layout.categories, &fail)?;
        for (series, fresh) in series.iter_mut().zip(fresh) {
            series.categories = fresh.categories;
            series.paint.no_line = fresh.paint.no_line;
        }
    }
    for series in &mut series {
        // The new kind has its plain look: no smoothed line, no markers of its own.
        (series.smooth, series.marker) = (false, None);
        series.exploded.clear();
    }
    let categories = series.iter().any(|series| series.categories.is_some());
    let combo = kind.starts_with("combo");
    if combo && series.len() < 2 {
        return Err("Select at least two series for a combination chart.".into());
    }
    let count = if combo { series.len() as u32 } else { 0 };
    let fail = |reason: &str| reason.to_owned();
    let new = chart::NewChart {
        anchor: held.anchor,
        drawing_id: None,
        unique_start: held.unique_next,
        title: held.title.clone(),
        auto_title_deleted: held.auto_title_deleted,
        legend: held.legend.is_some(),
        // A chart made on the page states its looks, its border among them.
        styled: held.area_border.color.is_some(),
    };
    let edits = chart::assemble(host, sheet, kind, series, count, categories, new, &fail)?;
    let Some(CellEdit::Charts { mut charts, .. }) = edits.into_iter().next() else { return Ok(Vec::new()) };
    let fresh = charts.pop().ok_or("The chart no longer exists.")?;
    let mut changed = Chart { plots: fresh.plots, axes: fresh.axes, ..held.clone() };
    // What the reader set on an axis goes along to the axis at the same side.
    for vertical in [false, true] {
        let Some(old) = primary_axis(held, vertical).cloned() else { continue };
        let Some(id) = primary_axis(&changed, vertical).map(|axis| axis.id) else { continue };
        if let Some(axis) = changed.axes.iter_mut().find(|axis| axis.id == id) {
            (axis.title, axis.deleted) = (old.title, old.deleted);
        }
    }
    fit_labels(&mut changed);
    replaced(host, sheet, changed)
}

fn design(host: &HostState, sheet: SheetId, held: &Chart, change: &ChartDesign) -> Result<Vec<CellEdit>, String> {
    let revision = host.revision().get();
    let part = held.part.as_str();
    // The common refusals: a protected sheet, a macro sheet, an XLSB workbook.
    chart::prepare_properties(host, sheet, revision, part, None, false, None)?;
    let axis = |vertical: bool| {
        primary_axis(held, vertical).ok_or_else(|| "This kind of chart has no axes.".to_owned())
    };
    match change {
        ChartDesign::Kind(kind) => as_kind(host, sheet, held, kind),
        ChartDesign::SwitchRowColumn => {
            let (rows, area) = host.chart_source_of(sheet, held)
                .ok_or("The data of this chart is too complex to switch its rows and columns.")?;
            replaced(host, sheet, plotted(host, sheet, held, area, Some(!rows))?)
        }
        ChartDesign::Source(area) => {
            let area = crate::chart_source::data_region(host, *area).ok_or("Select the cells the chart is drawn from.")?;
            replaced(host, sheet, plotted(host, sheet, held, area, None)?)
        }
        // The title it shows already stays an automatic one.
        ChartDesign::Title(title) if title.is_some() && *title == host.shown_chart_title(sheet, held) => Ok(Vec::new()),
        ChartDesign::Title(title) => chart::prepare_properties(host, sheet, revision, part, title.clone(), true, None),
        ChartDesign::AxisTitle { vertical, title } => {
            chart::prepare_axis_labels(host, sheet, revision, part, axis(*vertical)?.id, Some(title.clone()), None)
        }
        ChartDesign::Titles { title, horizontal, vertical } => {
            let edits = if *title == host.shown_chart_title(sheet, held) {
                Vec::new()
            } else {
                chart::prepare_properties(host, sheet, revision, part, title.clone(), true, None)?
            };
            let mut changed = match edits.into_iter().next() {
                Some(CellEdit::Charts { charts, .. }) => charts.into_iter().find(|chart| chart.part == part)
                    .ok_or("The chart no longer exists.")?,
                _ => held.clone(),
            };
            for (upright, title) in [(false, horizontal), (true, vertical)] {
                let id = primary_axis(held, upright).map(|axis| axis.id);
                if id.is_none() && title.is_some() {
                    axis(upright)?;
                }
                for axis in changed.axes.iter_mut().filter(|axis| Some(axis.id) == id) {
                    axis.title = title.clone();
                }
            }
            replaced(host, sheet, changed)
        }
        ChartDesign::Axis { vertical, shown } => {
            chart::prepare_axis_visible(host, sheet, revision, part, axis(*vertical)?.id, *shown, None)
        }
        ChartDesign::Gridlines { vertical, minor, shown } => {
            let id = axis(*vertical)?.id;
            let mut changed = held.clone();
            for axis in changed.axes.iter_mut().filter(|axis| axis.id == id) {
                let lines = if *minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
                if lines.is_some() != *shown {
                    *lines = shown.then(Default::default);
                }
            }
            replaced(host, sheet, changed)
        }
        ChartDesign::Legend(None) => chart::prepare_properties(host, sheet, revision, part, None, false, Some(false)),
        ChartDesign::Legend(Some(place)) => chart::prepare_legend(host, sheet, revision, part, place),
        ChartDesign::Labels(shown) => {
            let mut changed = held.clone();
            for plot in &mut changed.plots {
                let places = label_places(&plot.kind, plot.grouping.as_deref());
                // A plot can state labels for all its series, which a series then has to take back.
                let inherited = plot.show_values.is_some() || plot.labels.is_some();
                for series in &mut plot.series {
                    series.show_values = shown.as_ref().map(|_| false);
                    series.value_labels_source_linked = false;
                    series.labels = match shown {
                        None => inherited.then(|| ChartLabels { deleted: true, ..Default::default() }),
                        Some(place) => {
                            let mut labels = series.labels.take().filter(|labels| !labels.deleted)
                                .unwrap_or_else(|| ChartLabels { value: true, ..Default::default() });
                            labels.position = place.clone().filter(|at| places.contains(&at.as_str()));
                            Some(labels)
                        }
                    };
                }
            }
            replaced(host, sheet, changed)
        }
    }
}

/// The one chart of that name. Two of one name leave the change without a target.
pub(crate) fn named<'a>(host: &'a HostState, sheet: SheetId, name: &str) -> Option<&'a Chart> {
    let mut found = host.model().definitions().charts(sheet).iter().filter(|chart| chart.name == name);
    found.next().filter(|_| found.next().is_none())
}

/// What happens to selected drawing objects.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectsChange {
    /// The objects of these names go.
    Delete(Vec<String>),
    /// Each object's new left, top, width and height in points.
    Place(Vec<(String, [f64; 4])>),
}

fn one_object(host: &HostState, sheet: SheetId, name: &str, place: Option<[f64; 4]>) -> Result<Vec<CellEdit>, String> {
    let revision = host.revision().get();
    let definitions = host.model().definitions();
    if let Some(held) = named(host, sheet, name) {
        chart::prepare_properties(host, sheet, revision, &held.part, None, false, None)?;
        if let Some(place) = place {
            return chart::prepare_frame(host, sheet, revision, &held.part, None, Some(place.map(Points::new)));
        }
        if chart::is_chart_sheet(host, sheet) {
            return Err("Delete the chart sheet and not its chart.".into());
        }
        let charts: Vec<_> = definitions.charts(sheet).iter().filter(|chart| chart.part != held.part).cloned().collect();
        host.loaded().check_chart_set_on(sheet, &charts, false).map_err(|error| error.to_string())?;
        return Ok(vec![CellEdit::Charts { sheet, charts }]);
    }
    if definitions.controls(sheet).iter().any(|control| control.name == name) {
        return Err("A form control cannot be deleted, moved or resized yet (dc-sei2d).".into());
    }
    let id = crate::drawing_edit::shape_named(host, sheet, name)?.id;
    let change = match place.map(|place| place.map(|at| Some(Points::new(at)))) {
        None => ShapeChange::Delete { id },
        Some([left, top, width, height]) => ShapeChange::Place { id, left, top, width, height },
    };
    shapes::prepare(host, sheet, revision, change)
}

impl HostSession {
    /// Plan one change of the Chart Design tab to the chart `name`: no edits when the chart is so already.
    pub fn prepare_chart_design(&self, sheet: SheetId, name: &str, change: &ChartDesign) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        let held = named(host, sheet, name).ok_or("Select one chart.")?;
        design(host, sheet, held, change)
    }

    /// Plan a change to selected charts, pictures and shapes, all of them or none.
    pub fn prepare_objects(&self, sheet: SheetId, change: &ObjectsChange) -> Result<Vec<CellEdit>, String> {
        let steps: Vec<(&str, Option<[f64; 4]>)> = match change {
            ObjectsChange::Delete(names) => names.iter().map(|name| (name.as_str(), None)).collect(),
            ObjectsChange::Place(places) => places.iter().map(|(name, place)| (name.as_str(), Some(*place))).collect(),
        };
        self.prepare_steps(steps, |host, (name, place)| one_object(host, sheet, name, place))
    }

    /// Plans each step on what the ones before it leave: an edit of drawing objects holds the sheet's whole list.
    pub(crate) fn prepare_steps<T>(
        &self, steps: Vec<T>, plan: impl Fn(&HostState, T) -> Result<Vec<CellEdit>, String>,
    ) -> Result<Vec<CellEdit>, String> {
        let mut edits = Vec::new();
        let mut staged: Option<Self> = None;
        let mut left = steps.len();
        for step in steps {
            left -= 1;
            let session = staged.as_ref().unwrap_or(self);
            let step = plan(session.host(), step)?;
            if left > 0 && !step.is_empty() {
                let model = session.for_staged_edits(session.host().model().clone())
                    .preview_edits(&step).map_err(|error| error.to_string())?;
                staged = Some(session.for_staged_edits(model));
            }
            edits.extend(step);
        }
        Ok(edits)
    }
}

impl HostState {
    /// The cells the chart is drawn from and whether its series run along rows.
    pub fn chart_source(&self, sheet: SheetId, chart: &Chart) -> Option<(bool, GridArea)> {
        self.chart_source_of(sheet, chart)
    }
}
