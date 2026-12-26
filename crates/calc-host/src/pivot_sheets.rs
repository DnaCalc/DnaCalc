//! The worksheets that a PivotTable makes: List Formulas, and Show Report Filter Pages with one for each item (Excel
//! 16.0.20729, 26 December 2026, dc-2y7n7).

use crate::pivot::{append_layout_formats, cache_with_records, fail, free_table_name, page_block_edits, part_names, preflight_output_collapsing, PivotSheet};
use crate::pivot_design::table_with;
use crate::{BeforePaste, BorderPatch, CellEdit, FormatPatch, HostSession};
use calc_doc_model::{SheetEdit, SheetName};
use calc_value::{CellKey, GridArea, SheetId};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The note under the lists: its rows below the word "Note:", and its texts.
const NOTE: [(u32, &str); 4] = [
    (0, "When a cell is updated by more than one formula,"),
    (1, "the value is set by the formula with the last solve order."),
    (3, "To change the solve order for multiple calculated items or fields,"),
    (4, "on the Options tab, in the Calculations group, click Fields, Items, & Sets, and then click Solve Order."),
];

/// One list of the sheet: its heading, the heading of its names, and each name with its formula.
type List = (&'static str, &'static str, Vec<(String, String)>);

impl HostSession {
    /// Plan the worksheet left of `before` that lists the calculated fields and items of the PivotTable at `at`.
    pub fn prepare_pivot_formula_list(&self, at: CellKey, before: SheetId) -> Result<PivotSheet, String> {
        let host = self.host();
        let lists = lists(host, at)?;
        let name = self.next_default_sheet_name();
        let (sheet, insert) = self.prepare_worksheet_insert_at(name.clone(), Some(before)).map_err(|error| error.to_string())?;
        let key = |row: u32, column: u32| CellKey::new(sheet, row, column).map_err(|_| fail("The formulas do not fit on a worksheet"));

        let mut styles = (**host.styles()).clone();
        let title = crate::format::patched_style(&mut styles, 0, &FormatPatch { bold: Some(true), italic: Some(true), ..Default::default() })?;
        let line = BorderPatch { bottom: true, style: "thin".into(), ..Default::default() };
        let heading = crate::format::patched_style(&mut styles, 0, &FormatPatch { bold: Some(true), borders: Some(line), ..Default::default() })?;
        let mut cells = Vec::new();
        let mut row = 1;
        for (about, names, rows) in lists {
            cells.push((key(row, 1)?, crate::tables::text(about), Some(title)));
            for (column, text) in [(1, "Solve Order"), (2, names), (3, "Formula")] {
                cells.push((key(row + 1, column)?, crate::tables::text(text), Some(heading)));
            }
            row += 2;
            for (order, (name, formula)) in rows.into_iter().enumerate() {
                let order = calc_doc_model::FiniteNumber::new(order as f64 + 1.0).expect("a small number");
                cells.push((key(row, 1)?, calc_doc_model::CellInput::Number(order), None));
                cells.push((key(row, 2)?, crate::tables::text(&name), None));
                cells.push((key(row, 3)?, crate::tables::text(&format!("={formula}")), None));
                row += 1;
            }
            row += 1;
        }
        row += 1;
        cells.push((key(row, 1)?, crate::tables::text("Note:"), Some(title)));
        for (below, text) in NOTE {
            cells.push((key(row + below, 2)?, crate::tables::text(text), None));
        }

        let mut edits = vec![insert, CellEdit::Styles(Arc::new(styles))];
        for (at, input, format) in cells {
            edits.push(CellEdit::Set { at, input });
            edits.extend(format.map(|format| CellEdit::SetFormat { at, format: Some(format) }));
        }
        let at = key(1, 1)?;
        Ok(PivotSheet { sheet, name, at, selected: GridArea::cell(at), edits })
    }

    /// Have the columns of the formulas that the last step listed on `sheet` fitted. The note under them does not count.
    pub fn fit_formula_list(&mut self, sheet: SheetId, before: BeforePaste) {
        let cells: Vec<_> = self.host().model().sheet_cells(sheet).into_iter().flatten().map(|(at, _)| at).collect();
        let last = cells.iter().map(|at| at.row()).max().unwrap_or(0).saturating_sub(NOTE[3].0 + 1);
        self.fit_listed(cells.into_iter().filter(|at| at.row() <= last).collect(), before);
    }

