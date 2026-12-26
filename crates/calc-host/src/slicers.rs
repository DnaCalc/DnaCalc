//! What a table's slicer shows: the values of its column, which of them the table's filter lets through, and which still
//! have rows under the filters of the other columns (dc-p1ef1.11). Those of PivotTables are in [`crate::pivot_slicers`].

use crate::filter::{read_filter_values, table_filter_area};
use crate::value::CellKey;
use crate::{CellEdit, HostSession, HostState};
use calc_doc_model::value::SheetId;
use calc_doc_model::{AutoFilter, ChartAnchor, CrossFilter, DrawingPoint, FilterCriteria, NameScope, Shape, Slicer};
use std::collections::BTreeSet;

/// One button of a slicer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlicerItem {
    /// The value as the table's filter states it; none for the blank cells.
    pub value: Option<String>,
    /// The value as its first cell shows it; empty for the blank cells.
    pub label: String,
    /// The table's filter lets it through.
    pub chosen: bool,
    /// Rows with it are left by the filters of the other columns.
    pub has_data: bool,
}

/// The buttons of a slicer in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlicerItems {
    /// The header of its column, which a filter is set on.
    pub header: CellKey,
    pub items: Vec<SlicerItem>,
    /// The column has a filter.
    pub filtered: bool,
}

/// The header of the column that `slicer` filters, with its table's filter or the one that a click would begin.
fn column(host: &HostState, slicer: &Slicer) -> Result<(CellKey, AutoFilter), String> {
    let table = host.model().definitions().tables().iter().find(|table| table.id == slicer.table)
        .ok_or("The table of this slicer no longer exists")?;
    let place = table.column_ids.iter().position(|id| *id == slicer.column)
        .ok_or("The column of this slicer no longer exists")?;
    let filter = match &table.filter {
        Some(filter) => filter.clone(),
        None => AutoFilter::new(table_filter_area(table).ok_or("The table of this slicer has no header row")?),
    };
    let first = filter.area.first();
    let header = CellKey::new(table.sheet, first.row(), first.column() + place as u32).map_err(|error| error.to_string())?;
    Ok((header, filter))
}

/// Whether a slicer filters the column with the header `at`, which so can begin a filter in a table without one.
pub(crate) fn filters_column(host: &HostState, at: CellKey) -> bool {
    host.model().sheets().iter().flat_map(|sheet| host.shapes(sheet.id())).filter_map(|shape| shape.slicer.as_deref())
        .any(|slicer| column(host, slicer).is_ok_and(|(header, _)| header == at))
}

/// Lists the buttons of `slicer`.
///
/// # Errors
/// Returns why its values can't be listed: the table or the column is gone, or values wait for a calculation.
pub fn slicer_items(host: &HostState, slicer: &Slicer) -> Result<SlicerItems, String> {
    let (header, filter) = column(host, slicer)?;
    let mut listed = read_filter_values(host, &filter, header.column(), true)?;
    // A filter by a condition chooses no button, though rows are left (Excel 16.0.20625, 25 December 2026).
    if filter.columns.get(&header.column()).is_some_and(|criteria| !matches!(criteria, FilterCriteria::Values { .. } | FilterCriteria::Dates { .. })) {
        listed.blank = false;
        listed.values.iter_mut().for_each(|value| value.chosen = false);
    }
    let mut items: Vec<_> = listed.values.into_iter()
        .map(|value| SlicerItem { value: Some(value.text), label: value.label, chosen: value.chosen, has_data: value.has_data })
        .collect();
    if slicer.descending {
        items.reverse();
    }
    if listed.has_blank {
        items.push(SlicerItem { value: None, label: String::new(), chosen: listed.blank, has_data: listed.blank_has_data });
    }
    if slicer.hide_without_data {
        items.retain(|item| item.has_data);
    }
    match slicer.cross_filter {
        CrossFilter::None => items.iter_mut().for_each(|item| item.has_data = true),
        CrossFilter::DataFirst => items.sort_by_key(|item| !item.has_data),
        CrossFilter::InPlace => {}
    }
    Ok(SlicerItems { header, items, filtered: filter.columns.contains_key(&header.column()) })
}

/// The slicers of the workbook, with `shapes` in place of those of `sheet`.
fn every<'a>(host: &'a HostState, sheet: SheetId, shapes: &'a [Shape]) -> impl Iterator<Item = &'a Slicer> {
    host.model().sheets().iter().map(|held| held.id())
        .flat_map(move |held| if held == sheet { shapes } else { host.shapes(held) })
        .filter_map(|shape| shape.slicer.as_deref())
}

fn unlike(name: &str, separator: &str, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(name.to_owned()).chain((1..).map(|n| format!("{name}{separator}{n}"))).find(|name| !taken(name)).expect("a free name")
}

