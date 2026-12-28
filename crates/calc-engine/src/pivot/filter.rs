//! The label, date, value and Top 10 filters of row and column fields. Excel 16.0.20625 (28 workbooks of 23 December 2026,
//! dc-2y7n7): every total counts only what is shown. The label and date filters choose first. A value filter then judges the
//! items under each outer item by themselves, by the totals of the records that are left.
//!
//! A filtered table is therefore the plain layout of the records that pass, with the items named by their places in
//! the full list.
use super::*;
use crate::text_match;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

fn axis_fields(fields: &[i32]) -> impl Iterator<Item = usize> + '_ {
    fields
        .iter()
        .filter_map(|&field| usize::try_from(field).ok())
}

/// The filters at work. That of a field off the table waits until the field comes back to an axis (Excel, dc-2y7n7).
fn active(table: &PivotTable) -> impl Iterator<Item = &PivotFilter> {
    table.filters.iter().filter(|filter| {
        axis_fields(&table.row_fields)
            .chain(axis_fields(&table.column_fields))
            .any(|field| field == filter.field as usize)
    })
}

/// The layout of `table`, with its filters.
pub(super) fn layout(table: &PivotTable, cache: &PivotCache) -> Result<PivotLayout, PivotIssue> {
    // Choices that contradict each other leave the line and the column of grand totals (Excel 16.0.20729, dc-p1ef1.17).
    if slicers::leave_nothing(table, cache)? {
        let mut empty = without_rows(table, render::layout(&slicers::unfiltered(table), cache)?)?;
        if axis_fields(&table.column_fields).next().is_some() {
            empty = without_columns(table, empty)?;
        }
        slicers::refilter(table, &mut empty.table);
        return Ok(empty);
    }
    if table.filters.is_empty() {
        return render::layout(table, cache);
    }
    let bad = |why: &str| refusal(&table.part, why);
    let mut plain = table.clone();
    plain.filters.clear();
    if active(table).next().is_none() {
        let mut layout = render::layout(&plain, cache)?;
        layout.table.filters = table.filters.clone();
        return Ok(layout);
    }
    if records::show_all_mode(&plain) || records::show_all_rows_mode(&plain) {
        return Err(bad(
            "Filtering a field that shows its items without data is not modelled",
        ));
    }
    let folded = one_spelling(table, cache);
    let cache = folded.as_ref().unwrap_or(cache);
    let full = render::layout(&plain, cache)?;
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| bad("No explicit source refresh has run"))?;
    // A field that has just come onto its axis has its items from this layout.
    let mut listed = table.clone();
    listed.fields.clone_from(&full.table.fields);
    let Passed { marks, emptied } = pass(&listed, cache, snapshot)?;
    let on = |fields: &[i32], field: u32| axis_fields(fields).any(|on| on == field as usize);
    let by_labels = matches!(emptied, Some(Emptied::Labels));
    let (base, rows, columns) = match emptied {
        None => return left(table, cache, &plain, &full, &marks),
        // A label or date filter that leaves nothing takes the items of both axes away.
        Some(Emptied::Labels) => (
            full,
            true,
            axis_fields(&table.column_fields).next().is_some(),
        ),
        // A value filter takes away those of its own axis.
        Some(Emptied::Values { field, before }) => {
            let base = left(table, cache, &plain, &full, &before)?;
            (
                base,
                on(&table.row_fields, field),
                on(&table.column_fields, field),
            )
        }
    };
    let mut empty = base;
    if rows {
        empty = without_rows(table, empty)?;
    }
    if columns {
        empty = without_columns(table, empty)?;
    }
    // The share of the grand total is then one of nothing, but not after a value filter (Excel 16.0.20729, every-layout.tsv).
    if by_labels
        && let [data] = table.data_fields.as_slice()
        && data
            .attributes
            .get("showDataAs")
            .is_some_and(|show| show == "percentOfTotal")
    {
        empty.cells.insert(
            empty.table.area.last(),
            CalcValue::error(calc_value::WorksheetErrorCode::Div0),
        );
    }
    empty.table.filters = table.filters.clone();
    Ok(empty)
}

