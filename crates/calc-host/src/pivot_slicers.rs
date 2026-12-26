//! Slicers of PivotTables (dc-p1ef1.17). What is chosen are the items that the PivotTables show; each PivotTable names the
//! slicers it follows. As Excel 16.0.20729 answered on 26 December 2026 (pivot-slicers.tsv).

use crate::pivot::{relayout_all, relayout_one};
use crate::slicers::{SlicerItem, every_slicer, free_cache, new_slicer, place_new};
use crate::value::CellKey;
use crate::{CellEdit, HostSession, HostState};
use calc_doc_model::pivot::{PivotCache, PivotState, PivotTable};
use calc_doc_model::value::SheetId;
use calc_doc_model::{CrossFilter, PivotSlicer, PivotSlicerItem, Shape, Slicer};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The PivotTables that the slicers with the cache `cache` filter.
pub fn pivot_slicer_tables<'a>(host: &'a HostState, cache: &'a str) -> impl Iterator<Item = &'a PivotTable> {
    follow_it(host.model().definitions().pivots(), cache)
}

fn follow_it<'a>(state: &'a PivotState, cache: &'a str) -> impl Iterator<Item = &'a PivotTable> {
    state.tables().filter(move |table| table.slicers.iter().any(|(_, held)| held == cache))
}

/// The data that a slicer lists and the place of its field there.
fn source<'a>(state: &'a PivotState, slicer: &PivotSlicer) -> Result<(&'a Arc<PivotCache>, usize), String> {
    let cache = state.caches.caches.values().find(|cache| cache.slicer_id == Some(slicer.cache))
        .ok_or("The data of this slicer's PivotTable no longer exists")?;
    let field = cache.fields.iter().position(|field| field.name == slicer.field)
        .ok_or("The field of this slicer no longer exists")?;
    Ok((cache, field))
}

/// The PivotTables that a slicer of this data can filter.
pub fn pivots_for_slicer<'a>(host: &'a HostState, slicer: &'a PivotSlicer) -> impl Iterator<Item = &'a PivotTable> {
    let state = host.model().definitions().pivots();
    state.tables().filter(|table| state.caches.caches.get(&table.cache_id).is_some_and(|cache| cache.slicer_id == Some(slicer.cache)))
}

/// The part of the PivotTable whose first cell is `at`.
pub fn pivot_part_at(host: &HostState, at: CellKey) -> Option<String> {
    host.model().definitions().pivots().tables().find(|table| table.area.first() == at).map(|table| table.part.clone())
}

/// The buttons of a slicer of PivotTables, each with its number for [`prepare_slicer_choice`], and whether its field is
/// filtered.
///
/// # Errors
/// Returns why they can't be listed: the slicer is one of a table, or its data or field is gone.
pub fn pivot_slicer_items(host: &HostState, slicer: &Slicer) -> Result<(Vec<(u32, SlicerItem)>, bool), String> {
    let pivot = slicer.pivot.as_ref().ok_or("This slicer filters a table")?;
    let (cache, field) = source(host.model().definitions().pivots(), pivot)?;
    // A table shows an item by its caption; without a table it has the text of its value.
    let mut plain = None;
    let table = pivot_slicer_tables(host, &slicer.cache).next().unwrap_or_else(|| {
        let at = CellKey::new(host.model().sheets()[0].id(), 1, 1).expect("the first cell");
        plain.insert(crate::pivot::empty_table("", "", cache.id, at, cache.fields.len()))
    });
    let label = |index: u32| {
        let own = table.fields.get(field).and_then(|field| field.items.iter().find(|item| item.index == Some(index)));
        if let Some(caption) = own.and_then(|item| item.caption.clone()) {
            return Some(caption);
        }
        let bare = calc_doc_model::pivot::PivotFieldItem {
            index: Some(index), kind: "data".into(), hidden: false, missing: false, calculated: false, collapsed: false, caption: None,
        };
        crate::pivot_filter::date_text(host, table, cache, field, &bare).or_else(|| calc_engine::pivot::cache_text(cache, field, index))
    };
    let filtered = pivot.items.iter().any(|item| !item.chosen);
    let items = pivot.items.iter().filter(|item| item.has_data || !slicer.hide_without_data).filter_map(|item| {
        let label = label(item.item)?;
        // Without a mark for items without data all look alike.
        let has_data = item.has_data || slicer.cross_filter == CrossFilter::None;
        Some((item.item, SlicerItem { value: Some(label.clone()), label, chosen: item.chosen, has_data }))
    }).collect();
    Ok((items, filtered))
}

