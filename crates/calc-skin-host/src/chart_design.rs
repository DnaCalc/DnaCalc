//! The Chart Design tab: what it shows of a chart, and its changes as the host names them.

use calc_doc_model::{Chart, ChartAxis};
use calc_host::value::SheetId;
use calc_host::{ChartDesign, HostState, SeriesPlot, label_places, on_secondary, primary_axis};
use calc_skin::grid::Area;
use calc_skin::{ChartAxisFacts, ChartChoice, ChartEdit, ChartFacts, ChartSide, ChartSeriesFacts, LabelPlace, LegendPlace, Refusal, SeriesKind, SeriesLook};

const LEGENDS: [(LegendPlace, &str); 5] = [
    (LegendPlace::Right, "r"),
    (LegendPlace::Top, "t"),
    (LegendPlace::Left, "l"),
    (LegendPlace::Bottom, "b"),
    (LegendPlace::TopRight, "tr"),
];

const LABELS: [(LabelPlace, &str); 9] = [
    (LabelPlace::Center, "ctr"),
    (LabelPlace::InsideEnd, "inEnd"),
    (LabelPlace::InsideBase, "inBase"),
    (LabelPlace::OutsideEnd, "outEnd"),
    (LabelPlace::BestFit, "bestFit"),
    (LabelPlace::Left, "l"),
    (LabelPlace::Right, "r"),
    (LabelPlace::Above, "t"),
    (LabelPlace::Below, "b"),
];

/// The name Insert > Charts gives a kind, which the host reads too.
pub(crate) fn kind_name(chart: ChartChoice) -> String {
    serde_json::to_value(chart).ok().and_then(|name| name.as_str().map(str::to_owned)).expect("a chart choice is a name")
}

/// The kinds of a combination's series, by the plot that draws each.
const SERIES: [(SeriesKind, &str, &str); 9] = [
    (SeriesKind::Column, "barChart", "clustered"),
    (SeriesKind::ColumnStacked, "barChart", "stacked"),
    (SeriesKind::ColumnPercent, "barChart", "percentStacked"),
    (SeriesKind::Line, "lineChart", "standard"),
    (SeriesKind::LineStacked, "lineChart", "stacked"),
    (SeriesKind::LinePercent, "lineChart", "percentStacked"),
    (SeriesKind::Area, "areaChart", "standard"),
    (SeriesKind::AreaStacked, "areaChart", "stacked"),
    (SeriesKind::AreaPercent, "areaChart", "percentStacked"),
];

/// The series in their order, each by its shown name.
fn series(chart: &Chart, view: &calc_host::ChartView) -> Vec<ChartSeriesFacts> {
    let mut found: Vec<_> = chart.plots.iter().enumerate().flat_map(|(at, plot)| {
        let look = (plot.bar_direction.as_deref() != Some("bar")).then(|| {
            let grouping = plot.grouping.as_deref().unwrap_or(if plot.kind == "barChart" { "clustered" } else { "standard" });
            SERIES.iter().find(|(_, kind, grouped)| *kind == plot.kind && *grouped == grouping)
        }).flatten().map(|(kind, ..)| SeriesLook { kind: *kind, secondary: on_secondary(chart, plot) });
        plot.series.iter().enumerate().map(move |(place, series)| {
            let name = view.plots.get(at).and_then(|plot| plot.series.get(place)).map(|series| series.name.clone()).unwrap_or_default();
            (series.index, ChartSeriesFacts { name, look })
        })
    }).collect();
    found.sort_by_key(|(index, _)| *index);
    found.into_iter().map(|(_, facts)| facts).collect()
}

pub(crate) fn change(edit: &ChartEdit) -> Result<ChartDesign, Refusal> {
    let vertical = |axis: &ChartSide| *axis == ChartSide::Vertical;
    let title = |title: &Option<String>| title.clone().filter(|title| !title.is_empty());
    Ok(match edit {
        ChartEdit::Kind(kind) => ChartDesign::Kind(kind_name(*kind)),
        ChartEdit::SwitchRowColumn => ChartDesign::SwitchRowColumn,
        ChartEdit::Source(area) => ChartDesign::Source(crate::grid_area(*area)?),
        ChartEdit::Title(text) => ChartDesign::Title(title(text)),
        ChartEdit::AxisTitle { axis, title: text } => ChartDesign::AxisTitle { vertical: vertical(axis), title: title(text) },
        ChartEdit::Titles { title: text, horizontal, vertical } => {
            ChartDesign::Titles { title: title(text), horizontal: title(horizontal), vertical: title(vertical) }
        }
        ChartEdit::Axis { axis, shown } => ChartDesign::Axis { vertical: vertical(axis), shown: *shown },
        ChartEdit::Gridlines { axis, minor, shown } => {
            ChartDesign::Gridlines { vertical: vertical(axis), minor: *minor, shown: *shown }
        }
        ChartEdit::Legend(place) => ChartDesign::Legend(
            place.and_then(|place| LEGENDS.iter().find(|(own, _)| *own == place)).map(|(_, name)| (*name).to_owned()),
        ),
        ChartEdit::Labels(place) => ChartDesign::Labels(place.map(|place| {
            LABELS.iter().find(|(own, _)| *own == place).map(|(_, name)| (*name).to_owned())
        })),
        ChartEdit::Series(looks) => ChartDesign::Series(looks.iter().map(|look| {
            let (_, plot, grouping) = SERIES.iter().find(|(kind, ..)| *kind == look.kind).expect("every kind is listed");
            SeriesPlot { plot, grouping, secondary: look.secondary }
        }).collect()),
    })
}

