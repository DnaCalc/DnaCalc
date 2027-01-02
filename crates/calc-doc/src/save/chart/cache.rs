//! The data caches Excel writes with the references of a session-made chart's series (dc-piw0.9):
//! `c:strCache` for a series name and for text categories, `c:numCache` with `General` for values,
//! filled from the cells at save time (a literal cell's input, a formula cell's supplied value).
use crate::load::address;
use calc_doc_model::value::{CellKey, SheetId};
use calc_doc_model::{AxisLayouts, CachedValue, CellInput, Chart, ChartData, ModelRoot};
use std::collections::BTreeMap;

/// What a save knows of the cells a chart reads.
pub(crate) struct CacheSource<'a> {
    pub model: &'a ModelRoot,
    /// The calculated values the caller supplied for formula cells; without them a formula cell's
    /// point is left out.
    pub values: Option<&'a BTreeMap<CellKey, CachedValue>>,
    /// The numbers among texts that name points, as their cells show them.
    pub shown_names: &'a BTreeMap<CellKey, String>,
}

/// `chart` with the cache of every series reference that names cells of the workbook refreshed.
/// `after` with the values of the cells it reads and `before`, the same chart in the file, did not.
pub(crate) fn refilled(before: &Chart, after: &Chart, source: &CacheSource<'_>) -> Chart {
    let mut chart = filled(after, source);
    for ((plot, plain), old) in chart.plots.iter_mut().zip(&after.plots).zip(&before.plots) {
        for (at, (series, plain)) in plot.series.iter_mut().zip(&plain.series).enumerate() {
            let old = if plot.kind.starts_with("cx:") { old.series.get(at) } else { old.series.iter().find(|old| old.index == plain.index) };
            let Some(old) = old else { continue };
            let mut same = true;
            for (data, plain, old) in [
                (&mut series.name, &plain.name, &old.name),
                (&mut series.categories, &plain.categories, &old.categories),
                (&mut series.values, &plain.values, &old.values),
                (&mut series.bubble_sizes, &plain.bubble_sizes, &old.bubble_sizes),
                (&mut series.label_cells, &plain.label_cells, &old.label_cells),
            ] {
                if plain == old {
                    data.clone_from(plain);
                } else {
                    same = false;
                }
            }
            if same {
                series.outer_levels.clone_from(&plain.outer_levels);
            }
        }
    }
    chart
}

pub(crate) fn filled(chart: &Chart, source: &CacheSource<'_>) -> Chart {
    let mut chart = chart.clone();
    let layouts = chart.plot_visible_only.then(|| source.model.definitions().visible_axis_layouts());
    for plot in &mut chart.plots {
        for series in &mut plot.series {
            for (data, visibility) in [
                (&mut series.name, None),
                (&mut series.categories, layouts.as_ref()),
                (&mut series.values, layouts.as_ref()),
                (&mut series.bubble_sizes, layouts.as_ref()),
                (&mut series.label_cells, layouts.as_ref()),
            ] {
                if let Some(data) = data
                    && let Some(cache) = cache_of(source, data, visibility)
                {
                    data.cache = cache;
                }
            }
            if (plot.kind.starts_with("cx:") || !series.outer_levels.is_empty())
                && let Some(mut levels) = category_levels(source, series, layouts.as_ref())
                && let Some(leaves) = levels.pop()
            {
                series.categories.as_mut().expect("it has levels").cache = leaves;
                levels.reverse();
                series.outer_levels = levels;
            }
        }
    }
    chart
}

/// The most cells of one source that a save reads for its cache.
const LIMIT: u64 = 1 << 18;

