//! Explicit pivot refresh commands. Source formulas must supply current calculated values;
//! file caches, stale results and refusals never become refresh inputs.
use crate::{CellEdit, HostState, ProjectedValue, ProjectionRequest, project};
use calc_doc_model::pivot::*;
use calc_value::{CalcValue, CellKey, CoreRef, GridArea, SheetId};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Read-only comparison of one PivotTable cache with its worksheet source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotCacheInspection {
    /// Workbook name of the PivotTable.
    pub name: String,
    /// The bound worksheet source, when the cache supplies one.
    pub source: Option<GridArea>,
    /// Last refresh metadata retained by the file.
    pub saved_refresh: Option<String>,
    /// When this host read the current cache, if the carrier supplied a clock.
    pub observed_refresh_unix_ms: Option<u64>,
    /// Whether all inspected records agree, when the comparison was available.
    pub source_matches: Option<bool>,
    /// Why the source comparison could not be made.
    pub unavailable: Option<String>,
}

pub use calc_engine::pivot::DataReference as PivotDataReference;

/// The visible row, column and value-field identities for a pointed PivotTable cell.
pub fn data_reference(host: &HostState, at: CellKey) -> Option<PivotDataReference> {
    calc_engine::pivot::data_reference(host.model().definitions().pivots(), at)
}

#[derive(Debug)]
pub(crate) struct RefreshTime {
    snapshot: std::sync::Weak<PivotSnapshot>,
    unix_ms: u64,
}

fn observe_refresh(host: &HostState, snapshot: &Arc<PivotSnapshot>) {
    let Some(unix_ms) = host.observation_clock.and_then(|clock| clock()) else {
        return;
    };
    let mut times = host.pivot_refresh_times.borrow_mut();
    times.retain(|time| time.snapshot.strong_count() != 0);
    if times.len() == 100 {
        times.pop_front();
    }
    times.push_back(RefreshTime {
        snapshot: Arc::downgrade(snapshot),
        unix_ms,
    });
}

/// Compare the saved cache to current workbook values without refreshing or publishing it.
pub fn inspect_cache(
    host: &HostState,
    at: CellKey,
    mut admit: impl FnMut(u64) -> bool,
) -> Result<PivotCacheInspection, String> {
    let pivots = host.model().definitions().pivots();
    let table = pivots
        .tables()
        .find(|table| table.area.contains(at))
        .ok_or_else(|| fail("Select a cell inside the PivotTable"))?;
    let cache = pivots
        .caches
        .caches
        .get(&table.cache_id)
        .ok_or_else(|| fail("The PivotTable has no cache"))?;
    let saved_refresh = cache
        .attributes
        .get("refreshedDateIso")
        .or_else(|| cache.attributes.get("refreshedDate"))
        .cloned();
    let observed_refresh_unix_ms = cache.snapshot.as_ref().and_then(|snapshot| {
        let snapshot = Arc::downgrade(snapshot);
        host.pivot_refresh_times
            .borrow()
            .iter()
            .rev()
            .find(|time| time.snapshot.ptr_eq(&snapshot))
            .map(|time| time.unix_ms)
    });
    let source = source_area(host, cache, table.area.first());
    let comparison = match &source {
        Ok(area) => compare_cache(host, cache, *area, &mut admit),
        Err(reason) => Err(reason.clone()),
    };
    let (source_matches, unavailable) = match comparison {
        Ok(matches) => (Some(matches), None),
        Err(reason) => (None, Some(reason)),
    };
    Ok(PivotCacheInspection {
        name: table.name.clone(),
        source: source.ok(),
        saved_refresh,
        observed_refresh_unix_ms,
        source_matches,
        unavailable,
    })
}

