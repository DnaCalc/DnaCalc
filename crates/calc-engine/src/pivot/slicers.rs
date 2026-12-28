//! What slicers do to a PivotTable, and what their buttons follow from (Excel 16.0.20729, 26 December 2026, dc-p1ef1.17):
//! the items hidden by a slicer filter also while its field stands on no axis.
use super::records::{axis_items, axis_value};
use super::*;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

fn on_axis(table: &PivotTable, field: u32) -> bool {
    table.row_fields.contains(&(field as i32)) || table.column_fields.contains(&(field as i32))
}

/// Lists the items of the fields that slicers filter, as the choice is kept with them. An item that comes with a refresh
/// is not chosen while others are; when no chosen item has records any more, all are chosen again.
pub fn list_sliced(table: &mut PivotTable, cache: &PivotCache) {
    let fields: BTreeSet<u32> = table.slicers.iter().map(|(field, _)| *field).collect();
    for field in fields {
        let at = field as usize;
        let page = table.page_fields.iter().find(|page| page.field == field);
        let chooses = page.is_some_and(|page| page.selected_item.is_some());
        let off = !on_axis(table, field) && page.is_none();
        if at >= cache.fields.len() || at >= table.fields.len() {
            continue;
        }
        let items = &mut table.fields[at].items;
        let hides = items.iter().any(|item| item.hidden);
        if off || hides || chooses {
            let listed: BTreeSet<u32> = items
                .iter()
                .filter(|item| item.kind == "data")
                .filter_map(|item| item.index)
                .collect();
            let new = slicer_order(cache, at, false)
                .into_iter()
                .filter(|index| !listed.contains(index))
                .map(|index| PivotFieldItem {
                    index: Some(index),
                    kind: "data".into(),
                    hidden: hides,
                    missing: false,
                    calculated: false,
                    collapsed: false,
                    caption: None,
                });
            let end = items
                .iter()
                .rposition(|item| item.kind == "data")
                .map_or(0, |last| last + 1);
            items.splice(end..end, new.collect::<Vec<_>>());
            if !items.iter().any(|item| item.kind != "data") {
                items.push(PivotFieldItem {
                    index: None,
                    kind: "default".into(),
                    hidden: false,
                    missing: false,
                    calculated: false,
                    collapsed: false,
                    caption: None,
                });
            }
        }
        for item in items.iter_mut().filter(|item| item.kind == "data") {
            item.missing = item
                .index
                .is_some_and(|index| cache.fields[at].is_unused(index));
        }
        if hides
            && !items
                .iter()
                .any(|item| item.kind == "data" && !item.hidden && !item.missing)
        {
            items.iter_mut().for_each(|item| item.hidden = false);
        }
    }
}

/// The item of the list `items` that a record with the item `index` counts for: a text in another spelling has none of
/// its own.
fn listed<'a>(
    items: &'a [PivotFieldItem],
    cache: &PivotCache,
    field: usize,
    index: u32,
) -> Option<&'a PivotFieldItem> {
    items
        .iter()
        .find(|item| item.index == Some(index))
        .or_else(|| {
            let values = &cache.fields.get(field)?.items;
            let value = values.get(index as usize)?;
            items.iter().find(|item| {
                item.index
                    .and_then(|at| values.get(at as usize))
                    .and_then(|held| records::compare(held, value))
                    == Some(Ordering::Equal)
            })
        })
}

/// The items of a field in the order of a slicer's buttons: blanks are last also in a descending one.
pub fn slicer_order(cache: &PivotCache, field: usize, descending: bool) -> Vec<u32> {
    let items = axis_items(cache, field);
    let spellings = super::filter::first_spellings(cache, field);
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&at| {
            spellings
                .get(&(at as u32))
                .is_none_or(|&first| first as usize == at)
        })
        .collect();
    order.sort_by(|&a, &b| {
        let blank = |at: usize| matches!(items[at], PivotItem::Missing);
        let compared = records::compare(&items[a], &items[b]).unwrap_or(Ordering::Equal);
        // Blanks are the greatest: last on the way up, first on the way down (Excel 16.0.20729, dc-p1ef1.17).
        let order = blank(a).cmp(&blank(b)).then(compared);
        if descending { order.reverse() } else { order }
    });
    order.into_iter().map(|at| at as u32).collect()
}

