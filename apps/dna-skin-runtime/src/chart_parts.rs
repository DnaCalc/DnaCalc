//! The parts of a chart by the names the ribbon's Chart Elements box lists them with.

use calc_skin::{ChartFacts, ChartLines, ChartPart, DataTableFacts};

/// What the box calls the chart as a whole.
pub const AREA: &str = "Chart Area";

/// The parts that the chart has, each with its name: the chart itself, then its parts by name, then its series, each
/// before what belongs to it.
pub fn parts(chart: &ChartFacts) -> Vec<(Option<ChartPart>, String)> {
    let mut parts = vec![ChartPart::PlotArea];
    parts.extend(chart.title.is_some().then_some(ChartPart::Title));
    parts.extend(chart.legend.is_some().then_some(ChartPart::Legend));
    parts.extend(chart.data_table.is_some_and(|table| table != DataTableFacts::None).then_some(ChartPart::DataTable));
    parts.extend(match chart.lines {
        Some(ChartLines::Drop) => Some(ChartPart::DropLines),
        Some(ChartLines::HighLow) => Some(ChartPart::HighLowLines),
        _ => None,
    });
    parts.extend((chart.up_down_bars == Some(true)).then_some(ChartPart::UpDownBars));
    for axis in &chart.axes {
        let id = axis.id;
        parts.push(ChartPart::Axis(id));
        parts.extend(axis.title.is_some().then_some(ChartPart::AxisTitle(id)));
        parts.extend(axis.major_gridlines.then_some(ChartPart::Gridlines { axis: id, minor: false }));
        parts.extend(axis.minor_gridlines.then_some(ChartPart::Gridlines { axis: id, minor: true }));
    }
    let mut named: Vec<_> = parts.into_iter().map(|part| (Some(part), name(chart, Some(part)))).collect();
    named.sort_by(|a, b| a.1.cmp(&b.1));
    named.insert(0, (None, AREA.to_owned()));
    // A series that a filter leaves out has nothing to choose.
    for (at, series) in chart.series.iter().enumerate().filter(|(_, series)| !series.hidden) {
        let at = at as u32;
        let mut own = vec![ChartPart::Series(at)];
        own.extend(series.labels.is_some().then_some(ChartPart::Labels(at)));
        own.extend((series.error_bars.is_some() || series.horizontal_error_bars.is_some()).then_some(ChartPart::ErrorBars(at)));
        own.extend((0..series.trendlines.unwrap_or(0)).map(|line| ChartPart::Trendline { series: at, line }));
        named.extend(own.into_iter().map(|part| (Some(part), name(chart, Some(part)))));
    }
    named
}

/// What the box shows while this part is chosen. None is the chart itself.
pub fn name(chart: &ChartFacts, part: Option<ChartPart>) -> String {
    let series = |at: u32| format!("Series \"{}\"", chart.series.get(at as usize).map_or("", |series| series.name.as_str()));
    let axis = |id: u32| chart.axes.iter().find(|axis| axis.id == id).map_or("Axis", |axis| axis.name.as_str());
    let Some(part) = part else { return AREA.to_owned() };
    match part {
        ChartPart::Title => "Chart Title".into(),
        ChartPart::Legend => "Legend".into(),
        ChartPart::LegendEntry(_) => "Legend Entry".into(),
        ChartPart::PlotArea => "Plot Area".into(),
        ChartPart::DataTable => "Data Table".into(),
        ChartPart::Axis(id) => axis(id).into(),
        ChartPart::AxisTitle(id) => format!("{} Title", axis(id)),
        ChartPart::Gridlines { axis: id, minor } => format!("{} {} Gridlines", axis(id), if minor { "Minor" } else { "Major" }),
        ChartPart::Series(at) => series(at),
        ChartPart::Point { series: at, point } => format!("{} Point {}", series(at), point + 1),
        ChartPart::Labels(at) => format!("{} Data Labels", series(at)),
        ChartPart::Label { series: at, point } => format!("{} Point {} Data Label", series(at), point + 1),
        ChartPart::ErrorBars(at) => format!("{} Error Bars", series(at)),
        ChartPart::Trendline { series: at, line } => format!("{} Trendline {}", series(at), line + 1),
        ChartPart::DropLines => "Drop Lines".into(),
        ChartPart::HighLowLines => "High-Low Lines".into(),
        ChartPart::UpDownBars => "Up/Down Bars".into(),
    }
}

/// The part of that name. Two series can have one name: the first is meant.
pub fn part(chart: &ChartFacts, wanted: &str) -> Result<Option<ChartPart>, String> {
    let wanted = wanted.trim();
    let found = parts(chart).into_iter().find(|(_, name)| name.eq_ignore_ascii_case(wanted));
    found.map(|(part, _)| part).ok_or_else(|| format!("The chart has no part called \"{wanted}\"."))
}

/// The first part that has this name, or whose name ends with it, such as `Gridlines`.
pub fn first(chart: &ChartFacts, wanted: &str) -> Result<Option<ChartPart>, String> {
    let found = parts(chart).into_iter().find(|(_, name)| name.ends_with(wanted));
    found.map(|(part, _)| part).ok_or_else(|| format!("The chart has no {} yet. Add that first.", wanted.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{ChartAxisName, ChartSeriesFacts, LegendPlace};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__a_chart_lists_the_parts_it_has() {
        let axis = |id, name: &str| ChartAxisName { id, name: name.into(), title: None, title_formula: None, format: None, major_gridlines: false, minor_gridlines: false };
        let series = |name: &str| ChartSeriesFacts { name: name.into(), ..Default::default() };
        let chart = ChartFacts {
            title: Some("Sales".into()),
            legend: Some(LegendPlace::Bottom),
            axes: vec![
                axis(1, "Horizontal (Category) Axis"),
                ChartAxisName { title: Some("Rand".into()), major_gridlines: true, ..axis(2, "Vertical (Value) Axis") },
            ],
            series: vec![ChartSeriesFacts { trendlines: Some(2), ..series("Q1") }, ChartSeriesFacts { hidden: true, ..series("Q2") }, series("Q3")],
            ..Default::default()
        };
        let listed = parts(&chart);
        let names: Vec<_> = listed.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, [
            "Chart Area", "Chart Title", "Horizontal (Category) Axis", "Legend", "Plot Area", "Vertical (Value) Axis",
            "Vertical (Value) Axis Major Gridlines", "Vertical (Value) Axis Title", "Series \"Q1\"", "Series \"Q1\" Trendline 1",
            "Series \"Q1\" Trendline 2", "Series \"Q3\"",
        ]);
        for (one, name) in &listed {
            assert_eq!(part(&chart, name), Ok(*one));
        }
        assert_eq!(part(&chart, " series \"q3\" "), Ok(Some(ChartPart::Series(2))));
        assert_eq!(first(&chart, "Gridlines"), Ok(Some(ChartPart::Gridlines { axis: 2, minor: false })));
        assert_eq!(first(&chart, "Data Table").unwrap_err(), "The chart has no data table yet. Add that first.");
        assert_eq!(part(&chart, "Series \"Q2\"").unwrap_err(), "The chart has no part called \"Series \"Q2\"\".");
    }
}