fn compare_cache(
    host: &HostState,
    cache: &PivotCache,
    area: GridArea,
    admit: &mut impl FnMut(u64) -> bool,
) -> Result<bool, String> {
    let expected = area.row_count().saturating_sub(1) as usize;
    let imported;
    let records = if let Some(snapshot) = &cache.snapshot {
        snapshot.records.as_slice()
    } else {
        // Decode at most the source size plus one record to detect a longer saved cache.
        let limit = (expected + 1).min(100_000);
        if !admit((limit as u64).saturating_mul(cache.fields.len() as u64)) {
            return Err(fail("The saved pivot records exceed the inspection budget"));
        }
        imported = host
            .loaded()
            .pivot_records(cache.id, limit)
            .map_err(|issue| fail(issue.detail))?;
        if imported.truncated && imported.records.len() > expected {
            return Ok(false);
        }
        if imported.truncated
            || imported
                .declared_count
                .is_some_and(|n| n != imported.records.len() as u64)
        {
            return Err(fail("The saved pivot records are incomplete"));
        }
        imported.records.as_slice()
    };
    if records.len() != expected {
        return Ok(false);
    }
    let fields = worksheet_field_count(cache)
        .ok_or_else(|| fail("The cache source fields are not in worksheet order"))?;
    if fields as u32 != area.column_count() {
        return Ok(false);
    }
    let charge = |admit: &mut dyn FnMut(u64) -> bool| {
        admit(u64::from(area.column_count()))
            .then_some(())
            .ok_or_else(|| fail("The worksheet source exceeds the inspection budget"))
    };
    charge(admit)?;
    let headers = source_names(host, area)?;
    if headers
        .iter()
        .zip(&cache.fields)
        .any(|(name, field)| !text_equal(name, &field.name))
    {
        return Ok(false);
    }
    for (record, row) in records
        .iter()
        .zip(area.first().row() + 1..=area.last().row())
    {
        charge(admit)?;
        for (field, value) in read_row(host, area, row)?.iter().enumerate() {
            if cache_record_key(cache, record, field)? != key(&item(value)?)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn cache_record_key(
    cache: &PivotCache,
    record: &[PivotItem],
    field: usize,
) -> Result<(u8, String), String> {
    let item = record
        .get(field)
        .ok_or_else(|| fail("A cache record is missing a source field"))?;
    match item {
        PivotItem::Index(index) => {
            let item = cache
                .fields
                .get(field)
                .and_then(|field| field.items.get(*index as usize))
                .ok_or_else(|| fail("A cache record refers to an unavailable shared item"))?;
            key(item)
        }
        item => key(item),
    }
}
fn fail(detail: impl AsRef<str>) -> String {
    format!("{} (dc-8wp)", detail.as_ref())
}
fn model_fail(detail: impl AsRef<str>) -> String {
    format!("{} (dc-8wp.19)", detail.as_ref())
}
fn observed(cell: &crate::ProjectedCell) -> Result<CalcValue, String> {
    match cell.value() {
        ProjectedValue::Empty => Ok(CalcValue::empty()),
        ProjectedValue::Literal(v) => Ok(v.clone()),
        ProjectedValue::Calculated { value, calculation }
            if !calculation.reads_external_links() && !calculation.held_by_circular_rule() =>
        {
            Ok(value.clone())
        }
        _ => Err(fail(
            "Calculate the source formulas before refreshing; saved caches, stale values and refused formulas cannot supply source data",
        )),
    }
}
/// Whether a number in the cell at `at` is a date for a PivotTable: its number format shows a date or a time.
fn shows_a_date(host: &HostState, at: CellKey) -> bool {
    !host.declared_date1904()
        && host.number_format(at).is_some_and(|code| {
            matches!(calc_func::edited_number(code, None), calc_func::EditedNumber::DateTime { .. })
        })
}
fn item(value: &CalcValue) -> Result<PivotItem, String> {
    if value.image_value().is_some() {
        return Err(fail(
            "Picture source values are not modelled for pivot caches",
        ));
    }
    Ok(match value.core_ref() {
        CoreRef::Empty => PivotItem::Missing,
        CoreRef::Number(n) if n.is_finite() && !value.is_excel_overflow() => {
            PivotItem::Number(n.to_string())
        }
        CoreRef::Text(s) => PivotItem::Text(
            String::from_utf16(s.utf16_code_units())
                .map_err(|_| fail("Unpaired UTF-16 source labels are not modelled"))?,
        ),
        CoreRef::Logical(b) => PivotItem::Boolean(b),
        CoreRef::Error(e) => PivotItem::Error(e.excel_spelling().into()),
        _ => return Err(fail("This source value cannot be stored in a pivot cache")),
    })
}
fn key(item: &PivotItem) -> Result<(u8, String), String> {
    Ok(match item {
        PivotItem::Missing => (0, String::new()),
        PivotItem::Number(_) | PivotItem::Date(_) => (
            1,
            match item {
                PivotItem::Date(_) => item.date_serial(),
                PivotItem::Number(s) => s.parse::<f64>().ok(),
                _ => None,
            }
            .filter(|n| n.is_finite())
            .map(|n| format!("{:016x}", if n == 0. { 0 } else { n.to_bits() }))
            .ok_or_else(|| fail("Invalid saved numeric cache item"))?,
        ),
        PivotItem::Text(s) => (2, s.clone()),
        PivotItem::Boolean(b) => (3, u8::from(*b).to_string()),
        PivotItem::Error(s) => (4, s.clone()),
        _ => {
            return Err(fail(
                "Grouped, date and unknown cache items need measured refresh semantics",
            ));
        }
    })
}
fn read_row(host: &HostState, area: GridArea, row: u32) -> Result<Vec<CalcValue>, String> {
    let cells = (area.first().column()..=area.last().column())
        .map(|c| CellKey::new(area.sheet(), row, c).expect("source bounds"))
        .collect();
    let page = project(host, &ProjectionRequest { cells }).map_err(|e| e.to_string())?;
    page.cells().iter().map(observed).collect()
}
pub(crate) fn source_area(
    host: &HostState,
    cache: &PivotCache,
    origin: CellKey,
) -> Result<GridArea, String> {
    if cache.source_type != "worksheet" {
        return Err(fail("Only worksheet source data can be refreshed"));
    }
    if let Some(part) = &cache.source_part {
        return Err(fail(&format!("The source data is in another workbook, {part}, which can't be read here")));
    }
    let quote = |name: &str| format!("'{}'", name.replace('\'', "''"));
    if let Some(name) = &cache.source_name {
        if let Some(table) = host.model().definitions().tables().iter().find(|t| {
            t.name.eq_ignore_ascii_case(name) || t.display_name.eq_ignore_ascii_case(name)
        }) {
            return table_records(table);
        }
    }
    let reference = match (&cache.source_sheet, &cache.source_range, &cache.source_name) {
        (Some(sheet), _, Some(name)) => format!("{}!{name}", quote(sheet)),
        (_, _, Some(name)) => name.clone(),
        (Some(sheet), Some(range), _) => format!("{}!{range}", quote(sheet)),
        _ => return Err(fail("The cache has no worksheet source reference")),
    };
    // A name without a worksheet is the workbook's, whatever name the PivotTable's own worksheet has.
    let names = host.model().definitions().name_table();
    let shadows = |sheet: SheetId| cache.source_name.as_ref()
        .is_some_and(|name| cache.source_sheet.is_none() && names.lookup(calc_doc_model::NameScope::Sheet(sheet), name).is_some());
    let origin = match &cache.source_name {
        Some(name) if shadows(origin.sheet()) && names.lookup(calc_doc_model::NameScope::Workbook, name).is_some() => {
            host.sheets().iter().find(|sheet| !shadows(sheet.id())).and_then(|sheet| CellKey::new(sheet.id(), 1, 1).ok())
                .ok_or_else(|| fail("Every worksheet has a name of its own like the PivotTable's source, which can't be told apart"))?
        }
        _ => origin,
    };
    match host.resolve_reference_text(origin, &reference) {
        calc_fml::reference::TextReference::Area(area) => Ok(area),
        _ => Err(fail(
            "The pivot source name or worksheet range is unavailable",
        )),
    }
}
fn distinct_group_labels(items: &[PivotItem]) -> bool {
    let mut order: Vec<_> = items.iter().collect();
    let mut undecided = false;
    let mut compare = |a: &PivotItem, b: &PivotItem| match (a, b) {
        (PivotItem::Missing, PivotItem::Missing) => std::cmp::Ordering::Equal,
        (PivotItem::Missing, _) => std::cmp::Ordering::Greater,
        (_, PivotItem::Missing) => std::cmp::Ordering::Less,
        (PivotItem::Text(a), PivotItem::Text(b)) => calc_fml::text_order(
            &a.encode_utf16().collect::<Vec<_>>(),
            &b.encode_utf16().collect::<Vec<_>>(),
        )
        .unwrap_or_else(|| {
            undecided = true;
            std::cmp::Ordering::Equal
        }),
        _ => {
            undecided = true;
            std::cmp::Ordering::Equal
        }
    };
    order.sort_by(|a, b| compare(a, b));
    let unique = order
        .windows(2)
        .all(|pair| compare(pair[0], pair[1]) != std::cmp::Ordering::Equal);
    unique && !undecided
}
pub(crate) fn worksheet_field_count(cache: &PivotCache) -> Option<usize> {
    let source_field = |field: &PivotCacheField| {
        !matches!(
            field.attributes.get("databaseField").map(String::as_str),
            Some("0" | "false")
        )
    };
    let count = cache
        .fields
        .iter()
        .take_while(|field| source_field(field))
        .count();
    (!cache.fields[count..].iter().any(source_field)).then_some(count)
}

/// Read every source field, preserving cache item identities and recording actual values only.
fn snapshot(
    host: &HostState,
    cache: &PivotCache,
    area: GridArea,
) -> Result<PivotCache, String> {
    if area.cell_count() > 1_000_000 || area.row_count() > 100_001 {
        return Err(fail(
            "Refresh exceeds its budget of 100,000 source records or 1,000,000 source cells",
        ));
    }
    let source_count = worksheet_field_count(cache)
        .filter(|&count| count == area.column_count() as usize)
        .ok_or_else(|| fail("The source column count or grouped-field order changed"))?;
    if host.declared_date1904()
        && cache
            .fields
            .iter()
            .any(|field| field.attributes.contains_key("formula"))
    {
        return Err(fail(
            "Calculated pivot fields in the 1904 date system are not modelled",
        ));
    }
    // The names the source's headers give its fields, as Excel names them (see `source_names`).
    let names = source_names(host, area)?;
    for (name, field) in names.iter().zip(&cache.fields[..source_count]) {
        if !text_equal(name, &field.name) {
            return Err(fail(
                "The source header names changed; field remapping is not modelled",
            ));
        }
    }
    for field in &cache.fields[..source_count] {
        if let Some(items) = field
            .group
            .as_ref()
            .and_then(|group| group.numeric_items.as_ref())
        {
            if !distinct_group_labels(items) {
                return Err(fail("Ambiguous numeric group labels are not modelled"));
            }
        }
    }
    for field in &cache.fields[source_count..] {
        if let Some(group) = field
            .group
            .as_ref()
            .filter(|group| group.discrete.is_some())
        {
            let base = group
                .attributes
                .get("base")
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|&base| base < source_count)
                .ok_or_else(|| fail("Invalid discrete grouping base"))?;
            if !distinct_group_labels(&field.items)
                || !distinct_group_labels(&cache.fields[base].items)
            {
                return Err(fail("Ambiguous discrete group labels are not modelled"));
            }
        }
    }
    let mut cache = cache.clone();
    let tracked_unused: Vec<_> = cache
        .fields
        .iter()
        .map(|field| !field.unused_items.is_empty())
        .collect();
    if tracked_unused.iter().any(|tracked| *tracked) && !cache.calculated_items.is_empty() {
        return Err(fail(
            "Calculated and retained items together are not modelled",
        ));
    }
    if tracked_unused.iter().any(|tracked| *tracked)
        && !matches!(
            cache
                .attributes
                .get("missingItemsLimit")
                .map(String::as_str),
            Some("32500" | "0") | None
        )
    {
        return Err(fail("This unused-item retention limit is not modelled"));
    }
    let mut indexes = Vec::new();
    for field in &cache.fields {
        let mut map = BTreeMap::new();
        for (i, item) in field.items.iter().enumerate() {
            map.entry(key(item)?).or_insert(i as u32);
        }
        indexes.push(map);
    }
    let mut records = Vec::new();
    // Whether the cells of a style show their number as a date. A 1904 workbook keeps its dates as numbers here.
    let mut dated = BTreeMap::new();
    // One format for all dates of a field is the field's. With several it states none (Excel 16.0.20625, 23 December
    // 2026, dc-2y7n7).
    let mut date_formats = vec![BTreeSet::new(); source_count];
    for row in area.first().row() + 1..=area.last().row() {
        let values = read_row(host, area, row)?;
        let mut record = Vec::new();
        for (field, value) in values.iter().enumerate() {
            let at = CellKey::new(area.sheet(), row, area.first().column() + field as u32).expect("source bounds");
            let mut value = item(value)?;
            let mut format = None;
            if let PivotItem::Number(number) = &value
                && let Some(shown) = *dated.entry(host.cell_style(at))
                    .or_insert_with(|| shows_a_date(host, at).then(|| host.number_format_id(at).unwrap_or(0)))
                && let Some(date) = number.parse().ok().and_then(PivotItem::of_date_serial)
            {
                value = date;
                format = Some(shown);
            }
            let next = cache.fields[field].items.len() as u32;
            let index = *indexes[field].entry(key(&value)?).or_insert_with(|| {
                cache.fields[field].items.push(value);
                next
            });
            if let Some(format) = format {
                date_formats[field].insert(format);
            }
            record.push(PivotItem::Index(index));
        }
        for field in &cache.fields[source_count..] {
            if field.group.is_none() && field.attributes.contains_key("formula") {
                record.push(PivotItem::Missing);
                continue;
            }
            let group = field
                .group
                .as_ref()
                .ok_or_else(|| fail("A grouped cache field is missing its definition"))?;
            let base = group
                .attributes
                .get("base")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|i| *i < source_count)
                .ok_or_else(|| fail("Invalid grouped source field"))?;
            if let Some(discrete) = &group.discrete {
                let PivotItem::Index(index) = record[base] else {
                    return Err(fail("Invalid discrete grouping source"));
                };
                let mapped = discrete
                    .get(index as usize)
                    .copied()
                    .filter(|&index| (index as usize) < field.items.len())
                    .ok_or_else(|| fail("New source items in a discrete group are not modelled"))?;
                record.push(PivotItem::Index(mapped));
                continue;
            }
            let range = group
                .range
                .as_ref()
                .ok_or_else(|| fail("A grouped date range is unavailable"))?;
            let date = match values[base].core_ref() {
                CoreRef::Number(n) if n.is_finite() => n,
                _ => return Err(fail("Grouping nonnumeric date values is not modelled")),
            };
            let system = if host.declared_date1904() {
                calc_func::locale::DateSystem::System1904
            } else {
                calc_func::locale::DateSystem::System1900
            };
            let bound = |name: &str| -> Result<f64, String> {
                let date = range
                    .get(name)
                    .ok_or_else(|| fail("Missing grouping bound"))?;
                if !date
                    .split('-')
                    .next()
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_some_and(|year| (1900..=9999).contains(&year))
                {
                    return Err(fail("Invalid grouping year"));
                }
                let serial = PivotItem::Date(date.clone())
                    .date_serial()
                    .ok_or_else(|| fail("Invalid grouping bound"))?;
                Ok(if host.declared_date1904() {
                    serial - 1462.0
                } else {
                    serial
                })
            };
            let start = bound("startDate")?;
            let end = bound("endDate")?;
            if start > end {
                return Err(fail("Invalid grouping range"));
            }
            let min_date = calc_func::locale::excel_serial_from_ymd(system, 1900, 1, 1)
                .ok_or_else(|| fail("Invalid date system"))?;
            let max_date = calc_func::locale::excel_serial_from_ymd(system, 9999, 12, 31)
                .ok_or_else(|| fail("Invalid date system"))?
                + 1.0;
            if date < min_date || date >= max_date {
                return Err(fail("Invalid grouped date"));
            }
            let (year, month, day) = calc_func::locale::ymd_from_excel_serial(system, date)
                .ok_or_else(|| fail("Invalid grouped date"))?;
            let seven_day = range.get("groupBy").is_some_and(|v| v == "days")
                && range.get("groupInterval").is_some_and(|v| v == "7");
            if !seven_day && (date < start || date > end) {
                return Err(fail(
                    "Dates outside the saved grouping range are not modelled",
                ));
            }
            let index = match range.get("groupBy").map(String::as_str) {
                Some("days") if seven_day => {
                    if date.floor() < start {
                        Some(0)
                    } else if date.floor() > end {
                        Some(field.items.len() - 1)
                    } else {
                        Some(((date.floor() - start) / 7.0).floor() as usize + 1)
                    }
                }
                Some("days") => {
                    // The saved day labels cover a leap year, so March follows February 29.
                    let first = calc_func::locale::excel_serial_from_ymd(system, 2000, 1, 1);
                    let current =
                        calc_func::locale::excel_serial_from_ymd(system, 2000, month, day);
                    first
                        .zip(current)
                        .map(|(first, current)| (current - first) as usize + 1)
                }
                Some("months") => usize::try_from(month).ok(),
                Some("quarters") => usize::try_from((month - 1) / 3 + 1).ok(),
                Some("years") => {
                    let start = range
                        .get("startDate")
                        .and_then(|v| v.split('-').next())
                        .and_then(|v| v.parse::<i64>().ok())
                        .ok_or_else(|| fail("Invalid grouping year"))?;
                    usize::try_from(year - start + 1).ok()
                }
                _ => None,
            }
            .filter(|i| {
                if seven_day {
                    *i < field.items.len()
                } else {
                    *i > 0 && *i + 1 < field.items.len()
                }
            })
            .ok_or_else(|| fail("The grouped date is outside its saved items"))?;
            record.push(PivotItem::Index(index as u32));
        }
        if cache.calculated_items.iter().any(|item| {
            matches!(record.get(item.field as usize),
            Some(PivotItem::Index(index)) if *index == item.item)
        }) {
            return Err(fail(
                "A calculated item that also occurs in source data is not modelled",
            ));
        }
        records.push(record);
    }
    for (field, formats) in cache.fields.iter_mut().zip(date_formats) {
        let Some(&format) = formats.first() else { continue };
        if formats.len() > 1 {
            field.attributes.insert("numFmtId".into(), "0".into());
        } else if field.attributes.get("numFmtId").is_none_or(|id| id == "0") {
            field.attributes.insert("numFmtId".into(), format.to_string());
        }
    }
    if cache.fields.iter().map(|f| f.items.len()).sum::<usize>() > 100_000 {
        return Err(fail(
            "Refreshed shared items exceed the cache reader budget of 100,000",
        ));
    }
    let retaining_items = cache.calculated_items.is_empty()
        && matches!(cache.attributes.get("missingItemsLimit").map(String::as_str), None | Some("32500"));
    for (index, field) in cache.fields[..source_count].iter_mut().enumerate() {
        field.shared_items = Some(field.items.len() as u32);
        if retaining_items {
            let used: std::collections::BTreeSet<_> = records
                .iter()
                .filter_map(|record| match record[index] {
                    PivotItem::Index(item) => Some(item),
                    _ => None,
                })
                .collect();
            let unused: Vec<_> = (0..field.items.len() as u32)
                .filter(|item| !used.contains(item))
                .collect();
            field.unused_items = unused;
        }
    }
    cache.record_count = Some(records.len() as u64);
    let snapshot = Arc::new(PivotSnapshot {
        records,
        origin: PivotSnapshotOrigin::SourceRead,
        source_revision: host.revision().get(),
        numeric: host.recalc_context().numeric,
    });
    observe_refresh(host, &snapshot);
    cache.snapshot = Some(snapshot);
    Ok(cache)
}
fn overlaps(a: GridArea, b: GridArea) -> bool {
    a.intersection(b).is_some()
}
/// The cells of `area` that hold something once `pending`, edits of cells that go before this change, are made.
fn filled_after(host: &HostState, area: GridArea, pending: &[CellEdit]) -> BTreeSet<CellKey> {
    let mut filled: BTreeSet<CellKey> = host.model().cells(area).into_iter().flatten().map(|(at, _)| at).collect();
    for edit in pending {
        match edit {
            CellEdit::Clear { area } => filled.retain(|at| !area.contains(*at)),
            CellEdit::Set { at, .. } if area.contains(*at) => {
                filled.insert(*at);
            }
            _ => {}
        }
    }
    filled
}
/// Whether a dynamic array fills a cell of `area` once `pending` is made: one whose formula goes takes its cells along.
fn spilled_after(host: &HostState, area: GridArea, pending: &[CellEdit]) -> bool {
    let gone = |anchor: CellKey| pending.iter().any(|edit| match edit {
        CellEdit::Clear { area } => area.contains(anchor),
        CellEdit::Set { at, input } => *at == anchor && !matches!(input, calc_doc_model::CellInput::Formula(_)),
        _ => false,
    });
    host.engine.spills().map(|spill| spill.area())
        .chain(host.model().definitions().arrays_meeting(area).filter(|array| array.kind() != calc_doc_model::ArrayKind::Legacy).map(|array| array.area()))
        .any(|spilled| overlaps(area, spilled) && !gone(spilled.first()))
}
/// Checks where each pivot of the cache will sit. A hard problem (protection, the source, a table, an array, a
/// spill, merged cells) is an error; the protection of the sheet `let_through` was asked for this change already. Output that would grow over another pivot or over nonblank cells is not: Excel
/// lets the pivot take one cell, so those pivots are returned with the reason, for [`collapse`].
fn preflight_output_collapsing(
    host: &HostState,
    before: &PivotState,
    after: &PivotState,
    source: GridArea,
    cache_id: u32,
    let_through: Option<SheetId>,
    pending: &[CellEdit],
) -> Result<Vec<(String, String)>, String> {
    if after
        .tables()
        .filter(|t| {
            after
                .caches
                .caches
                .get(&t.cache_id)
                .is_some_and(|c| c.snapshot.is_some())
        })
        .map(|t| t.area.cell_count())
        .sum::<u64>()
        > 1_000_000
    {
        return Err(fail(
            "Refreshed pivot output exceeds the workbook budget of 1,000,000 cells",
        ));
    }
    let changed = after
        .tables()
        .filter(|t| t.cache_id == cache_id)
        .collect::<Vec<_>>();
    // The merged labels of the tables themselves go with them.
    let own_merges: Vec<GridArea> = before.tables().filter(|table| table.cache_id == cache_id).flat_map(|table| merged_labels(table).0).collect();
    let mut blocked = Vec::new();
    for (index, table) in changed.iter().enumerate() {
        let area = table.area;
        if let_through != Some(area.sheet()) {
            crate::can_edit(host, area.first())?;
        }
        if overlaps(area, source) {
            return Err(fail("Pivot output cannot overlap its source data"));
        }
        if host
            .model()
            .definitions()
            .tables()
            .iter()
            .any(|t| overlaps(area, t.area))
            || host.model().definitions().arrays_meeting(area).any(|array| array.kind() == calc_doc_model::ArrayKind::Legacy)
        {
            return Err(fail(
                "Pivot output cannot overwrite a table or array result",
            ));
        }
        // Merged cells, also empty ones, and a spilled array are no room either (Excel 16.0.20625, dc-2y7n7).
        if host.merged_areas(area.sheet()).iter().any(|merged| overlaps(area, *merged) && !own_merges.contains(merged)) || spilled_after(host, area, pending) {
            blocked.push((table.part.clone(), fail("Merged cells or a spilled array stand in the way of this pivot")));
            continue;
        }
        if changed
            .iter()
            .skip(index + 1)
            .any(|t| overlaps(area, t.area))
            || after
                .tables()
                .any(|t| t.cache_id != cache_id && overlaps(area, t.area))
        {
            blocked.push((
                table.part.clone(),
                fail("There is not enough space between pivot tables"),
            ));
            continue;
        }
        let old = before
            .tables()
            .find(|t| t.part == table.part)
            .map_or_else(Vec::new, |t| {
                let filters = if t.collapsed { 0 } else { t.page_fields.len() };
                [vec![t.area], page_cells(t, t.area.first(), filters).unwrap_or_default()].concat()
            });
        let others: Vec<_> = filled_after(host, area, pending).into_iter().filter(|at| !old.iter().any(|old| old.contains(*at))).collect();
        // A table takes its first cell also without room. A new one doesn't write over what it holds; a moved one does
        // (Excel 16.0.20625, pivot-edges.tsv).
        if old.is_empty() && others.contains(&area.first()) {
            return Err(fail("There is already data in the first cell of the PivotTable's new place. Clear or move it first"));
        }
        if others.iter().any(|at| *at != area.first()) {
            blocked.push((
                table.part.clone(),
                fail("Move the cells beside this pivot before refreshing into a larger range"),
            ));
        }
    }
    Ok(blocked)
}
/// [`preflight_output_collapsing`] for callers that cannot collapse a pivot: any blocked pivot is an error.
fn preflight_output(
    host: &HostState,
    before: &PivotState,
    after: &PivotState,
    source: GridArea,
    cache_id: u32,
) -> Result<(), String> {
    match preflight_output_collapsing(host, before, after, source, cache_id, None, &[])?
        .into_iter()
        .next()
    {
        Some((_, reason)) => Err(reason),
        None => Ok(()),
    }
}
/// Excel's answer to a pivot that has no room for its output: it shows one cell, the top-left, holding an error, and
/// keeps its fields. The pivots named by `blocked` (their parts) are reduced to that cell in `after`.
fn collapse(after: &mut PivotState, blocked: &[(String, String)]) {
    for tables in after.sheets.values_mut() {
        for table in &mut tables.tables {
            if blocked.iter().any(|(part, _)| *part == table.part) {
                for name in ["rowPageCount", "colPageCount"] {
                    table.location.remove(name);
                }
                for name in ["firstHeaderRow", "firstDataRow", "firstDataCol"] {
                    table.location.insert(name.into(), "0".into());
                }
                table.area = GridArea::cell(table.area.first());
                table.collapsed = true;
            }
        }
    }
}
// The captured no-preservation refresh removes direct fills from data cells. Apply this to
// known point-style coordinates; other formatting and ranges without point records remain open.
fn direct_data_fills_to_clear(
    host: &HostState,
    before: &PivotState,
    cache_id: u32,
) -> Result<BTreeSet<CellKey>, String> {
    let mut points = BTreeSet::new();
    for table in before.tables().filter(|table| {
        table.cache_id == cache_id
            && matches!(
                table
                    .attributes
                    .get("preserveFormatting")
                    .map(String::as_str),
                Some("0" | "false")
            )
    }) {
        let row = table
            .location
            .get("firstDataRow")
            .and_then(|v| v.parse::<u32>().ok())
            .and_then(|v| table.area.first().row().checked_add(v))
            .ok_or_else(|| fail("The pivot data row is unavailable"))?;
        let column = table
            .location
            .get("firstDataCol")
            .and_then(|v| v.parse::<u32>().ok())
            .and_then(|v| table.area.first().column().checked_add(v))
            .ok_or_else(|| fail("The pivot data column is unavailable"))?;
        let in_body =
            |at: CellKey| table.area.contains(at) && at.row() >= row && at.column() >= column;
        points.extend(
            host.model()
                .definitions()
                .cell_formats()
                .map(|(at, _)| at)
                .filter(|&at| in_body(at)),
        );
        points.extend(
            host.styles()
                .runs
                .iter()
                .filter(|run| run.area.cell_count() == 1)
                .map(|run| run.area.first())
                .filter(|&at| in_body(at)),
        );
        if let Some(sheet) = host.loaded().sheet(table.area.sheet()) {
            points.extend(
                sheet
                    .explicit_styles()
                    .filter_map(|(row, col, _)| CellKey::new(table.area.sheet(), row, col).ok())
                    // The file's cells, where the rows and columns inserted and deleted since have put them.
                    .filter_map(|at| host.axis_edits.iter().try_fold(GridArea::cell(at), |area, edit| calc_doc_model::moved_area(*edit, area)))
                    .map(|area| area.first())
                    .filter(|&at| in_body(at)),
            );
        }
    }
    let styles = host.styles();
    let mut clear = BTreeSet::new();
    for at in points {
        let xf = styles
            .cell_formats
            .get(host.cell_style(at) as usize)
            .ok_or_else(|| fail("The pivot cell's source format is unavailable"))?;
        let parent = xf
            .xf_id
            .and_then(|id| styles.cell_style_formats.get(id as usize));
        let fill = xf
            .fill_id
            .or_else(|| parent.and_then(|p| p.fill_id))
            .unwrap_or(0);
        if fill == 0 && styles.fills.is_empty() {
            continue;
        }
        let fill = styles
            .fills
            .get(fill as usize)
            .ok_or_else(|| fail("The pivot cell's source fill is unavailable"))?;
        if !matches!(fill.pattern_type.as_deref(), None | Some("none")) || fill.gradient.is_some() {
            clear.insert(at);
        }
    }
    if !clear.is_empty()
        && styles.fills.first().is_none_or(|fill| {
            !matches!(fill.pattern_type.as_deref(), None | Some("none")) || fill.gradient.is_some()
        })
    {
        return Err(fail("The workbook's empty fill is unavailable"));
    }
    Ok(clear)
}

/// Take the number format of a date or number label from the cells that hold no such label any more.
fn leave_label_formats(host: &HostState, before: &PivotState, cache: u32, formats: &mut BTreeMap<CellKey, u32>) {
    let Some(source) = before.caches.caches.get(&cache) else { return };
    for table in before.tables().filter(|table| table.cache_id == cache) {
        let labels: BTreeSet<_> = table.row_fields.iter().chain(&table.column_fields)
            .filter_map(|&field| usize::try_from(field).ok().filter(|&field| field < source.fields.len()))
            .flat_map(|field| (0..source.fields[field].items.len() as u32)
                .filter_map(move |item| calc_engine::pivot::item_format(table, source, field, item))
                .chain(calc_engine::pivot::label_format(table, source, field)))
            .collect();
        let size = |name: &str| table.location.get(name).and_then(|size| size.parse::<u32>().ok()).unwrap_or(0);
        let (header, width) = (size("firstDataRow"), size("firstDataCol"));
        if labels.is_empty() {
            continue;
        }
        let (first, last) = (table.area.first(), table.area.last());
        for row in first.row()..=last.row() {
            let last_column = if row < first.row() + header { last.column() } else { last.column().min(first.column() + width.max(1) - 1) };
            for at in (first.column()..=last_column).filter_map(|column| CellKey::new(first.sheet(), row, column).ok()) {
                if host.number_format_id(at).is_some_and(|id| labels.contains(&id)) {
                    formats.entry(at).or_insert(0);
                }
            }
        }
    }
}

/// The row labels of a PivotTable in compact form, each with its indent. Excel aligns them all left, a grand total and an
/// empty line too, and indents a label once for each field outside its own in the same column (all tables of the
/// Excel-saved workbooks in tests/fixtures). Fields inside Values can have the next column. Without a row field of the
/// source, or with one in outline or tabular form, no label is aligned.
fn label_indents(table: &PivotTable) -> impl Iterator<Item = (CellKey, u32)> + '_ {
    let size = |name: &str| table.location.get(name).and_then(|size| size.parse::<u32>().ok()).unwrap_or(0);
    let on = |attributes: &BTreeMap<String, String>, name: &str| {
        attributes.get(name).is_none_or(|value| !matches!(value.as_str(), "0" | "false"))
    };
    let fields = || table.row_fields.iter().filter_map(|&field| table.fields.get(usize::try_from(field).ok()?));
    // Every field keeps the flag, and not all are tabular (Excel's P15 and P16 in forms/subtotals.xlsx).
    let compact = size("firstDataCol") > 0 && fields().all(|field| on(&field.attributes, "compact"))
        && fields().any(|field| on(&field.attributes, "outline"));
    // The column of each level and its indent there. A tabular field and, over a second column, Values end their column.
    let several = size("firstDataCol") > 1;
    // The file counts one less than the window does; 127 stands for none.
    let step = table.attributes.get("indent").and_then(|indent| indent.parse::<u32>().ok()).map_or(1, |indent| (indent + 1) % 128);
    let mut places = Vec::new();
    let (mut column, mut indent) = (0, 0);
    for &field in &table.row_fields {
        places.push((column, indent));
        let tabular = usize::try_from(field).ok().and_then(|field| table.fields.get(field)).is_some_and(|field| !on(&field.attributes, "outline"));
        (column, indent) = if tabular || (field == -2 && several) { (column + 1, 0) } else { (column, indent + 1) };
    }
    let first = table.area.first();
    let top = first.row() + size("firstDataRow");
    table.row_items.iter().zip(top..).filter(move |_| compact).flat_map(move |(item, row)| {
        let last = match item.kind.as_str() {
            "grand" | "blank" => 0,
            _ => (item.repeat as usize + item.indexes.len()).saturating_sub(1),
        };
        // Values and what is outside it stand on the line of the first item inside. The innermost label of a column shows.
        let shown = places.iter().take(last + 1).skip(last.min(item.repeat as usize)).copied().collect::<BTreeMap<u32, u32>>();
        shown.into_iter().filter_map(move |(column, indent)| {
            let at = CellKey::new(first.sheet(), row, first.column() + column).ok()?;
            table.area.contains(at).then_some((at, indent * step))
        })
    })
}

fn merges_labels(table: &PivotTable) -> bool {
    !table.collapsed && table.attributes.get("mergeItem").is_some_and(|value| matches!(value.as_str(), "1" | "true"))
}

/// The labels of one axis with "Merge and center cells with labels" on: each as its line, its level, and how many lines
/// and levels it covers. A label covers the lines inside it, a total's the levels inside its own (Excel 16.0.20625).
fn covered_labels(items: &[PivotAxisItem], levels: u32) -> Vec<(u32, u32, u32, u32)> {
    let mut covered = Vec::new();
    for (line, item) in items.iter().enumerate().filter(|(_, item)| item.kind != "blank") {
        let last = item.repeat + (item.indexes.len() as u32).max(1);
        for level in (item.repeat..last).filter(|level| *level < levels) {
            let (lines, over) = if item.kind != "data" {
                (1, if level + 1 == last { levels - level } else { 1 })
            } else {
                (1 + items[line + 1..].iter().take_while(|inner| inner.kind != "blank" && inner.repeat > level).count() as u32, 1)
            };
            covered.push((line as u32, level, lines, over));
        }
    }
    covered
}