/// The items of `field` with records that the choices in the other fields of `table` leave: those of slicers, of report
/// filters, and the items hidden on the axes.
///
/// # Errors
/// Returns why the records can't be read.
pub fn items_with_data(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
) -> Result<BTreeSet<u32>, PivotIssue> {
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| refusal(&table.part, "No explicit source refresh has run"))?;
    let mut refused: Vec<(usize, BTreeSet<u32>)> = Vec::new();
    for (at, saved) in table
        .fields
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != field)
    {
        let page = table
            .page_fields
            .iter()
            .find(|page| page.field as usize == at);
        if page.is_none()
            && !on_axis(table, at as u32)
            && !table.sliced_off().any(|off| off as usize == at)
        {
            continue;
        }
        let chosen = page.and_then(|page| page.selected_item);
        let hidden: BTreeSet<u32> = saved
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == "data")
            .filter(|(place, item)| chosen.map_or(item.hidden, |chosen| chosen as usize != *place))
            .filter_map(|(_, item)| item.index)
            .collect();
        if !hidden.is_empty() {
            refused.push((at, hidden));
        }
    }
    let spellings: BTreeMap<usize, BTreeMap<u32, u32>> = refused
        .iter()
        .map(|(at, _)| *at)
        .chain([field])
        .map(|at| (at, super::filter::first_spellings(cache, at)))
        .filter(|(_, all)| !all.is_empty())
        .collect();
    let item = |record: &[PivotItem], at: usize| -> Result<u32, PivotIssue> {
        let index = axis_value(cache, record, at)?.1;
        Ok(spellings
            .get(&at)
            .and_then(|all| all.get(&index))
            .copied()
            .unwrap_or(index))
    };
    let mut left = BTreeSet::new();
    'records: for record in &snapshot.records {
        for (at, hidden) in &refused {
            if hidden.contains(&item(record, *at)?) {
                continue 'records;
            }
        }
        left.insert(item(record, field)?);
    }
    Ok(left)
}

/// Whether the slicers off the table let `record` through.
pub(super) fn slicers_allow(
    table: &PivotTable,
    cache: &PivotCache,
    record: &[PivotItem],
) -> Result<bool, PivotIssue> {
    for field in table.sliced_off() {
        let items = table
            .fields
            .get(field as usize)
            .map_or(&[][..], |field| &field.items);
        if !items.iter().any(|item| item.hidden) {
            continue;
        }
        let index = axis_value(cache, record, field as usize)?.1;
        if listed(items, cache, field as usize, index).is_some_and(|item| item.hidden) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether slicers and the other choices of items leave no record at all.
pub(super) fn leave_nothing(table: &PivotTable, cache: &PivotCache) -> Result<bool, PivotIssue> {
    let Some(snapshot) = cache
        .snapshot
        .as_ref()
        .filter(|_| !table.slicers.is_empty())
    else {
        return Ok(false);
    };
    let axes: Vec<usize> = table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter_map(|&field| usize::try_from(field).ok())
        .filter(|&field| {
            table
                .fields
                .get(field)
                .is_some_and(|field| field.items.iter().any(|item| item.hidden))
        })
        .collect();
    'records: for record in &snapshot.records {
        for &field in &axes {
            let index = axis_value(cache, record, field)?.1;
            if listed(&table.fields[field].items, cache, field, index)
                .is_some_and(|item| item.hidden)
            {
                continue 'records;
            }
        }
        if page_allows(table, cache, record)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The table with every item, on which nothing filters.
pub(super) fn unfiltered(table: &PivotTable) -> PivotTable {
    let mut all = table.clone();
    all.filters.clear();
    all.slicers.clear();
    all.page_fields
        .iter_mut()
        .for_each(|page| page.selected_item = None);
    all.fields
        .iter_mut()
        .flat_map(|field| &mut field.items)
        .for_each(|item| item.hidden = false);
    all
}

/// Puts the choices of `table` back into the layout of [`unfiltered`].
pub(super) fn refilter(table: &PivotTable, laid_out: &mut PivotTable) {
    laid_out.filters.clone_from(&table.filters);
    laid_out.slicers.clone_from(&table.slicers);
    laid_out.page_fields.clone_from(&table.page_fields);
    for (at, (now, was)) in laid_out.fields.iter_mut().zip(&table.fields).enumerate() {
        if !on_axis(table, at as u32) {
            now.items.clone_from(&was.items);
            continue;
        }
        let hidden: BTreeSet<u32> = was
            .items
            .iter()
            .filter(|item| item.hidden)
            .filter_map(|item| item.index)
            .collect();
        now.items
            .iter_mut()
            .for_each(|item| item.hidden = item.index.is_some_and(|index| hidden.contains(&index)));
    }
}