/// The buttons of `slicer` under the PivotTables of `state`. `None` while nothing read its records.
fn items(state: &PivotState, name: &str, slicer: &Slicer) -> Option<Vec<PivotSlicerItem>> {
    let pivot = slicer.pivot.as_ref()?;
    let (cache, field) = source(state, pivot).ok()?;
    cache.snapshot.as_ref()?;
    let tables: Vec<&PivotTable> = follow_it(state, name).filter(|table| table.cache_id == cache.id).collect();
    let held: BTreeMap<u32, bool> = pivot.items.iter().map(|item| (item.item, item.chosen)).collect();
    let all = held.values().all(|chosen| *chosen);
    let hidden: Option<BTreeSet<u32>> = tables.first().map(|table| {
        let page = table.page_fields.iter().find(|page| page.field as usize == field).and_then(|page| page.selected_item);
        table.fields.get(field).into_iter().flat_map(|field| field.items.iter().enumerate())
            .filter(|(place, item)| page.map_or(item.hidden, |page| page as usize != *place))
            .filter_map(|(_, item)| item.index).collect()
    });
    let mut data = BTreeSet::new();
    for table in &tables {
        data.extend(calc_engine::pivot::items_with_data(table, cache, field).ok()?);
    }
    let mut items: Vec<_> = calc_engine::pivot::slicer_order(cache, field, slicer.descending).into_iter().map(|item| PivotSlicerItem {
        item,
        chosen: hidden.as_ref().map_or_else(|| held.get(&item).copied().unwrap_or(all), |hidden| !hidden.contains(&item)),
        has_data: if tables.is_empty() { !cache.fields[field].is_unused(item) } else { data.contains(&item) },
    }).collect();
    if slicer.cross_filter == CrossFilter::DataFirst {
        items.sort_by_key(|item| !item.has_data);
    }
    Some(items)
}

/// Adds the edits by which the slicers of PivotTables show what the PivotTables are after `edits`.
pub(crate) fn follow(host: &HostState, edits: &mut Vec<CellEdit>) {
    let mut state = None;
    let mut sheets: BTreeMap<SheetId, &[Shape]> = BTreeMap::new();
    for edit in edits.iter() {
        match edit {
            CellEdit::Pivots(pivots) => state = Some(pivots),
            CellEdit::Shapes { sheet, shapes } => drop(sheets.insert(*sheet, shapes)),
            _ => {}
        }
    }
    if state.is_none() && sheets.is_empty() {
        return;
    }
    let state = state.unwrap_or_else(|| host.model().definitions().pivots());
    for sheet in host.model().sheets() {
        sheets.entry(sheet.id()).or_insert_with(|| host.shapes(sheet.id()));
    }
    let mut more = Vec::new();
    for (sheet, shapes) in sheets {
        let changed: Vec<_> = shapes.iter().enumerate().filter_map(|(at, shape)| {
            let slicer = shape.slicer.as_deref()?;
            let now = items(state, &slicer.cache, slicer)?;
            (slicer.pivot.as_ref()?.items != now).then_some((at, now))
        }).collect();
        if changed.is_empty() {
            continue;
        }
        let mut shapes = shapes.to_vec();
        for (at, now) in changed {
            if let Some(pivot) = shapes[at].slicer.as_mut().and_then(|slicer| slicer.pivot.as_mut()) {
                pivot.items = now;
            }
        }
        more.push(CellEdit::Shapes { sheet, shapes });
    }
    edits.extend(more);
}

/// Shows the items `chosen` of `field` and hides its others; all of them when none is chosen.
fn show(table: &mut PivotTable, field: usize, chosen: &BTreeSet<u32>) {
    let page = table.page_fields.iter().position(|page| page.field as usize == field);
    let saved = &mut table.fields[field];
    let shown: Vec<usize> = saved.items.iter().enumerate()
        .filter(|(_, item)| item.kind == "data" && item.index.is_some_and(|index| chosen.contains(&index))).map(|(place, _)| place).collect();
    let all = shown.is_empty() || shown.len() == saved.items.iter().filter(|item| item.kind == "data").count();
    // A report filter that takes one item names it, and one that takes several keeps doing so.
    let several = matches!(saved.attributes.get("multipleItemSelectionAllowed").map(String::as_str), Some("1" | "true"));
    let single = (page.is_some() && !several && !all && shown.len() == 1).then(|| shown[0] as u32);
    for (place, item) in saved.items.iter_mut().enumerate().filter(|(_, item)| item.kind == "data") {
        item.hidden = !all && single.is_none() && !shown.contains(&place);
    }
    if let Some(page) = page {
        table.page_fields[page].selected_item = single;
        if !all && single.is_none() {
            saved.attributes.insert("multipleItemSelectionAllowed".into(), "1".into());
        }
    }
}

fn may_filter(host: &HostState, table: &PivotTable) -> Result<(), String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    Ok(())
}