/// The merged labels of a PivotTable and the alignment of every label. Row labels merge in tabular form only; what Excel
/// does with an outline is not measured.
fn merged_labels(table: &PivotTable) -> (Vec<GridArea>, BTreeMap<CellKey, calc_doc_model::Alignment>) {
    let (mut merged, mut aligned) = (Vec::new(), BTreeMap::new());
    if !merges_labels(table) {
        return (merged, aligned);
    }
    let size = |name: &str| table.location.get(name).and_then(|size| size.parse::<u32>().ok()).unwrap_or(0);
    let (header, top, left) = (size("firstHeaderRow"), size("firstDataRow"), size("firstDataCol"));
    let first = table.area.first();
    let at = |row: u32, column: u32| CellKey::new(first.sheet(), first.row() + row, first.column() + column).ok().filter(|at| table.area.contains(*at));
    let empty = calc_doc_model::Alignment { horizontal: Some("center".into()), ..Default::default() };
    let label = calc_doc_model::Alignment { vertical: Some("center".into()), wrap_text: true, ..empty.clone() };
    let on = |field: i32, name: &str| usize::try_from(field).ok().and_then(|field| table.fields.get(field))
        .is_none_or(|field| field.attributes.get(name).is_none_or(|value| !matches!(value.as_str(), "0" | "false")));
    let indented: BTreeMap<_, _> = label_indents(table).collect();
    for row in 0..table.area.row_count() {
        let columns = if row < top { table.area.column_count() } else if indented.is_empty() { left } else { 0 };
        aligned.extend((0..columns).filter_map(|column| Some((at(row, column)?, empty.clone()))));
    }
    aligned.extend(indented.into_iter().map(|(at, indent)| (at, label_alignment(indent))));
    let tabular = table.row_fields.iter().all(|&field| field >= 0 && !on(field, "outline"));
    let mut take = |from: Option<CellKey>, to: Option<CellKey>| {
        let Some(area) = from.zip(to).and_then(|(from, to)| GridArea::new(from, to).ok()) else { return };
        aligned.insert(area.first(), label.clone());
        if area.cell_count() > 1 {
            merged.push(area);
        }
    };
    if tabular && left as usize == table.row_fields.len() {
        for (line, level, lines, over) in covered_labels(&table.row_items, left) {
            take(at(top + line, level), at(top + line + lines - 1, level + over - 1));
        }
    }
    if top.checked_sub(header).is_some_and(|levels| levels as usize == table.column_fields.len()) {
        for (line, level, lines, over) in covered_labels(&table.col_items, top - header) {
            take(at(header + level, left + line), at(header + level + over - 1, left + line + lines - 1));
        }
    }
    (merged, aligned)
}

/// The alignment of every label of a PivotTable.
fn aligned_labels(table: &PivotTable) -> BTreeMap<CellKey, calc_doc_model::Alignment> {
    if merges_labels(table) {
        merged_labels(table).1
    } else {
        label_indents(table).map(|(at, indent)| (at, label_alignment(indent))).collect()
    }
}

/// The merged areas of each worksheet when the tables of `cache` go from `before` to `after`.
fn label_merges(host: &HostState, before: &PivotState, after: &PivotState, cache: u32) -> Vec<CellEdit> {
    let labels = |state: &PivotState| -> Vec<GridArea> {
        state.tables().filter(|table| table.cache_id == cache).flat_map(|table| merged_labels(table).0).collect()
    };
    let (old, new) = (labels(before), labels(after));
    let sheets: BTreeSet<SheetId> = old.iter().chain(&new).map(|area| area.sheet()).collect();
    sheets.into_iter().filter_map(|sheet| {
        let now = host.merged_areas(sheet);
        let mut areas: Vec<_> = now.iter().copied().filter(|area| !old.contains(area) || new.contains(area)).collect();
        areas.extend(new.iter().filter(|area| area.sheet() == sheet && !now.contains(area)));
        (areas != now).then_some(CellEdit::Merges { sheet, areas })
    }).collect()
}

fn label_alignment(indent: u32) -> calc_doc_model::Alignment {
    calc_doc_model::Alignment {
        horizontal: Some("left".into()),
        indent: (indent > 0).then(|| indent.to_string()),
        ..Default::default()
    }
}

/// The alignments that change when the tables of `cache` go from `before` to `after`: new labels get theirs, and cells
/// that hold no label any more lose it. An alignment that somebody chose stays.
fn label_alignments(
    host: &HostState,
    before: &PivotState,
    after: &PivotState,
    cache: u32,
) -> BTreeMap<CellKey, Option<calc_doc_model::Alignment>> {
    let labels = |state: &PivotState| -> BTreeMap<CellKey, calc_doc_model::Alignment> {
        state.tables().filter(|table| table.cache_id == cache).flat_map(aligned_labels).collect()
    };
    let (old, new) = (labels(before), labels(after));
    let styles = host.styles();
    let own = |at: CellKey| {
        styles.cell_formats.get(host.cell_style(at) as usize).and_then(|format| format.alignment.clone())
            .filter(|alignment| *alignment != calc_doc_model::Alignment::default())
    };
    let given = |at: CellKey| {
        let own = own(at);
        own.is_none() || old.get(&at) == own.as_ref()
    };
    let mut changed: BTreeMap<_, _> = new.iter()
        .filter(|&(&at, aligned)| given(at) && own(at).as_ref() != Some(aligned))
        .map(|(&at, aligned)| (at, Some(aligned.clone())))
        .collect();
    changed.extend(old.keys().filter(|&&at| !new.contains_key(&at) && given(at) && own(at).is_some()).map(|&at| (at, None)));
    changed
}

/// Give the cells of a new layout their number formats and the alignment of its row labels, in the same styles the grid
/// and save use.
fn append_layout_formats(
    host: &HostState,
    before: &PivotState,
    after: &PivotState,
    cache: u32,
    mut formats: BTreeMap<CellKey, u32>,
    clear_fills: &BTreeSet<CellKey>,
    styles: Option<calc_doc_model::StyleTable>,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    leave_label_formats(host, before, cache, &mut formats);
    edits.extend(label_merges(host, before, after, cache));
    append_cell_formats(host, &formats, clear_fills, &label_alignments(host, before, after, cache), styles, edits)
}

fn append_cell_formats(
    host: &HostState,
    formats: &BTreeMap<CellKey, u32>,
    clear_fills: &BTreeSet<CellKey>,
    alignments: &BTreeMap<CellKey, Option<calc_doc_model::Alignment>>,
    styles: Option<calc_doc_model::StyleTable>,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    if styles.is_none() && formats.is_empty() && clear_fills.is_empty() && alignments.is_empty() {
        return Ok(());
    }
    let mut styles = styles.unwrap_or_else(|| (**host.styles()).clone());
    let mut assignments = Vec::new();
    let mut derived = std::collections::HashMap::new();
    let points: BTreeSet<_> = formats
        .keys()
        .copied()
        .chain(clear_fills.iter().copied())
        .chain(alignments.keys().copied())
        .collect();
    for at in points {
        let source = host.cell_style(at);
        let number_format = formats.get(&at).copied();
        let clear_fill = clear_fills.contains(&at);
        let alignment = alignments.get(&at);
        let style = if let Some(&style) = derived.get(&(source, number_format, clear_fill, alignment)) {
            style
        } else {
            let mut xf = styles
                .cell_formats
                .get(source as usize)
                .cloned()
                .ok_or_else(|| fail("The pivot cell's source format is unavailable"))?;
            if let Some(number_format) = number_format {
                xf.number_format_id = Some(number_format);
                xf.apply_number_format = true;
            }
            if clear_fill {
                xf.fill_id = Some(0);
                xf.apply_fill = true;
            }
            if let Some(alignment) = alignment {
                xf.alignment = alignment.clone();
                xf.apply_alignment = alignment.is_some();
            }
            let style = if let Some(index) = styles.cell_formats.iter().position(|old| *old == xf) {
                index as u32
            } else {
                let index = u32::try_from(styles.cell_formats.len())
                    .map_err(|_| fail("Too many cell formats"))?;
                styles.cell_formats.push(xf);
                styles.sources.cell_formats.insert(index, source);
                index
            };
            if number_format.is_some() && host.style_number_format(&styles, style).is_none() {
                return Err(fail("The value-field number format is unavailable"));
            }
            derived.insert((source, number_format, clear_fill, alignment), style);
            style
        };
        assignments.push(CellEdit::SetFormat {
            at,
            format: Some(style),
        });
    }
    if styles != **host.styles() {
        edits.push(CellEdit::Styles(Arc::new(styles)));
    }
    edits.extend(assignments);
    Ok(())
}

/// Select the captured zero-retention policy. Existing cached items are removed on refresh.
pub(crate) fn prepare_forget_missing_items(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
) -> Result<Vec<CellEdit>, String> {
    prepare_missing_items_limit(host, sheet, revision, part, Some(0))
}
pub(crate) fn prepare_missing_items_limit(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    limit: Option<u32>,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(fail("The workbook changed before setting item retention"));
    }
    if !matches!(limit, None | Some(0 | 32500)) {
        return Err(fail("This unused-item retention limit is not modelled"));
    }
    let before = host.model().definitions().pivots();
    let selected = before
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    let mut after = (**before).clone();
    let cache = after
        .caches
        .caches
        .get_mut(&selected.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let attributes = &mut Arc::make_mut(cache).attributes;
    if let Some(limit) = limit {
        attributes.insert("missingItemsLimit".into(), limit.to_string());
    } else {
        attributes.remove("missingItemsLimit");
    }
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    Ok(vec![CellEdit::Pivots(Arc::new(after))])
}

/// Recompute an edited field layout from the current cache records, without reading source cells.
/// The cache a layout change or a move draws from: its refreshed records, or the records the file saved (decision D1:
/// a layout change on an unrefreshed pivot computes from the cache, as Excel does). The records of `axis_fields` get
/// shared-item identities. Returns the source area and the cache.
fn layout_cache(
    host: &HostState,
    cache: &PivotCache,
    revision: u64,
    at: CellKey,
    axis_fields: impl IntoIterator<Item = usize>,
) -> Result<(GridArea, Arc<PivotCache>), String> {
    if !cache.unsupported.is_empty() {
        return Err(fail("This source cache cannot be used for a layout change"));
    }
    let area = source_area(host, cache, at)?;
    Ok((area, cache_with_records(host, cache, revision, axis_fields)?))
}