/// `chart` as its part has it, with the points that its cells show now, and `None` where the part has those. Excel 16.0.20625
/// writes the cells of the hidden rows into no cache, and numbers the others anew (25 December 2026). A source is left as it
/// is where a value is not known, or where what Excel writes for it is not.
pub(crate) fn current(chart: &Chart, source: &CacheSource<'_>, unknown: &dyn Fn(CellKey) -> bool) -> Option<Chart> {
    let layouts = chart.plot_visible_only.then(|| source.model.definitions().visible_axis_layouts());
    let mut now = chart.clone();
    let mut changed = false;
    for plot in now.plots.iter_mut().filter(|plot| !plot.kind.starts_with("cx:")) {
        for series in &mut plot.series {
            let categories = if series.outer_levels.is_empty() { series.categories.as_mut() } else { None };
            for (data, visibility, counted) in [
                (series.name.as_mut(), None, false),
                (categories, layouts.as_ref(), false),
                (series.values.as_mut(), layouts.as_ref(), true),
                (series.bubble_sizes.as_mut(), layouts.as_ref(), false),
            ] {
                let Some(data) = data else { continue };
                if let Some(cache) = known_points(source, data, visibility, counted, unknown)
                    && !same_points(&data.cache, &cache, data.numeric)
                {
                    data.cache = cache;
                    changed = true;
                }
            }
        }
    }
    changed.then_some(now)
}

fn known_points(
    source: &CacheSource<'_>,
    data: &ChartData,
    layouts: Option<&AxisLayouts>,
    counted: bool,
    unknown: &dyn Fn(CellKey) -> bool,
) -> Option<Vec<Option<String>>> {
    let (sheet, top, left, bottom, right) = reference(source.model, data.formula.as_deref()?)?;
    if u64::from(bottom - top + 1) * u64::from(right - left + 1) > LIMIT {
        return None;
    }
    let mut points = Vec::new();
    for row in top..=bottom {
        for column in left..=right {
            let at = CellKey::new(sheet, row, column).ok()?;
            if !layouts.is_none_or(|layouts| layouts.cell_visible(at)) {
                continue;
            }
            let value = match source.model.cell(at) {
                Some(CellInput::Formula(_)) => Some(source.values?.get(&at)?.clone()),
                Some(CellInput::Number(n)) => Some(CachedValue::Number(*n)),
                Some(CellInput::Text(t)) => Some(CachedValue::Text(t.clone())),
                Some(CellInput::Logical(on)) => Some(CachedValue::Logical(*on)),
                Some(CellInput::Error(e)) => Some(CachedValue::Error(*e)),
                // A cell that a formula beside it fills.
                None => match source.values.and_then(|values| values.get(&at)) {
                    None if unknown(at) => return None,
                    value => value.cloned(),
                },
            };
            points.push(match value {
                None => None,
                Some(CachedValue::Number(n)) if data.numeric => Some(super::super::text::number(n.get())),
                Some(CachedValue::Error(e)) if data.numeric && e == calc_doc_model::value::WorksheetErrorCode::NA => Some(e.excel_spelling().to_owned()),
                // Among numbers a text and any other error count as zero, and TRUE as one.
                Some(CachedValue::Text(_) | CachedValue::Error(_)) if counted => Some("0".to_owned()),
                Some(CachedValue::Logical(on)) if counted => Some(if on { "1" } else { "0" }.to_owned()),
                Some(CachedValue::Text(t)) if !data.numeric => Some(t.text().to_string_lossy()),
                Some(CachedValue::Number(_)) if !data.numeric => Some(source.shown_names.get(&at)?.clone()),
                Some(_) => return None,
            });
        }
    }
    Some(points)
}

/// Whether two caches hold the same points, however the numbers of a `numeric` one are written: among texts `007` is not `7`.
/// A read cache ends at its last point.
fn same_points(old: &[Option<String>], new: &[Option<String>], numeric: bool) -> bool {
    let point = |points: &[Option<String>], at: usize| points.get(at).cloned().flatten();
    (0..old.len().max(new.len())).all(|at| match (point(old, at), point(new, at)) {
        (Some(old), Some(new)) => {
            old == new
                || numeric && matches!((old.trim().parse::<f64>(), new.parse::<f64>()), (Ok(old), Ok(new)) if old == new)
        }
        (old, new) => old == new,
    })
}

