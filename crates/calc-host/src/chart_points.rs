//! The points of a chart that have a look of their own, when rows or columns are hidden or shown. Their numbers count only
//! the points that show, and a look stays with its cell: March keeps its color when February's row is hidden or filtered
//! out (Excel 16.0.20625, 25 December 2026).
use crate::{CellEdit, HostState};
use calc_doc_model::value::CellKey;
use calc_doc_model::{AxisLayouts, ChartSeries, ModelRoot, MovedPoint};

fn looked(series: &ChartSeries) -> bool {
    !series.points.is_empty()
        || !series.point_markers.is_empty()
        || !series.moved_points.is_empty()
        || series.exploded.iter().any(|(at, _)| at.is_some())
        || series.labels.as_ref().is_some_and(|labels| !labels.points.is_empty())
}

/// Whether `edits` can hide or show a point beside one with a look of its own.
pub(crate) fn may_move(host: &HostState, edits: &[CellEdit]) -> bool {
    edits.iter().any(|edit| {
        matches!(
            edit,
            CellEdit::AxisFormat(_) | CellEdit::Tables(_) | CellEdit::AutoFilter { .. } | CellEdit::Charts { .. } | CellEdit::RowsHiddenByDefault { .. }
        )
    }) && host.model().definitions().all_charts().flat_map(|(_, charts)| charts).flat_map(|chart| &chart.plots).flat_map(|plot| &plot.series).any(looked)
}

/// The charts whose points have other numbers once `after` is the workbook.
pub(crate) fn follow_visibility(host: &HostState, after: &ModelRoot) -> Vec<CellEdit> {
    let (was, now) = (host.model().definitions().visible_axis_layouts(), after.definitions().visible_axis_layouts());
    let mut edits = Vec::new();
    for (sheet, charts) in after.definitions().all_charts() {
        let Ok(origin) = CellKey::new(sheet, 1, 1) else { continue };
        let before = host.model().definitions().charts(sheet);
        let mut charts = charts.to_vec();
        let mut changed = false;
        for chart in &mut charts {
            let Some(old) = before.iter().find(|old| old.part == chart.part) else { continue };
            if was == now && old.plot_visible_only == chart.plot_visible_only {
                continue;
            }
            let read = host.current_chart(sheet, chart).into_owned();
            let layouts = [(&was, old.plot_visible_only), (&now, chart.plot_visible_only)]
                .map(|(layouts, only)| only.then_some(layouts));
            for (plot, read) in chart.plots.iter_mut().zip(&read.plots) {
                for (series, read) in plot.series.iter_mut().zip(&read.series).filter(|(series, _)| looked(series)) {
                    let Some(formula) = read.values.as_ref().and_then(|data| data.formula.as_deref()) else { continue };
                    let [old, new] = layouts.map(|layouts| visible_places(host, formula, origin, layouts));
                    if old != new {
                        renumber(series, &old, &new);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            edits.push(CellEdit::Charts { sheet, charts });
        }
    }
    edits
}

/// The places of the cells that show, among all cells that a series reads.
fn visible_places(host: &HostState, formula: &str, origin: CellKey, layouts: Option<&AxisLayouts>) -> Vec<u32> {
    let areas = host.chart_areas(formula, origin);
    if areas.iter().map(|area| area.cell_count()).sum::<u64>() > crate::validation::CHART_LIMIT {
        return Vec::new();
    }
    let cells = areas.iter().flat_map(|area| {
        (area.first().row()..=area.last().row()).flat_map(move |row| {
            (area.first().column()..=area.last().column()).filter_map(move |column| CellKey::new(area.sheet(), row, column).ok())
        })
    });
    (0..).zip(cells).filter(|(_, at)| layouts.is_none_or(|layouts| layouts.cell_visible(*at))).map(|(place, _)| place).collect()
}

/// Gives the points of `series` the numbers they have when the cells at `new` show instead of those at `old`.
fn renumber(series: &mut ChartSeries, old: &[u32], new: &[u32]) {
    let shown = |place: u32| new.binary_search(&place).ok().map(|at| at as u32);
    let first = series.moved_points.is_empty();
    let mut numbers: Vec<u32> = series.points.iter().map(|(at, _)| *at).collect();
    numbers.extend(series.point_markers.iter().map(|(at, _)| *at));
    numbers.extend(series.exploded.iter().filter_map(|(at, _)| *at));
    numbers.extend(series.labels.iter().flat_map(|labels| &labels.points).map(|(at, _)| *at));
    numbers.sort_unstable();
    numbers.dedup();
    let points = std::mem::take(&mut series.points);
    let exploded = std::mem::take(&mut series.exploded);
    let markers = std::mem::take(&mut series.point_markers);
    let labels = series.labels.as_mut().map(|labels| std::mem::take(&mut labels.points)).unwrap_or_default();
    let mut moved: Vec<MovedPoint> = std::mem::take(&mut series.moved_points);
    for number in numbers {
        // A look past the last cell stays with its number.
        let Some(place) = old.get(number as usize).copied() else { continue };
        if !moved.iter().any(|point| point.shown == Some(number)) {
            // One that got its look after the first change has none in the file.
            moved.push(MovedPoint { stored: first.then_some(number), place, shown: Some(number), ..MovedPoint::default() });
        }
    }
    for point in &mut moved {
        if let Some(number) = point.shown {
            point.paint = points.iter().find(|(at, _)| *at == number).map(|(_, paint)| paint.clone());
            point.exploded = exploded.iter().find(|(at, _)| *at == Some(number)).map(|(_, percent)| *percent);
            point.marker = markers.iter().find(|(at, _)| *at == number).map(|(_, marker)| marker.clone());
            point.label = labels.iter().find(|(at, _)| *at == number).map(|(_, label)| Box::new(label.clone()));
        }
        point.shown = shown(point.place);
    }
    let past = |number: u32| number as usize >= old.len();
    series.exploded = exploded.into_iter().filter(|(at, _)| at.is_none_or(past)).collect();
    series.points = points.into_iter().filter(|(at, _)| past(*at)).collect();
    series.point_markers = markers.into_iter().filter(|(at, _)| past(*at)).collect();
    let mut shown_labels: Vec<_> = labels.into_iter().filter(|(at, _)| past(*at)).collect();
    for point in &mut moved {
        let Some(number) = point.shown else { continue };
        series.points.extend(point.paint.take().map(|paint| (number, paint)));
        series.exploded.extend(point.exploded.take().map(|percent| (Some(number), percent)));
        series.point_markers.extend(point.marker.take().map(|marker| (number, marker)));
        shown_labels.extend(point.label.take().map(|label| (number, *label)));
    }
    series.points.sort_by_key(|(at, _)| *at);
    series.exploded.sort_by_key(|(at, _)| *at);
    series.point_markers.sort_by_key(|(at, _)| *at);
    shown_labels.sort_by_key(|(at, _)| *at);
    if let Some(labels) = &mut series.labels {
        labels.points = shown_labels;
    }
    series.moved_points = moved;
}