/// The items of `field` that are one text in several spellings, each with the one of the first record.
pub(super) fn first_spellings(cache: &PivotCache, field: usize) -> BTreeMap<u32, u32> {
    let mut first = BTreeMap::new();
    let (Some(snapshot), Some(source)) = (
        cache.snapshot.as_deref(),
        cache
            .fields
            .get(field)
            .filter(|source| source.group.is_none()),
    ) else {
        return first;
    };
    let mut texts: Vec<_> = (0..)
        .zip(&source.items)
        .filter(|(_, item)| matches!(item, PivotItem::Text(_)))
        .collect();
    texts.sort_by(|a, b| records::compare(a.1, b.1).unwrap_or(Ordering::Equal));
    let same = texts
        .chunk_by(|a, b| records::compare(a.1, b.1) == Some(Ordering::Equal))
        .filter(|same| same.len() > 1);
    // The spellings by their group, until the records say which one is first.
    let groups: BTreeMap<u32, usize> = same
        .enumerate()
        .flat_map(|(group, same)| same.iter().map(move |(item, _)| (*item, group)))
        .collect();
    if groups.is_empty() {
        return first;
    }
    let mut of_group = BTreeMap::new();
    for record in &snapshot.records {
        if let Some(PivotItem::Index(item)) = record.get(field)
            && let Some(group) = groups.get(item)
        {
            of_group.entry(*group).or_insert(*item);
        }
    }
    first.extend(
        groups
            .iter()
            .filter_map(|(item, group)| Some((*item, *of_group.get(group)?))),
    );
    first
}

/// The cache with one spelling of each text on the axes of `table`, that of the first record, as the table shows them: "abc"
/// and "ABC" are one item. `None` when it has no text in two spellings.
pub(super) fn one_spelling(table: &PivotTable, cache: &PivotCache) -> Option<PivotCache> {
    let snapshot = cache.snapshot.as_deref()?;
    let spellings: BTreeMap<usize, BTreeMap<u32, u32>> = axis_fields(&table.row_fields)
        .chain(axis_fields(&table.column_fields))
        .map(|field| (field, first_spellings(cache, field)))
        .filter(|(_, spellings)| !spellings.is_empty())
        .collect();
    if spellings.is_empty() {
        return None;
    }
    let mut snapshot = snapshot.clone();
    for record in &mut snapshot.records {
        for (field, spellings) in &spellings {
            if let PivotItem::Index(item) = &mut record[*field] {
                *item = spellings.get(item).copied().unwrap_or(*item);
            }
        }
    }
    Some(PivotCache {
        snapshot: Some(Arc::new(snapshot)),
        ..cache.clone()
    })
}

/// The layout of the records with a mark. `plain` is the table without its filters and `full` its layout.
fn left(
    table: &PivotTable,
    cache: &PivotCache,
    plain: &PivotTable,
    full: &PivotLayout,
    marks: &[bool],
) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let mut plain = plain.clone();
    let mut kept = cache.clone();
    let mut left = cache
        .snapshot
        .as_deref()
        .cloned()
        .ok_or_else(|| bad("No explicit source refresh has run"))?;
    let mut marks = marks.iter();
    left.records.retain(|_| marks.next() == Some(&true));
    for field in axis_fields(&table.row_fields).chain(axis_fields(&table.column_fields)) {
        let present = left
            .records
            .iter()
            .map(|record| records::axis_value(cache, record, field).map(|(_, shared)| shared))
            .collect::<Result<BTreeSet<_>, _>>()?;
        plain.fields[field].items.retain(|item| {
            item.kind != "data" || item.index.is_some_and(|index| present.contains(&index))
        });
        kept.fields[field].unused_items.clear();
    }
    // The item that a value is compared with has another place among those that are left.
    plain.data_fields.clone_from(&full.table.data_fields);
    render::keep_bases(&full.table, &mut plain);
    kept.snapshot = Some(Arc::new(left));
    let mut filtered = render::layout(&plain, &kept)?;

    let place = |field: usize, index: u32| {
        let shared = filtered.table.fields[field]
            .items
            .get(index as usize)?
            .index;
        let place = full.table.fields[field]
            .items
            .iter()
            .position(|item| item.kind == "data" && item.index == shared)?;
        u32::try_from(place).ok()
    };
    let renamed = |fields: &[i32], items: &[PivotAxisItem]| {
        items
            .iter()
            .cloned()
            .map(|mut item| {
                if !matches!(item.kind.as_str(), "grand" | "blank") {
                    for (level, index) in (item.repeat as usize..).zip(&mut item.indexes) {
                        if let Some(field) = fields
                            .get(level)
                            .and_then(|&field| usize::try_from(field).ok())
                        {
                            *index = place(field, *index)
                                .ok_or_else(|| bad("A filtered item is missing from its field"))?;
                        }
                    }
                }
                Ok(item)
            })
            .collect::<Result<Vec<_>, PivotIssue>>()
    };
    let rows = renamed(&table.row_fields, &filtered.table.row_items)?;
    let columns = renamed(&table.column_fields, &filtered.table.col_items)?;
    filtered.table.row_items = rows;
    filtered.table.col_items = columns;
    filtered.table.fields = full.table.fields.clone();
    filtered.table.data_fields = full.table.data_fields.clone();
    filtered.table.filters = table.filters.clone();
    Ok(filtered)
}