fn field_of(table: &PivotTable, cache: &str) -> Option<usize> {
    table.slicers.iter().find(|(_, held)| held == cache).map(|(field, _)| *field as usize)
}

/// A click on the slicers with the cache `cache`: their PivotTables show the items `chosen` alone, or all when there is none.
///
/// # Errors
/// Returns why the choice is refused.
pub fn prepare_slicer_choice(host: &HostState, cache: &str, chosen: &[u32]) -> Result<Vec<CellEdit>, String> {
    let chosen: BTreeSet<u32> = chosen.iter().copied().collect();
    let slicer = every_slicer(host).map(|(_, _, slicer)| slicer).find(|slicer| slicer.cache == cache).ok_or("The slicer no longer exists")?;
    let pivot = slicer.pivot.as_ref().ok_or("This slicer filters a table")?;
    if chosen.iter().any(|item| !pivot.items.iter().any(|own| own.item == *item)) {
        return Err("The slicer has no such item".into());
    }
    let tables: Vec<&PivotTable> = pivot_slicer_tables(host, cache).collect();
    let Some(first) = tables.first() else {
        // Nothing is filtered: the slicers alone keep the choice.
        let clear = chosen.is_empty();
        return Ok(host.model().sheets().iter().map(|sheet| sheet.id())
            .filter(|&sheet| host.shapes(sheet).iter().any(|shape| shape.slicer.as_ref().is_some_and(|slicer| slicer.cache == cache)))
            .map(|sheet| {
                let mut shapes = host.shapes(sheet).to_vec();
                for slicer in shapes.iter_mut().filter_map(|shape| shape.slicer.as_mut()).filter(|slicer| slicer.cache == cache) {
                    slicer.pivot.iter_mut().flat_map(|pivot| &mut pivot.items).for_each(|item| item.chosen = clear || chosen.contains(&item.item));
                }
                CellEdit::Shapes { sheet, shapes }
            }).collect());
    };
    for table in &tables {
        may_filter(host, table)?;
    }
    relayout_all(host, host.model().definitions().pivots(), first, field_of(first, cache), |state, _| {
        for table in state.sheets.values_mut().flat_map(|sheet| &mut sheet.tables) {
            if let Some(field) = field_of(table, cache) {
                show(table, field, &chosen);
            }
        }
        Ok(())
    })
}

/// Report Connections: the slicers with the cache `cache` filter the PivotTable `part` too, which takes their choice, or no
/// longer. A table that is let go keeps its choice, as far as its field stands in it.
///
/// # Errors
/// Returns why they can't be connected: the table reads other data.
pub fn prepare_slicer_connection(host: &HostState, cache: &str, part: &str, connected: bool) -> Result<Vec<CellEdit>, String> {
    let slicer = every_slicer(host).map(|(_, _, slicer)| slicer).find(|slicer| slicer.cache == cache).ok_or("The slicer no longer exists")?;
    let pivot = slicer.pivot.as_ref().ok_or("This slicer filters a table")?;
    let state = host.model().definitions().pivots();
    let table = state.tables().find(|table| table.part == part).ok_or("The PivotTable no longer exists")?;
    if field_of(table, cache).is_some() == connected {
        return Ok(Vec::new());
    }
    may_filter(host, table)?;
    let (data, field) = source(state, pivot)?;
    if data.id != table.cache_id {
        return Err("A slicer filters only PivotTables that share their data".into());
    }
    let chosen: BTreeSet<u32> = pivot.items.iter().filter(|item| item.chosen).map(|item| item.item).collect();
    relayout_one(host, state, table, Some(table.area.sheet()), Some(field), |table, data| {
        if connected {
            table.slicers.insert((field as u32, cache.to_owned()));
            calc_engine::pivot::list_sliced(table, data);
            show(table, field, &chosen);
        } else {
            table.slicers.retain(|(_, held)| held != cache);
        }
        Ok(())
    })
}

