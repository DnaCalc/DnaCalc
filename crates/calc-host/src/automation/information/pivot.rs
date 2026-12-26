//! GET.PIVOT.TABLE, GET.PIVOT.FIELD, GET.PIVOT.ITEM and the items of GET.CELL about a PivotTable.
use super::*;
use crate::automation::pivot_macros as own;
use calc_doc_model::pivot::{PivotCache, PivotTable};
use calc_object_model::{PivotFieldKey, PivotFieldSet};

/// The number Excel has for each summary function of a field's subtotals, in the order of PIVOT.FIELD.PROPERTIES.
const SUBTOTALS: [(&str, u32); 12] = [
    ("defaultSubtotal", 1), ("sumSubtotal", 2), ("countASubtotal", 4), ("avgSubtotal", 8), ("maxSubtotal", 16), ("minSubtotal", 32),
    ("productSubtotal", 64), ("countSubtotal", 128), ("stdDevSubtotal", 256), ("stdDevPSubtotal", 512), ("varSubtotal", 1024),
    ("varPSubtotal", 2048),
];

/// The number an item stands for, where it is one.
fn item_value(table: &PivotTable, cache: &PivotCache, field: u32, place: usize) -> Option<CalcValue> {
    let own = table.fields.get(field as usize)?.items.get(place)?;
    match cache.fields.get(field as usize)?.items.get(own.index? as usize)? {
        calc_doc_model::pivot::PivotItem::Number(value) if own.caption.is_none() => value.parse::<f64>().ok().map(number),
        _ => None,
    }
}

/// Whether a field groups the items of another one, or is made by such a grouping.
fn grouped(cache: &PivotCache, field: u32) -> bool {
    cache.fields.get(field as usize).is_some_and(|own| own.group.is_some() || own.attributes.contains_key("databaseField"))
}