/// The cache with its records, read from the file where nothing refreshed it, and with shared items for `axis_fields`.
pub(crate) fn cache_with_records(
    host: &HostState,
    cache: &PivotCache,
    revision: u64,
    axis_fields: impl IntoIterator<Item = usize>,
) -> Result<Arc<PivotCache>, String> {
    let mut cache = cache.clone();
    if cache.snapshot.is_none() {
        let saved = host
            .loaded()
            .pivot_records(cache.id, 100_000)
            .map_err(|e| fail(e.detail))?;
        if saved.truncated
            || saved
                .declared_count
                .is_some_and(|n| n != saved.records.len() as u64)
            || saved
                .records
                .iter()
                .any(|row| row.len() != cache.fields.len())
        {
            return Err(fail("Saved pivot records are incomplete"));
        }
        let part = cache
            .records_part
            .clone()
            .ok_or_else(|| fail("The source cache has no saved records"))?;
        cache.snapshot = Some(Arc::new(PivotSnapshot {
            records: saved.records,
            origin: PivotSnapshotOrigin::FileRecords { part },
            source_revision: revision,
            numeric: host.recalc_context().numeric,
        }));
    }
    // A field outside the saved axes can be stored inline. Give its records shared-item
    // identities before the walk, preserving the actual file values and their origin.
    let records = &mut Arc::make_mut(cache.snapshot.as_mut().expect("snapshot available")).records;
    if records.iter().any(|row| row.len() != cache.fields.len()) {
        return Err(fail("Pivot records are incomplete"));
    }
    for field in axis_fields {
        let saved_field = cache
            .fields
            .get_mut(field)
            .ok_or_else(|| fail("Invalid axis field"))?;
        let mut indexes = BTreeMap::new();
        for (index, item) in saved_field.items.iter().enumerate() {
            indexes.entry(key(item)?).or_insert(index as u32);
        }
        for record in records.iter_mut() {
            match &record[field] {
                PivotItem::Index(index) if (*index as usize) < saved_field.items.len() => {}
                PivotItem::Index(_) => return Err(fail("A saved pivot item index is invalid")),
                item => {
                    if saved_field.group.is_some() {
                        return Err(fail("Inline grouped cache items are not modelled"));
                    }
                    let identity = key(item)?;
                    let index = if let Some(index) = indexes.get(&identity) {
                        *index
                    } else {
                        let index = u32::try_from(saved_field.items.len())
                            .map_err(|_| fail("Too many saved cache items"))?;
                        saved_field.items.push(item.clone());
                        indexes.insert(identity, index);
                        index
                    };
                    record[field] = PivotItem::Index(index);
                }
            }
        }
        saved_field.shared_items = Some(saved_field.items.len() as u32);
    }
    if cache
        .fields
        .iter()
        .map(|field| field.items.len())
        .sum::<usize>()
        > 100_000
    {
        return Err(fail("Saved pivot items exceed the cache reader budget"));
    }
    Ok(Arc::new(cache))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_set_layout(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    rows: Vec<i32>,
    columns: Vec<i32>,
    pages: Vec<u32>,
    values: Option<Vec<crate::PivotValueField>>,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(fail(
            "The workbook changed before changing the pivot layout",
        ));
    }
    let before = host.model().definitions().pivots();
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail("Unread pivot definitions prevent a layout change"));
    }
    let selected = before
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    if !selected.unsupported.is_empty() {
        return Err(fail(
            "Changing this pivot's unsupported metadata is not modelled",
        ));
    }
    // Report filters as M5 measured them (lay-clean-page-product): each shows (All), one row each in the first two
    // columns of the table, down from the top, with one blank row between them and the table.
    let old_pages: Vec<u32> = selected.page_fields.iter().map(|p| p.field).collect();
    // Several chosen items are the ticks of the field, which it takes along wherever it goes. One chosen item is the
    // report filter's: a field that leaves the filters shows all its items (Excel 16.0.20625, dc-2y7n7).
    if selected.page_fields.iter().any(|p| selected.fields.get(p.field as usize).is_none()) {
        return Err(fail("Invalid report filter field"));
    }
    let mut seen = std::collections::BTreeSet::new();
    let page_axis: Vec<i32> = pages.iter().map(|&field| field as i32).collect();
    for &field in rows.iter().chain(&columns).chain(&page_axis) {
        if (field < 0 && field != -2)
            || (field >= 0 && field as usize >= selected.fields.len())
            || !seen.insert(field)
        {
            return Err(fail(
                "Choose distinct source fields for the row, column and filter areas",
            ));
        }
    }
    let cache = before
        .caches
        .caches
        .get(&selected.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let data_fields = match &values {
        None => selected.data_fields.clone(),
        Some(values) => {
            let names: Vec<String> = cache.fields.iter().map(|f| f.name.clone()).collect();
            layout_value_fields(selected, &names, values)?
        }
    };
    if (data_fields.len() > 1) != seen.contains(&-2) {
        return Err(fail("This layout change needs a valid Values position"));
    }
    let axis_fields: Vec<usize> = rows
        .iter()
        .chain(&columns)
        .filter_map(|&field| usize::try_from(field).ok())
        .chain(pages.iter().map(|&field| field as usize))
        .collect();
    let (area, cache) = layout_cache(host, cache, revision, selected.area.first(), axis_fields)?;
    let mut after = (**before).clone();
    let changed = after
        .sheets
        .get_mut(&sheet)
        .and_then(|s| s.tables.iter_mut().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    if values.is_some() {
        for (index, field) in changed.fields.iter_mut().enumerate() {
            if data_fields.iter().any(|data| data.field as usize == index) {
                field.attributes.insert("dataField".into(), "1".into());
            } else {
                field.attributes.remove("dataField");
            }
        }
        changed.data_fields = data_fields;
        // Sorts and filters by a value field name it by its place. They go with the value field that is taken off, and
        // do not come back with it (Excel 16.0.20625, dc-2y7n7).
        let place = |measure: u32| {
            values.iter().flatten().position(|value| value.existing == Some(measure)).and_then(|place| u32::try_from(place).ok())
        };
        for field in changed.fields.iter_mut() {
            let Some(measure) = field.sort_measure else { continue };
            field.sort_measure = place(measure);
            if field.sort_measure.is_none() {
                field.sort_at.clear();
                field.attributes.remove("sortType");
            }
        }
        changed.filters.retain_mut(|filter| match filter.measure {
            Some(measure) => {
                filter.measure = place(measure);
                filter.measure.is_some()
            }
            None => true,
        });
        for (index, field) in changed.fields.iter_mut().enumerate() {
            if !changed.filters.iter().any(|filter| filter.field as usize == index && filter.measure.is_some()) {
                field.attributes.remove("measureFilter");
            }
        }
    }
    // A sort by the values of one column goes with a field that names the column, as it goes with its value field.
    for (index, field) in changed.fields.iter_mut().enumerate() {
        let across = if rows.contains(&(index as i32)) { &columns } else { &rows };
        if field.sort_at.iter().any(|(other, _)| !across.contains(&(*other as i32))) {
            field.sort_at.clear();
            field.sort_measure = None;
            field.attributes.remove("sortType");
        }
    }
    // A filter goes along to the other axis and waits while its field is off the table; the page area removes it, but
    // keeps the ticks (Excel 16.0.20625, dc-2y7n7).
    for &page in &pages {
        changed.filters.retain(|filter| filter.field != page);
        let field = &mut changed.fields[page as usize];
        field.attributes.remove("measureFilter");
        if field.items.iter().any(|item| item.hidden) {
            field.attributes.insert("multipleItemSelectionAllowed".into(), "1".into());
        }
    }
    for page in old_pages.iter().filter(|page| !pages.contains(page)) {
        changed.fields[*page as usize].attributes.remove("multipleItemSelectionAllowed");
    }
    changed.row_fields = rows;
    changed.column_fields = columns;
    changed.page_fields = pages
        .iter()
        .map(|&field| PivotPageField {
            field,
            selected_item: selected.page_fields.iter().find(|page| page.field == field).and_then(|page| page.selected_item),
        })
        .collect();
    changed.area = GridArea::cell(below_pages(changed.area.first(), changed.page_places(pages.len() as u32).1.0)?);
    place_values(changed);
    if pages.is_empty() {
        changed.location.remove("rowPageCount");
        changed.location.remove("colPageCount");
    } else {
        count_pages(changed);
    }
    for field in &mut changed.fields {
        if matches!(
            field.attributes.get("axis").map(String::as_str),
            Some("axisRow" | "axisCol" | "axisPage")
        ) {
            field.attributes.remove("axis");
        }
    }
    for &field in &pages {
        changed.fields[field as usize]
            .attributes
            .insert("axis".into(), "axisPage".into());
    }
    // A field taken off every axis keeps no item list in Excel's save (m5 lay-clean-hide-product); one with hidden,
    // calculated or missing items keeps its list, as before (not measured).
    let placed: BTreeSet<usize> = changed
        .row_fields
        .iter()
        .chain(&changed.column_fields)
        .filter_map(|&f| usize::try_from(f).ok())
        .chain(pages.iter().map(|&f| f as usize))
        .collect();
    let was_placed: BTreeSet<usize> = selected
        .row_fields
        .iter()
        .chain(&selected.column_fields)
        .filter_map(|&f| usize::try_from(f).ok())
        .chain(old_pages.iter().map(|&f| f as usize))
        .collect();
    for field in was_placed.difference(&placed) {
        let items = &mut changed.fields[*field].items;
        if items
            .iter()
            .all(|i| !i.hidden && !i.calculated && !i.missing)
        {
            items.clear();
        }
    }
    for &field in &changed.row_fields {
        if field >= 0 {
            changed.fields[field as usize]
                .attributes
                .insert("axis".into(), "axisRow".into());
        }
    }
    for &field in &changed.column_fields {
        if field >= 0 {
            changed.fields[field as usize]
                .attributes
                .insert("axis".into(), "axisCol".into());
        }
    }
    crate::pivot_filter::move_periods(host, changed)?;
    after.caches.caches.insert(cache.id, cache.clone());
    let mut formats = BTreeMap::new();
    for tables in after.sheets.values_mut() {
        for table in &mut tables.tables {
            if table.cache_id == cache.id {
                crate::pivot_filter::write_date_texts(host, table, &cache);
                let layout =
                    calc_engine::pivot::layout(table, &cache).map_err(|e| fail(e.detail))?;
                formats.extend(layout.number_formats);
                *table = layout.table;
            }
        }
    }
    let mut blocked = preflight_output_collapsing(host, before, &after, area, cache.id, None, &[])?;
    let page_edits = settle_pages(host, before, &mut after, &cache, &mut blocked, &[])?;
    collapse(&mut after, &blocked);
    formats.retain(|at, _| after.tables().any(|t| t.area.contains(*at)));
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    let mut edits = before
        .tables()
        .filter(|t| t.cache_id == cache.id)
        .map(|t| CellEdit::Clear { area: t.area })
        .collect::<Vec<_>>();
    edits.extend(page_edits);
    append_layout_formats(host, before, &after, cache.id, formats, &BTreeSet::new(), None, &mut edits)?;
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// Excel's `PivotTable.Location` (Move PivotTable) within the pivot's sheet, as M5 and M7 measured it
/// (ovl-move-location-*, col-move-location): the pivot is drawn from its cache at the new first cell and its old cells
/// are emptied; nonblank cells in the way leave it one cell holding #SPILL!; a first cell inside another pivot is
/// refused with Excel's text and nothing changes.
pub(crate) fn prepare_move(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    destination: &str,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(fail("The workbook changed before moving the pivot"));
    }
    let (from, to, corner) = moved_extent(host, sheet, part, destination)?;
    let mut edits = move_table(host, sheet, part, corner, &[], None)?;
    let moving = crate::copy::move_coordinates(host, from, to.first());
    crate::copy::move_outside_references(host, from, to, &moving, host.model().definitions(), &mut edits)?;
    Ok(edits)
}

/// Where Excel's Location puts the pivot `part`: the cells it leaves, those they go to, with the report filters, and the
/// table's own corner. The filters stand above the cell; without room for them the table moves down.
fn moved_extent(host: &HostState, sheet: SheetId, part: &str, destination: &str) -> Result<(GridArea, GridArea, CellKey), String> {
    let selected = host.model().definitions().pivots()
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    let destination = match host.resolve_reference_text(selected.area.first(), destination) {
        calc_fml::reference::TextReference::Area(area) if area.cell_count() == 1 => area.first(),
        _ => return Err(fail("Enter one destination cell, including its sheet when needed")),
    };
    extent_at(selected, destination)
}

fn extent_at(selected: &PivotTable, destination: CellKey) -> Result<(GridArea, GridArea, CellKey), String> {
    let corner = below_pages(destination, selected.page_places(selected.page_fields.len() as u32).1.0)?;
    let from = output_extent(selected);
    let above = selected.area.first().row() - from.first().row();
    let past = |_| fail("The pivot would reach past the end of the worksheet");
    let first = CellKey::new(corner.sheet(), corner.row() - above, corner.column()).map_err(past)?;
    let last = CellKey::new(corner.sheet(), first.row() + from.row_count() - 1, first.column() + from.column_count() - 1).map_err(past)?;
    Ok((from, GridArea::new(first, last).map_err(|_| fail("Invalid pivot range"))?, corner))
}

/// How the cells that Excel's Location moves change their places: formulas that read them follow (Excel 16.0.20625,
/// dc-2y7n7).
pub(crate) fn location_coordinates(host: &HostState, sheet: SheetId, part: &str, destination: &str) -> Option<calc_fml::reference::StructuralEdit> {
    let (from, to, _) = moved_extent(host, sheet, part, destination).ok()?;
    Some(crate::copy::move_coordinates(host, from, to.first()))
}

/// A cut of `from` pasted at `to`, when `from` holds a pivot: the edits that move the pivot, and the cells it goes to.
/// The corner of the report filters goes to the place that `to` gives it, what stands there goes, and the other cells of
/// `from` are for the ordinary cut to move (Excel 16.0.20625, dc-2y7n7). `None` when no pivot stands in `from`.
pub(crate) fn prepare_cut(host: &HostState, from: GridArea, to: GridArea) -> Result<Option<PivotCut>, crate::copy::CopyRefusal> {
    use crate::copy::CopyRefusal;
    let state = host.model().definitions().pivots();
    let held: Vec<&PivotTable> = state.tables().filter(|table| overlaps(output_extent(table), from)).collect();
    let Some(&table) = held.first() else { return Ok(None) };
    let extent = output_extent(table);
    if held.iter().any(|table| !from.contains(output_extent(table).first()) || !from.contains(output_extent(table).last())) {
        return Err(CopyRefusal::PartOfPivot);
    }
    if held.len() > 1 {
        return Err(CopyRefusal::Pivot("Moving several PivotTables at once is not modelled (dc-2y7n7); move them one by one".into()));
    }
    let place = |at: CellKey| {
        CellKey::new(to.sheet(), to.first().row() + at.row() - from.first().row(), to.first().column() + at.column() - from.first().column())
            .map_err(|_| CopyRefusal::PastTheGrid)
    };
    let target = GridArea::new(place(extent.first())?, place(extent.last())?).map_err(|_| CopyRefusal::PastTheGrid)?;
    let mut edits = vec![CellEdit::Clear { area: from }, CellEdit::Clear { area: to }];
    edits.extend(move_table(host, table.area.sheet(), &table.part, place(table.area.first())?, &edits, None).map_err(CopyRefusal::Pivot)?);
    Ok(Some(PivotCut { edits, from: extent, to: target }))
}

/// What a cut that holds a pivot does with it.
pub(crate) struct PivotCut {
    pub(crate) edits: Vec<CellEdit>,
    /// The pivot's cells, with its report filters, before and after.
    pub(crate) from: GridArea,
    pub(crate) to: GridArea,
}

/// The edits that take the pivot at `at` off its worksheet with its report filters: their contents, formats and notes
/// (Excel 16.0.20625, dc-2y7n7). Cells beside the filters stay, and so does the cache, as when all its cells are cleared.
pub fn prepare_pivot_delete(host: &HostState, at: CellKey) -> Result<Vec<CellEdit>, String> {
    let table = crate::pivot_design::table_with(host, at).ok_or("Choose a cell inside the PivotTable")?;
    if host.loaded().slicer_filters(&table.name) {
        return Err(fail("A slicer or timeline filters this PivotTable, which can't be deleted yet"));
    }
    let filters = if table.collapsed { 0 } else { table.page_fields.len() };
    let areas = [vec![table.area], page_cells(table, table.area.first(), filters)?].concat();
    let range = calc_value::ReferenceLike::from_areas(areas.clone()).map_err(|_| fail("Invalid pivot area"))?;
    let mut edits = crate::prepare_clear(host, &range, crate::ClearWhat::All)?;
    let mut after = (**host.model().definitions().pivots()).clone();
    for sheet in after.sheets.values_mut() {
        sheet.tables.retain(|held| held.part != table.part);
    }
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// Draws the pivot `part` on `sheet` with its first cell at `destination`, on any worksheet, and empties its old cells.
/// `pending` are edits of cells that go before it.
/// The edits that draw the pivot `part` at `destination`, which can stand on `added`, a worksheet that the batch adds.
fn move_table(host: &HostState, sheet: SheetId, part: &str, destination: CellKey, pending: &[CellEdit], added: Option<SheetId>) -> Result<Vec<CellEdit>, String> {
    let unmeasured = |detail: &str| format!("{detail} (dc-8wp.16)");
    let revision = host.revision().get();
    let before = host.model().definitions().pivots();
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail("Unread pivot definitions prevent a move"));
    }
    let selected = before
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    if destination.sheet() != sheet {
        crate::can_edit(host, selected.area.first())?;
        if host.loaded().sheet(destination.sheet()).is_some_and(|target| target.is_macro_sheet()) || host.sheet_edit_refused(destination.sheet()) {
            return Err(fail("The destination worksheet must be editable"));
        }
    }
    if !selected.unsupported.is_empty() {
        return Err(fail(
            "Moving a pivot with unsupported metadata is not modelled",
        ));
    }
    // Excel refuses a first cell inside another pivot with this text (measured, ovl-move-location-onto-pivot).
    if let Some(other) = before
        .tables()
        .find(|t| t.part != part && t.area.contains(destination))
    {
        let sheet_name = host
            .model()
            .sheet_by_id(destination.sheet())
            .map(|s| s.name().text().to_string_lossy())
            .unwrap_or_default();
        return Err(format!(
            "We couldn't complete the action for the PivotTable \"{}\" in the sheet \"{sheet_name}\" \
            because there's already a PivotTable \"{}\" there. Make space and try again.",
            selected.name, other.name
        ));
    }
    if destination == selected.area.first() {
        return Err(fail("The pivot already starts at that cell"));
    }
    let cache = before
        .caches
        .caches
        .get(&selected.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let axis_fields: Vec<usize> = selected
        .row_fields
        .iter()
        .chain(&selected.column_fields)
        .filter_map(|&field| usize::try_from(field).ok())
        .chain(selected.page_fields.iter().map(|page| page.field as usize))
        .collect();
    let (area, cache) = layout_cache(host, cache, revision, selected.area.first(), axis_fields)?;
    let mut after = (**before).clone();
    let tables = &mut after.sheets.get_mut(&sheet).ok_or_else(|| fail("The selected pivot is unavailable"))?.tables;
    let place = tables.iter().position(|t| t.part == part).ok_or_else(|| fail("The selected pivot is unavailable"))?;
    tables[place].area = GridArea::cell(destination);
    if destination.sheet() != sheet {
        let moved = tables.remove(place);
        after.sheets.entry(destination.sheet()).or_default().tables.push(moved);
    }
    after.caches.caches.insert(cache.id, cache.clone());
    let mut formats = BTreeMap::new();
    for tables in after.sheets.values_mut() {
        for table in &mut tables.tables {
            if table.cache_id == cache.id {
                crate::pivot_filter::write_date_texts(host, table, &cache);
                let layout =
                    calc_engine::pivot::layout(table, &cache).map_err(|e| fail(e.detail))?;
                formats.extend(layout.number_formats);
                *table = layout.table;
            }
        }
    }
    // Growing over another pivot is measured for a refresh, not for a move.
    let new_area = after
        .tables()
        .find(|t| t.part == part)
        .map(|t| t.area)
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    if after
        .tables()
        .any(|t| t.part != part && overlaps(t.area, new_area))
    {
        return Err(unmeasured(
            "Moving a pivot over part of another pivot is not modelled",
        ));
    }
    let mut blocked = preflight_output_collapsing(host, before, &after, area, cache.id, added, pending)?;
    let page_edits = settle_pages(host, before, &mut after, &cache, &mut blocked, pending)?;
    if blocked.iter().any(|(blocked, _)| blocked.as_str() != part) {
        return Err(unmeasured(
            "A move that leaves another pivot of the cache without room is not modelled",
        ));
    }
    collapse(&mut after, &blocked);
    formats.retain(|at, _| after.tables().any(|t| t.area.contains(*at)));
    let mut edits = before
        .tables()
        .filter(|t| t.cache_id == cache.id)
        .map(|t| CellEdit::Clear { area: t.area })
        .collect::<Vec<_>>();
    edits.extend(page_edits);
    append_layout_formats(host, before, &after, cache.id, formats, &BTreeSet::new(), None, &mut edits)?;
    // A file holds a pivot with its worksheet, so on another one it becomes a part of its own.
    if destination.sheet() != sheet {
        let name = host.loaded().available_part_name("pivotTables/dnaPivot", "xml", &part_names(before));
        for table in after.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).filter(|table| table.part == part) {
            table.part = name.clone();
        }
    }
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// A pivot's output as Excel's TableRange2 has it: the table and, above it, its report filters and the blank row
/// under them.
pub(crate) fn output_extent(table: &PivotTable) -> GridArea {
    table.extent()
}

/// The pivots whose whole output (with its report filters) lies inside one of the cleared areas: Excel removes such
/// a pivot and keeps its cache (m5 out-clear-all, out-clear-pivot-table).
pub(crate) fn cleared_outputs(
    state: &PivotState,
    cleared: impl Iterator<Item = GridArea> + Clone,
) -> Vec<String> {
    state
        .tables()
        .filter(|t| {
            let extent = output_extent(t);
            cleared
                .clone()
                .any(|area| area.contains(extent.first()) && area.contains(extent.last()))
        })
        .map(|t| t.part.clone())
        .collect()
}

/// Whether `at` is one of a pivot's value cells: at or below its first data row and right of its row labels
/// (`location` firstDataRow and firstDataCol).
pub(crate) fn in_data_body(table: &PivotTable, at: CellKey) -> bool {
    let offset = |name: &str| table.location.get(name).and_then(|v| v.parse::<u32>().ok());
    let (Some(row), Some(column)) = (offset("firstDataRow"), offset("firstDataCol")) else {
        return false;
    };
    let first = table.area.first();
    !table.collapsed
        && !table.data_fields.is_empty()
        && table.area.contains(at)
        && at.row() >= first.row() + row
        && at.column() >= first.column() + column
}

/// Whether a cell shift (`area` and the cells it moves, `tail`) leaves every pivot as it was, as Excel's capture
/// shows (m5 out-ins-cells-beside-down; src-ins-cells-partial-down and src-del-cells-partial-up: a worksheet
/// source over more columns than the shift keeps its reference and the next refresh reads the moved cells).
/// `Ok(false)`: the workbook has no pivot; `Ok(true)`: it has pivots and none is affected; otherwise the refusal.
pub(crate) fn cell_shift_beside_pivots(
    host: &HostState,
    area: GridArea,
    tail: GridArea,
    down: bool,
    edited_source: Option<&calc_doc_model::Table>,
) -> Result<bool, String> {
    let unmeasured = |detail: &str| format!("{detail} (dc-8wp.16); nothing changed");
    let state = host.model().definitions().pivots();
    if state.tables().next().is_none() && state.caches.caches.is_empty() {
        return Ok(false);
    }
    if !state.caches.issues.is_empty() || state.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail("Unread pivot definitions prevent shifting cells"));
    }
    for table in state.tables() {
        if overlaps(output_extent(table), tail) {
            // Excel adds a calculated item or hides an item (out-ins-cells-partial-down, out-del-cells-partial-up).
            return Err(unmeasured(
                "Inserting or deleting cells inside or below a pivot is not modelled",
            ));
        }
    }
    for cache in state.caches.caches.values() {
        if cache.source_type != "worksheet" {
            continue;
        }
        // A source in another workbook, or one that is gone, has no cells here.
        let Ok(source) = source_area(host, cache, area.first()) else {
            continue;
        };
        if !overlaps(source, tail) {
            continue;
        }
        // A pivot bound to the edited table picks up changed columns on refresh (m5
        // tbl-del-listcolumn-used and m7 tbl-col-add-pos1). Its source name stays the same.
        if edited_source.is_some_and(|table| {
            cache.source_name.as_deref().is_some_and(|name| {
                table.name.eq_ignore_ascii_case(name) || table.display_name.eq_ignore_ascii_case(name)
            })
        }) {
            continue;
        }
        let spans = area.first().column() <= source.first().column()
            && area.last().column() >= source.last().column();
        if !down || spans || cache.source_name.is_some() {
            return Err(unmeasured(
                "Shifting cells across a whole pivot source, to the right, or in a named source is not modelled",
            ));
        }
    }
    Ok(true)
}

/// Text typed over a row label renames that item, as Excel does (m5 out-set-label-cell: C7 North typed as
/// `Renamed` keeps its place and its values, and keeps the caption through a refresh, a save and a reopen). The
/// measured shape is a compact pivot with one row field; `None` leaves the cell to the ordinary refusal of an edit
/// in a pivot output. An empty caption, one another item or field already shows, or a pivot without saved or
/// refreshed records is refused.
pub(crate) fn prepare_rename_item(
    host: &HostState,
    at: CellKey,
    text: &str,
) -> Option<Result<Vec<CellEdit>, String>> {
    let before = host.model().definitions().pivots();
    let (table, field, position) = row_label_item(before, at)?;
    Some(rename_item(host, before, table, field, position, text))
}

/// The item a row label cell shows: (pivot, field, position in the field's item list), for the measured shape, a
/// compact pivot with one row field whose label is in its first column.
fn row_label_item(before: &PivotState, at: CellKey) -> Option<(&PivotTable, usize, usize)> {
    let table = before
        .sheet(at.sheet())?
        .tables
        .iter()
        .find(|t| t.area.contains(at))?;
    let first = table.area.first();
    let data_row = table
        .location
        .get("firstDataRow")
        .and_then(|v| v.parse::<u32>().ok())?;
    if table.collapsed
        || table.row_fields.len() != 1
        || table.row_fields[0] < 0
        || at.column() != first.column()
        || table
            .attributes
            .get("compact")
            .is_some_and(|v| v == "0" || v == "false")
    {
        return None;
    }
    let row = at.row().checked_sub(first.row() + data_row)? as usize;
    let item = table.row_items.get(row)?;
    if item.kind != "data" || item.repeat != 0 || item.indexes.len() != 1 {
        return None;
    }
    Some((
        table,
        table.row_fields[0] as usize,
        item.indexes[0] as usize,
    ))
}

/// Deleting or inserting cells with a shift up or down over a row label and the cells right of it, inside a pivot,
/// changes the pivot and leaves the cells around it in place (m5, C7:D7 over North). A delete hides that item; its
/// row goes and the totals leave it out (out-del-cells-partial-up). An insert adds a calculated item `Formula1` with no
/// formula before it; its row is blank and the totals are unchanged (out-ins-cells-partial-down). Both hold through a
/// refresh. `None` leaves every other shift to the ordinary rules.
pub(crate) fn prepare_item_by_shift(
    host: &HostState,
    area: GridArea,
    down: bool,
    insert: bool,
) -> Option<Result<Vec<CellEdit>, String>> {
    if !down || area.row_count() != 1 {
        return None;
    }
    let before = host.model().definitions().pivots();
    let (table, field, position) = row_label_item(before, area.first())?;
    if area.last().column() > table.area.last().column() {
        return None;
    }
    if insert {
        if before.tables().filter(|t| t.cache_id == table.cache_id).count() > 1 {
            return Some(Err(
                "Inserting cells inside a pivot that shares its cache is not modelled (dc-8wp.16)".into(),
            ));
        }
        let part = table.part.clone();
        let edits = relayout_one(host, before, table, None, None, |changed, cache| {
            add_blank_calculated_item(changed, cache, field, position)
        });
        // The new item shows in the row inserted at (measured before North; other rows follow the same item order).
        let in_place = |edits: &Vec<CellEdit>| {
            edits.iter().any(|edit| match edit {
                CellEdit::Pivots(after) => after.tables().any(|t| {
                    t.part == part
                        && t.fields[field].items.get(position).is_some_and(|item| item.calculated)
                }),
                _ => false,
            })
        };
        return Some(edits.and_then(|edits| {
            if in_place(&edits) {
                Ok(edits)
            } else {
                Err("Inserting cells where the new item would not show in that row is not modelled (dc-8wp.16)".into())
            }
        }));
    }
    Some(relayout_one(host, before, table, None, None, |changed, _| {
        let shown = changed.fields[field]
            .items
            .iter()
            .filter(|i| i.kind == "data" && !i.hidden)
            .count();
        // Excel keeps at least one item showing; what it does then is not measured.
        if shown <= 1 {
            return Err("Hiding the last item of a field is not modelled (dc-8wp.16)".into());
        }
        let item = changed.fields[field]
            .items
            .get_mut(position)
            .filter(|item| item.kind == "data")
            .ok_or_else(|| fail("Invalid pivot item"))?;
        item.hidden = true;
        Ok(())
    }))
}