    /// Plan the worksheet left of `before` with a copy of the PivotTable at `at` whose report filter `field` shows the item at the
    /// place `item` alone.
    pub fn prepare_pivot_filter_page(&self, at: CellKey, field: u32, item: u32, before: SheetId) -> Result<PivotSheet, String> {
        let host = self.host();
        let table = table_with(host, at).ok_or("Select a cell of a PivotTable first")?;
        let held = host.model().definitions().pivots();
        if !table.unsupported.is_empty() || !held.caches.issues.is_empty() || held.sheets.values().any(|sheet| !sheet.issues.is_empty()) {
            return Err(fail("A PivotTable with parts that are not read cannot be copied"));
        }
        let cache = held.caches.caches.get(&table.cache_id).ok_or_else(|| fail("The source cache is unavailable"))?;
        let used = table.row_fields.iter().chain(&table.column_fields).filter_map(|field| usize::try_from(*field).ok())
            .chain(table.page_fields.iter().map(|page| page.field as usize));
        let cache = cache_with_records(host, cache, host.revision().get(), used)?;
        let caption = calc_engine::pivot::item_label(table, &cache, field as usize, item as usize).map_err(|issue| fail(issue.detail))?;
        let name = self.name_of_page(&caption);
        // Excel lets no one type the name History, but names a page so.
        let free = SheetName::new(excel_text(&name)).map_err(|error| error.to_string())?;
        let (sheet, mut insert) = self.prepare_worksheet_insert_at(self.next_default_sheet_name(), Some(before)).map_err(|error| error.to_string())?;
        if let CellEdit::Sheet(SheetEdit::Insert { name, .. }) = &mut insert {
            *name = free;
        }

        let mut page = table.clone();
        page.name = free_table_name(host)?;
        page.attributes.insert("name".into(), page.name.clone());
        page.part = host.loaded().available_part_name("pivotTables/dnaPivot", "xml", &part_names(held));
        page.slicers.clear();
        // The filters stand from the first row on, with a blank row under them.
        let (_, (rows, _)) = table.page_places(table.page_fields.len() as u32);
        let corner = CellKey::new(sheet, rows + 2, 1).map_err(|_| fail("Invalid pivot cell"))?;
        page.area = GridArea::cell(corner);
        let chosen = page.page_fields.iter_mut().find(|page| page.field == field).ok_or("Choose a report filter of the PivotTable")?;
        chosen.selected_item = Some(item);
        for item in &mut page.fields[field as usize].items {
            item.hidden = false;
        }
        crate::pivot_filter::write_date_texts(host, &mut page, &cache);
        let layout = calc_engine::pivot::layout(&page, &cache).map_err(|issue| fail(issue.detail))?;
        let page = layout.table;
        let pages: Vec<u32> = page.page_fields.iter().map(|page| page.field).collect();

        let mut after = (**held).clone();
        after.caches.caches.insert(cache.id, cache.clone());
        after.sheets.entry(sheet).or_default().tables.push(page.clone());
        let source = crate::pivot::source_area(host, &cache, table.area.first())?;
        if let Some((_, reason)) = preflight_output_collapsing(host, held, &after, source, cache.id, Some(sheet), &[])?.into_iter().find(|(part, _)| *part == page.part) {
            return Err(reason);
        }
        let mut edits = vec![insert];
        edits.extend(page_block_edits(host, &after, &page, &[], &pages, &cache, &[])?.ok_or_else(|| fail("The report filters have no room"))?);
        host.loaded().check_pivot_state(&after).map_err(|error| error.to_string())?;
        append_layout_formats(host, held, &after, cache.id, layout.number_formats, &BTreeSet::new(), None, &mut edits)?;
        edits.push(CellEdit::Pivots(Arc::new(after)));
        Ok(PivotSheet { sheet, name, at: corner, selected: GridArea::cell(CellKey::new(sheet, 1, 1).expect("the first cell")), edits })
    }

    /// The item's name, with a number behind it when a sheet has that name. An item whose name no sheet can have leaves
    /// the ordinary name.
    fn name_of_page(&self, caption: &str) -> String {
        let taken = |name: &str| self.host().model().sheets().iter()
            .any(|sheet| calc_value::workbook_names_equal(&sheet.name().text().to_string_lossy(), name));
        std::iter::once(caption.to_owned()).chain((2..).map(|number| format!("{caption} ({number})")))
            .take_while(|name| SheetName::new(excel_text(name)).is_ok()).find(|name| !taken(name))
            .unwrap_or_else(|| self.next_default_sheet_name())
    }
}

fn excel_text(text: &str) -> calc_value::ExcelText {
    calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())
}

/// The report filters of the PivotTable at `at` as Show Report Filter Pages offers them, with the places of the items
/// that get a page, in their order.
pub fn pivot_filter_pages(host: &crate::HostState, at: CellKey) -> Vec<(u32, Vec<u32>)> {
    let Some(table) = table_with(host, at) else { return Vec::new() };
    table.page_fields.iter().map(|page| {
        let items = table.fields.get(page.field as usize).map_or(&[][..], |field| &field.items);
        let items = items.iter().enumerate().filter(|(_, item)| item.kind == "data" && !item.hidden && !item.missing);
        (page.field, items.map(|(place, _)| place as u32).collect())
    }).collect()
}

fn lists(host: &crate::HostState, at: CellKey) -> Result<[List; 2], String> {
    let table = table_with(host, at).ok_or("Select a cell of a PivotTable first")?;
    let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(|| fail("The source cache is unavailable"))?;
    let fields = cache.fields.iter().filter_map(|field| Some((field.name.clone(), field.attributes.get("formula")?.clone()))).collect();
    let items = cache.calculated_items.iter().map(|own| {
        let places = table.fields.get(own.field as usize).map_or(&[][..], |field| &field.items);
        let place = places.iter().position(|item| item.index == Some(own.item)).ok_or_else(|| fail("A calculated item is not in the PivotTable"))?;
        let name = calc_engine::pivot::item_label(table, cache, own.field as usize, place).map_err(|issue| fail(issue.detail))?;
        let formula = calc_engine::pivot::shown_item_formula(cache, own).map_err(|issue| fail(issue.text()))?;
        Ok((name, formula))
    }).collect::<Result<_, String>>()?;
    Ok([("Calculated Field", "Field", fields), ("Calculated Item", "Item", items)])
}
