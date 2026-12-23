//! The label, value and Top 10 filters of row and column fields. Excel 16.0.20625 (28 workbooks of 23 December 2026,
//! dc-2y7n7): every total counts only what is shown. The label filters choose first. A value filter then judges the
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
    fields.iter().filter_map(|&field| usize::try_from(field).ok())
}

/// The layout of `table`, with its filters.
pub(super) fn layout(table: &PivotTable, cache: &PivotCache) -> Result<PivotLayout, PivotIssue> {
    if table.filters.is_empty() {
        return render::layout(table, cache);
    }
    let bad = |why: &str| refusal(&table.part, why);
    let mut plain = table.clone();
    plain.filters.clear();
    if records::show_all_mode(&plain) || records::show_all_rows_mode(&plain) {
        return Err(bad("Filtering a field that shows its items without data is not modelled"));
    }
    if !cache.calculated_items.is_empty() {
        return Err(bad("Filtering a PivotTable with calculated items is not modelled"));
    }
    let full = render::layout(&plain, cache)?;
    let snapshot = cache.snapshot.as_ref().ok_or_else(|| bad("No explicit source refresh has run"))?;
    let passing = passing(table, cache, snapshot)?;

    let mut kept = cache.clone();
    let mut left = (**snapshot).clone();
    let mut any = false;
    let mut marks = passing.iter();
    left.records.retain(|_| marks.next() == Some(&true));
    for record in &left.records {
        any |= page_allows(table, cache, record)?;
    }
    if !any {
        return nothing_left(table, full);
    }
    for field in axis_fields(&table.row_fields).chain(axis_fields(&table.column_fields)) {
        let present = left.records.iter()
            .map(|record| records::axis_value(cache, record, field).map(|(_, shared)| shared))
            .collect::<Result<BTreeSet<_>, _>>()?;
        plain.fields[field].items.retain(|item| {
            item.kind != "data" || item.index.is_some_and(|index| present.contains(&index))
        });
        kept.fields[field].unused_items.clear();
    }
    kept.snapshot = Some(Arc::new(left));
    let mut filtered = render::layout(&plain, &kept)?;

    let place = |field: usize, index: u32| {
        let shared = filtered.table.fields[field].items.get(index as usize)?.index;
        let place = full.table.fields[field].items.iter()
            .position(|item| item.kind == "data" && item.index == shared)?;
        u32::try_from(place).ok()
    };
    let renamed = |fields: &[i32], items: &[PivotAxisItem]| {
        items.iter().cloned().map(|mut item| {
            if !matches!(item.kind.as_str(), "grand" | "blank") {
                for (level, index) in (item.repeat as usize..).zip(&mut item.indexes) {
                    if let Some(field) = fields.get(level).and_then(|&field| usize::try_from(field).ok()) {
                        *index = place(field, *index).ok_or_else(|| bad("A filtered item is missing from its field"))?;
                    }
                }
            }
            Ok(item)
        }).collect::<Result<Vec<_>, PivotIssue>>()
    };
    let rows = renamed(&table.row_fields, &filtered.table.row_items)?;
    let columns = renamed(&table.column_fields, &filtered.table.col_items)?;
    filtered.table.row_items = rows;
    filtered.table.col_items = columns;
    filtered.table.fields = full.table.fields;
    filtered.table.filters = table.filters.clone();
    Ok(filtered)
}

/// When a filter leaves no row, Excel keeps every column and an empty line of grand totals.
fn nothing_left(table: &PivotTable, full: PivotLayout) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let PivotLayout { table: mut next, mut cells, mut number_formats } = full;
    let header = next.location.get("firstDataRow").and_then(|rows| rows.parse::<u32>().ok())
        .ok_or_else(|| bad("The PivotTable has no header"))?;
    let filters_columns = table.filters.iter()
        .any(|filter| axis_fields(&table.column_fields).any(|field| field == filter.field as usize));
    let grand = next.row_items.iter().filter(|item| item.kind == "grand").count();
    if filters_columns || grand != 1 || next.row_items.last().is_none_or(|item| item.kind != "grand") {
        return Err(bad("No item passes the filter, and what Excel shows then is not known for this layout"));
    }
    let (first, last) = (next.area.first(), next.area.last());
    let labels = next.location.get("firstDataCol").and_then(|columns| columns.parse::<u32>().ok()).unwrap_or(1);
    let total = first.row() + header;
    let grand_labels: Vec<_> = (0..labels)
        .filter_map(|offset| cells.get(&CellKey::new(first.sheet(), last.row(), first.column() + offset).ok()?).cloned())
        .collect();
    cells.retain(|at, _| at.row() < total);
    number_formats.retain(|at, _| at.row() < total);
    for column in first.column()..=last.column() {
        let at = CellKey::new(first.sheet(), total, column).map_err(|_| bad("Pivot output exceeds worksheet"))?;
        let label = grand_labels.get((column - first.column()) as usize).cloned();
        cells.insert(at, label.unwrap_or_else(CalcValue::empty));
    }
    let end = CellKey::new(first.sheet(), total, last.column()).map_err(|_| bad("Pivot output exceeds worksheet"))?;
    next.area = GridArea::new(first, end).map_err(|_| bad("Invalid pivot output area"))?;
    next.row_items.retain(|item| item.kind == "grand");
    next.filters = table.filters.clone();
    Ok(PivotLayout { table: next, cells, number_formats })
}