impl<'a> Asking<'a> {
    fn table_at(&self, at: CellKey) -> Option<&'a PivotTable> {
        let state = self.host.model().definitions().pivots();
        state.sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at) || own::page_range(table).is_some_and(|area| area.contains(at)))
    }

    /// The table of that name on the active sheet, or the one around the active cell.
    fn table(&mut self, name: Option<&CalcValue>) -> Result<(&'a PivotTable, &'a PivotCache), Missing> {
        let table = match self.text_of(name)? {
            Some(name) => {
                let sheet = self.current_sheet()?;
                let tables = self.host.model().definitions().pivots().sheet(sheet).into_iter().flat_map(|own| &own.tables);
                tables.into_iter().find(|table| calc_value::workbook_names_equal(&table.name, &name))
            }
            None => self.table_at(self.active_cell()?),
        }.ok_or(NO_SUCH_ITEM)?;
        Ok((table, own::cache_of(self.host, table)?))
    }

    fn field(&mut self, table: &PivotTable, cache: &PivotCache, name: Option<&CalcValue>) -> Result<PivotFieldKey, Missing> {
        let name = self.text_of(name)?.ok_or(NO_SUCH_ITEM)?;
        own::find_field(table, cache, PivotFieldSet::All, &AutoValue::text(&name)).ok_or(NO_SUCH_ITEM)
    }

    pub(super) fn get_pivot_table(&mut self, item: i64, name: Option<&CalcValue>) -> Answer {
        let (table, cache) = self.table(name)?;
        let fields = |set| {
            let keys = match set {
                // Those of the rows, the columns and the report filters, then the values.
                PivotFieldSet::Visible => [PivotFieldSet::Row, PivotFieldSet::Column, PivotFieldSet::Page, PivotFieldSet::Data]
                    .into_iter().flat_map(|set| own::fields_in(table, cache, set)).collect(),
                set => own::fields_in(table, cache, set),
            };
            across(keys.into_iter().filter_map(|key| own::name_of(table, cache, key)).map(|name| text(&name)))
        };
        let area = |area: Option<GridArea>| area.map(|area| text(&a1(area))).ok_or(NOT_AVAILABLE);
        let flag = |name: &str, default| Ok(CalcValue::logical(own::flag(table.attributes.get(name), default)));
        match item {
            1 => cache.attributes.get("refreshedBy").map(|own| text(own)).ok_or(NOT_AVAILABLE),
            2 => cache.attributes.get("refreshedDate").and_then(|own| own.parse::<f64>().ok()).map(number)
                .ok_or_else(|| unmodelled("the date a PivotTable was refreshed")),
            3 => fields(PivotFieldSet::All),
            4 => Ok(number(own::fields_in(table, cache, PivotFieldSet::All).len() as f64)),
            5 => fields(PivotFieldSet::Visible),
            6 => fields(PivotFieldSet::Hidden),
            7 => fields(PivotFieldSet::Row),
            8 => fields(PivotFieldSet::Column),
            9 => fields(PivotFieldSet::Page),
            10 => fields(PivotFieldSet::Data),
            11 => area(Some(table.area)),
            12 => area(Some(table.extent())),
            13 => area(own::row_range(table).filter(|_| !table.row_fields.is_empty())),
            14 => area(own::column_range(table)),
            15 => match table.data_fields.len() {
                0 => Err(NOT_AVAILABLE),
                1 => area(Some(GridArea::cell(table.area.first()))),
                _ => Err(unmodelled("the data header of a PivotTable with several values")),
            },
            16 => area(own::page_range(table)),
            17 => area(own::data_range(table)),
            // The file names the totals by what they add up, and Excel by where they stand (`RowGrand`).
            18 => flag("colGrandTotals", true),
            19 => flag("rowGrandTotals", true),
            20 => Ok(CalcValue::logical(own::flag(cache.attributes.get("saveData"), true))),
            21 => flag("useAutoFormatting", false),
            22 => {
                Ok(text(&own::source_words(self.host.model(), cache)?))
            }
            _ => Err(NO_SUCH_ITEM),
        }
    }

    pub(super) fn get_pivot_field(&mut self, item: i64, rest: &[CalcValue]) -> Answer {
        let (table, cache) = self.table(rest.get(1))?;
        let key = self.field(table, cache, rest.first())?;
        let source = match key { PivotFieldKey::Source(field) => Some(field), _ => None };
        let (kind, place) = own::orientation(table, key);
        let ungrouped = |field: u32| if grouped(cache, field) { Err(unmodelled("a grouped field of a PivotTable")) } else { Ok(()) };
        match item {
            1..=3 => {
                let field = source.ok_or(NOT_AVAILABLE)?;
                let items = own::items_of(self.host, table, field)?;
                let value = |place: usize, label: &str| item_value(table, cache, field, place).unwrap_or_else(|| text(label));
                // A report filter shows one of its items or `(All)`, and all others are hidden.
                if let Some(page) = table.page_fields.iter().find(|page| page.field == field) && item != 1 {
                    if page.selected_item.is_some() || items.iter().any(|(.., shown)| !shown) {
                        return Err(unmodelled("the items of a report filter that filters"));
                    }
                    return if item == 2 { across([text("(All)")]) } else { across(items.iter().map(|(place, label, _)| value(*place, label))) };
                }
                across(items.iter().filter(|(.., shown)| item == 1 || *shown == (item == 2)).map(|(place, label, _)| value(*place, label)))
            }
            // A column that only the values use is hidden itself.
            4 if matches!(key, PivotFieldKey::Source(_)) && place.is_none() => Ok(number(0)),
            4 => Ok(number(kind as f64)),
            5 | 13 | 14 | 17 => {
                ungrouped(source.ok_or(NOT_AVAILABLE)?)?;
                Err(NOT_AVAILABLE)
            }
            6 => {
                let field = table.fields.get(source.ok_or(NOT_AVAILABLE)? as usize).ok_or(NOT_AVAILABLE)?;
                let sum = SUBTOTALS.iter().filter(|(name, _)| own::flag(field.attributes.get(*name), *name == "defaultSubtotal")).map(|(_, bit)| bit).sum::<u32>();
                Ok(number(sum))
            }
            7 => {
                let own = match key {
                    PivotFieldKey::Source(field) => field,
                    PivotFieldKey::Data(place) => table.data_fields.get(place as usize).ok_or(NOT_AVAILABLE)?.field,
                    PivotFieldKey::Values => return Err(NOT_AVAILABLE),
                };
                ungrouped(own)?;
                Ok(number(u8::from(crate::pivot_field_is_numeric(cache, own as usize))))
            }
            // How a value is summed up, what it is shown as, of which field and item, and its number format.
            8 => {
                let PivotFieldKey::Data(place) = key else { return Err(NOT_AVAILABLE) };
                let data = table.data_fields.get(place as usize).ok_or(NOT_AVAILABLE)?;
                let sums = match data.subtotal.as_str() {
                    "sum" => "Sum", "count" => "Count", "average" => "Average", "max" => "Max", "min" => "Min", "product" => "Product",
                    "countNums" => "Count Nums", "stdDev" => "StdDev", "stdDevp" => "StdDevp", "var" => "Var", "varp" => "Varp",
                    own => return Err(unmodelled(format!("the summary {own} of a PivotTable"))),
                };
                let plain = data.extended_show.is_none() && data.attributes.get("showDataAs").is_none_or(|own| own == "normal")
                    && data.attributes.get("numFmtId").is_none_or(|own| own == "0");
                if !plain {
                    return Err(unmodelled("a value of a PivotTable with a calculation or a number format"));
                }
                let none = || CalcValue::error(WorksheetErrorCode::NA);
                across([text(sums), text(""), none(), none(), text("General")])
            }
            9 | 10 => self.pivot_field_area(table, key, item == 9),
            11 | 12 => {
                source.map_or(Ok(()), ungrouped)?;
                Ok(number(1))
            }
            18 => Ok(CalcValue::logical(false)),
            15 => {
                let field = match key {
                    PivotFieldKey::Source(field) => field,
                    PivotFieldKey::Data(place) => table.data_fields.get(place as usize).ok_or(NOT_AVAILABLE)?.field,
                    PivotFieldKey::Values => return Err(NOT_AVAILABLE),
                };
                cache.fields.get(field as usize).map(|own| text(&own.name)).ok_or(NOT_AVAILABLE)
            }
            16 => place.map(|at| number((at + 1) as f64)).ok_or(NOT_AVAILABLE),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    pub(super) fn get_pivot_item(&mut self, item: i64, rest: &[CalcValue]) -> Answer {
        if !(1..=9).contains(&item) {
            return Err(NO_SUCH_ITEM);
        }
        let (table, cache) = self.table(rest.get(2))?;
        let key = self.field(table, cache, rest.get(1))?;
        let name = self.text_of(rest.first())?.ok_or(NO_SUCH_ITEM)?;
        let PivotFieldKey::Source(field) = key else { return Err(NOT_AVAILABLE) };
        let items = own::items_of(self.host, table, field)?;
        let (at, (place, label, shown)) = items.iter().enumerate().find(|(_, (_, label, _))| calc_value::workbook_names_equal(label, &name)).ok_or(NOT_AVAILABLE)?;
        match item {
            2 | 3 if *shown => self.pivot_item_area(table, field, *place, item == 3),
            1 if *shown => Ok(number((at + 1) as f64)),
            1 => Err(NOT_AVAILABLE),
            4..=6 if !grouped(cache, field) => Err(NOT_AVAILABLE),
            7 => Ok(CalcValue::logical(!table.fields.get(field as usize).and_then(|own| own.items.get(*place)).is_some_and(|own| own.collapsed))),
            8 => Ok(CalcValue::logical(*shown)),
            9 if table.fields.get(field as usize).and_then(|own| own.items.get(*place)).is_some_and(|own| own.caption.is_none()) => Ok(text(label)),
            2..=6 | 9 => Err(unmodelled(format!("GET.PIVOT.ITEM({item})"))),
            _ => Err(NO_SUCH_ITEM),
        }
    }

    /// The row or the column of its table that an item of the only field of the rows or the columns has.
    fn pivot_lines(&self, table: &PivotTable, field: u32) -> Result<(bool, Vec<Option<u32>>), Missing> {
        let one = |fields: &[i32]| matches!(fields, [own] if *own == field as i32);
        let (rows, lines) = match (one(&table.row_fields), one(&table.column_fields)) {
            (true, _) => (true, &table.row_items),
            (_, true) => (false, &table.col_items),
            _ => return Err(unmodelled("the cells of a PivotTable's field that shares its rows or columns with others")),
        };
        Ok((rows, lines.iter().map(|line| line.indexes.first().copied().filter(|_| line.kind == "data")).collect()))
    }

    /// The part of a table that belongs to its lines from `first` to `last`: their labels, or their values without totals.
    fn pivot_part(&self, table: &PivotTable, rows: bool, lines: (usize, usize), values: bool) -> Answer {
        let body = own::data_range(table).ok_or(NOT_AVAILABLE)?;
        let start = body.first();
        let (first, last) = (lines.0 as u32, lines.1 as u32);
        let across = if rows { &table.col_items } else { &table.row_items };
        let count = across.iter().filter(|line| line.kind == "data").count().max(1) as u32;
        let cell = |row, column| CellKey::new(start.sheet(), row, column).map_err(|_| NOT_AVAILABLE);
        let (one, other) = match (rows, values) {
            (true, true) => (cell(start.row() + first, start.column())?, cell(start.row() + last, start.column() + count - 1)?),
            (true, false) => (cell(start.row() + first, table.area.first().column())?, cell(start.row() + last, table.area.first().column())?),
            (false, true) => (cell(start.row(), start.column() + first)?, cell(start.row() + count - 1, start.column() + last)?),
            (false, false) => (cell(start.row() - 1, start.column() + first)?, cell(start.row() - 1, start.column() + last)?),
        };
        GridArea::new(one, other).map(|area| text(&a1(area))).map_err(|_| NOT_AVAILABLE)
    }

    /// GET.PIVOT.FIELD 9, the cells of a field's items or of a value, and 10, the cell with its name.
    fn pivot_field_area(&self, table: &PivotTable, key: PivotFieldKey, items: bool) -> Answer {
        let one = |at: Option<CellKey>| at.map(|at| text(&a1(GridArea::cell(at)))).ok_or(NOT_AVAILABLE);
        let first = table.area.first();
        let field = match key {
            PivotFieldKey::Data(_) if table.data_fields.len() == 1 && table.row_fields.len() <= 1 && table.column_fields.len() <= 1 => {
                let count = table.row_items.iter().filter(|line| line.kind == "data").count().max(1);
                return if items { self.pivot_part(table, true, (0, count - 1), true) } else { one(Some(first)) };
            }
            PivotFieldKey::Source(field) => field,
            _ => return Err(unmodelled("the cells of a PivotTable with several values")),
        };
        if let Some(at) = table.page_fields.iter().position(|page| page.field == field) {
            let [_] = table.page_fields.as_slice() else { return Err(unmodelled("the cells of several report filters")) };
            let corner = own::page_range(table).ok_or(NOT_AVAILABLE)?.first();
            return one(CellKey::new(corner.sheet(), corner.row() + at as u32, corner.column() + u32::from(items)).ok());
        }
        if own::orientation(table, key).1.is_none() {
            return Err(NOT_AVAILABLE);
        }
        let (rows, lines) = self.pivot_lines(table, field)?;
        if !items {
            let start = own::data_range(table).ok_or(NOT_AVAILABLE)?.first();
            return one(if rows { CellKey::new(start.sheet(), start.row() - 1, first.column()) } else { CellKey::new(start.sheet(), first.row(), start.column()) }.ok());
        }
        let own = |line: &Option<u32>| line.is_some();
        let (from, to) = (lines.iter().position(own).ok_or(NOT_AVAILABLE)?, lines.iter().rposition(own).ok_or(NOT_AVAILABLE)?);
        self.pivot_part(table, rows, (from, to), false)
    }

    /// GET.PIVOT.ITEM 2, the cell with an item's name, and 3, its values.
    fn pivot_item_area(&self, table: &PivotTable, field: u32, place: usize, values: bool) -> Answer {
        if table.data_fields.len() > 1 {
            return Err(unmodelled("the cells of a PivotTable with several values"));
        }
        let (rows, lines) = self.pivot_lines(table, field)?;
        let at = lines.iter().position(|own| *own == Some(place as u32)).ok_or(NOT_AVAILABLE)?;
        self.pivot_part(table, rows, (at, at), values)
    }

    /// GET.CELL 54 the PivotTable around a cell, 55 what the cell is in it, 56 its field and 61 its item.
    pub(super) fn pivot_place(&self, item: i64, at: CellKey) -> Answer {
        let Some(table) = self.table_at(at) else { return Err(NOT_AVAILABLE) };
        if item == 54 {
            return Ok(text(&table.name));
        }
        let cache = own::cache_of(self.host, table)?;
        let cell = crate::pivot_cell::pivot_cell(self.host, at);
        let name = |key| own::name_of(table, cache, key).map(|name| text(&name)).ok_or(NOT_AVAILABLE);
        let inside = |area: Option<GridArea>| area.is_some_and(|area| area.contains(at));
        // Only the labels and the values are certain; what the other cells of the frame are waits for Excel's answers.
        match cell {
            Some(cell) if inside(own::data_range(table)) && !cell.heading => match item {
                55 => Ok(number(8)),
                // What it is a value of stands in both places.
                _ => cell.value.map(PivotFieldKey::Data).map_or(Err(NOT_AVAILABLE), name),
            },
            Some(cell) if cell.label.is_some() => {
                let field = cell.label.ok_or(NOT_AVAILABLE)?;
                match item {
                    55 => Ok(number(if table.row_fields.contains(&(field as i32)) { 4 } else { 5 })),
                    56 => name(PivotFieldKey::Source(field)),
                    _ => Err(unmodelled("the item a PivotTable's cell shows")),
                }
            }
            _ => Err(unmodelled("what this cell of a PivotTable is")),
        }
    }
}
