//! The sparklines in the asked cells, with the ends of their axes worked out and their colors resolved (dc-zjsg.7).

use crate::query::rgb_channels;
use calc_host::value::{CellKey, GridArea};
use calc_host::{HostState, LookColor, SparklineChange};
use calc_skin::{
    EmptyPoints, FormatColor, PaletteColor, Refusal, Sparkline, SparklineEdit, SparklineEnd, SparklineKind, SparklinePoint,
};
use std::collections::BTreeMap;

/// The lowest and highest of the numbers.
fn ends<'a>(values: impl IntoIterator<Item = &'a Option<f64>>) -> Option<(f64, f64)> {
    values.into_iter().flatten().filter(|value| value.is_finite())
        .fold(None, |ends, &value| Some(ends.map_or((value, value), |(low, high): (f64, f64)| (low.min(value), high.max(value)))))
}

fn stated(kind: &Option<String>, manual: &Option<String>) -> SparklineEnd {
    match kind.as_deref() {
        Some("group") => SparklineEnd::Group,
        Some("custom") => manual.as_deref().and_then(|value| value.parse().ok()).filter(|value: &f64| value.is_finite())
            .map_or(SparklineEnd::Each, SparklineEnd::Value),
        _ => SparklineEnd::Each,
    }
}

/// The host's change for one of the page's. Its cell is the active one; the host takes it to each selected group.
pub(crate) fn edit(host: &HostState, cell: CellKey, change: &SparklineEdit) -> Result<SparklineChange, Refusal> {
    let part = |point: SparklinePoint| match point {
        SparklinePoint::Negative => "negative",
        SparklinePoint::Markers => "markers",
        SparklinePoint::High => "high",
        SparklinePoint::Low => "low",
        SparklinePoint::First => "first",
        SparklinePoint::Last => "last",
    }.to_owned();
    let option = |name: &str, value: &str| SparklineChange::Option { cell, name: name.into(), value: value.into() };
    let switch = |name, on: bool| option(name, if on { "on" } else { "off" });
    let end = |name, end: SparklineEnd| match end {
        SparklineEnd::Each => option(name, "individual"),
        SparklineEnd::Group => option(name, "group"),
        SparklineEnd::Value(value) => option(name, &value.to_string()),
    };
    // A reference that names no range is the person's to repair.
    let area = |text: &str| {
        let text = text.trim().trim_start_matches('=').trim();
        let origin = CellKey::new(cell.sheet(), 1, 1).ok();
        match origin.map(|origin| host.resolve_reference_text(origin, text)) {
            Some(calc_host::ReferenceTarget::Area(area)) => Ok(area),
            _ => Err(Refusal::Invalid { reason: "Data source reference is not valid.".into() }),
        }
    };
    Ok(match change.clone() {
        SparklineEdit::Kind(kind) => SparklineChange::Kind { cell, kind: kind_name(kind) },
        SparklineEdit::Show { point, on } => SparklineChange::Show { cell, point: part(point), on },
        SparklineEdit::Color { point, color } => {
            let color = match color {
                FormatColor::Rgb([r, g, b]) => PaletteColor::Rgb(format!("{r:02X}{g:02X}{b:02X}")),
                FormatColor::Theme { index, tint } => PaletteColor::Theme { index, tint },
                FormatColor::Automatic => return Err(Refusal::Invalid { reason: "Choose a color.".into() }),
            };
            SparklineChange::Paint { cell, part: point.map_or_else(|| "series".into(), part), color: crate::palette::style_color(&color)? }
        }
        SparklineEdit::Style(style) => SparklineChange::Style { cell, style },
        SparklineEdit::Weight(points) => option("weight", &points.to_string()),
        SparklineEdit::Axis(on) => switch("axis", on),
        SparklineEdit::RightToLeft(on) => switch("rightToLeft", on),
        SparklineEdit::HiddenData(on) => switch("hidden", on),
        SparklineEdit::Empty(empty) => option("empty", match empty {
            EmptyPoints::Gap => "gap",
            EmptyPoints::Zero => "zero",
            EmptyPoints::Span => "span",
        }),
        SparklineEdit::Lowest(to) => end("min", to),
        SparklineEdit::Highest(to) => end("max", to),
        SparklineEdit::Group => SparklineChange::Group { cell },
        SparklineEdit::Ungroup => SparklineChange::Ungroup { cell },
        SparklineEdit::Clear => SparklineChange::Delete { cell },
        SparklineEdit::ClearGroups => SparklineChange::DeleteGroup { cell },
        SparklineEdit::Data(data) => SparklineChange::Data { cell, data: area(&data)? },
        SparklineEdit::Place { data, cells } => SparklineChange::Place { cell, data: area(&data)?, cells: area(&cells)? },
        SparklineEdit::SwitchRowColumn => SparklineChange::Switch { cell },
        SparklineEdit::Dates(dates) => option("dates", dates.trim().trim_start_matches('=')),
        SparklineEdit::Several(changes) => {
            SparklineChange::Several(changes.iter().map(|change| edit(host, cell, change)).collect::<Result<_, _>>()?)
        }
    })
}

/// The type as the file names it; a line is not named.
pub(crate) fn kind_name(kind: SparklineKind) -> Option<String> {
    match kind {
        SparklineKind::Line => None,
        SparklineKind::Column => Some("column".into()),
        SparklineKind::WinLoss => Some("stacked".into()),
    }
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
                    lowest: stated(&group.min_axis, &group.manual_min),
                    highest: stated(&group.max_axis, &group.manual_max),
                    hidden_data: group.hidden,
                }));
            }
        }
    }
    shown
}

/// Where the sparkline in `cell` and its group take their data.
pub(crate) fn sources(host: &HostState, cell: CellKey) -> Option<calc_skin::SparklineSources> {
    host.sparkline_sources(cell).map(|found| calc_skin::SparklineSources {
        data: found.data,
        group_data: found.group_data,
        cells: found.cells,
        dates: found.dates,
        square: found.square,
    })
}