/// The line of grand totals alone under the headers, its cells empty but for the label.
fn without_rows(table: &PivotTable, full: PivotLayout) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let PivotLayout {
        table: mut next,
        mut cells,
        mut number_formats,
    } = full;
    let grand = next
        .row_items
        .iter()
        .filter(|item| item.kind == "grand")
        .count();
    if grand != 1
        || next
            .row_items
            .last()
            .is_none_or(|item| item.kind != "grand")
    {
        return Err(bad(
            "No item passes the filter, and what Excel shows then is not known for this layout",
        ));
    }
    let (first, last) = (next.area.first(), next.area.last());
    let (header, labels) = headers(&next)?;
    let total = first.row() + header;
    let at = |row: u32, column: u32| {
        CellKey::new(first.sheet(), row, column).map_err(|_| bad("Pivot output exceeds worksheet"))
    };
    for column in first.column()..=last.column() {
        let (from, to) = (at(last.row(), column)?, at(total, column)?);
        let label = cells
            .get(&from)
            .filter(|_| column < first.column() + labels)
            .cloned();
        cells.insert(to, label.unwrap_or_else(CalcValue::empty));
        match number_formats.get(&from).copied() {
            Some(format) => number_formats.insert(to, format),
            None => number_formats.remove(&to),
        };
    }
    cells.retain(|at, _| at.row() <= total);
    number_formats.retain(|at, _| at.row() <= total);
    next.area = GridArea::new(first, at(total, last.column())?)
        .map_err(|_| bad("Invalid pivot output area"))?;
    next.row_items.retain(|item| item.kind == "grand");
    Ok(PivotLayout {
        table: next,
        cells,
        number_formats,
    })
}

/// The columns of grand totals alone beside the row labels, empty under their headers.
fn without_columns(table: &PivotTable, full: PivotLayout) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let PivotLayout {
        table: mut next,
        cells,
        number_formats,
    } = full;
    let grand = next
        .col_items
        .iter()
        .filter(|item| item.kind == "grand")
        .count() as u32;
    if grand == 0
        || next
            .col_items
            .iter()
            .rev()
            .take(grand as usize)
            .any(|item| item.kind != "grand")
    {
        return Err(bad(
            "No item passes the filter, and what Excel shows then is not known for this layout",
        ));
    }
    let (first, last) = (next.area.first(), next.area.last());
    let (header, labels) = headers(&next)?;
    let (body, data, totals) = (
        first.row() + header,
        first.column() + labels,
        last.column() + 1 - grand,
    );
    let at = |row: u32, column: u32| {
        CellKey::new(first.sheet(), row, column).map_err(|_| bad("Pivot output exceeds worksheet"))
    };
    // The top line, with the caption of the column fields, stays as it is.
    let place = |key: CellKey| match key.column() {
        column if column < data || key.row() == first.row() && column < data + grand => Some(key),
        column if column >= totals && key.row() > first.row() => {
            at(key.row(), data + column - totals).ok()
        }
        _ => None,
    };
    let cells = cells
        .into_iter()
        .filter_map(|(key, value)| {
            let empty = key.row() >= body && key.column() >= data;
            Some((place(key)?, if empty { CalcValue::empty() } else { value }))
        })
        .collect();
    let number_formats = number_formats
        .into_iter()
        .filter_map(|(key, format)| Some((place(key)?, format)))
        .collect();
    next.area = GridArea::new(first, at(last.row(), data + grand - 1)?)
        .map_err(|_| bad("Invalid pivot output area"))?;
    next.col_items.retain(|item| item.kind == "grand");
    Ok(PivotLayout {
        table: next,
        cells,
        number_formats,
    })
}

