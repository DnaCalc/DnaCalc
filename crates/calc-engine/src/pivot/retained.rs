//! Items without records. Excel keeps an item in the list of its field when the source loses it, with `m="1"` in the table
//! and `u="1"` in the cache, and shows no line for it (Excel 16.0.20625, dc-2y7n7).
use super::*;

fn unused(cache: &PivotCache, field: usize, item: &PivotFieldItem) -> bool {
    item.kind == "data"
        && (item.missing
            || item.index.is_some_and(|index| {
                cache
                    .fields
                    .get(field)
                    .is_some_and(|field| field.is_unused(index))
            }))
}

/// The table and its cache without those items; `None` when there are none. The list of a report filter with a choice stays,
/// because the choice is a place in it.
pub(super) fn without(table: &PivotTable, cache: &PivotCache) -> Option<(PivotTable, PivotCache)> {
    let chosen = |field: usize| {
        table.page_fields.iter().any(|page| {
            page.field as usize == field
                && (page.selected_item.is_some()
                    || table.fields[field].items.iter().any(|item| item.hidden))
        })
    };
    let fields: Vec<_> = (0..table.fields.len().min(cache.fields.len()))
        .filter(|&field| {
            !cache.fields[field].unused_items.is_empty()
                || table.fields[field]
                    .items
                    .iter()
                    .any(|item| unused(cache, field, item))
        })
        .collect();
    if fields.is_empty() {
        return None;
    }
    let (mut bare, mut used) = (table.clone(), cache.clone());
    for field in fields {
        used.fields[field].unused_items.clear();
        if chosen(field) {
            bare.fields[field]
                .items
                .iter_mut()
                .for_each(|item| item.missing = false);
        } else {
            bare.fields[field]
                .items
                .retain(|item| !unused(cache, field, item));
        }
    }
    render::keep_bases(table, &mut bare);
    Some((bare, used))
}

/// Puts the items of `table` that `without` left out back into its layout, each after the item that it followed.
pub(super) fn restore(table: &PivotTable, cache: &PivotCache, layout: &mut PivotLayout) {
    let next = &mut layout.table;
    let mut places = BTreeMap::new();
    for (field, (was, now)) in table.fields.iter().zip(&mut next.fields).enumerate() {
        let listed = |items: &[PivotFieldItem], index: Option<u32>| {
            items
                .iter()
                .position(|item| item.kind == "data" && item.index == index)
        };
        let before = now.items.clone();
        for (at, item) in was.items.iter().enumerate() {
            if !unused(cache, field, item) {
                continue;
            }
            if let Some(kept) = listed(&now.items, item.index) {
                now.items[kept].missing = true;
                continue;
            }
            let after = was.items[..at]
                .iter()
                .rev()
                .find_map(|item| listed(&now.items, item.index).filter(|_| item.kind == "data"));
            now.items.insert(
                after.map_or(0, |after| after + 1),
                PivotFieldItem {
                    missing: true,
                    ..item.clone()
                },
            );
        }
        if now.items.len() != before.len() {
            let moved: Vec<_> = before
                .iter()
                .map(|item| {
                    if item.kind == "data" {
                        listed(&now.items, item.index)
                    } else {
                        None
                    }
                })
                .collect();
            places.insert(field, moved);
        }
    }
    let renumber = |fields: &[i32], items: &mut [PivotAxisItem]| {
        for item in items
            .iter_mut()
            .filter(|item| !matches!(item.kind.as_str(), "grand" | "blank"))
        {
            for (level, index) in (item.repeat as usize..).zip(&mut item.indexes) {
                let moved = fields.get(level).and_then(|&field| {
                    places
                        .get(&usize::try_from(field).ok()?)?
                        .get(*index as usize)
                        .copied()?
                });
                if let Some(moved) = moved {
                    *index = moved as u32;
                }
            }
        }
    };
    renumber(&table.row_fields, &mut next.row_items);
    renumber(&table.column_fields, &mut next.col_items);
    // What a value is compared with has its own item again.
    next.data_fields
        .iter_mut()
        .zip(&table.data_fields)
        .for_each(|(now, was)| match was.attributes.get("baseItem") {
            Some(item) => drop(now.attributes.insert("baseItem".into(), item.clone())),
            None => drop(now.attributes.remove("baseItem")),
        });
    render::keep_bases(table, next);
}
