//! Show Details: the source rows behind a value of a PivotTable, as a table on a new sheet (Excel 16.0.20625,
//! dc-b4k8c). The rows come from the PivotTable's cache, so a change of the source shows only after a refresh.
//!
//! Excel puts the rows of one item in an order that no rule was found for; here they keep the source's order.
use crate::{CellEdit, FormatPatch, HostSession, HostState};
use calc_doc_model::pivot::{PivotCache, PivotItem, PivotTable};
use calc_doc_model::{Axis, AxisFormat, AxisFormatEdit, CellInput, CellText, FiniteNumber};
use calc_value::{CellKey, CoreRef, GridArea, Selection, SheetId};
use std::sync::Arc;

/// Who asks: Excel gives a person's double-click and a macro's `ShowDetail` different sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailSheet {
    /// `Detail1`, with a heading above the table.
    Person,
    /// `Sheet1`, with the table from A1.
    Macro,
}

/// The rows behind one value, before they are on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotDetail {
    /// The heading a person's sheet has, such as `Details for Sum of Units - Region: East`.
    pub heading: String,
    /// The names of the source's columns.
    pub columns: Vec<String>,
    /// Which columns hold dates.
    pub dates: Vec<bool>,
    /// The rows, one input or blank for each column.
    pub rows: Vec<Vec<Option<CellInput>>>,
}

/// The planned sheet: the edits of one batch, and what the window shows after it.
#[derive(Clone, Debug)]
pub struct PivotDetailSheet {
    /// The identity the new sheet gets when the plan is committed.
    pub sheet: SheetId,
    /// Its name.
    pub name: String,
    /// The batch, the sheet's insertion first.
    pub edits: Vec<CellEdit>,
    /// The table, from its first cell.
    pub selection: Selection,
}

/// Why there is no sheet with the rows. Nothing has changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailRefusal {
    /// The cell is in no PivotTable, or is a cell of one for which Excel does nothing.
    NoValue,
    /// A row or column label: Excel asks for a field to show under it.
    Label,
    /// Excel refuses, with this message.
    Refused(String),
}

impl PivotDetail {
    /// The `count` longest texts that the rows show in `column`, to fit the column to. Two texts of one length are
    /// both kept, because either can be the wider one.
    pub fn longest_texts(&self, host: &HostState, column: usize, count: usize) -> Vec<String> {
        let system = if host.declared_date1904() {
            calc_func::locale::DateSystem::System1904
        } else {
            calc_func::locale::DateSystem::System1900
        };
        let profile = host.options().locale;
        let date = profile.as_ref().map_or_else(|| SHORT_DATE.into(), |profile| profile.short_date_pattern.to_ascii_lowercase());
        let code = if self.dates[column] { date.as_str() } else { "General" };
        let texts: std::collections::BTreeSet<String> = self.rows.iter().filter_map(|row| match row[column].as_ref()? {
            CellInput::Text(text) => Some(text.text().to_string_lossy()),
            CellInput::Logical(logical) => Some(if *logical { "TRUE" } else { "FALSE" }.into()),
            CellInput::Error(code) => Some(code.excel_spelling().into()),
            CellInput::Number(number) => {
                let number = number.get();
                match profile.as_ref() {
                    Some(profile) => calc_func::cell_text(profile, system, &calc_value::CalcValue::number(number), code).ok(),
                    // Without a region a cell shows the bare number.
                    None => Some(crate::automation::formula::edited_digits(number)),
                }
            }
            _ => None,
        }).collect();
        let mut texts: Vec<String> = texts.into_iter().collect();
        texts.sort_by_key(|text| std::cmp::Reverse(text.chars().count()));
        texts.truncate(count);
        texts
    }
}

fn refused(why: impl ToString) -> DetailRefusal {
    DetailRefusal::Refused(why.to_string())
}

const PROTECTED: &str = "Workbook is protected and cannot be changed.";
const NO_ROWS: &str = "The PivotTable report was saved without the underlying data. Use the Refresh Data command to update the report.";
const OFF: &str = "We can't change this part of the PivotTable.";
/// Built-in format 14, the region's short date.
pub const SHORT_DATE: &str = "m/d/yyyy";

fn is_off(value: Option<&String>) -> bool {
    value.is_some_and(|value| value == "0" || value == "false")
}

/// Whether `at` holds the label of an item on the rows or columns.
fn is_item_label(table: &PivotTable, at: CellKey) -> bool {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let (Some(first_row), Some(first_column)) = (number("firstDataRow"), number("firstDataCol")) else { return false };
    let row = at.row() - table.area.first().row();
    let column = at.column() - table.area.first().column();
    let is_item = |fields: &[i32], items: &[calc_doc_model::pivot::PivotAxisItem], position: u32| {
        fields.iter().any(|&field| field >= 0)
            && items.get(position as usize).is_some_and(|item| item.kind == "data" && !item.indexes.is_empty())
    };
    match (row.checked_sub(first_row), column.checked_sub(first_column)) {
        (Some(row), None) => is_item(&table.row_fields, &table.row_items, row),
        // The first row of the table names the axis.
        (None, Some(column)) => row > 0 && is_item(&table.column_fields, &table.col_items, column),
        _ => false,
    }
}