/// The edits by which the PivotTables let go of the slicers with these caches, which are gone. The items of a field in
/// the table stay hidden; a field off the table filters no more.
pub(crate) fn let_go(host: &HostState, gone: &BTreeSet<&str>) -> Result<Vec<CellEdit>, String> {
    let mut now = (**host.model().definitions().pivots()).clone();
    let mut edits: Vec<CellEdit> = Vec::new();
    let styled = |edits: &[CellEdit]| edits.iter().any(|edit| matches!(edit, CellEdit::Styles(_)));
    let next = |state: &PivotState| state.tables().find(|table| table.slicers.iter().any(|(_, held)| gone.contains(held.as_str()))).cloned();
    while let Some(table) = next(&now) {
        let release = |state: &mut PivotState| {
            for table in state.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).filter(|own| own.cache_id == table.cache_id) {
                table.slicers.retain(|(_, held)| !gone.contains(held.as_str()));
            }
        };
        let filters = now.tables().filter(|own| own.cache_id == table.cache_id).any(|own| own.slicers.iter().any(|(field, held)| {
            gone.contains(held.as_str()) && own.sliced_off().any(|off| off == *field)
                && own.fields.get(*field as usize).is_some_and(|field| field.items.iter().any(|item| item.hidden))
        }));
        if !filters {
            release(&mut now);
            continue;
        }
        let mut more = relayout_all(host, &now, &table, None, |state, _| {
            release(state);
            Ok(())
        })?;
        let Some(CellEdit::Pivots(after)) = more.pop() else { return Err("The PivotTable can't be laid out again".into()) };
        if styled(&edits) && styled(&more) {
            return Err("Delete the slicers of one PivotTable at a time".into());
        }
        edits.append(&mut more);
        now = (*after).clone();
    }
    if now != **host.model().definitions().pivots() {
        edits.push(CellEdit::Pivots(Arc::new(now)));
    }
    Ok(edits)
}

impl HostSession {
    /// Report Connections: the slicers with the cache `cache` filter the PivotTables `parts` alone.
    ///
    /// # Errors
    /// Returns why one of them can't be connected or let go.
    pub fn prepare_slicer_connections(&self, cache: &str, parts: &[String]) -> Result<Vec<CellEdit>, String> {
        let now: BTreeSet<&str> = pivot_slicer_tables(self.host(), cache).map(|table| table.part.as_str()).collect();
        // New ones first: they take the choice from those that show it.
        let more = parts.iter().filter(|part| !now.contains(part.as_str())).map(|part| (part.clone(), true));
        let less = now.iter().filter(|held| !parts.iter().any(|part| part == *held)).map(|part| ((*part).to_owned(), false));
        self.prepare_steps(more.chain(less).collect(), |host, (part, connected)| prepare_slicer_connection(host, cache, &part, connected))
    }

    /// Insert > Slicer in a PivotTable: a slicer for each of these fields of its data, counted from 0.
    pub(crate) fn prepare_new_pivot_slicers(&self, part: &str, fields: &[u32], corner: CellKey) -> Result<Vec<CellEdit>, String> {
        self.prepare_steps(fields.iter().copied().enumerate().collect(), |host, (step, field)| {
            let (slicer, mut edits) = pivot_slicer(host, corner.sheet(), part, field as usize, None)?;
            // The PivotTable first: the slicer's own edits read the workbook as it is.
            edits.extend(place_new(host, slicer, corner, step)?);
            Ok(edits)
        })
    }
}

/// A new slicer on `sheet` for the field `field` of the PivotTable `part`, and the edits by which the PivotTable follows it.
/// It shares the cache of a slicer that the field has; `name` is one for a new cache.
pub(crate) fn pivot_slicer(host: &HostState, sheet: SheetId, part: &str, field: usize, name: Option<String>) -> Result<(Slicer, Vec<CellEdit>), String> {
    let state = host.model().definitions().pivots();
    let table = state.tables().find(|table| table.part == part).ok_or("The PivotTable no longer exists")?;
    let cache = state.caches.caches.get(&table.cache_id).ok_or("The PivotTable's data is unavailable")?;
    let saved = cache.fields.get(field).ok_or("The PivotTable has no such field")?;
    if saved.attributes.contains_key("formula") {
        return Err("A calculated field has no items to choose, so it gets no slicer".into());
    }
    let own = table.slicers.iter().filter(|(at, _)| *at as usize == field)
        .find_map(|(_, held)| every_slicer(host).map(|(_, _, slicer)| slicer).find(|slicer| slicer.cache == *held));
    if let Some(own) = own {
        let mut slicer = new_slicer(host, sheet, &saved.name, own.cache.clone(), (0, 0));
        (slicer.descending, slicer.custom_lists, slicer.cross_filter, slicer.hide_without_data, slicer.pivot) =
            (own.descending, own.custom_lists, own.cross_filter, own.hide_without_data, own.pivot.clone());
        return Ok((slicer, Vec::new()));
    }
    let id = cache.slicer_id.unwrap_or_else(|| 1 + state.caches.caches.values().filter_map(|cache| cache.slicer_id).max().unwrap_or(0));
    let name = name.unwrap_or_else(|| free_cache(host, &saved.name, &[]));
    let mut slicer = new_slicer(host, sheet, &saved.name, name.clone(), (0, 0));
    slicer.pivot = Some(PivotSlicer { cache: id, field: saved.name.clone(), show_missing: true, items: Vec::new() });
    let edits = relayout_all(host, state, table, Some(field), |state, data| {
        data.slicer_id = Some(id);
        crate::pivot::changed_table(state, table)?.slicers.insert((field as u32, name));
        Ok(())
    })?;
    Ok((slicer, edits))
}