/// Which records the filters of `table` let through. A record of an item that is hidden by hand does not pass.
pub(super) fn passing(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<Vec<bool>, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let mut passing = vec![true; snapshot.records.len()];
    if table.filters.is_empty() {
        return Ok(passing);
    }
    let axes: Vec<usize> = axis_fields(&table.row_fields).chain(axis_fields(&table.column_fields)).collect();
    if table.filters.iter().any(|filter| !axes.contains(&(filter.field as usize))) {
        return Err(bad("A filter of a field that is on neither axis is not modelled"));
    }
    let mut refused = BTreeSet::new();
    for &field in &axes {
        let labels: Vec<_> = table.filters.iter()
            .filter(|filter| filter.field as usize == field)
            .filter_map(|filter| match &filter.kind {
                PivotFilterKind::Label(condition) => Some(condition),
                _ => None,
            })
            .collect();
        let saved = table.fields.get(field).ok_or_else(|| bad("Invalid axis field"))?;
        for (position, item) in saved.items.iter().enumerate().filter(|(_, item)| item.kind == "data") {
            let index = item.index.ok_or_else(|| bad("Invalid pivot item"))?;
            let mut shown = !item.hidden;
            for condition in &labels {
                shown = shown && label_passes(table, cache, field, position, condition)?;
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
    let mut totals = table.filters.iter().filter(|filter| !matches!(filter.kind, PivotFilterKind::Label(_)));
    let Some(filter) = totals.next() else {
        return Ok(passing);
    };
    if totals.next().is_some() {
        return Err(bad("Filtering two fields of a PivotTable by their values is not modelled"));
    }
    by_total(table, cache, snapshot, filter, &mut passing)?;
    Ok(passing)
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
fn label_fits(label: &str, number: Option<f64>, condition: &PivotCondition) -> Result<bool, &'static str> {
    let is = |pattern: String| text_match::matches(label, &pattern, false, true, true);
    let operand = &condition.operand;
    let order = |limit: &str| match limit.trim().parse::<f64>() {
        Ok(limit) if limit.is_finite() => Ok(number.and_then(|number| number.partial_cmp(&limit))),
        _ => compare(&PivotItem::Text(label.to_owned()), &PivotItem::Text(limit.to_owned()))
            .map(Some)
            .ok_or("The shared comparator cannot order this pivot label"),
    };
    let fits = |limit: &str, test: fn(Ordering) -> bool| Ok::<_, &'static str>(order(limit)?.is_some_and(test));
    let between = || -> Result<bool, &'static str> {
        let upper = condition.upper.as_deref().ok_or("The label filter has no upper end")?;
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
    let data = filter.measure.and_then(|measure| table.data_fields.get(measure as usize))
        .ok_or_else(|| bad("Invalid value-filter measure"))?;
    let field = filter.field as usize;
    let axis = if axis_fields(&table.row_fields).any(|on| on == field) { &table.row_fields } else { &table.column_fields };
    let outer: Vec<usize> = axis_fields(axis).take_while(|&on| on != field).collect();
    let place = |record: &[PivotItem]| -> Result<(Vec<u32>, u32), PivotIssue> {
        let above = outer.iter()
            .map(|&on| records::axis_value(cache, record, on).map(|(_, shared)| shared))
            .collect::<Result<_, _>>()?;
        Ok((above, records::axis_value(cache, record, field)?.1))
    };
    let mut groups = BTreeMap::<Vec<u32>, BTreeMap<u32, Total>>::new();
    for (record, _) in snapshot.records.iter().zip(&*passing).filter(|(_, passes)| **passes) {
        if page_allows(table, cache, record)? {
            let (above, item) = place(record)?;
            groups.entry(above).or_default().entry(item).or_default()
                .push(resolve(cache, record, data.field as usize)?)?;
        }
    }
    let mut kept = BTreeSet::new();
    for (above, totals) in groups {
        let scores = totals.into_iter()
            .map(|(item, total)| match total.result(&data.subtotal).core_ref() {
                calc_value::CoreRef::Number(number) if number.is_finite() => Ok((item, number)),
                _ => Err(bad("A nonnumeric value-filter total is not modelled")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        for item in chosen(scores, &filter.kind).map_err(bad)? {
            kept.insert((above.clone(), item));
        }
    }
    for (record, passes) in snapshot.records.iter().zip(passing).filter(|(_, passes)| **passes) {
        *passes = kept.contains(&place(record)?);
    }
    Ok(())
}

/// The items of one outer item that a value or Top 10 filter keeps.
fn chosen(mut scores: Vec<(u32, f64)>, kind: &PivotFilterKind) -> Result<Vec<u32>, &'static str> {
    let number = |text: &str| {
        text.trim().parse::<f64>().ok().filter(|number| number.is_finite()).ok_or("Invalid value-filter number")
    };
    match kind {
        PivotFilterKind::Value(condition) => {
            let low = number(&condition.operand)?;
            let high = condition.upper.as_deref().map(number).transpose()?.unwrap_or(low);
            let test = condition.test;
            if test.is_pattern() {
                return Err("This value filter is not modelled");
            }
            scores.retain(|&(_, score)| match test {
                PivotTest::Equal => score == low,
                PivotTest::NotEqual => score != low,
                PivotTest::Greater => score > low,
                PivotTest::GreaterOrEqual => score >= low,
                PivotTest::Less => score < low,
                PivotTest::LessOrEqual => score <= low,
                PivotTest::NotBetween => score < low || score > high,
                _ => score >= low && score <= high,
            });
        }
        PivotFilterKind::Top { by, smallest, amount } => {
            let amount = number(amount)?;
            scores.sort_by(|a, b| if *smallest { a.1.total_cmp(&b.1) } else { b.1.total_cmp(&a.1) });
            let count = match by {
                PivotTop::Items => amount as usize,
                PivotTop::Percent | PivotTop::Sum => {
                    if scores.iter().any(|score| score.1 < 0.0) {
                        return Err("A Top 10 filter by percent or sum over negative totals is not modelled");
                    }
                    let all: f64 = scores.iter().map(|score| score.1).sum();
                    let limit = if *by == PivotTop::Percent { all * amount / 100.0 } else { amount };
                    let mut running = 0.0;
                    let short = scores.iter().take_while(|score| {
                        let before = running;
                        running += score.1;
                        before < limit
                    });
                    short.count()
                }
            };
            if count > 0 && count < scores.len() && scores[count - 1].1 == scores[count].1 {
                if *by != PivotTop::Items {
                    return Err("Which of the equal totals at the limit of a percent or sum filter stay is not known");
                }
                // Every item equal to the last one stays.
                let last = scores[count - 1].1;
                scores.retain(|&(_, score)| if *smallest { score <= last } else { score >= last });
            } else {
                scores.truncate(count);
            }
        }
        PivotFilterKind::Label(_) => {}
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
        let totals = [('a', 5.0), ('b', 9.0), ('c', 5.0), ('d', 5.0), ('e', 1.0), ('f', 1.0)];
        for (smallest, amount, kept) in
            [(false, "1", "b"), (false, "2", "abcd"), (false, "3", "abcd"), (false, "4", "abcd"), (false, "5", "abcdef"), (true, "1", "ef")]
        {
            let kind = PivotFilterKind::Top { by: PivotTop::Items, smallest, amount: amount.into() };
            let mut names: Vec<char> = chosen(totals.iter().map(|&(name, total)| (name as u32, total)).collect(), &kind)
                .unwrap().into_iter().filter_map(char::from_u32).collect();
            names.sort_unstable();
            assert_eq!(names.into_iter().collect::<String>(), kept, "{smallest} {amount}");
        }
    }

    /// Excel 16.0.20625, 23 December 2026 (dc-2y7n7): the numbers 2, 9, 10 and 100, "5" and "text" as text, a blank.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__a_label_filter_compares_numbers_with_numbers_and_text_with_every_label() {
        use PivotTest::*;
        let items = [
            ("2", Some(2.0)), ("9", Some(9.0)), ("10", Some(10.0)), ("100", Some(100.0)),
            ("5", None), ("text", None), ("(blank)", None),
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
            let condition = PivotCondition { test, operand: operand.into(), upper: upper.map(str::to_owned) };
            let names: Vec<_> = items.iter()
                .filter(|(label, number)| label_fits(label, *number, &condition).unwrap())
                .map(|(label, _)| *label).collect();
            assert_eq!(names.join(" "), kept, "{test:?} {operand}");
        }
    }
}
