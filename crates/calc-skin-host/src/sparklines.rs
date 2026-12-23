//! The sparklines in the asked cells, with the ends of their axes worked out and their colors resolved (dc-zjsg.7).

use crate::query::rgb_channels;
use calc_host::value::{CellKey, GridArea};
use calc_host::{HostState, LookColor};
use calc_skin::{EmptyPoints, Sparkline, SparklineKind};
use std::collections::BTreeMap;

/// The lowest and highest of the numbers.
fn ends<'a>(values: impl IntoIterator<Item = &'a Option<f64>>) -> Option<(f64, f64)> {
    values.into_iter().flatten().filter(|value| value.is_finite())
        .fold(None, |ends, &value| Some(ends.map_or((value, value), |(low, high): (f64, f64)| (low.min(value), high.max(value)))))
}

pub(crate) fn shown(host: &HostState, areas: &[GridArea]) -> BTreeMap<CellKey, Box<Sparkline>> {
    let mut shown = BTreeMap::new();
    let mut sheets: Vec<_> = areas.iter().map(|area| area.sheet()).collect();
    sheets.dedup();
    for sheet in sheets {
        for (group, lines) in host.sparklines_in(sheet, areas) {
            let color = |name: &str| match host.sparkline_colour(group.colour(name)?)? {
                LookColor::Rgb(rgb) => rgb_channels(&rgb),
                LookColor::Indexed(index) => rgb_channels(&host.indexed_color(index)?),
            };
            let apart = |on: bool, name: &str| on.then(|| color(name)).flatten();
            let number = |text: &Option<String>| text.as_deref()?.parse::<f64>().ok().filter(|value| value.is_finite());
            let empty = match group.empty_cells.as_deref() {
                Some("gap") => EmptyPoints::Gap,
                Some("span") => EmptyPoints::Span,
                _ => EmptyPoints::Zero,
            };
            // An empty point that shows as zero counts for the axis.
            let ends_of = |line: &calc_host::SparklineView| ends(&line.values).map(|(low, high)| {
                if empty == EmptyPoints::Zero && line.values.contains(&None) { (low.min(0.), high.max(0.)) } else { (low, high) }
            });
            let whole = lines.iter().filter_map(ends_of).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
            for line in lines {
                let Some((low, high)) = ends_of(&line) else { continue };
                let (group_low, group_high) = whole.unwrap_or((low, high));
                let end = |kind: &Option<String>, manual, group, own| match kind.as_deref() {
                    Some("custom") => number(manual).unwrap_or(own),
                    Some("group") => group,
                    _ => own,
                };
                let positions = ends(&line.dates).map_or_else(Vec::new, |(first, last)| {
                    line.dates.iter().map(|date| date.map(|date| {
                        if last > first { (date - first) / (last - first) } else { 0.5 }
                    })).collect()
                });
                shown.insert(line.cell, Box::new(Sparkline {
                    kind: match group.kind.as_deref() {
                        Some("column") => SparklineKind::Column,
                        Some("stacked") => SparklineKind::WinLoss,
                        _ => SparklineKind::Line,
                    },
                    min: end(&group.min_axis, &group.manual_min, group_low, low),
                    max: end(&group.max_axis, &group.manual_max, group_high, high),
                    values: line.values,
                    positions,
                    empty,
                    weight: number(&group.line_weight).unwrap_or(0.75),
                    right_to_left: group.right_to_left,
                    series: color("colorSeries").unwrap_or_default(),
                    axis: apart(group.axis, "colorAxis"),
                    markers: apart(group.markers, "colorMarkers"),
                    negative: apart(group.negative, "colorNegative"),
                    first: apart(group.first, "colorFirst"),
                    last: apart(group.last, "colorLast"),
                    high: apart(group.high, "colorHigh"),
                    low: apart(group.low, "colorLow"),
                }));
            }
        }
    }
    shown
}