/// How many lines and columns of a layout are headers.
fn headers(table: &PivotTable) -> Result<(u32, u32), PivotIssue> {
    let count = |name: &str| {
        table
            .location
            .get(name)
            .and_then(|count| count.parse::<u32>().ok())
    };
    count("firstDataRow")
        .zip(count("firstDataCol"))
        .ok_or_else(|| refusal(&table.part, "The PivotTable has no header"))
}

/// The filter after which nothing was left.
enum Emptied {
    Labels,
    Values { field: u32, before: Vec<bool> },
}

struct Passed {
    marks: Vec<bool>,
    emptied: Option<Emptied>,
}

/// Which records the filters of `table` let through. A record of an item that is hidden by hand does not pass.
pub(super) fn passing(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<Vec<bool>, PivotIssue> {
    if !cache.calculated_items.is_empty() && active(table).next().is_some() {
        return Err(refusal(
            &table.part,
            "The rows behind a value of a filtered PivotTable with calculated items are not modelled",
        ));
    }
    pass(table, cache, snapshot).map(|passed| passed.marks)
}

fn pass(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<Passed, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let mut passing = vec![true; snapshot.records.len()];
    if active(table).next().is_none() {
        return Ok(Passed {
            marks: passing,
            emptied: None,
        });
    }
    let axes: Vec<usize> = axis_fields(&table.row_fields)
        .chain(axis_fields(&table.column_fields))
        .collect();
    let mut refused = BTreeSet::new();
    for &field in &axes {
        let labels: Vec<_> = active(table)
            .filter(|filter| filter.field as usize == field)
            .map(|filter| &filter.kind)
            .filter(|kind| kind.by_item())
            .collect();
        let saved = table
            .fields
            .get(field)
            .ok_or_else(|| bad("Invalid axis field"))?;
        for (position, item) in saved
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == "data")
        {
            let index = item.index.ok_or_else(|| bad("Invalid pivot item"))?;
            let mut shown = !item.hidden;
            for kind in &labels {
                shown = shown
                    && match kind {
                        PivotFilterKind::Label(condition) => {
                            label_passes(table, cache, field, position, condition)?
                        }
                        _ => date_passes(cache, field, index, kind).map_err(bad)?,
                    };
            }
            if !shown {
                refused.insert((field, index));
            }
        }
    }
    for (record, passes) in snapshot.records.iter().zip(&mut passing) {
        for &field in &axes {
            *passes &= !refused.contains(&(field, records::axis_value(cache, record, field)?.1));
        }
    }
    let nothing = |passing: &[bool]| -> Result<bool, PivotIssue> {
        for (record, _) in snapshot
            .records
            .iter()
            .zip(passing)
            .filter(|(_, passes)| **passes)
        {
            if page_allows(table, cache, record)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if nothing(&passing)? {
        return Ok(Passed {
            marks: passing,
            emptied: Some(Emptied::Labels),
        });
    }
    // The value filters run in the order they were set, which is their order in the file. A later one counts only what
    // the earlier ones left, and an earlier one is not asked again.
    for filter in active(table).filter(|filter| !filter.kind.by_item()) {
        let before = passing.clone();
        by_total(table, cache, snapshot, filter, &mut passing)?;
        if nothing(&passing)? {
            return Ok(Passed {
                marks: passing,
                emptied: Some(Emptied::Values {
                    field: filter.field,
                    before,
                }),
            });
        }
    }
    Ok(Passed {
        marks: passing,
        emptied: None,
    })
}

/// Whether the item `index` of a field that is not grouped passes a date filter.
fn date_passes(
    cache: &PivotCache,
    field: usize,
    index: u32,
    kind: &PivotFilterKind,
) -> Result<bool, &'static str> {
    let source = cache
        .fields
        .get(field)
        .filter(|field| !field.is_grouped())
        .ok_or("A date filter of a grouped field is not modelled")?;
    match source.items.get(index as usize) {
        Some(PivotItem::Missing | PivotItem::Text(_)) => date_fits(None, kind),
        item => item
            .and_then(PivotItem::date_serial)
            .ok_or("A date filter of items that are no dates is not modelled")
            .and_then(|serial| date_fits(Some(serial), kind)),
    }
}

/// Whether an item with this date passes the date filter `kind`; `None` for a blank or a text, which has no date.
///
/// Excel 16.0.20625 compares with serial numbers, or with whole days where the filter says so. No test keeps an item
/// without a date, Does Not Equal and Not Between neither (23 December 2026, dc-2y7n7).
fn date_fits(serial: Option<f64>, kind: &PivotFilterKind) -> Result<bool, &'static str> {
    let number = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .ok_or("Invalid date-filter day")
    };
    match kind {
        PivotFilterKind::Date(condition) => {
            let low = number(&condition.operand)?;
            let high = condition
                .upper
                .as_deref()
                .map(number)
                .transpose()?
                .unwrap_or(low);
            let Some(serial) = serial else {
                return Ok(false);
            };
            let day = |serial: f64| {
                if condition.whole_days {
                    serial.floor()
                } else {
                    serial
                }
            };
            let (serial, low, high) = (day(serial), day(low), day(high));
            compared(condition.test, serial, low, high).ok_or("This date filter is not modelled")
        }
        PivotFilterKind::Period { period, days } => {
            let Some(serial) = serial else {
                return Ok(false);
            };
            if let Some((first, last)) = calc_doc_model::pivot::period_months(period) {
                let (_, month, _) = calc_doc_model::pivot::date_of(serial.floor() as i64);
                return Ok((first..=last).contains(&month));
            }
            let (first, end) = days.ok_or("The days of this date filter are not known")?;
            Ok((first as f64..end as f64).contains(&serial))
        }
        _ => Err("This date filter is not modelled"),
    }
}