/// The calculated item an insert over a row label adds (m5 out-ins-cells-partial-down, Excel 16.0.20527): a shared
/// item `Formula1` flagged as a formula item at the end of the cache field, a calculated item with no formula, and a
/// field item before the one at `position`. Only the first such item of a cache is measured.
fn add_blank_calculated_item(
    table: &mut PivotTable,
    cache: &mut PivotCache,
    field: usize,
    position: usize,
) -> Result<(), String> {
    let unmeasured = |detail: &str| format!("{detail} (dc-8wp.16)");
    const NAME: &str = "Formula1";
    if !cache.calculated_items.is_empty()
        || cache.fields.iter().any(|f| !f.formula_items.is_empty() || !f.unused_items.is_empty())
    {
        return Err(unmeasured(
            "Inserting cells inside a pivot whose cache has calculated or retained items is not modelled",
        ));
    }
    let cache_field = cache
        .fields
        .get_mut(field)
        .filter(|f| f.group.is_none())
        .ok_or_else(|| unmeasured("Inserting cells over a grouped field is not modelled"))?;
    let folded = calc_value::fold_workbook_name(NAME);
    if cache_field.items.iter().any(|item| {
        matches!(item, PivotItem::Text(text) if calc_value::fold_workbook_name(text) == folded)
    }) || table.fields[field].items.iter().any(|item| {
        item.caption
            .as_deref()
            .is_some_and(|caption| calc_value::fold_workbook_name(caption) == folded)
    }) {
        return Err(unmeasured(
            "Inserting cells where an item is already named Formula1 is not modelled",
        ));
    }
    let shared = u32::try_from(cache_field.items.len()).map_err(|_| fail("Too many pivot items"))?;
    cache_field.items.push(PivotItem::Text(NAME.into()));
    cache_field.formula_items.push(shared);
    if let Some(count) = cache_field.shared_items.as_mut() {
        *count += 1;
    }
    cache.calculated_items.push(PivotCalculatedItem {
        formula: String::new(),
        field: field as u32,
        item: shared,
    });
    let items = &mut table.fields[field].items;
    if items.get(position).is_none_or(|item| item.kind != "data") {
        return Err(fail("Invalid pivot item"));
    }
    items.insert(
        position,
        PivotFieldItem {
            index: Some(shared),
            kind: "data".into(),
            hidden: false,
            missing: false,
            calculated: true,
            collapsed: false,
            caption: None,
        },
    );
    Ok(())
}

pub(crate) fn rename_item(
    host: &HostState,
    before: &PivotState,
    table: &PivotTable,
    field: usize,
    position: usize,
    text: &str,
) -> Result<Vec<CellEdit>, String> {
    let unmeasured = |detail: &str| format!("{detail} (dc-8wp.16)");
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail("Unread pivot definitions prevent renaming an item"));
    }
    if !table.unsupported.is_empty() {
        return Err(fail("Renaming an item of this pivot is not modelled"));
    }
    let cache = before
        .caches
        .caches
        .get(&table.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let shown = |item: &PivotFieldItem| -> Option<String> {
        item.caption.clone().or_else(|| {
            let value = cache.fields.get(field)?.items.get(item.index? as usize)?;
            match value {
                PivotItem::Text(s) | PivotItem::Number(s) | PivotItem::Error(s) => Some(s.clone()),
                PivotItem::Missing => Some("(blank)".into()),
                PivotItem::Boolean(b) => Some(if *b { "TRUE" } else { "FALSE" }.into()),
                _ => None,
            }
        })
    };
    let items = &table
        .fields
        .get(field)
        .ok_or_else(|| fail("Invalid pivot field"))?
        .items;
    let renamed = items
        .get(position)
        .filter(|item| item.kind == "data")
        .ok_or_else(|| fail("Invalid pivot item"))?;
    let caption = text.to_owned();
    if caption.trim().is_empty() {
        return Err(unmeasured("Clearing an item's label is not modelled"));
    }
    // Excel moves an item when another one's name is typed; that is not measured.
    if items
        .iter()
        .enumerate()
        .filter(|(i, item)| *i != position && item.kind == "data")
        .any(|(_, item)| shown(item).is_some_and(|s| text_equal(&s, &caption)))
        || cache.fields.iter().any(|f| text_equal(&f.name, &caption))
        || table
            .data_fields
            .iter()
            .any(|d| d.name.as_deref().is_some_and(|n| text_equal(n, &caption)))
    {
        return Err(unmeasured(
            "Typing another item's or field's name over an item is not modelled",
        ));
    }
    if shown(renamed).as_deref() == Some(caption.as_str()) {
        return Err(fail("The item already has that name"));
    }
    relayout_one(host, before, table, None, None, |changed, _| {
        changed.fields[field].items[position].caption = Some(caption);
        Ok(())
    })
}

/// A change to one pivot, laid out again from its cache (the refreshed records, or the saved ones) with every other
/// pivot of that cache; the old outputs are cleared. `let_through` is the sheet whose protection allows the change, and
/// `added` the source field it puts on an axis. A pivot left without room is not measured for these changes.
pub(crate) fn relayout_one(
    host: &HostState,
    before: &PivotState,
    table: &PivotTable,
    let_through: Option<SheetId>,
    added: Option<usize>,
    change: impl FnOnce(&mut PivotTable, &mut PivotCache) -> Result<(), String>,
) -> Result<Vec<CellEdit>, String> {
    relayout_styled(host, before, table, let_through, added, None, &[], change)
}

/// The cells of a value field that gave up its number format show as General again.
fn general_values(host: &HostState, before: &PivotTable, after: &PivotTable, formats: &mut BTreeMap<CellKey, u32>) {
    let format = |data: &PivotDataField| data.attributes.get("numFmtId").and_then(|id| id.parse::<u32>().ok()).filter(|id| *id != 0);
    let given_up: Vec<u32> = before.data_fields.iter().zip(&after.data_fields)
        .filter(|(_, now)| format(now).is_none()).filter_map(|(was, _)| format(was)).collect();
    let number = |name: &str| after.location.get(name).and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
    let (first, last) = (after.area.first(), after.area.last());
    if given_up.is_empty() {
        return;
    }
    for row in first.row() + number("firstDataRow")..=last.row() {
        for column in first.column() + number("firstDataCol")..=last.column() {
            let Ok(at) = CellKey::new(first.sheet(), row, column) else { continue };
            if !formats.contains_key(&at) && host.number_format_id(at).is_some_and(|id| given_up.contains(&id)) {
                formats.insert(at, 0);
            }
        }
    }
}

/// The edits that bring back the pivots that show #SPILL!, when `edits` clear the cells in their way. Excel 16.0.20625
/// does so at once, without a refresh (dc-2y7n7).
pub(crate) fn returning(host: &HostState, edits: &[CellEdit]) -> Vec<CellEdit> {
    let cleared = |sheet| edits.iter().any(|edit| match edit {
        CellEdit::Clear { area } => area.sheet() == sheet,
        CellEdit::Set { at, .. } => at.sheet() == sheet,
        _ => false,
    });
    let state = host.model().definitions().pivots();
    let waiting: Vec<&PivotTable> = state.tables().filter(|table| table.collapsed && cleared(table.area.sheet())).collect();
    // An edit that changes more than cells decides about the pivots itself.
    if waiting.is_empty() || edits.iter().any(|edit| !matches!(edit, CellEdit::Clear { .. } | CellEdit::Set { .. } | CellEdit::SetFormat { .. } | CellEdit::View(_))) {
        return Vec::new();
    }
    let (mut now, mut more) = ((**state).clone(), Vec::new());
    for table in waiting {
        if edits.iter().any(|edit| matches!(edit, CellEdit::Clear { area } if overlaps(*area, table.area))) {
            continue;
        }
        let Ok(mut found) = relayout_styled(host, &now, table, None, None, None, edits, |_, _| Ok(())) else { continue };
        let Some(CellEdit::Pivots(after)) = found.pop() else { continue };
        let styled = |edits: &[CellEdit]| edits.iter().any(|edit| matches!(edit, CellEdit::Styles(_)));
        if after.tables().any(|other| other.part == table.part && other.collapsed) || (styled(&more) && styled(&found)) {
            continue;
        }
        more.append(&mut found);
        now = (*after).clone();
    }
    if !more.is_empty() {
        more.push(CellEdit::Pivots(Arc::new(now)));
    }
    more
}

/// [`relayout_one`] with a style table that already holds the number formats the change brings, and `pending` edits of
/// cells that go before it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn relayout_styled(
    host: &HostState,
    before: &PivotState,
    table: &PivotTable,
    let_through: Option<SheetId>,
    added: Option<usize>,
    styles: Option<calc_doc_model::StyleTable>,
    pending: &[CellEdit],
    change: impl FnOnce(&mut PivotTable, &mut PivotCache) -> Result<(), String>,
) -> Result<Vec<CellEdit>, String> {
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail("Unread pivot definitions prevent this pivot change"));
    }
    if !table.unsupported.is_empty() {
        return Err(fail("Changing this pivot is not modelled"));
    }
    let cache = before
        .caches
        .caches
        .get(&table.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let axis_fields: Vec<usize> = table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter_map(|&f| usize::try_from(f).ok())
        .chain(table.page_fields.iter().map(|page| page.field as usize))
        .chain(added)
        .collect();
    let (area, cache) = layout_cache(
        host,
        cache,
        host.revision().get(),
        table.area.first(),
        axis_fields,
    )?;
    let mut after = before.clone();
    let changed = after
        .sheets
        .get_mut(&table.area.sheet())
        .and_then(|s| s.tables.iter_mut().find(|t| t.part == table.part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    let mut cache = cache;
    change(changed, Arc::make_mut(&mut cache))?;
    calc_engine::pivot::keep_bases(table, changed);
    crate::pivot_filter::move_periods(host, changed)?;
    after.caches.caches.insert(cache.id, cache.clone());
    let mut formats = BTreeMap::new();
    for tables in after.sheets.values_mut() {
        for each in &mut tables.tables {
            if each.cache_id == cache.id {
                crate::pivot_filter::write_date_texts(host, each, &cache);
                let layout =
                    calc_engine::pivot::layout(each, &cache).map_err(|e| fail(e.detail))?;
                formats.extend(layout.number_formats);
                *each = layout.table;
            }
        }
    }
    let mut blocked = preflight_output_collapsing(host, before, &after, area, cache.id, let_through, pending)?;
    let page_edits = settle_pages(host, before, &mut after, &cache, &mut blocked, pending)?;
    collapse(&mut after, &blocked);
    if let Some(now) = after.tables().find(|now| now.part == table.part) {
        general_values(host, table, now, &mut formats);
    }
    formats.retain(|at, _| after.tables().any(|t| t.area.contains(*at)));
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    let mut edits = before
        .tables()
        .filter(|t| t.cache_id == cache.id)
        .map(|t| CellEdit::Clear { area: t.area })
        .collect::<Vec<_>>();
    edits.extend(page_edits);
    append_layout_formats(host, before, &after, cache.id, formats, &BTreeSet::new(), styles, &mut edits)?;
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// Writes which axis holds Values and, unless it stands last there, at which place.
fn place_values(table: &mut PivotTable) {
    table.attributes.remove("dataOnRows");
    table.attributes.remove("dataPosition");
    for (axis, on_rows) in [(&table.row_fields, true), (&table.column_fields, false)] {
        let Some(place) = axis.iter().position(|&field| field == -2) else { continue };
        if on_rows {
            table.attributes.insert("dataOnRows".into(), "1".into());
        }
        if place + 1 < axis.len() {
            table.attributes.insert("dataPosition".into(), place.to_string());
        }
    }
}

/// Puts a table further down where its report filters need more rows than there are above it.
pub(crate) fn room_above(table: &mut PivotTable) -> Result<(), String> {
    let first = table.area.first();
    let placed = below_pages(first, table.page_places(table.page_fields.len() as u32).1.0)?;
    if !table.page_fields.is_empty() && placed != first {
        table.area = GridArea::cell(placed);
    }
    Ok(())
}

/// The size of a table's block of report filters, as the file states it.
fn count_pages(table: &mut PivotTable) {
    let (_, (rows, columns)) = table.page_places(table.page_fields.len() as u32);
    table.location.insert("rowPageCount".into(), rows.to_string());
    table.location.insert("colPageCount".into(), columns.to_string());
}

/// Where a pivot at `first` stands under `rows` rows of report filters and a blank row: the same cell, or further down
/// when the sheet has no such rows above it.
fn below_pages(first: CellKey, rows: u32) -> Result<CellKey, String> {
    let row = if rows == 0 { 1 } else { rows + 2 };
    CellKey::new(first.sheet(), first.row().max(row), first.column()).map_err(|_| fail("Invalid report filter cell"))
}

/// The label and the item of each of `count` report filters over a table at `first`, and the first two cells of the
/// blank row under them.
fn page_cells(table: &PivotTable, first: CellKey, count: usize) -> Result<Vec<GridArea>, String> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let (places, (rows, _)) = table.page_places(count as u32);
    let Some(top) = first.row().checked_sub(rows + 1).filter(|row| *row >= 1) else {
        return Err(fail("There is no room above the pivot for its report filters"));
    };
    places.into_iter().map(|(row, column)| (top + row, column * 3)).chain([(first.row() - 1, 0)])
        .map(|(row, column)| {
            let at = |more| CellKey::new(first.sheet(), row, first.column() + column + more).map_err(|_| fail("Invalid report filter cell"));
            GridArea::new(at(0)?, at(1)?).map_err(|_| fail("Invalid report filter area"))
        })
        .collect()
}

/// The item of the cache that the report filter of `field` chooses.
fn chosen_page(table: &PivotTable, field: u32) -> Option<u32> {
    let chosen = table.page_fields.iter().find(|page| page.field == field)?.selected_item?;
    table.fields.get(field as usize)?.items.get(chosen as usize)?.index
}

/// The cells of a report filter block: for each page field its caption and `(All)`, a row each from the first column of
/// the table or as `PivotTable::page_places` has them, the last row two rows above the table (m5
/// lay-clean-page-product). The old block is
/// cleared and the new one written as the plain cells a saved workbook holds there.
///
/// `None` when other cells are in the way.
fn page_block_edits(
    host: &HostState,
    after: &PivotState,
    before: &PivotTable,
    old_pages: &[u32],
    pages: &[u32],
    cache: &PivotCache,
    pending: &[CellEdit],
) -> Result<Option<Vec<CellEdit>>, String> {
    let placed = after.tables().find(|table| table.part == before.part);
    let first = placed.unwrap_or(before).area.first();
    let old = page_cells(before, before.area.first(), old_pages.len())?;
    let new = page_cells(placed.unwrap_or(before), first, pages.len())?;
    let mut edits: Vec<_> = old.iter().map(|&area| CellEdit::Clear { area }).collect();
    if new.is_empty() {
        return Ok(Some(edits));
    }
    // These cells must be empty (or those of the old filters) and lie in no pivot.
    let taken = |new: GridArea| {
        let definitions = host.model().definitions();
        filled_after(host, new, pending).into_iter().any(|at| !old.iter().any(|old| old.contains(at)) && !before.area.contains(at))
            || after.tables().any(|t| t.part != before.part && overlaps(t.area, new))
            || definitions.tables().iter().any(|t| overlaps(t.area, new))
            || definitions.arrays_meeting(new).any(|array| array.kind() == calc_doc_model::ArrayKind::Legacy)
            || spilled_after(host, new, pending)
            || host.merged_areas(new.sheet()).iter().any(|merged| overlaps(new, *merged))
    };
    if new.iter().any(|&area| taken(area)) {
        return Ok(None);
    }
    let text = |value: &str| {
        calc_doc_model::CellText::new(calc_value::ExcelText::from_utf16_code_units(
            value.encode_utf16().collect(),
        ))
        .map(calc_doc_model::CellInput::Text)
        .ok_or_else(|| fail("A report filter caption is too long"))
    };
    for (row, &field) in pages.iter().enumerate() {
        let caption = placed
            .unwrap_or(before)
            .fields
            .get(field as usize)
            .and_then(|f| f.attributes.get("name"))
            .or_else(|| cache.fields.get(field as usize).map(|f| &f.name))
            .ok_or_else(|| fail("Invalid report filter field"))?;
        let (label, item) = (new[row].first(), new[row].last());
        // A sheet that this batch adds is not there to ask.
        if host.model().sheet_by_id(label.sheet()).is_some() {
            crate::can_edit(host, label)?;
            crate::can_edit(host, item)?;
        }
        edits.push(CellEdit::Set {
            at: label,
            input: text(caption)?,
        });
        // A chosen item stays in the cell as it stands there.
        let chosen = placed.and_then(|table| Some((table, table.page_fields.iter().find(|page| page.field == field)?.selected_item?)));
        let input = if let Some((table, chosen)) = chosen {
            let same = page_words(before, field, cache) == page_words(table, field, cache);
            let shown = old_pages.iter().position(|&page| same && page == field).map(|row| old[row].last())
                .and_then(|at| host.model().cells(GridArea::cell(at)).into_iter().flatten().next().map(|(_, input)| input.clone()));
            match shown {
                Some(shown) => shown,
                None => text(&calc_engine::pivot::item_label(table, cache, field as usize, chosen as usize).map_err(|issue| fail(issue.detail))?)?,
            }
        } else {
            let items = placed.and_then(|table| table.fields.get(field as usize)).map_or(&[][..], |field| &field.items);
            let mut shown = items.iter().enumerate().filter(|(_, item)| item.kind == "data" && !item.hidden);
            match (placed, shown.next(), shown.next()) {
                _ if !items.iter().any(|item| item.hidden) => text("(All)")?,
                // One item left of the ticks shows by its name.
                (Some(table), Some((only, _)), None) => {
                    text(&calc_engine::pivot::item_label(table, cache, field as usize, only).map_err(|issue| fail(issue.detail))?)?
                }
                _ => text("(Multiple Items)")?,
            }
        };
        edits.push(CellEdit::Set { at: item, input });
    }
    Ok(Some(edits))
}

/// What the two cells of a report filter say: its name, the item it chooses, and otherwise which items it hides.
fn page_words(table: &PivotTable, field: u32, cache: &PivotCache) -> (Option<String>, Option<(u32, Option<String>)>, Vec<u32>) {
    let saved = table.fields.get(field as usize);
    let hidden = saved.into_iter().flat_map(|field| &field.items).filter(|item| item.hidden).filter_map(|item| item.index).collect();
    let chosen = chosen_page(table, field).map(|item| {
        let place = saved.and_then(|field| field.items.iter().position(|own| own.index == Some(item)));
        (item, place.and_then(|place| calc_engine::pivot::item_label(table, cache, field as usize, place).ok()))
    });
    (saved.and_then(|field| field.attributes.get("name").cloned()), chosen, hidden)
}

/// The cells of the report filters when the tables of `cache` go from `before` to `after`. A table named by `blocked`
/// takes its filters off the sheet. One whose filters have no room joins them: Excel 16.0.20625 shows #SPILL! at once,
/// asks nothing, and leaves the cells in the way as they are (dc-2y7n7). A table that comes back brings its filters.
fn settle_pages(
    host: &HostState,
    before: &PivotState,
    after: &mut PivotState,
    cache: &PivotCache,
    blocked: &mut Vec<(String, String)>,
    pending: &[CellEdit],
) -> Result<Vec<CellEdit>, String> {
    let pages = |table: &PivotTable| table.page_fields.iter().map(|page| page.field).collect::<Vec<u32>>();
    let words = |table: &PivotTable| table.page_fields.iter().map(|page| page_words(table, page.field, cache)).collect::<Vec<_>>();
    let mut edits = Vec::new();
    for table in before.tables().filter(|table| table.cache_id == cache.id) {
        let Some(now) = after.tables().find(|now| now.part == table.part) else { continue };
        let old = if table.collapsed { Vec::new() } else { pages(table) };
        let is_blocked = blocked.iter().any(|(part, _)| *part == table.part);
        let places = |table: &PivotTable| (table.area.first(), table.page_places(old.len() as u32));
        if !is_blocked && old == pages(now) && (old.is_empty() || places(table) == places(now) && words(table) == words(now)) {
            continue;
        }
        let new = if is_blocked { Vec::new() } else { pages(now) };
        match page_block_edits(host, after, table, &old, &new, cache, pending)? {
            Some(changed) => {
                edits.extend(changed);
                let part = &table.part;
                if let Some(now) = after.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).find(|now| now.part == *part && !new.is_empty()) {
                    count_pages(now);
                }
            }
            None => {
                blocked.push((table.part.clone(), fail("Cells above this pivot are in the way of its report filters")));
                edits.extend(page_block_edits(host, after, table, &old, &[], cache, pending)?.unwrap_or_default());
            }
        }
    }
    Ok(edits)
}

// Model-pivot refresh reads only the already retained data-model snapshot. The first supported
// shape is the captured one-table, one-row-axis, one-column-axis layout.
pub(crate) fn prepare_model_pivot_refresh(
    host: &HostState,
    before: &PivotState,
    selected: &PivotTable,
    cache: &PivotCache,
    data: Arc<calc_doc_model::DataModel>,
) -> Result<Vec<CellEdit>, String> {
    if data.model_connection_id.is_none()
        || cache.source_connection_id != data.model_connection_id
        || !data.other_connections.is_empty()
        || before
            .tables()
            .filter(|table| table.cache_id == cache.id)
            .count()
            != 1
    {
        return Err(model_fail("This model-pivot source is not modelled"));
    }
    let snapshot = data
        .snapshot
        .as_ref()
        .ok_or_else(|| model_fail("The retained data-model snapshot is unavailable"))?;
    if snapshot.tables.is_empty() || snapshot.tables.len() != data.tables.len() {
        return Err(model_fail("This model-pivot table set is not modelled"));
    }
    let mut source_revision = None;
    let mut sources = Vec::new();
    for held in &snapshot.tables {
        let revision = match &held.provenance {
            calc_doc_model::ModelSnapshotProvenance::WorksheetTables { revision } => *revision,
            _ => return Err(model_fail("A model-only pivot source is not modelled")),
        };
        if *source_revision.get_or_insert(revision) != revision {
            return Err(model_fail("The model tables were read at different revisions"));
        }
        sources.push(
            host.model()
                .definitions()
                .tables()
                .iter()
                .find(|table| {
                    calc_value::workbook_names_equal(&table.name, &held.name)
                        || calc_value::workbook_names_equal(&table.display_name, &held.name)
                })
                .map(|table| table.area)
                .ok_or_else(|| model_fail("The worksheet model source is unavailable"))?,
        );
    }
    let source_revision = source_revision.expect("a snapshot with tables");
    let mut refreshed = cache.clone();
    refreshed.snapshot = Some(Arc::new(PivotSnapshot {
        records: Vec::new(),
        origin: PivotSnapshotOrigin::DataModel { model: data },
        source_revision,
        numeric: host.recalc_context().numeric,
    }));
    let layout = calc_engine::pivot::layout(selected, &refreshed)
        .map_err(|issue| format!("{} ({})", issue.detail, issue.owner))?;
    if layout.table.area != selected.area {
        return Err(model_fail("The model-pivot output extent changed"));
    }
    let mut after = before.clone();
    after.caches.caches.insert(cache.id, Arc::new(refreshed));
    for source in sources {
        preflight_output(host, before, &after, source, cache.id)?;
    }
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|error| error.to_string())?;
    Ok(vec![
        CellEdit::Clear {
            area: selected.area,
        },
        CellEdit::Pivots(Arc::new(after)),
    ])
}