fn input(value: &PivotItem) -> Result<Option<CellInput>, DetailRefusal> {
    let value = calc_engine::pivot::item_value(value).map_err(|issue| refused(issue.detail))?;
    Ok(match value.core_ref() {
        CoreRef::Number(number) => FiniteNumber::new(number).map(CellInput::Number),
        CoreRef::Text(text) => CellText::new(text.clone()).map(CellInput::Text),
        CoreRef::Logical(logical) => Some(CellInput::Logical(logical)),
        CoreRef::Error(code) => Some(CellInput::Error(code)),
        _ => None,
    })
}

/// The rows behind the PivotTable value at `at`.
pub fn pivot_detail(host: &HostState, at: CellKey) -> Result<PivotDetail, DetailRefusal> {
    let pivots = host.model().definitions().pivots();
    let table = pivots.sheet(at.sheet()).into_iter().flat_map(|sheet| &sheet.tables)
        .find(|table| table.area.contains(at))
        .ok_or(DetailRefusal::NoValue)?;
    let off = is_off(table.attributes.get("enableDrill"));
    if is_item_label(table, at) {
        return Err(if off { DetailRefusal::NoValue } else { DetailRefusal::Label });
    }
    let cache = pivots.caches.caches.get(&table.cache_id)
        .ok_or_else(|| refused("The source cache is unavailable (dc-8wp)"))?;
    // Whether the cell is a value shows without the source's rows.
    let shape = |cache: &PivotCache| {
        calc_engine::pivot::value_detail(table, cache, at).map_err(|issue| refused(issue.detail))
    };
    let mut bare = (**cache).clone();
    if let Some(snapshot) = bare.snapshot.as_mut() {
        Arc::make_mut(snapshot).records.clear();
    } else {
        bare.snapshot = Some(Arc::new(calc_doc_model::pivot::PivotSnapshot {
            records: Vec::new(),
            origin: calc_doc_model::pivot::PivotSnapshotOrigin::SourceRead,
            source_revision: host.revision().get(),
            numeric: host.recalc_context().numeric,
        }));
    }
    if shape(&bare)?.is_none() {
        return Err(DetailRefusal::NoValue);
    }
    if off {
        return Err(refused(OFF));
    }
    if cache.snapshot.is_none() && (cache.records_part.is_none() || is_off(cache.attributes.get("saveData"))) {
        return Err(refused(NO_ROWS));
    }
    if cache.source_type != "worksheet" || !cache.unsupported.is_empty() {
        return Err(refused("Showing the rows of this PivotTable's source is not modelled (dc-b4k8c)"));
    }
    let fields = table.row_fields.iter().chain(&table.column_fields)
        .filter_map(|&field| usize::try_from(field).ok())
        .chain(table.page_fields.iter().map(|page| page.field as usize))
        .collect::<Vec<_>>();
    let cache = crate::pivot::cache_with_records(host, cache, host.revision().get(), fields).map_err(refused)?;
    let found = shape(&cache)?.ok_or(DetailRefusal::NoValue)?;
    let mut heading = format!("Details for {}", found.measure);
    for (index, (field, item)) in found.items.iter().enumerate() {
        heading += if index == 0 { " - " } else { ", " };
        heading += &format!("{field}: {item}");
    }

    let count = crate::pivot::worksheet_field_count(&cache)
        .ok_or_else(|| refused("The order of this PivotTable's source fields is not modelled (dc-b4k8c)"))?;
    let records = &cache.snapshot.as_ref().expect("records were read").records;
    let value = |record: &[PivotItem], field: usize| -> Result<PivotItem, DetailRefusal> {
        let held = record.get(field).ok_or_else(|| refused("Pivot records are incomplete (dc-8wp)"))?;
        match held {
            PivotItem::Index(index) => cache.fields[field].items.get(*index as usize).cloned()
                .ok_or_else(|| refused("A saved pivot item index is invalid (dc-8wp)")),
            held => Ok(held.clone()),
        }
    };
    let mut dates: Vec<bool> = cache.fields[..count].iter().map(|field| {
        // A refresh here keeps a date as its number; the field has the format of the source's cells.
        field.attributes.get("numFmtId").and_then(|id| id.parse::<u32>().ok())
            .and_then(|id| {
                host.styles().number_formats.iter().find(|format| format.id == id).map(|format| format.code.as_str())
                    .or_else(|| calc_doc_model::builtin_number_format(id))
            })
            .is_some_and(|code| matches!(calc_func::edited_number(code, None), calc_func::EditedNumber::DateTime { .. }))
    }).collect();
    let mut rows = Vec::with_capacity(found.records.len());
    for index in found.records {
        let mut row = Vec::with_capacity(count);
        for (field, date) in dates.iter_mut().enumerate() {
            let held = value(&records[index], field)?;
            *date |= matches!(held, PivotItem::Date(_));
            row.push(input(&held)?);
        }
        rows.push(row);
    }
    let columns = cache.fields[..count].iter().map(|field| field.name.clone()).collect();
    Ok(PivotDetail { heading, columns, dates, rows })
}