/// Whether `score` passes a test of numbers; `None` for a test of texts.
fn compared(test: PivotTest, score: f64, low: f64, high: f64) -> Option<bool> {
    Some(match test {
        PivotTest::Equal => score == low,
        PivotTest::NotEqual => score != low,
        PivotTest::Greater => score > low,
        PivotTest::GreaterOrEqual => score >= low,
        PivotTest::Less => score < low,
        PivotTest::LessOrEqual => score <= low,
        PivotTest::Between => score >= low && score <= high,
        PivotTest::NotBetween => score < low || score > high,
        _ => return None,
    })
}

fn label_passes(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
    position: usize,
    condition: &PivotCondition,
) -> Result<bool, PivotIssue> {
    let label = render::item_label(table, cache, field, position)?;
    let number = render::item_number(table, cache, field, position);
    label_fits(&label, number, condition).map_err(|why| refusal(&table.part, why))
}

/// Whether an item with this label, which stands for `number` where it is one, passes `condition`.
///
/// A limit that reads as a number is compared with numbers alone, so text and "(blank)" are neither above nor below
/// it; any other limit is compared with every label as text (Excel 16.0.20625, after a workbook is opened and the
/// table refreshed, dc-2y7n7).
fn label_fits(
    label: &str,
    number: Option<f64>,
    condition: &PivotCondition,
) -> Result<bool, &'static str> {
    let is = |pattern: String| text_match::matches(label, &pattern, false, true, true);
    let operand = &condition.operand;
    let order = |limit: &str| match limit.trim().parse::<f64>() {
        Ok(limit) if limit.is_finite() => Ok(number.and_then(|number| number.partial_cmp(&limit))),
        _ => compare(
            &PivotItem::Text(label.to_owned()),
            &PivotItem::Text(limit.to_owned()),
        )
        .map(Some)
        .ok_or("The shared comparator cannot order this pivot label"),
    };
    let fits = |limit: &str, test: fn(Ordering) -> bool| {
        Ok::<_, &'static str>(order(limit)?.is_some_and(test))
    };
    let between = || -> Result<bool, &'static str> {
        let upper = condition
            .upper
            .as_deref()
            .ok_or("The label filter has no upper end")?;
        Ok(fits(operand, Ordering::is_ge)? && fits(upper, Ordering::is_le)?)
    };
    Ok(match condition.test {
        PivotTest::Equal => is(operand.clone()),
        PivotTest::NotEqual => !is(operand.clone()),
        PivotTest::Begins => is(format!("{operand}*")),
        PivotTest::NotBegins => !is(format!("{operand}*")),
        PivotTest::Ends => is(format!("*{operand}")),
        PivotTest::NotEnds => !is(format!("*{operand}")),
        PivotTest::Contains => is(format!("*{operand}*")),
        PivotTest::NotContains => !is(format!("*{operand}*")),
        PivotTest::Greater => fits(operand, Ordering::is_gt)?,
        PivotTest::GreaterOrEqual => fits(operand, Ordering::is_ge)?,
        PivotTest::Less => fits(operand, Ordering::is_lt)?,
        PivotTest::LessOrEqual => fits(operand, Ordering::is_le)?,
        PivotTest::Between => between()?,
        PivotTest::NotBetween => !between()?,
    })
}