/// Excel's name for a pivot field whose source header is blank: `Field` and the column's position in the source
/// (1 for the first column of the source range, whatever its worksheet column). Measured 2026-11-09 on 16.0.20527
/// (m7-names hdr-blank-*, hdr-create-blank): creating a pivot over a blank header and refreshing after a header
/// was cleared give the same names; two blank headers give `Field3` and `Field4`; a header made of a space is
/// the space, a number header is its text. (A table source never has a blank header: the table names that column
/// itself, `Column<n>`, see `calc_doc_model::new_table_column_name`.)
fn blank_header_name(position: usize) -> String {
    format!("Field{}", position + 1)
}

/// The headers of the source as cache field names: text as it stands, and a blank header as Excel names it
/// ([`blank_header_name`]).
fn source_names(host: &HostState, area: GridArea) -> Result<Vec<String>, String> {
    let mut raw = Vec::<String>::new();
    for (position, value) in read_row(host, area, area.first().row())?.iter().enumerate() {
        let name = match value.core_ref() {
            CoreRef::Text(text) => String::from_utf16(text.utf16_code_units())
                .map_err(|_| fail("The source header cannot be represented"))?,
            CoreRef::Empty => blank_header_name(position),
            // Excel takes a number in the header row as text.
            CoreRef::Number(number) => format!("{number}"),
            _ => return Err(fail("Every source column needs a text header")),
        };
        raw.push(if name.is_empty() {
            blank_header_name(position)
        } else {
            name
        });
    }
    // A header that repeats an earlier name is that name with the smallest number from 2 that no header has
    // (m7-names hdr-duplicate-name: `Region2`; a third repeat taking `Region3` follows the table capture, tbln-typed-duplicate-three).
    let mut names = Vec::<String>::with_capacity(raw.len());
    for name in &raw {
        if names.iter().any(|prior| text_equal(prior, name)) {
            let taken: Vec<String> = names.iter().chain(&raw).cloned().collect();
            names.push(calc_doc_model::numbered_duplicate(name, &taken));
        } else {
            names.push(name.clone());
        }
    }
    Ok(names)
}
pub(crate) fn text_equal(a: &str, b: &str) -> bool {
    calc_fml::text_order(
        &a.encode_utf16().collect::<Vec<_>>(),
        &b.encode_utf16().collect::<Vec<_>>(),
    ) == Some(std::cmp::Ordering::Equal)
}

/// A source whose columns changed (one inserted, deleted or a header renamed): Excel keeps the pivot, matches the
/// cache fields to the new headers by name, drops the fields whose column is gone (and with them their place in
/// the axes and their data fields) and adds a new column as a field that sits in no axis (measured:
/// tests/fixtures/pivot/m5-structure, the `src-ins-col-*`, `src-del-col-*` and `tbl-*-col-*` scenarios).
///
/// Returns the pivot state with the cache and every table of it remapped, or `None` when the headers are the
/// cache's own. Pivots with report filters, value filters, formats, groups, calculated items or value sorts keep
/// the old refusal: their field indexes live in more places than are modelled.
fn remap_fields(
    host: &HostState,
    before: &PivotState,
    cache: &PivotCache,
    area: GridArea,
) -> Result<Option<(PivotState, bool)>, String> {
    let names = source_names(host, area)?;
    let source_count = cache
        .fields
        .iter()
        .take_while(|field| {
            !matches!(
                field.attributes.get("databaseField").map(String::as_str),
                Some("0" | "false")
            )
        })
        .count();
    if names.len() == source_count
        && names
            .iter()
            .zip(&cache.fields)
            .all(|(name, field)| text_equal(name, &field.name))
    {
        return Ok(None);
    }
    if source_count != cache.fields.len()
        || cache
            .fields
            .iter()
            .any(|f| f.group.is_some() || !f.formula_items.is_empty())
        || !cache.calculated_items.is_empty()
    {
        return Err(fail(
            "A changed source column count with grouped or calculated fields is not modelled",
        ));
    }
    // Old field -> new position, by name.
    let mut taken = vec![false; names.len()];
    let map: Vec<Option<usize>> = cache
        .fields
        .iter()
        .map(|field| {
            let found = names
                .iter()
                .enumerate()
                .position(|(j, name)| !taken[j] && text_equal(name, &field.name));
            if let Some(j) = found {
                taken[j] = true;
            }
            found
        })
        .collect();
    let mut fields: Vec<PivotCacheField> = names
        .iter()
        .map(|name| PivotCacheField {
            name: name.clone(),
            shared_items: Some(0),
            group: None,
            items: Vec::new(),
            unused_items: Vec::new(),
            formula_items: Vec::new(),
            attributes: BTreeMap::from([
                ("name".into(), name.clone()),
                ("numFmtId".into(), "0".into()),
            ]),
        })
        .collect();
    for (old, to) in map.iter().enumerate() {
        if let Some(j) = *to {
            fields[j] = cache.fields[old].clone();
        }
    }
    let mut remapped = cache.clone();
    remapped.fields = fields;
    remapped.snapshot = None;
    let mut after = before.clone();
    // The fields a pivot uses that the new headers still have. When none of them has its column any more (the
    // source was cleared, its columns or its header row deleted) Excel's refresh leaves the pivot with no field:
    // the empty pivot, a frame of 3 columns by 18 rows from its first cell (m7-names stub-clear-source,
    // stub-delete-all-columns), which takes only its first cell, holding #SPILL!, when the frame meets cells that
    // are not blank (the m5 scenarios src-clear-all, src-del-cols-all and src-del-row-header have such cells).
    // When only the value fields disappear, the measured single report keeps its axis labels.
    // Each pivot of a shared cache is decided on its own: one that lost every field is the empty frame while the
    // others keep the fields they still have (ww11 shared-cache: LeftPivot lost Region and Amount, RightPivot kept
    // Product, Month and Sum of Units). The second value says every pivot of the cache is the empty frame.
    let survives = |field: i32| field >= 0 && map.get(field as usize).copied().flatten().is_some();
    let lost_all = |t: &PivotTable| {
        !t.row_fields
            .iter()
            .chain(&t.column_fields)
            .any(|f| survives(*f))
            && !t.page_fields.iter().any(|p| survives(p.field as i32))
            && t.data_fields.iter().all(|d| !survives(d.field as i32))
    };
    let tables: Vec<&PivotTable> = before.tables().filter(|t| t.cache_id == cache.id).collect();
    let value_gone = tables
        .iter()
        .filter(|t| !lost_all(t))
        .any(|t| t.data_fields.iter().all(|d| !survives(d.field as i32)));
    let all_stub = tables.iter().all(|t| lost_all(t));
    if value_gone && tables.len() != 1 {
        return Err(fail(
            "A labels-only report sharing a cache with other reports is not modelled",
        ));
    }
    for tables in after.sheets.values_mut() {
        for table in tables.tables.iter_mut().filter(|t| t.cache_id == cache.id) {
            if lost_all(table) {
                *table = stub_table(table, names.len())?;
            } else {
                *table = remap_table(table, &map, names.len())?;
            }
        }
    }
    after.caches.caches.insert(cache.id, Arc::new(remapped));
    Ok(Some((after, all_stub)))
}

/// The pivot as the stub: its fields, none in an axis, no value field, one cell holding the error.
fn stub_table(table: &PivotTable, width: usize) -> Result<PivotTable, String> {
    if !table.page_fields.is_empty()
        || !table.filters.is_empty()
        || !table.formats.is_empty()
        || !table.unsupported.is_empty()
    {
        return Err(fail(
            "A source that left the pivot no value field, under report filters, value filters or formats, is not modelled",
        ));
    }
    let mut next = table.clone();
    next.fields = (0..width)
        .map(|_| PivotField {
            attributes: BTreeMap::from([("showAll".into(), "0".into())]),
            items: Vec::new(),
            sort_measure: None,
            sort_at: Vec::new(),
            date_texts: Default::default(),
        })
        .collect();
    next.row_fields.clear();
    next.column_fields.clear();
    next.data_fields.clear();
    next.row_items.clear();
    next.col_items.clear();
    // The empty pivot's frame (m7-names stub-*): 3 columns by 18 rows, its location a header row and no data
    // columns. `refresh` collapses it to its first cell when the frame meets cells that are not blank.
    let first = table.area.first();
    let last = CellKey::new(
        first.sheet(),
        (first.row() + 17).min(calc_value::MAX_ROWS),
        (first.column() + 2).min(calc_value::MAX_COLUMNS),
    )
    .map_err(|_| fail("The empty pivot frame leaves the sheet"))?;
    next.area =
        GridArea::new(first, last).map_err(|_| fail("The empty pivot frame leaves the sheet"))?;
    next.collapsed = false;
    for (name, value) in [
        ("firstHeaderRow", "1"),
        ("firstDataRow", "1"),
        ("firstDataCol", "0"),
    ] {
        next.location.insert(name.into(), value.into());
    }
    Ok(next)
}

fn remap_table(
    table: &PivotTable,
    map: &[Option<usize>],
    width: usize,
) -> Result<PivotTable, String> {
    if !table.page_fields.is_empty()
        || !table.filters.is_empty()
        || !table.formats.is_empty()
        || !table.unsupported.is_empty()
        || table.fields.len() != map.len()
        || table.fields.iter().any(|f| f.sort_measure.is_some())
    {
        return Err(fail(
            "A changed source column count under report filters, value filters, formats or sorts is not modelled",
        ));
    }
    let to = |field: i32| {
        if field < 0 {
            Some(field)
        } else {
            map.get(field as usize).copied().flatten().map(|j| j as i32)
        }
    };
    let mut next = table.clone();
    let blank = || PivotField {
        attributes: BTreeMap::from([("showAll".into(), "0".into())]),
        items: Vec::new(),
        sort_measure: None,
        sort_at: Vec::new(),
        date_texts: Default::default(),
    };
    next.fields = (0..width).map(|_| blank()).collect();
    for (old, field) in table.fields.iter().enumerate() {
        if let Some(j) = map[old] {
            next.fields[j] = field.clone();
        }
    }
    next.row_fields = table.row_fields.iter().filter_map(|&f| to(f)).collect();
    next.column_fields = table.column_fields.iter().filter_map(|&f| to(f)).collect();
    next.data_fields = table
        .data_fields
        .iter()
        .filter_map(|data| {
            let j = map.get(data.field as usize).copied().flatten()?;
            let mut data = data.clone();
            data.field = j as u32;
            data.attributes.insert("fld".into(), j.to_string());
            let compared = crate::pivot_design::has_base_field(&data);
            if let Some(base) = data.attributes.get("baseField").and_then(|base| base.parse::<usize>().ok()) {
                match map.get(base).copied().flatten() {
                    Some(base) => data.attributes.insert("baseField".into(), base.to_string()),
                    // Without its column the value is shown as it is again (Excel 16.0.20625, pivot-edges.tsv).
                    None => {
                        if compared {
                            data.attributes.remove("showDataAs");
                            data.attributes.insert("baseItem".into(), "0".into());
                            data.extended_show = None;
                        }
                        data.attributes.insert("baseField".into(), "0".into())
                    }
                };
            }
            Some(data)
        })
        .collect();
    // The Values position is only on an axis while there are several value fields.
    if next.data_fields.len() < 2 {
        next.row_fields.retain(|&f| f != -2);
        next.column_fields.retain(|&f| f != -2);
    }
    for (index, field) in next.fields.iter_mut().enumerate() {
        field.attributes.remove("axis");
        if next.row_fields.contains(&(index as i32)) {
            field.attributes.insert("axis".into(), "axisRow".into());
        }
        if next.column_fields.contains(&(index as i32)) {
            field.attributes.insert("axis".into(), "axisCol".into());
        }
        if next.data_fields.iter().any(|d| d.field as usize == index) {
            field.attributes.insert("dataField".into(), "1".into());
        } else {
            field.attributes.remove("dataField");
        }
    }
    Ok(next)
}

pub(crate) fn prepare_refresh(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(fail("The workbook changed before pivot refresh"));
    }
    refresh_from(host, host.model().definitions().pivots(), sheet, part)
}