/// The first columns of a new worksheet with these widths, in digits of the Normal font.
pub(crate) fn fitted_columns(host: &HostState, sheet: SheetId, widths: impl Iterator<Item = f64>) -> Result<Vec<CellEdit>, String> {
    let mut edits = Vec::new();
    for (column, width) in widths.enumerate() {
        let stored = calc_value::stored_axis_size_with_digit_width(false, width, host.default_digit_px() as u32).map_err(|error| error.to_string())?;
        let format = AxisFormat::new(stored, false, true).ok_or("A column has an invalid width")?.with_best_fit(true);
        edits.extend(AxisFormatEdit::new(sheet, Axis::Columns, column as u32 + 1, format).map(CellEdit::AxisFormat));
    }
    Ok(edits)
}

impl HostSession {
    /// Plan the sheet with the rows behind the PivotTable value at `at`, left of the PivotTable's sheet. `widths` are
    /// the widths of its columns in digits of the Normal font; a column without one keeps the ordinary width.
    pub fn prepare_pivot_detail(&self, at: CellKey, kind: DetailSheet, widths: &[f64]) -> Result<PivotDetailSheet, DetailRefusal> {
        let host = self.host();
        let detail = pivot_detail(host, at)?;
        if host.structure_protected() {
            return Err(refused(PROTECTED));
        }
        let base = if kind == DetailSheet::Person { "Detail" } else { "Sheet" };
        let name = (1..).map(|n| format!("{base}{n}"))
            .find(|name| !host.model().sheets().iter().any(|sheet| {
                calc_value::workbook_names_equal(&sheet.name().text().to_string_lossy(), name)
            }))
            .expect("a free sheet name");
        let (sheet, insert) = self.prepare_worksheet_insert_at(name.clone(), Some(at.sheet())).map_err(refused)?;
        let top = if kind == DetailSheet::Person { 3 } else { 1 };
        // A value with no source rows gets one empty row.
        let last = top + detail.rows.len().max(1) as u32;
        let key = |row: u32, column: usize| {
            CellKey::new(sheet, row, column as u32 + 1).map_err(|_| refused("The rows do not fit on a worksheet"))
        };
        let area = GridArea::new(key(top, 0)?, key(last, detail.columns.len() - 1)?).map_err(|_| refused("The rows do not fit on a worksheet"))?;

        let mut edits = vec![insert];
        let mut styles = (**host.styles()).clone();
        let mut formats = Vec::new();
        if kind == DetailSheet::Person {
            let bold = FormatPatch { bold: Some(true), ..Default::default() };
            formats.push((key(1, 0)?, crate::format::patched_style(&mut styles, 0, &bold).map_err(refused)?));
        }
        if detail.dates.contains(&true) && !detail.rows.is_empty() {
            let date = FormatPatch { number_format: Some(SHORT_DATE.into()), ..Default::default() };
            let date = crate::format::patched_style(&mut styles, 0, &date).map_err(refused)?;
            for (column, _) in detail.dates.iter().enumerate().filter(|(_, dates)| **dates) {
                for row in top + 1..=last {
                    formats.push((key(row, column)?, date));
                }
            }
        }
        if styles != **host.styles() {
            edits.push(CellEdit::Styles(Arc::new(styles)));
        }
        if kind == DetailSheet::Person {
            edits.push(CellEdit::Set { at: key(1, 0)?, input: crate::tables::text(&detail.heading) });
        }
        for (column, name) in detail.columns.iter().enumerate() {
            edits.push(CellEdit::Set { at: key(top, column)?, input: crate::tables::text(name) });
        }
        for (index, row) in detail.rows.into_iter().enumerate() {
            for (column, input) in row.into_iter().enumerate() {
                if let Some(input) = input {
                    edits.push(CellEdit::Set { at: key(top + 1 + index as u32, column)?, input });
                }
            }
        }
        edits.extend(formats.into_iter().map(|(at, format)| CellEdit::SetFormat { at, format: Some(format) }));
        edits.extend(fitted_columns(host, sheet, widths.iter().copied().take(detail.columns.len())).map_err(refused)?);
        let mut tables = host.model().definitions().tables().to_vec();
        let table = crate::tables::created(host, &tables, area, crate::tables::free_name(&tables), detail.columns);
        tables.push(table);
        edits.push(CellEdit::Tables(tables));
        let selection = Selection { active: Some(area.first()), areas: vec![area] };
        Ok(PivotDetailSheet { sheet, name, edits, selection })
    }
}