/// The kind as Insert > Charts names it, or none where that does not offer it.
fn kind(chart: &Chart) -> Option<ChartChoice> {
    use ChartChoice as Of;
    let plot = match chart.plots.as_slice() {
        [plot] => plot,
        [bars, line] if bars.kind == "barChart" && line.kind == "lineChart" && line.series.len() == 1
            && bars.bar_direction.as_deref() == Some("col") && bars.grouping.as_deref() == Some("clustered") => return Some(Of::Combo),
        _ => return None,
    };
    let grouped = |[plain, stacked, percent]: [ChartChoice; 3]| match plot.grouping.as_deref() {
        Some("stacked") => stacked,
        Some("percentStacked") => percent,
        _ => plain,
    };
    Some(match (plot.kind.as_str(), plot.bar_direction.as_deref()) {
        ("barChart", Some("bar")) => grouped([Of::Bar, Of::BarStacked, Of::BarPercent]),
        ("barChart", _) => grouped([Of::Column, Of::ColumnStacked, Of::ColumnPercent]),
        ("lineChart", _) => grouped([Of::Line, Of::LineStacked, Of::LinePercent]),
        ("areaChart", _) => grouped([Of::Area, Of::AreaStacked, Of::AreaPercent]),
        ("pieChart", _) => Of::Pie,
        ("doughnutChart", _) => Of::Doughnut,
        ("scatterChart", _) => Of::Scatter,
        ("bubbleChart", _) => Of::Bubble,
        ("stockChart", _) => Of::Stock,
        ("radarChart", _) => match plot.style.as_deref() {
            Some("filled") => Of::RadarFilled,
            _ if plot.series.iter().all(|series| series.marker.as_ref().and_then(|marker| marker.symbol.as_deref()) == Some("none")) => Of::Radar,
            _ => Of::RadarMarkers,
        },
        ("cx:treemap", _) => Of::Treemap,
        ("cx:sunburst", _) => Of::Sunburst,
        ("cx:clusteredColumn", _) => if plot.pareto { Of::Pareto } else { Of::Histogram },
        ("cx:boxWhisker", _) => Of::BoxWhisker,
        ("cx:waterfall", _) => Of::Waterfall,
        ("cx:funnel", _) => Of::Funnel,
        _ => return None,
    })
}

fn axis(axis: &ChartAxis) -> ChartAxisFacts {
    ChartAxisFacts {
        shown: !axis.deleted,
        title: axis.title.clone(),
        major_gridlines: axis.major_gridlines.is_some(),
        minor_gridlines: axis.minor_gridlines.is_some(),
    }
}

pub(crate) fn facts(host: &HostState, sheet: SheetId, chart: &Chart, view: &calc_host::ChartView) -> ChartFacts {
    let place = |name: &str| LABELS.iter().find(|(_, own)| *own == name).map(|(place, _)| *place);
    let plot = chart.plots.first();
    let grouping = plot.and_then(|plot| plot.grouping.as_deref());
    let places = plot.map_or(&[][..], |plot| label_places(&plot.kind, grouping));
    let labels = plot.and_then(|plot| {
        let first = plot.series.first()?;
        let labels = first.labels.as_ref().or(plot.labels.as_ref());
        let shown = labels.map_or(first.show_values.or(plot.show_values) == Some(true), |labels| {
            !labels.deleted && (labels.value || labels.category || labels.series || labels.percent)
        });
        // Labels that name no place stand where the file format puts them for this kind.
        let own = match (plot.kind.as_str(), grouping) {
            ("barChart", Some("stacked" | "percentStacked")) => "ctr",
            ("barChart", _) => "outEnd",
            ("lineChart" | "scatterChart" | "bubbleChart" | "stockChart", _) => "r",
            ("pieChart", _) => "bestFit",
            _ => "",
        };
        let at = labels.and_then(|labels| labels.position.as_deref()).unwrap_or(own);
        shown.then(|| place(at).unwrap_or(LabelPlace::Automatic))
    });
    let source = host.chart_source(sheet, chart);
    ChartFacts {
        kind: kind(chart),
        title: host.shown_chart_title(sheet, chart),
        source: source.map(|(_, area)| Area::of(area)),
        by_rows: source.is_some_and(|(rows, _)| rows),
        horizontal: primary_axis(chart, false).map(axis),
        vertical: primary_axis(chart, true).map(axis),
        legend: chart.legend.as_deref().and_then(|at| LEGENDS.iter().find(|(_, own)| *own == at)).map(|(place, _)| *place),
        labels,
        label_places: places.iter().filter_map(|name| place(name)).collect(),
        series: series(chart, view),
    }
}