fn by_total(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
    filter: &PivotFilter,
    passing: &mut [bool],
) -> Result<(), PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let data = filter
        .measure
        .and_then(|measure| table.data_fields.get(measure as usize))
        .ok_or_else(|| bad("Invalid value-filter measure"))?;
    let field = filter.field as usize;
    let axis = if axis_fields(&table.row_fields).any(|on| on == field) {
        &table.row_fields
    } else {
        &table.column_fields
    };
    let outer: Vec<usize> = axis_fields(axis).take_while(|&on| on != field).collect();
    let place = |record: &[PivotItem]| -> Result<(Vec<u32>, u32), PivotIssue> {
        let above = outer
            .iter()
            .map(|&on| records::axis_value(cache, record, on).map(|(_, shared)| shared))
            .collect::<Result<_, _>>()?;
        Ok((above, records::axis_value(cache, record, field)?.1))
    };
    let mut groups = BTreeMap::<Vec<u32>, BTreeMap<u32, Total>>::new();
    let mut calculated = formula::Sums::of(table, cache, data.field as usize)?;
    for (record, _) in snapshot
        .records
        .iter()
        .zip(&*passing)
        .filter(|(_, passes)| **passes)
    {
        if page_allows(table, cache, record)? {
            let (above, item) = place(record)?;
            let total = groups
                .entry(above.clone())
                .or_default()
                .entry(item)
                .or_default();
            match &mut calculated {
                Some(sums) => sums.add((above, item), cache, record)?,
                None => total.push(resolve(cache, record, data.field as usize)?)?,
            }
        }
    }
    if let Some(sums) = calculated {
        for (above, totals) in &mut groups {
            for (item, total) in totals {
                *total = sums.total(&(above.clone(), *item), cache, &snapshot.numeric)?;
            }
        }
    }
    let mut kept = BTreeSet::new();
    // Among equal totals the order of the field's item list decides.
    let places: BTreeMap<u32, usize> = table.fields[field]
        .items
        .iter()
        .enumerate()
        .filter_map(|(place, item)| Some((item.index?, place)))
        .collect();
    for (above, totals) in groups {
        let mut totals: Vec<_> = totals.into_iter().collect();
        totals.sort_by_key(|(item, _)| places.get(item).copied().unwrap_or(usize::MAX));
        let scores = totals
            .into_iter()
            .map(
                |(item, total)| match total.result(&data.subtotal).core_ref() {
                    calc_value::CoreRef::Number(number) if number.is_finite() => Ok((item, number)),
                    _ => Err(bad("A nonnumeric value-filter total is not modelled")),
                },
            )
            .collect::<Result<Vec<_>, _>>()?;
        for item in chosen(scores, &filter.kind).map_err(bad)? {
            kept.insert((above.clone(), item));
        }
    }
    for (record, passes) in snapshot
        .records
        .iter()
        .zip(passing)
        .filter(|(_, passes)| **passes)
    {
        *passes = kept.contains(&place(record)?);
    }
    Ok(())
}