/// The names of a hierarchy, a level each, the outermost first: the columns of a categories reference beside values in
/// one column, or its rows over values in one row. `None` where the categories are one line.
fn category_levels(
    source: &CacheSource<'_>,
    series: &calc_doc_model::ChartSeries,
    layouts: Option<&AxisLayouts>,
) -> Option<Vec<Vec<Option<String>>>> {
    let formula = |data: &Option<ChartData>| data.as_ref().and_then(|data| reference(source.model, data.formula.as_deref()?));
    let (sheet, top, left, bottom, right) = formula(&series.categories)?;
    let (_, first, start, last, end) = formula(&series.values)?;
    if top == bottom || left == right {
        return None;
    }
    let read = |cells: &mut dyn Iterator<Item = (u32, u32)>| {
        cells
            .filter_map(|(row, column)| CellKey::new(sheet, row, column).ok())
            .filter(|at| layouts.is_none_or(|layouts| layouts.cell_visible(*at)))
            .map(|at| point(source, at, false))
            .collect::<Vec<_>>()
    };
    if start == end && last - first == bottom - top {
        Some((left..=right).map(|column| read(&mut (top..=bottom).map(|row| (row, column)))).collect())
    } else if first == last && end - start == right - left {
        Some((top..=bottom).map(|row| read(&mut (left..=right).map(|column| (row, column)))).collect())
    } else {
        None
    }
}

fn cache_of(
    source: &CacheSource<'_>,
    data: &ChartData,
    layouts: Option<&AxisLayouts>,
) -> Option<Vec<Option<String>>> {
    let (sheet, top, left, bottom, right) = reference(source.model, data.formula.as_deref()?)?;
    let mut points = Vec::new();
    for row in top..=bottom {
        for column in left..=right {
            let at = CellKey::new(sheet, row, column).ok()?;
            if layouts.is_none_or(|layouts| layouts.cell_visible(at)) {
                points.push(point(source, at, data.numeric));
            }
        }
    }
    Some(points)
}

/// The sheet and corners of a series reference such as `Sheet1!$B$2:$B$4` or `'My Sheet'!$A$1`.
pub(crate) fn reference(model: &ModelRoot, text: &str) -> Option<(SheetId, u32, u32, u32, u32)> {
    let (sheet, cells) = text.trim_start_matches('=').rsplit_once('!')?;
    let sheet = match sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        Some(quoted) => quoted.replace("''", "'"),
        None => sheet.to_owned(),
    };
    let id = model
        .sheets()
        .iter()
        .find(|s| {
            calc_doc_model::value::workbook_names_equal(&s.name().text().to_string_lossy(), &sheet)
        })?
        .id();
    let (top, left, bottom, right) = address::area(&cells.replace('$', ""))?;
    Some((id, top, left, bottom, right))
}

/// One point of a cache: what the cell shows as text, or as a number for a numeric reference
/// (a text cell is no number, so it leaves no point).
fn point(source: &CacheSource<'_>, at: CellKey, numeric: bool) -> Option<String> {
    let value = match source.model.cell(at) {
        // Without an entry of its own a formula elsewhere may have filled it.
        Some(CellInput::Formula(_)) | None => source.values?.get(&at)?.clone(),
        Some(CellInput::Number(n)) => CachedValue::Number(*n),
        Some(CellInput::Text(t)) => CachedValue::Text(t.clone()),
        Some(CellInput::Logical(b)) => CachedValue::Logical(*b),
        Some(CellInput::Error(e)) => CachedValue::Error(*e),
    };
    match value {
        CachedValue::Number(_) if !numeric && source.shown_names.contains_key(&at) => source.shown_names.get(&at).cloned(),
        CachedValue::Number(n) => Some(super::super::text::number(n.get())),
        CachedValue::Text(t) if !numeric => Some(t.text().to_string_lossy()),
        CachedValue::Logical(b) if !numeric => Some(if b { "TRUE" } else { "FALSE" }.to_owned()),
        CachedValue::Error(e) if !numeric => Some(e.excel_spelling().to_owned()),
        _ => None,
    }
}
