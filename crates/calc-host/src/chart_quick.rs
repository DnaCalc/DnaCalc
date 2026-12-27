//! Quick Layout: the parts a chart has after each of Excel's ready-made layouts. The list is that of `Chart.ApplyLayout`.

use calc_doc_model::{Chart, ChartAxis};

use crate::automation::chart_layouts::parts_of;
use crate::chart;
use crate::chart_design::{label_places, primary_axis};

fn family(chart: &Chart) -> Option<&'static str> {
    let [plot] = &chart.plots[..] else { return None };
    Some(match plot.kind.as_str() {
        "barChart" | "bar3DChart" if plot.bar_direction.as_deref() == Some("bar") => "bar",
        "barChart" | "bar3DChart" => "column",
        "lineChart" | "line3DChart" => "line",
        "areaChart" | "area3DChart" => "area",
        "pieChart" | "pie3DChart" => "pie",
        "doughnutChart" => "doughnut",
        "scatterChart" => "scatter",
        "radarChart" => "radar",
        _ => return None,
    })
}

/// The numbers of the layouts for this kind of chart.
pub fn layouts_of(chart: &Chart) -> Vec<u8> {
    let Some(family) = family(chart) else { return Vec::new() };
    (1..=12).filter(|number| parts_of(family, i64::from(*number)).is_some()).collect()
}

/// The chart in a layout: what the layout has is put there, the rest goes, and what stays keeps its look. `titled` says
/// whether the chart shows a title now.
pub fn laid_out(held: &Chart, titled: bool, number: u8) -> Result<Chart, String> {
    let family = family(held).ok_or("DNA Calc has no layouts for this kind of chart.")?;
    let parts = parts_of(family, i64::from(number)).ok_or("This kind of chart does not have that layout.")?;
    let has = |part: &str| parts.contains(&part);
    let of = |name: &str| parts.iter().find_map(|part| part.strip_prefix(name)?.strip_prefix(':'));
    let mut made = held.clone();
    // Each part stands where the layout has it, not where someone put it before.
    made.element_place.clear();
    if has("title") {
        if !titled {
            (made.title, made.title_formula, made.auto_title_deleted) = (Some("Chart Title".into()), None, false);
        }
    } else {
        (made.title, made.title_formula, made.auto_title_deleted) = (None, None, true);
    }
    made.legend = of("legend").map(str::to_owned);
    if calc_doc_model::ChartDataTable::offered(&held.plots) {
        made.data_table = has("table").then(|| held.data_table.clone().unwrap_or_else(|| chart::data_table_look(true)));
    }
    // The X axis of a layout is that of the names, wherever it stands.
    let across = if family == "bar" { [true, false] } else { [false, true] };
    for (axis, upright) in ["x", "y"].into_iter().zip(across) {
        if family == "radar" && axis == "x" {
            continue;
        }
        let Some(id) = primary_axis(held, upright).map(|axis| axis.id) else { continue };
        let Some(own) = made.axes.iter_mut().find(|own| own.id == id) else { continue };
        own.deleted = !has(axis);
        if own.deleted {
            continue;
        }
        let has = |end: &str| has(&format!("{axis}{end}"));
        axis_laid_out(own, &has, family);
        if axis == "x" && family == "area" && !has("out") {
            own.major_tick = Some("none".into());
        }
    }
    let plot = &mut made.plots[0];
    let number = |text: &str| text.parse::<i32>().unwrap_or(0);
    if matches!(family, "column" | "bar") {
        if let Some(gap) = of("gap") {
            plot.bar_gap = number(gap).unsigned_abs();
        }
        if let Some(over) = of("over").filter(|_| plot.grouping.as_deref() == Some("clustered")) {
            plot.bar_overlap = number(over);
        }
    }
    if let Some(hole) = of("hole") {
        plot.hole = number(hole) as u8;
    }
    if matches!(family, "line" | "area") {
        (plot.drop_lines, plot.high_low_lines) = (has("drop"), family == "line" && has("hilo"));
    }
    let labels: Option<Vec<&str>> = of("labels").map(|text| text.split(':').collect());
    let places = label_places(&plot.kind, plot.grouping.as_deref());
    let last = plot.series.len().saturating_sub(1);
    let inherited = plot.show_values.is_some() || plot.labels.is_some();
    let kind = plot.kind.clone();
    for (at, series) in plot.series.iter_mut().enumerate() {
        let wanted = labels.as_deref().filter(|labels| labels.get(2) != Some(&"last") || at == last);
        series.show_values = wanted.map(|_| false);
        series.value_labels_source_linked = false;
        series.labels = match wanted {
            None => inherited.then(|| calc_doc_model::ChartLabels { deleted: true, ..Default::default() }),
            Some(wanted) => {
                let mut labels = series.labels.take().filter(|labels| !labels.deleted).unwrap_or_else(|| chart::plain_labels(&kind));
                let shown = wanted.get(1).copied().unwrap_or("v");
                (labels.value, labels.category, labels.percent) = (shown.contains('v'), shown.contains('c'), shown.contains('p'));
                labels.leaders = true;
                let place = match wanted[0] {
                    "2" => "outEnd",
                    "3" => "inEnd",
                    "5" => "bestFit",
                    "-4108" => "ctr",
                    _ => "r",
                };
                labels.position = Some(place.to_owned()).filter(|_| places.contains(&place));
                Some(labels)
            }
        };
    }
    chart::forget_removed(&mut made);
    Ok(made)
}

fn axis_laid_out(axis: &mut ChartAxis, has: &dyn Fn(&str) -> bool, family: &str) {
    if family != "radar" {
        if !has("title") {
            (axis.title, axis.title_formula) = (None, None);
        } else if axis.title.is_none() && axis.title_formula.is_none() {
            axis.title = Some("Axis Title".into());
        }
    }
    for (minor, wanted) in [(false, has("major")), (true, has("minor"))] {
        let lines = if minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
        let drawn = lines.is_some() || !minor && axis.major_gridline_color.is_some();
        if drawn != wanted {
            *lines = wanted.then(|| chart::gridline_look(minor));
            if !minor {
                axis.major_gridline_color = None;
            }
        }
    }
    if has("out") {
        axis.major_tick = Some("out".into());
    }
    if has("plain") {
        (axis.paint.no_line, axis.line_hidden) = (true, true);
    }
}