/// Gives the slicers that `shapes` has twice, which are copies, names of their own; and the edits that make each cache
/// a name of the workbook, as Excel has it, while a slicer uses it. The PivotTables of a cache without slicers let it go.
pub(crate) fn settle(host: &HostState, sheet: SheetId, shapes: &mut [Shape]) -> Result<Vec<CellEdit>, String> {
    if shapes.iter().chain(host.shapes(sheet)).all(|shape| shape.slicer.is_none()) {
        return Ok(Vec::new());
    }
    for index in 0..shapes.len() {
        let Some(name) = shapes[index].slicer.as_ref().map(|slicer| slicer.name.clone()) else { continue };
        let held = |name: &str| every(host, sheet, shapes).filter(|slicer| slicer.name.eq_ignore_ascii_case(name)).count();
        if held(&name) > 1 && !host.shapes(sheet).iter().any(|shape| shape.id == shapes[index].id) {
            let free = unlike(name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end(), " ", |name| held(name) > 0);
            shapes[index].name.clone_from(&free);
            shapes[index].slicer.as_mut().expect("a slicer").name = free;
        }
    }
    let caches = |shapes: &[Shape]| every(host, sheet, shapes).map(|slicer| slicer.cache.clone()).collect::<BTreeSet<_>>();
    let (before, after) = (caches(host.shapes(sheet)), caches(shapes));
    let names = host.model().definitions().name_table();
    let set = |name: &String, formula: Option<&str>| CellEdit::SetName { name: name.clone(), scope: NameScope::Workbook, formula: formula.map(str::to_owned) };
    let gone = before.difference(&after).map(String::as_str).collect();
    let mut edits = crate::pivot_slicers::let_go(host, &gone)?;
    edits.extend(before.difference(&after).filter(|name| names.lookup(NameScope::Workbook, name).is_some()).map(|name| set(name, None)));
    edits.extend(after.difference(&before).map(|name| set(name, Some("#N/A"))));
    Ok(edits)
}

/// A name for the cache of a new slicer of the column `title`, unlike those of the workbook and `others`.
pub(crate) fn free_cache(host: &HostState, title: &str, others: &[String]) -> String {
    let names = host.model().definitions().name_table();
    let plain: String = title.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '.' { c } else { '_' }).collect();
    unlike(&format!("Slicer_{plain}"), "", |name| {
        names.lookup(NameScope::Workbook, name).is_some() || others.iter().any(|other| other.eq_ignore_ascii_case(name))
            || every_slicer(host).any(|(_, _, slicer)| slicer.cache.eq_ignore_ascii_case(name))
    })
}

/// A slicer on `sheet` as a new one is, for a column of a table.
pub(crate) fn new_slicer(host: &HostState, sheet: SheetId, title: &str, cache: String, (table, column): (u32, u32)) -> Slicer {
    let held = |name: &str| every_slicer(host).any(|(_, _, slicer)| slicer.name.eq_ignore_ascii_case(name)) || host.shapes(sheet).iter().any(|shape| shape.name == name);
    Slicer {
        name: unlike(title, " ", held),
        caption: Some(title.to_owned()),
        columns: 1,
        row_height: Slicer::ROW_HEIGHT,
        show_caption: true,
        locked: false,
        style: None,
        cache,
        table,
        column,
        descending: false,
        custom_lists: true,
        cross_filter: CrossFilter::default(),
        hide_without_data: false,
        pivot: None,
    }
}

/// The slicers of the workbook's tables with their sheets and shapes.
pub(crate) fn slicers(host: &HostState) -> impl Iterator<Item = (SheetId, u32, &Slicer)> {
    every_slicer(host).filter(|(_, _, slicer)| slicer.pivot.is_none())
}

/// The slicers of the workbook, of tables and of PivotTables.
pub(crate) fn every_slicer(host: &HostState) -> impl Iterator<Item = (SheetId, u32, &Slicer)> {
    host.model().sheets().iter().map(|sheet| sheet.id())
        .flat_map(|sheet| host.shapes(sheet).iter().filter_map(move |shape| Some((sheet, shape.id, shape.slicer.as_deref()?))))
}

/// The edits that put a new slicer at the cell `corner`, `step` steps lower and to the right.
pub(crate) fn place_new(host: &HostState, slicer: Slicer, corner: CellKey, step: usize) -> Result<Vec<CellEdit>, String> {
    let sheet = corner.sheet();
    let corner = DrawingPoint { column: corner.column() - 1, column_offset: 0, row: corner.row() - 1, row_offset: 0 };
    let (left, top, ..) = host.anchor_rectangle(sheet, &ChartAnchor::TwoCell { from: corner, to: corner });
    let point = |from: f64| crate::Points::new(from + 15.0 * step as f64);
    crate::shapes::prepare(host, sheet, host.revision().get(), crate::ShapeChange::AddSlicer { slicer: Box::new(slicer), left: point(left), top: point(top) })
}

impl HostSession {
    /// Insert > Slicer: a slicer for each of these columns, counted from 0, of the table or the PivotTable at `at`. The first has its corner
    /// at the cell `corner` and each next one stands a little lower and to the right.
    pub fn prepare_new_slicers(&self, at: CellKey, columns: &[u32], corner: CellKey) -> Result<Vec<CellEdit>, String> {
        if let Some(pivot) = crate::pivot_design::table_with(self.host(), at) {
            return self.prepare_new_pivot_slicers(&pivot.part, columns, corner);
        }
        let table = self.host().model().definitions().tables().iter().find(|table| table.sheet == at.sheet() && table.area.contains(at))
            .ok_or("Select a cell in a table or a PivotTable first")?;
        if table_filter_area(table).is_none() {
            return Err("A slicer needs a table with a header row".into());
        }
        let (id, sheet) = (table.id, table.sheet);
        let columns = columns.iter().enumerate().map(|(step, column)| {
            let column = *column as usize;
            Ok((step, *table.column_ids.get(column).ok_or("The table has no such column")?, table.columns[column].clone()))
        }).collect::<Result<Vec<_>, String>>()?;
        self.prepare_steps(columns, |host, (step, column, title)| {
            let cache = every(host, sheet, host.shapes(sheet)).find(|slicer| (slicer.table, slicer.column) == (id, column))
                .map_or_else(|| free_cache(host, &title, &[]), |slicer| slicer.cache.clone());
            place_new(host, new_slicer(host, sheet, &title, cache, (id, column)), corner, step)
        })
    }
}