/// Refresh the pivot `part` of `before`, which is the workbook's own state, or that state with another source.
pub(crate) fn refresh_from(
    host: &HostState,
    before: &PivotState,
    sheet: SheetId,
    part: &str,
) -> Result<Vec<CellEdit>, String> {
    let selected = before
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail(
            "Unread pivot definitions prevent a shared-cache refresh",
        ));
    }
    let cache = before
        .caches
        .caches
        .get(&selected.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    if cache.source_type == "external" {
        let data = host
            .model()
            .definitions()
            .data_model()
            .cloned()
            .ok_or_else(|| model_fail("The data model is unavailable"))?;
        return prepare_model_pivot_refresh(host, before, selected, cache, data);
    }
    if !cache.unsupported.is_empty() {
        return Err(fail("Grouped or calculated caches cannot be refreshed"));
    }
    let area = source_area(host, cache, selected.area.first())?;
    if before.tables().any(|t| overlaps(area, t.area)) {
        return Err(fail("A pivot source cannot read another pivot output"));
    }
    // A source whose columns changed: the cache fields follow the new headers by name (Excel's refresh).
    if area.row_count() < 2 {
        // Excel's text, bullets and all (measured, src-del-rows-all-data); the pivot is left as it was.
        return Err(concat!(
            "This command requires at least two rows of source data. You cannot use the command on a selection in only one row. ",
            "Try the following: \u{2022} If you're using an advanced filter, select a range of cells that contains at least two rows of data. ",
            "Then click the Advanced Filter command again. \u{2022} If you're creating a PivotTable report or PivotChart report, ",
            "type a cell reference or select a range that includes at least two rows of data."
        ).into());
    }
    let original = before;
    let (remapped, stub) = match remap_fields(host, before, cache, area)? {
        Some((state, stub)) => (Some(state), stub),
        None => (None, false),
    };
    let before: &PivotState = remapped.as_ref().unwrap_or(before);
    if stub {
        let mut edits = original
            .tables()
            .filter(|t| t.cache_id == selected.cache_id)
            .map(|t| CellEdit::Clear { area: t.area })
            .collect::<Vec<_>>();
        let mut state = before.clone();
        // The cache is read from the source as it stands, as Excel reads it (the cleared source's rows are
        // records of blanks).
        let read = {
            let cache = state
                .caches
                .caches
                .get(&selected.cache_id)
                .ok_or_else(|| fail("The source cache is unavailable"))?;
            snapshot(host, cache, area)?
        };
        state
            .caches
            .caches
            .insert(selected.cache_id, Arc::new(read));
        let blocked = preflight_output_collapsing(host, original, &state, area, selected.cache_id, None, &[])?;
        collapse(&mut state, &blocked);
        host.loaded()
            .check_pivot_state(&state)
            .map_err(|e| e.to_string())?;
        edits.push(CellEdit::Pivots(Arc::new(state)));
        return Ok(edits);
    }
    let selected = before
        .sheet(sheet)
        .and_then(|s| s.tables.iter().find(|t| t.part == part))
        .ok_or_else(|| fail("The selected pivot is unavailable"))?;
    let cache = before
        .caches
        .caches
        .get(&selected.cache_id)
        .ok_or_else(|| fail("The source cache is unavailable"))?;
    let old_formats: Vec<_> = cache.fields.iter().map(|field| field.attributes.get("numFmtId").cloned()).collect();
    let mut cache = snapshot(host, cache, area)?;
    let mut after = before.clone();
    // An item that the source has lost stays in the list of its field, and a report filter that chose it goes to the first
    // item with records (Excel 16.0.20625, pivot-edges.tsv).
    if cache.fields.iter().any(|field| field.unused_items.len() > 32500) {
        return Err(fail("Retaining more than 32500 unused items is not modelled"));
    }
    for table in after.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).filter(|table| table.cache_id == cache.id) {
        for (field, cached) in table.fields.iter_mut().zip(&cache.fields) {
            for item in field.items.iter_mut().filter(|item| item.kind == "data") {
                item.missing = item.index.is_some_and(|index| cached.unused_items.contains(&index));
            }
        }
        for page in &mut table.page_fields {
            let Some(chosen) = page.selected_item else { continue };
            let items = &table.fields[page.field as usize].items;
            if items.get(chosen as usize).is_some_and(|item| item.missing)
                && let Some(first) = items.iter().position(|item| item.kind == "data" && !item.missing && !item.hidden)
            {
                page.selected_item = Some(first as u32);
            }
        }
    }
    if cache
        .attributes
        .get("missingItemsLimit")
        .map(String::as_str)
        == Some("0")
    {
        if before.tables().filter(|t| t.cache_id == cache.id).count() != 1
            || !cache.calculated_items.is_empty()
            || cache
                .fields
                .iter()
                .any(|f| f.group.is_some() || !f.formula_items.is_empty())
            || selected
                .fields
                .iter()
                .any(|f| f.items.iter().any(|i| i.hidden || i.calculated))
            || !selected.page_fields.is_empty()
            || !selected.filters.is_empty()
        {
            return Err(fail("Removing unused items in this cache is not modelled"));
        }
        let records =
            &mut Arc::make_mut(cache.snapshot.as_mut().expect("snapshot just created")).records;
        // An item that a value is compared with stays without records, as Excel keeps every item.
        let compared: std::collections::BTreeSet<(usize, u32)> = selected
            .data_fields
            .iter()
            .filter(|data| crate::pivot_design::has_base_item(data))
            .filter_map(|data| {
                let number = |name: &str| data.attributes.get(name)?.parse::<usize>().ok();
                let field = number("baseField")?;
                Some((field, selected.fields.get(field)?.items.get(number("baseItem")?)?.index?))
            })
            .collect();
        let mut maps = Vec::new();
        for (field_index, field) in cache.fields.iter_mut().enumerate() {
            let used: std::collections::BTreeSet<_> = records
                .iter()
                .filter_map(|record| match record[field_index] {
                    PivotItem::Index(index) => Some(index),
                    _ => None,
                })
                .collect();
            let mut map = vec![None; field.items.len()];
            let mut items = Vec::new();
            let mut unused = Vec::new();
            for (old, item) in field.items.iter().enumerate() {
                let present = used.contains(&(old as u32));
                if present || compared.contains(&(field_index, old as u32)) {
                    if !present {
                        unused.push(items.len() as u32);
                    }
                    map[old] = Some(items.len() as u32);
                    items.push(item.clone());
                }
            }
            field.items = items;
            field.shared_items = Some(field.items.len() as u32);
            field.unused_items = unused;
            for record in records.iter_mut() {
                if let PivotItem::Index(index) = &mut record[field_index] {
                    *index =
                        map[*index as usize].ok_or_else(|| fail("Invalid cache item reference"))?;
                }
            }
            maps.push(map);
        }
        let table = after
            .sheets
            .get_mut(&sheet)
            .and_then(|s| s.tables.iter_mut().find(|t| t.part == part))
            .ok_or_else(|| fail("The selected pivot is unavailable"))?;
        for field in &mut table.fields {
            for (other, item) in &mut field.sort_at {
                *item = maps.get(*other as usize).and_then(|map| map.get(*item as usize).copied().flatten())
                    .ok_or_else(|| fail("The source no longer has the column that a field is sorted by"))?;
            }
        }
        // A value stays compared with its item, whose place and number change.
        let listed: Vec<_> = table.fields.iter().map(|field| field.items.clone()).collect();
        for data in table.data_fields.iter_mut().filter(|data| crate::pivot_design::has_base_item(data)) {
            let number = |name: &str| data.attributes.get(name).and_then(|number| number.parse::<usize>().ok());
            let (Some(field), Some(place)) = (number("baseField"), number("baseItem")) else { continue };
            let kept = |item: &PivotFieldItem| item.index.is_none_or(|old| maps.get(field).and_then(|map| map.get(old as usize)).copied().flatten().is_some());
            let Some(items) = listed.get(field).filter(|items| place < items.len()) else { continue };
            let place = items[..place].iter().filter(|item| kept(item)).count();
            data.attributes.insert("baseItem".into(), place.to_string());
        }
        for ((field, map), cached) in table.fields.iter_mut().zip(&maps).zip(&cache.fields) {
            field.items.retain_mut(|item| {
                if let Some(old) = item.index {
                    if let Some(Some(new)) = map.get(old as usize) {
                        item.index = Some(*new);
                        item.missing = cached.unused_items.contains(new);
                        true
                    } else {
                        false
                    }
                } else {
                    true
                }
            });
        }
    }
    let cache = Arc::new(cache);
    after.caches.caches.insert(cache.id, cache.clone());
    let mut formats = BTreeMap::new();
    for tables in after.sheets.values_mut() {
        for table in &mut tables.tables {
            // The empty pivot (no field at all) keeps its frame; a refresh draws nothing in it.
            let empty = table.row_fields.is_empty()
                && table.column_fields.is_empty()
                && table.page_fields.is_empty()
                && table.data_fields.is_empty();
            if table.cache_id == cache.id && !empty {
                // A field whose dates have come to differ in format gives up the one it had.
                for ((field, now), was) in table.fields.iter_mut().zip(&cache.fields).zip(&old_formats) {
                    if now.attributes.get("numFmtId").is_some_and(|id| id == "0") && was.is_some() && field.attributes.get("numFmtId") == was.as_ref() {
                        field.attributes.remove("numFmtId");
                    }
                }
                crate::pivot_filter::move_periods(host, table)?;
                crate::pivot_filter::write_date_texts(host, table, &cache);
                let layout = calc_engine::pivot::layout(table, &cache)
                    .map_err(|issue| format!("{} ({})", issue.detail, issue.owner))?;
                formats.extend(layout.number_formats);
                *table = layout.table;
            }
        }
    }
    // The cells that the tables have now, and not those that they get where the source lost a column, are theirs to clear.
    let mut blocked = preflight_output_collapsing(host, original, &after, area, cache.id, None, &[])?;
    let page_edits = settle_pages(host, original, &mut after, &cache, &mut blocked, &[])?;
    collapse(&mut after, &blocked);
    formats.retain(|at, _| after.tables().any(|t| t.area.contains(*at)));
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    let mut edits = original
        .tables()
        .filter(|t| t.cache_id == cache.id)
        .map(|t| CellEdit::Clear { area: t.area })
        .collect::<Vec<_>>();
    edits.extend(page_edits);
    let clear_fills = direct_data_fills_to_clear(host, original, cache.id)?;
    append_layout_formats(host, original, &after, cache.id, formats, &clear_fills, None, &mut edits)?;
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// Headers used by the creation controls and revalidated by the command.
pub fn source_fields(host: &HostState, area: GridArea) -> Result<Vec<String>, String> {
    if area.row_count() < 2
        || area.column_count() > 256
        || area.cell_count() > 1_000_000
        || area.row_count() > 100_001
    {
        return Err(fail(
            "Select headers and at least one data row, with at most 256 columns, 100,000 records and 1,000,000 cells",
        ));
    }
    let mut names = Vec::<String>::new();
    for value in read_row(host, area, area.first().row())? {
        let CoreRef::Text(text) = value.core_ref() else {
            return Err(fail("Every pivot source column needs a text header"));
        };
        let name = String::from_utf16(text.utf16_code_units())
            .map_err(|_| fail("The source header cannot be represented"))?;
        if name.trim().is_empty()
            || names.iter().any(|prior| {
                calc_fml::text_order(
                    &prior.encode_utf16().collect::<Vec<_>>(),
                    text.utf16_code_units(),
                ) != Some(std::cmp::Ordering::Less)
                    && calc_fml::text_order(
                        &prior.encode_utf16().collect::<Vec<_>>(),
                        text.utf16_code_units(),
                    ) != Some(std::cmp::Ordering::Greater)
            })
        {
            return Err(fail("Use nonblank, distinct source headers"));
        }
        names.push(name);
    }
    Ok(names)
}
/// The operation word of a value field's default caption (`Sum of Amount`) for the aggregations a pivot is created
/// or edited with.
pub(crate) fn operation_caption(subtotal: &str) -> Option<&'static str> {
    Some(match subtotal {
        "sum" => "Sum",
        "count" => "Count",
        "countNums" => "Count Numbers",
        "min" => "Min",
        "max" => "Max",
        "average" => "Average",
        "product" => "Product",
        "stdDev" => "StdDev",
        "stdDevp" => "StdDevp",
        "var" => "Var",
        "varp" => "Varp",
        _ => return None,
    })
}

/// Excel's caption of a new value field: `Sum of Amount`, and `Sum of Amount2` for the next one of the same name.
pub(crate) fn free_caption(caption: String, names: &[String], taken: &[String]) -> String {
    let free = |caption: &String| !names.iter().chain(taken).any(|other| text_equal(other, caption));
    if free(&caption) {
        return caption;
    }
    (2..).map(|number| format!("{caption}{number}")).find(free).expect("a free caption exists")
}

/// The value fields of a layout change. A kept value field keeps its number format and display settings and takes the
/// aggregation and caption given; a new one is written as Excel's `AddDataField` writes it (`name`, `fld`,
/// `baseField="0"`, `baseItem="0"`, `subtotal` unless it is a sum; m5 lay-clean-add-data).
fn layout_value_fields(
    selected: &PivotTable,
    names: &[String],
    values: &[crate::PivotValueField],
) -> Result<Vec<PivotDataField>, String> {
    let unmeasured = |detail: &str| format!("{detail} (dc-8wp.15)");
    let mut kept = BTreeSet::new();
    let mut captions: Vec<String> = Vec::new();
    let mut fields = Vec::new();
    for value in values {
        let name = names
            .get(value.field as usize)
            .ok_or_else(|| fail("Choose a source field to aggregate"))?;
        let operation = operation_caption(&value.subtotal)
            .ok_or_else(|| fail("Choose a supported value aggregation"))?;
        let caption = if value.caption.is_empty() {
            free_caption(format!("{operation} of {name}"), names, &captions)
        } else {
            value.caption.clone()
        };
        // Excel names a value field apart from every other value field and source field; that rule is not
        // measured, so a clash is refused.
        if captions.iter().any(|c| text_equal(c, &caption))
            || names.iter().any(|n| text_equal(n, &caption))
        {
            return Err(unmeasured(
                "A value field caption that repeats another field's name is not modelled",
            ));
        }
        captions.push(caption.clone());
        let mut data = match value.existing {
            Some(index) => {
                if !kept.insert(index) {
                    return Err(fail("A value field can be kept once"));
                }
                selected
                    .data_fields
                    .get(index as usize)
                    .filter(|data| data.field == value.field)
                    .cloned()
                    .ok_or_else(|| fail("The value field to keep is unavailable"))?
            }
            None => PivotDataField {
                name: None,
                field: value.field,
                subtotal: String::new(),
                extended_show: None,
                attributes: BTreeMap::from([
                    ("fld".into(), value.field.to_string()),
                    ("baseField".into(), "0".into()),
                    ("baseItem".into(), "0".into()),
                ]),
            },
        };
        data.name = Some(caption.clone());
        data.attributes.insert("name".into(), caption);
        data.subtotal = value.subtotal.clone();
        if value.subtotal == "sum" {
            data.attributes.remove("subtotal");
        } else {
            data.attributes
                .insert("subtotal".into(), value.subtotal.clone());
        }
        fields.push(data);
    }
    Ok(fields)
}

pub(crate) fn prepare_create(
    host: &HostState,
    revision: u64,
    source: GridArea,
    destination: &str,
    row: u32,
    value: u32,
    subtotal: &str,
) -> Result<Vec<CellEdit>, String> {
    prepare_create_layout(
        host,
        revision,
        &source.into(),
        PivotPlace::At(destination),
        &[row],
        &[],
        &[(value, subtotal.into())],
        &[],
        None,
    )
}

/// The names of the parts that the PivotTables and their caches have.
fn part_names(before: &PivotState) -> Vec<String> {
    let caches = before.caches.caches.values().flat_map(|cache| std::iter::once(cache.part.clone()).chain(cache.records_part.clone()));
    before.tables().map(|table| table.part.clone()).chain(caches).collect()
}

/// The identity of a further cache, and the names of its definition and its records.
pub(crate) fn new_cache_names(host: &HostState, before: &PivotState) -> Result<(u32, String, String), String> {
    let id = (0..u32::MAX)
        .find(|id| !before.caches.caches.contains_key(id))
        .ok_or_else(|| fail("Pivot cache identities are exhausted"))?;
    let reserved = part_names(before);
    let name = |stem: &str| host.loaded().available_part_name(stem, "xml", &reserved);
    Ok((id, name("pivotCache/dnaCache"), name("pivotCache/dnaRecords")))
}

/// Where a PivotTable's records come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotRecords {
    /// Cells with the names of the fields in the first row.
    Cells(GridArea),
    /// A table, a defined name or a range as the person types it in a cell of the worksheet of `at`.
    Named { text: String, at: CellKey },
}

impl From<GridArea> for PivotRecords {
    fn from(area: GridArea) -> Self {
        Self::Cells(area)
    }
}

/// The sheet, the range and the name by which a cache names its source.
type SourceNames = (Option<String>, Option<String>, Option<String>);

impl PivotRecords {
    /// The cells, and how the cache names them.
    pub(crate) fn of(&self, host: &HostState) -> Result<(GridArea, SourceNames), String> {
        let (text, at) = match self {
            Self::Cells(area) => return Ok((*area, source_reference(host, *area)?)),
            Self::Named { text, at } => (text.trim().trim_start_matches('=').trim(), *at),
        };
        let definitions = host.model().definitions();
        if let Some(table) = definitions.tables().iter().find(|table| text_equal(&table.display_name, text)) {
            let area = table_records(table)?;
            return Ok((area, (None, None, Some(table.display_name.clone()))));
        }
        let area = match host.resolve_reference_text(at, text) {
            calc_fml::reference::TextReference::Area(area) => area,
            _ => return Err("Data source reference is not valid.".into()),
        };
        // A name of the worksheet goes with the worksheet's.
        let (sheet, name) = match text.rsplit_once('!') {
            None => (at.sheet(), text),
            Some((of, name)) => {
                let of = of.strip_prefix('\'').and_then(|of| of.strip_suffix('\'')).map_or_else(|| of.to_owned(), |of| of.replace("''", "'"));
                let named = host.sheets().iter().find(|sheet| calc_value::workbook_names_equal(&sheet.name().text().to_string_lossy(), &of));
                (named.map_or(area.sheet(), |sheet| sheet.id()), name)
            }
        };
        for scope in [calc_doc_model::NameScope::Sheet(sheet), calc_doc_model::NameScope::Workbook] {
            if let Some(found) = definitions.name_table().lookup(scope, name) {
                let of = matches!(scope, calc_doc_model::NameScope::Sheet(_)).then(|| host.model().sheet_by_id(sheet)).flatten();
                return Ok((area, (of.map(|sheet| sheet.name().text().to_string_lossy()), None, Some(found.definition().name.clone()))));
            }
        }
        Ok((area, source_reference(host, area)?))
    }
}

/// The header and the data rows of a table.
pub(crate) fn table_records(table: &calc_doc_model::Table) -> Result<GridArea, String> {
    if table.header_rows != 1 || table.area.row_count() <= table.totals_rows {
        return Err(fail("The source table needs one header row"));
    }
    let last = CellKey::new(table.sheet, table.area.last().row() - table.totals_rows, table.area.last().column())
        .map_err(|_| fail("Invalid table extent"))?;
    GridArea::new(table.area.first(), last).map_err(|_| fail("Invalid table source"))
}

/// How a cache names its source: the sheet, the range and the name. A whole table goes by its name, so that the pivot
/// follows its rows.
pub(crate) fn source_reference(host: &HostState, source: GridArea) -> Result<SourceNames, String> {
    if let Some(table) = host.model().definitions().tables().iter().find(|table| {
        table.header_rows == 1 && table.sheet == source.sheet() && table.area.first() == source.first()
            && table.area.last().column() == source.last().column()
            && table.area.last().row() - table.totals_rows == source.last().row()
    }) {
        return Ok((None, None, Some(table.display_name.clone())));
    }
    let sheet = host.model().sheet_by_id(source.sheet()).ok_or_else(|| fail("The source worksheet is unavailable"))?;
    let range = format!("{}:{}", crate::chart::cell_a1(source.first()), crate::chart::cell_a1(source.last()));
    Ok((Some(sheet.name().text().to_string_lossy()), Some(range), None))
}

/// Where a new pivot goes.
pub(crate) enum PivotPlace<'a> {
    /// A cell of the workbook, as the person writes it.
    At(&'a str),
    /// A cell, also of a worksheet that the same batch adds.
    Cell(CellKey),
}