/// The items of one outer item that a value or Top 10 filter keeps.
fn chosen(mut scores: Vec<(u32, f64)>, kind: &PivotFilterKind) -> Result<Vec<u32>, &'static str> {
    let number = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .ok_or("Invalid value-filter number")
    };
    match kind {
        PivotFilterKind::Value(condition) => {
            let low = number(&condition.operand)?;
            let high = condition
                .upper
                .as_deref()
                .map(number)
                .transpose()?
                .unwrap_or(low);
            let test = condition.test;
            if test.is_pattern() {
                return Err("This value filter is not modelled");
            }
            scores.retain(|&(_, score)| compared(test, score, low, high) == Some(true));
        }
        PivotFilterKind::Top {
            by,
            smallest,
            amount,
        } => {
            let amount = number(amount)?;
            records::by_value(&mut scores, |score| score.1, !smallest);
            let count = match by {
                PivotTop::Items => amount as usize,
                PivotTop::Percent | PivotTop::Sum => {
                    if scores.iter().any(|score| score.1 < 0.0) {
                        return Err(
                            "A Top 10 filter by percent or sum over negative totals is not modelled",
                        );
                    }
                    let all: f64 = scores.iter().map(|score| score.1).sum();
                    let limit = if *by == PivotTop::Percent {
                        all * amount / 100.0
                    } else {
                        amount
                    };
                    let mut running = 0.0;
                    let short = scores.iter().take_while(|score| {
                        let before = running;
                        running += score.1;
                        before < limit
                    });
                    short.count()
                }
            };
            if *by == PivotTop::Items && count > 0 && count < scores.len() {
                // Every item equal to the last one stays.
                let last = scores[count - 1].1;
                scores.retain(|&(_, score)| {
                    if *smallest {
                        score <= last
                    } else {
                        score >= last
                    }
                });
            } else {
                // Percent and sum stop at the first item that reaches the limit.
                scores.truncate(count);
            }
        }
        PivotFilterKind::Label(_) | PivotFilterKind::Date(_) | PivotFilterKind::Period { .. } => {}
        PivotFilterKind::Unsupported => return Err("This pivot filter is not modelled"),
    }
    Ok(scores.into_iter().map(|(item, _)| item).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 16.0.20625, 23 December 2026 (dc-2y7n7).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__top_and_bottom_items_keep_every_equal_total() {
        let totals = [
            ('a', 5.0),
            ('b', 9.0),
            ('c', 5.0),
            ('d', 5.0),
            ('e', 1.0),
            ('f', 1.0),
        ];
        for (smallest, amount, kept) in [
            (false, "1", "b"),
            (false, "2", "abcd"),
            (false, "3", "abcd"),
            (false, "4", "abcd"),
            (false, "5", "abcdef"),
            (true, "1", "ef"),
        ] {
            let kind = PivotFilterKind::Top {
                by: PivotTop::Items,
                smallest,
                amount: amount.into(),
            };
            let mut names: Vec<char> = chosen(
                totals
                    .iter()
                    .map(|&(name, total)| (name as u32, total))
                    .collect(),
                &kind,
            )
            .unwrap()
            .into_iter()
            .filter_map(char::from_u32)
            .collect();
            names.sort_unstable();
            assert_eq!(
                names.into_iter().collect::<String>(),
                kept,
                "{smallest} {amount}"
            );
        }
        // Percent and sum stop at the first item that reaches the limit, in the order of a sort by value.
        for (by, smallest, amount, kept) in [
            (PivotTop::Percent, false, "50", "ba"),
            (PivotTop::Sum, false, "10", "ba"),
            (PivotTop::Sum, true, "3", "fec"),
        ] {
            let kind = PivotFilterKind::Top {
                by,
                smallest,
                amount: amount.into(),
            };
            let names: String = chosen(
                totals
                    .iter()
                    .map(|&(name, total)| (name as u32, total))
                    .collect(),
                &kind,
            )
            .unwrap()
            .into_iter()
            .filter_map(char::from_u32)
            .collect();
            assert_eq!(names, kept);
        }
    }

    /// Excel 16.0.20625, 23 December 2026 (dc-2y7n7): the numbers 2, 9, 10 and 100, "5" and "text" as text, a blank.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__a_label_filter_compares_numbers_with_numbers_and_text_with_every_label() {
        use PivotTest::*;
        let items = [
            ("2", Some(2.0)),
            ("9", Some(9.0)),
            ("10", Some(10.0)),
            ("100", Some(100.0)),
            ("5", None),
            ("text", None),
            ("(blank)", None),
        ];
        for (test, operand, upper, kept) in [
            (Greater, "9", None, "10 100"),
            (Less, "9", None, "2"),
            (Between, "5", Some("50"), "9 10"),
            (Equal, "5", None, "5"),
            (NotEqual, "9", None, "2 10 100 5 text (blank)"),
            (Equal, "(blank)", None, "(blank)"),
            (Begins, "(", None, "(blank)"),
            (Contains, "blank", None, "(blank)"),
            (Greater, "(", None, "2 9 10 100 5 text (blank)"),
            (NotEqual, "(blank)", None, "2 9 10 100 5 text"),
        ] {
            let condition = PivotCondition {
                test,
                operand: operand.into(),
                upper: upper.map(str::to_owned),
                whole_days: false,
            };
            let names: Vec<_> = items
                .iter()
                .filter(|(label, number)| label_fits(label, *number, &condition).unwrap())
                .map(|(label, _)| *label)
                .collect();
            assert_eq!(names.join(" "), kept, "{test:?} {operand}");
        }
    }
}