/// A new PivotTable on a cache with that many fields, with none of them on it, as Excel makes one.
pub(crate) fn empty_table(name: &str, part: &str, cache_id: u32, at: CellKey, fields: usize) -> PivotTable {
    PivotTable {
        name: name.to_owned(),
        part: part.to_owned(),
        cache_id,
        area: GridArea::cell(at),
        collapsed: false,
        row_fields: Vec::new(),
        column_fields: Vec::new(),
        page_fields: Vec::new(),
        filters: Vec::new(),
        data_fields: Vec::new(),
        attributes: BTreeMap::from([
            ("name".into(), name.to_owned()),
            ("cacheId".into(), cache_id.to_string()),
            ("dataCaption".into(), "Values".into()),
            // Without it Excel 16.0.20625 reads version 0 and offers no label filters (dc-2y7n7, 23 December 2026).
            ("createdVersion".into(), "6".into()),
            // Excel writes this for every new table: a second filter of a field takes the place of the first.
            ("multipleFieldFilters".into(), "0".into()),
            ("useAutoFormatting".into(), "1".into()),
            // Excel's own answer for a new table (16.0.20625, dc-2y7n7.1).
            ("itemPrintTitles".into(), "1".into()),
            ("compact".into(), "1".into()),
            ("outline".into(), "0".into()),
            ("rowGrandTotals".into(), "1".into()),
            ("colGrandTotals".into(), "1".into()),
        ]),
        location: BTreeMap::from([
            ("firstHeaderRow".into(), "1".into()),
            ("firstDataRow".into(), "1".into()),
            ("firstDataCol".into(), "1".into()),
        ]),
        fields: vec![
            PivotField {
                attributes: BTreeMap::from([("showAll".into(), "0".into())]),
                items: Vec::new(),
                sort_measure: None,
                sort_at: Vec::new(),
                date_texts: Default::default(),
            };
            fields
        ],
        row_items: Vec::new(),
        col_items: Vec::new(),
        style: Some(PivotStyle {
            attributes: BTreeMap::from([
                ("name".into(), "PivotStyleLight16".into()),
                ("showRowHeaders".into(), "1".into()),
                ("showColHeaders".into(), "1".into()),
                ("showRowStripes".into(), "0".into()),
                ("showColStripes".into(), "0".into()),
                ("showLastColumn".into(), "1".into()),
            ]),
        }),
        formats: Vec::new(),
        unsupported: Vec::new(),
    }
}

/// `shared` is a cache of the workbook that the new table reads too, in place of one of its own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_create_layout(
    host: &HostState,
    revision: u64,
    records: &PivotRecords,
    destination: PivotPlace<'_>,
    rows: &[u32],
    columns: &[u32],
    values: &[(u32, String)],
    pages: &[u32],
    shared: Option<u32>,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err(fail("The source changed; choose its fields again"));
    }
    if host.loaded().workbook_part().ends_with(".bin") {
        return Err(fail("Save the workbook as XLSX and reopen it before creating a pivot"));
    }
    let before = host.model().definitions().pivots();
    if !before.caches.issues.is_empty() || before.sheets.values().any(|s| !s.issues.is_empty()) {
        return Err(fail(
            "Unread pivot metadata must be resolved before creating another pivot",
        ));
    }
    let (source, (source_sheet, source_range, source_name)) = records.of(host)?;
    let names = source_fields(host, source)?;
    if rows
        .iter()
        .chain(columns)
        .any(|&i| i as usize >= names.len())
        || values.iter().any(|(i, _)| *i as usize >= names.len())
    {
        return Err(fail("Choose fields of the source"));
    }
    let mut unique = std::collections::BTreeSet::new();
    if rows
        .iter()
        .chain(columns)
        .chain(pages)
        .any(|i| !unique.insert(*i))
        || pages.iter().any(|&i| i as usize >= names.len())
    {
        return Err(fail("Choose distinct row, column and filter fields"));
    }
    let mut data_fields: Vec<PivotDataField> = Vec::new();
    for (value, subtotal) in values {
        let operation = operation_caption(subtotal)
            .ok_or_else(|| fail("Choose a supported value aggregation"))?;
        let taken: Vec<String> = data_fields.iter().filter_map(|data| data.name.clone()).collect();
        let caption = free_caption(format!("{operation} of {}", names[*value as usize]), &names, &taken);
        data_fields.push(PivotDataField {
            name: Some(caption.clone()),
            field: *value,
            subtotal: subtotal.clone(),
            extended_show: None,
            attributes: BTreeMap::from([
                ("name".into(), caption),
                ("fld".into(), value.to_string()),
                ("subtotal".into(), subtotal.clone()),
            ]),
        });
    }
    let destination = match destination {
        PivotPlace::Cell(at) => at,
        PivotPlace::At(text) => match host.resolve_reference_text(source.first(), text) {
            calc_fml::reference::TextReference::Area(area) if area.cell_count() == 1 => area.first(),
            _ => {
                return Err(fail(
                    "Enter one destination cell, including its sheet when needed",
                ));
            }
        },
    };
    let added = host.model().sheet_by_id(destination.sheet()).is_none().then_some(destination.sheet());
    if host.loaded().sheet(destination.sheet()).is_some_and(|target| target.is_macro_sheet())
        || host.sheet_edit_refused(destination.sheet())
    {
        return Err(fail("The destination worksheet must be editable"));
    }
    if before.tables().any(|t| overlaps(source, t.area)) {
        return Err(fail("A pivot source cannot read another pivot output"));
    }
    let (mut cache_id, cache_part, records_part) = new_cache_names(host, before)?;
    let part = host
        .loaded()
        .available_part_name("pivotTables/dnaPivot", "xml", &part_names(before));
    let name = (1u32..)
        .map(|i| format!("PivotTable{i}"))
        .find(|name| {
            !before.tables().any(|t| t.name.eq_ignore_ascii_case(name))
                && !host
                    .model()
                    .definitions()
                    .tables()
                    .iter()
                    .any(|t| t.name.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| fail("Pivot table names are exhausted"))?;
    // The number format of a field is the one of its first record.
    let first_format = |column: usize| {
        CellKey::new(source.sheet(), source.first().row() + 1, source.first().column() + column as u32).ok()
            .and_then(|at| host.number_format_id(at)).unwrap_or(0).to_string()
    };
    let cache = PivotCache {
        id: cache_id,
        part: cache_part,
        records_part: Some(records_part),
        record_count: Some(0),
        source_type: "worksheet".into(),
        source_connection_id: None,
        source_sheet,
        source_range,
        source_name,
        source_part: None,
        calculated_items: Vec::new(),
        fields: names
            .iter()
            .enumerate()
            .map(|(column, name)| PivotCacheField {
                name: name.clone(),
                shared_items: Some(0),
                group: None,
                items: Vec::new(),
                unused_items: Vec::new(),
                formula_items: Vec::new(),
                attributes: BTreeMap::from([
                    ("name".into(), name.clone()),
                    ("numFmtId".into(), first_format(column)),
                ]),
            })
            .collect(),
        attributes: BTreeMap::new(),
        unsupported: Vec::new(),
        snapshot: None,
    };
    let cache = match shared.and_then(|id| before.caches.caches.get(&id)) {
        Some(shared) if shared.fields.len() == names.len() => {
            cache_id = shared.id;
            shared.clone()
        }
        Some(_) => return Err(fail("The records have other fields now; refresh the PivotTable first")),
        None => Arc::new(snapshot(host, &cache, source)?),
    };
    let fields = (0..names.len())
        .map(|i| {
            let mut attributes = BTreeMap::from([("showAll".into(), "0".into())]);
            if rows.contains(&(i as u32)) {
                attributes.insert("axis".into(), "axisRow".into());
            }
            if columns.contains(&(i as u32)) {
                attributes.insert("axis".into(), "axisCol".into());
            }
            if pages.contains(&(i as u32)) {
                attributes.insert("axis".into(), "axisPage".into());
            }
            if values.iter().any(|(field, _)| *field as usize == i) {
                attributes.insert("dataField".into(), "1".into());
            }
            PivotField {
                attributes,
                items: Vec::new(),
                sort_measure: None,
                sort_at: Vec::new(),
                date_texts: Default::default(),
            }
        })
        .collect();
    let mut column_fields: Vec<i32> = columns.iter().map(|&i| i as i32).collect();
    if data_fields.len() > 1 {
        column_fields.push(-2);
    }
    let mut table = empty_table(&name, &part, cache_id, below_pages(destination, pages.len() as u32)?, names.len());
    table.row_fields = rows.iter().map(|&i| i as i32).collect();
    table.column_fields = column_fields;
    table.page_fields = pages.iter().map(|&field| PivotPageField { field, selected_item: None }).collect();
    table.data_fields = data_fields;
    table.fields = fields;
    if !pages.is_empty() {
        table.location.insert("rowPageCount".into(), pages.len().to_string());
        table.location.insert("colPageCount".into(), "1".into());
    }
    // Excel refuses a pivot whose first cell lies in another pivot, with this text (measured, ovl-create-onto-pivot).
    if let Some(existing) = before.tables().find(|t| t.area.contains(destination)) {
        let destination_sheet = host
            .model()
            .sheet_by_id(destination.sheet())
            .map(|s| s.name().text().to_string_lossy())
            .unwrap_or_default();
        return Err(format!(
            "We couldn't insert your PivotTable at the selected location in the sheet \"{destination_sheet}\" \
            because there's already a PivotTable \"{}\" there. Make space and try again.",
            existing.name
        ));
    }
    place_values(&mut table);
    crate::pivot_filter::write_date_texts(host, &mut table, &cache);
    let layout = calc_engine::pivot::layout(&table, &cache).map_err(|e| fail(e.detail))?;
    let mut after = (**before).clone();
    after.caches.caches.insert(cache_id, cache);
    after
        .sheets
        .entry(destination.sheet())
        .or_default()
        .tables
        .push(layout.table);
    // Nonblank cells or another pivot in the way: the new pivot takes its one corner cell (measured, ovl-create-onto-nonblank).
    let blocked = preflight_output_collapsing(host, before, &after, source, cache_id, added, &[])?;
    collapse(&mut after, &blocked);
    let mut edits = Vec::new();
    if !pages.is_empty() {
        if !blocked.is_empty() {
            return Err(
                "A report filter on a new pivot without room for its output is not modelled (dc-8wp.15)"
                    .into(),
            );
        }
        let created = after
            .tables()
            .find(|t| t.cache_id == cache_id)
            .ok_or_else(|| fail("The new pivot is unavailable"))?
            .clone();
        let cache = after
            .caches
            .caches
            .get(&cache_id)
            .ok_or_else(|| fail("The new cache is unavailable"))?
            .clone();
        edits.extend(page_block_edits(
            host,
            &after,
            &created,
            &[],
            pages,
            &cache,
            &[],
        )?
        .ok_or("Cells above the new pivot are in the way of its report filters (dc-8wp.15)")?);
    }
    let mut number_formats = layout.number_formats;
    number_formats.retain(|at, _| after.tables().any(|t| t.area.contains(*at)));
    host.loaded()
        .check_pivot_state(&after)
        .map_err(|e| e.to_string())?;
    append_layout_formats(host, before, &after, cache_id, number_formats, &BTreeSet::new(), None, &mut edits)?;
    edits.push(CellEdit::Pivots(Arc::new(after)));
    Ok(edits)
}

/// The PivotTables that `edits` lay out and whose columns then take the width of their texts, by the names of their
/// parts: every update does so, one that changes only the style or refreshes the same records too (Excel
/// 16.0.20625, 25 December 2026, dc-2y7n7). A table without fields keeps the widths, and so does one that only moves.
pub(crate) fn laid_out(host: &HostState, edits: &[CellEdit]) -> Vec<String> {
    let next = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Pivots(next) => Some(next),
        _ => None,
    });
    let Some(next) = next.filter(|_| !edits.iter().any(|edit| matches!(edit, CellEdit::Axis(_)))) else { return Vec::new() };
    let held = host.model().definitions().pivots();
    let written = |area: GridArea| edits.iter().any(|edit| match edit {
        CellEdit::Set { at, .. } => area.contains(*at),
        CellEdit::Clear { area: cleared } => cleared.intersection(area).is_some(),
        _ => false,
    });
    next.tables()
        .filter(|table| crate::pivot_design::on(&table.attributes, "useAutoFormatting", false) && !table.collapsed)
        .filter(|table| !(table.row_fields.is_empty() && table.column_fields.is_empty() && table.data_fields.is_empty()))
        .filter(|table| written(table.area) || held.tables().find(|old| old.part == table.part) != Some(*table))
        .map(|table| table.part.clone())
        .collect()
}

/// The cells of the PivotTables `parts` and of their report filters, whose texts decide the widths of the tables'
/// columns. Other cells of these columns don't count.
pub(crate) fn fitted_cells(host: &HostState, parts: &[String]) -> BTreeMap<SheetId, Vec<CellKey>> {
    let mut cells: BTreeMap<SheetId, Vec<CellKey>> = BTreeMap::new();
    for table in host.model().definitions().pivots().tables().filter(|table| parts.contains(&table.part)) {
        let columns = table.area.first().column()..=table.area.last().column();
        let sheet = table.area.first().sheet();
        if host.sheet_edit_refused(sheet) {
            continue;
        }
        let first = table.area.first();
        let (places, (rows, _)) = table.page_places(table.page_fields.len() as u32);
        let filters = places.into_iter().flat_map(|(row, column)| [0, 1].map(|value| (row, column * 3 + value)))
            .filter_map(|(row, column)| CellKey::new(sheet, (first.row() + row).checked_sub(rows + 1)?, first.column() + column).ok());
        let own = (first.row()..=table.area.last().row())
            .flat_map(|row| columns.clone().map(move |column| CellKey::new(sheet, row, column).expect("in the table's area")));
        cells.entry(sheet).or_default().extend(filters.filter(|at| columns.contains(&at.column())).chain(own));
    }
    cells
}

#[cfg(test)]
mod label_tests {
    use super::*;

    /// The rule of `label_indents` against each PivotTable that Excel saved in the fixture set.
    #[test]
    /// Native-only: reads the workbook files of the fixture set.
    fn dc_2y7n7__row_labels_are_aligned_as_in_each_workbook_excel_saved() {
        let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pivot"))];
        let (mut tables, mut labels) = (0, 0);
        let mut wrong = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "xlsx") {
                    continue;
                }
                let source: Arc<dyn crate::PackageRead> = Arc::new(crate::MemorySource::new(std::fs::read(&path).unwrap()));
                let Ok(book) = crate::HostSession::open(source, &crate::OpenPolicy::default(), crate::HostOptions::default()) else { continue };
                let host = book.host();
                for table in host.model().definitions().pivots().tables() {
                    let expected = aligned_labels(table);
                    let top = table.location.get("firstDataRow").and_then(|size| size.parse::<u32>().ok()).unwrap_or(0);
                    tables += 1;
                    for row in table.area.first().row() + top..=table.area.last().row() {
                        for column in 0..table.location.get("firstDataCol").and_then(|size| size.parse::<u32>().ok()).unwrap_or(0).max(1) {
                            let at = CellKey::new(table.area.sheet(), row, table.area.first().column() + column).unwrap();
                            let alignment = host.styles().cell_formats[host.cell_style(at) as usize].alignment.clone()
                                .filter(|alignment| alignment.horizontal.is_some());
                            let (excel, ours) = (alignment, expected.get(&at).cloned());
                            if excel != ours {
                                let say = |alignment: Option<calc_doc_model::Alignment>| alignment.map(|alignment| alignment.indent.unwrap_or_default());
                                wrong.push(format!("{path:?} {} row {row} column {column}: Excel {:?}, DNA Calc {:?}", table.name, say(excel), say(ours)));
                            }
                            labels += expected.contains_key(&at) as usize;
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} differences\n{}", wrong.len(), wrong.join("\n"));
        assert!(tables > 200 && labels > 1000, "{tables} tables, {labels} labels");
    }
}

/// The fields of a new PivotTable, by their places in the source; none at all makes Excel's empty PivotTable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PivotFields {
    /// The row labels, outermost first.
    pub rows: Vec<u32>,
    /// The column labels, outermost first.
    pub columns: Vec<u32>,
    /// Source field and aggregation token of each value field.
    pub values: Vec<(u32, String)>,
    /// The report filters, top to bottom.
    pub pages: Vec<u32>,
}

/// A PivotTable planned on a worksheet of its own.
#[derive(Clone, Debug)]
pub struct PivotSheet {
    /// The identity the new worksheet gets when the plan is committed.
    pub sheet: SheetId,
    /// Its name.
    pub name: String,
    /// The PivotTable's first cell.
    pub at: CellKey,
    /// What Excel leaves selected: the first cell of a new PivotTable, and the whole of a moved one with its filters.
    pub selected: GridArea,
    /// The batch, the worksheet's insertion first.
    pub edits: Vec<CellEdit>,
}

impl crate::HostSession {
    /// Plan a PivotTable on a new worksheet left of `before`, from A3 on, as "New Worksheet" in Excel's Insert
    /// PivotTable dialog makes it.
    pub fn prepare_pivot_on_new_sheet(&self, records: impl Into<PivotRecords>, before: SheetId, fields: &PivotFields) -> Result<PivotSheet, String> {
        let host = self.host();
        let name = self.next_default_sheet_name();
        let (sheet, insert) = self.prepare_worksheet_insert_at(name.clone(), Some(before)).map_err(|error| error.to_string())?;
        let place = CellKey::new(sheet, 3, 1).map_err(|_| fail("Invalid pivot cell"))?;
        let created = prepare_create_layout(
            host, host.revision().get(), &records.into(), PivotPlace::Cell(place), &fields.rows, &fields.columns, &fields.values, &fields.pages, None,
        )?;
        let at = below_pages(place, fields.pages.len() as u32)?;
        Ok(PivotSheet { sheet, name, at, selected: GridArea::cell(at), edits: std::iter::once(insert).chain(created).collect() })
    }

    /// Plan an empty PivotTable at a cell of the workbook.
    pub fn prepare_pivot_at(&self, records: &PivotRecords, to: CellKey) -> Result<Vec<CellEdit>, String> {
        self.prepare_pivot_on_cache(records, to, None)
    }

    /// The same on a cache that other PivotTables read, when there is one.
    pub(crate) fn prepare_pivot_on_cache(&self, records: &PivotRecords, to: CellKey, shared: Option<u32>) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        prepare_create_layout(host, host.revision().get(), records, PivotPlace::Cell(to), &[], &[], &[], &[], shared)
    }

    /// Plan the PivotTable at `at`, any of its cells, on a new worksheet left of its own, from A3 on as a new one. Formulas that read
    /// it follow, as with Excel's Location on another worksheet.
    pub fn prepare_pivot_move_to_new_sheet(&self, at: CellKey) -> Result<PivotSheet, String> {
        let host = self.host();
        let table = crate::pivot_design::table_with(host, at).ok_or("Choose a cell inside the PivotTable")?;
        let from_sheet = table.area.sheet();
        let name = self.next_default_sheet_name();
        let (sheet, insert) = self.prepare_worksheet_insert_at(name.clone(), Some(from_sheet)).map_err(|error| error.to_string())?;
        let place = CellKey::new(sheet, 3, 1).map_err(|_| fail("Invalid pivot cell"))?;
        let (from, to, corner) = extent_at(table, place)?;
        let mut edits = vec![insert];
        edits.extend(move_table(host, from_sheet, &table.part, corner, &[], Some(sheet))?);
        let moving = match crate::copy::move_coordinates(host, from, to.first()) {
            calc_fml::reference::StructuralEdit::MoveCells { area, to, source_name, .. } => {
                calc_fml::reference::StructuralEdit::MoveCells { area, to, source_name, target_name: name.clone() }
            }
            other => other,
        };
        crate::copy::move_outside_references(host, from, to, &moving, host.model().definitions(), &mut edits)?;
        Ok(PivotSheet { sheet, name, at: corner, selected: to, edits })
    }
}
