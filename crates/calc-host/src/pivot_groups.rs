//! Group and Ungroup in a PivotTable: a field's numbers or dates in ranges, or items chosen by hand under a new one. What
//! they do to the fields, their names and their items is compared with Excel 16.0.20729 (119 workbooks of 25 December
//! 2026, dc-2y7n7).
use crate::pivot::relayout_all;
use crate::pivot_expand::label_place;
use crate::{CellEdit, HostState};
use calc_doc_model::pivot::{
    PivotCache, PivotCacheField, PivotCacheGroup, PivotField, PivotFieldItem, PivotItem, PivotState, PivotTable,
};
use calc_doc_model::pivot_groups::{GroupRange, GroupText, GroupUnit};
use calc_value::{CellKey, GridArea};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const CANNOT: &str = "Cannot group that selection.";
const STEP: &str = "Number must be greater than zero.";
const ORDER: &str = "The end number must be greater than the start number.";
/// What Excel says itself when it cannot group.
pub(crate) const MESSAGES: [&str; 4] = [CANNOT, STEP, ORDER, crate::pivot_calculated::GROUPED];

/// How Group divides a field of numbers or dates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotRanges {
    /// The first number, or a date as a serial number of the workbook's date system. Without one the records decide, now
    /// and at each refresh.
    pub start: Option<f64>,
    pub end: Option<f64>,
    /// The length of a range, or how many days are one range.
    pub step: Option<f64>,
    /// The periods of dates. Without them dates are grouped by month.
    pub periods: Option<Vec<GroupUnit>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PivotGroupEdit {
    /// The field in ranges.
    Ranges(PivotRanges),
    /// The items whose labels are chosen get one item over them.
    Items,
    Ungroup,
}

/// What Group would do from the label of an item: what the Grouping window shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotGrouping {
    /// The field is one of dates.
    pub dates: bool,
    /// The bounds that the records give, as serial numbers of the workbook's date system for dates.
    pub first: f64,
    pub last: f64,
    /// The ranges the field has now, or those Excel proposes.
    pub now: PivotRanges,
}

fn fail(why: &str) -> String {
    format!("{why} (dc-2y7n7)")
}

fn unmodelled<T>(why: &str) -> Result<T, String> {
    Err(fail(why))
}

fn is_own(field: &PivotCacheField) -> bool {
    !matches!(field.attributes.get("databaseField").map(String::as_str), Some("0" | "false"))
}

/// What a number of the workbook's date system lacks to one of the 1900 system.
fn shift(host: &HostState) -> f64 {
    if host.declared_date1904() { 1462. } else { 0. }
}

/// The names that macros know the items of a field of ranges by: the labels as English of the United States writes them,
/// in every region (Excel 16.0.20729 in en-ZA). The items of a field of whole dates are named so too, an empty name standing
/// for one that is no date. `None` for other fields.
pub(crate) fn macro_names(cache: &PivotCache, field: usize) -> Option<Vec<String>> {
    let own = cache.fields.get(field)?;
    if !own.is_grouped() {
        // Dates without a time only: those with one go by their label.
        let whole = |item: &PivotItem| matches!(item, PivotItem::Date(_)).then(|| item.date_serial()).flatten().is_none_or(|serial| serial.fract() == 0.);
        if !own.items.iter().any(|item| matches!(item, PivotItem::Date(_))) || !own.items.iter().all(whole) {
            return None;
        }
        return Some(own.items.iter().map(|item| macro_date(item).unwrap_or_default()).collect());
    }
    let range = own.group.as_ref()?.range()?;
    let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let number = |number: f64| calc_func::general_format(&profile, number);
    let shown = |at: f64, code: &str| {
        calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(at), code).unwrap_or_else(|_| number(at))
    };
    if range.unit == GroupUnit::Range {
        // The first one keeps its name where the label says "(blank)".
        let mut names: Vec<_> = group_items(own).iter().map(|item| match item {
            PivotItem::Text(label) => label.clone(),
            _ => String::new(),
        }).collect();
        *names.first_mut()? = format!("<{}", number(range.start));
        return Some(names);
    }
    let mut names = range.labels(false, &GroupText {
        number: &number,
        date: &|at| shown(at, "m/d/yyyy"),
        day: &|at| shown(at, "d-mmm"),
        month: &|at| shown(at, "mmm"),
    });
    if range.unit == GroupUnit::Hours {
        for (hour, name) in names.iter_mut().skip(1).take(24).enumerate() {
            *name = shown(hour as f64 / 24., "h AM/PM");
        }
    }
    Some(names)
}

/// The same for one value of a field of dates.
fn macro_date(item: &PivotItem) -> Option<String> {
    let PivotItem::Date(_) = item else { return None };
    let serial = item.date_serial().filter(|serial| serial.fract() == 0.)?;
    let profile = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(serial), "m/d/yyyy").ok()
}

fn labels(host: &HostState, range: &GroupRange, whole: bool) -> Vec<String> {
    let fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let profile = host.entry_environment().profile.unwrap_or(fallback);
    let number = |number: f64| calc_func::general_format(&profile, number);
    let shown = |at: f64, code: &str| {
        calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(at), code).unwrap_or_else(|_| number(at))
    };
    // A region that writes a day with two digits does so here as well.
    let day = if profile.short_date_pattern.contains("dd") { "dd-mmm" } else { "d-mmm" };
    let short = host.builtin_formats.get(&calc_engine::pivot::SHORT_DATE).map(String::as_str)
        .or_else(|| calc_doc_model::builtin_number_format(calc_engine::pivot::SHORT_DATE)).unwrap_or("yyyy-mm-dd");
    range.labels(whole, &GroupText {
        number: &number,
        date: &|at| shown(at, short),
        day: &|at| shown(at, day),
        month: &|at| shown(at, "mmm"),
    })
}

/// The values of a source field in the records, as numbers of the 1900 date system for dates; `None` when one is neither
/// a number nor a date. A blank is no value.
fn values(cache: &PivotCache, field: usize, shift: f64) -> Option<Vec<f64>> {
    let source = cache.fields.get(field)?;
    let items: Vec<&PivotItem> = match &cache.snapshot {
        Some(snapshot) => snapshot.records.iter().map(|record| match record.get(field)? {
            PivotItem::Index(item) => source.items.get(*item as usize),
            item => Some(item),
        }).collect::<Option<_>>()?,
        None => (0..).zip(&source.items).filter(|(item, _)| !source.unused_items.contains(item)).map(|(_, item)| item).collect(),
    };
    items.into_iter().filter(|item| !matches!(item, PivotItem::Missing)).map(|item| match item {
        PivotItem::Number(number) => Some(number.parse::<f64>().ok()? + shift),
        PivotItem::Date(_) => item.date_serial(),
        _ => None,
    }).collect()
}

/// The lowest and the highest of the values. Whole days end where the day after the last one begins.
fn bounds(values: &[f64], unit: GroupUnit) -> Option<(f64, f64)> {
    let low = values.iter().copied().reduce(f64::min)?;
    let high = values.iter().copied().reduce(f64::max)?;
    Some((low, if unit != GroupUnit::Range && high.fract() == 0. { high + 1. } else { high }))
}

fn group_items(field: &PivotCacheField) -> &[PivotItem] {
    field.group.as_ref().and_then(|group| group.numeric_items.as_deref()).unwrap_or(&field.items)
}

/// Brings every group of the cache in line with its records: which group each item belongs to, and the group's number in
/// each record. With `refresh`, bounds that the records decide are read anew, and an item that the source has only now
/// stands beside the groups made by hand.
pub(crate) fn settle(host: &HostState, cache: &mut PivotCache, refresh: bool) -> Result<(), String> {
    if cache.fields.iter().all(|field| field.group.is_none()) {
        return Ok(());
    }
    for at in 0..cache.fields.len() {
        let Some(group) = cache.fields[at].group.clone() else { continue };
        let Some(base) = group.base().filter(|&base| base < cache.fields.len()) else { continue };
        if let Some(mut members) = group.discrete {
            for item in cache.fields[base].items.get(members.len()..).unwrap_or_default().to_vec() {
                members.push(cache.fields[at].items.len() as u32);
                cache.fields[at].items.push(item);
            }
            if let Some(group) = &mut cache.fields[at].group {
                group.discrete = Some(members);
            }
            continue;
        }
        let Some(was) = group.range() else { continue };
        let mut range = was;
        let numbers = range.unit == GroupUnit::Range;
        let shift = if numbers { 0. } else { shift(host) };
        let found = values(cache, base, shift).ok_or(CANNOT)?;
        if refresh && let Some((low, high)) = bounds(&found, range.unit) {
            if range.auto_start {
                range.start = low;
            }
            if range.auto_end {
                range.end = high;
            }
            range.end = range.end.max(range.start);
        }
        if !range.is_valid() {
            return unmodelled("The values give more ranges than a PivotTable's field can hold");
        }
        let known = if at == base { group_mut(cache, at)?.numeric_items.as_ref() } else { Some(&cache.fields[at].items).filter(|items| !items.is_empty()) };
        // The first number with a fraction gives ranges of whole numbers other labels, and the last one gives them back.
        if range != was || refresh && numbers || known.is_none() {
            let mut labels = labels(host, &range, found.iter().all(|value| value.fract() == 0.));
            // Records without a number stand before the ranges.
            if numbers && cache.fields[base].items.contains(&PivotItem::Missing) {
                labels[0] = "(blank)".into();
            }
            let labels = labels.into_iter().map(PivotItem::Text).collect();
            if at == base {
                group_mut(cache, at)?.numeric_items = Some(labels);
            } else {
                cache.fields[at].items = labels;
            }
            group_mut(cache, at)?.range = Some(range.attributes());
        }
        let count = group_items(&cache.fields[at]).len();
        let places = range.places(&cache.fields[base].items, count, shift).ok_or(CANNOT)?;
        group_mut(cache, at)?.places = places;
    }
    fill_records(cache)
}

fn group_mut(cache: &mut PivotCache, at: usize) -> Result<&mut PivotCacheGroup, String> {
    cache.fields[at].group.as_mut().ok_or_else(|| fail("A grouped field lost its group"))
}

/// Gives each record the item it has in every field that is not one of the source.
pub(crate) fn fill_records(cache: &mut PivotCache) -> Result<(), String> {
    let source = cache.fields.iter().take_while(|field| is_own(field)).count();
    let Some(snapshot) = &mut cache.snapshot else { return Ok(()) };
    let fields = &cache.fields;
    for record in &mut Arc::make_mut(snapshot).records {
        record.truncate(source);
        for field in &fields[source..] {
            let item = match &field.group {
                None => PivotItem::Missing,
                Some(group) => {
                    let base = group.base().filter(|&base| base < source).ok_or_else(|| fail("Invalid grouped source field"))?;
                    let place = match &record[base] {
                        PivotItem::Index(item) => Some(*item as usize),
                        own => fields[base].items.iter().position(|item| item == own),
                    };
                    let member = place.and_then(|place| group.members()?.get(place).copied());
                    PivotItem::Index(member.ok_or_else(|| fail("A value of the source has no group"))?)
                }
            };
            record.push(item);
        }
    }
    Ok(())
}

fn data_item(index: usize) -> PivotFieldItem {
    PivotFieldItem { index: Some(index as u32), kind: "data".into(), hidden: false, missing: false, calculated: false, collapsed: false, caption: None }
}

/// Takes a table's lists of ranges along when a refresh changed them. A range that is still there keeps its place, and the
/// new ones follow in their own order.
pub(crate) fn follow(before: &PivotCache, after: &PivotCache, table: &mut PivotTable) {
    for (at, field) in table.fields.iter_mut().enumerate() {
        let (Some(was), Some(now)) = (before.fields.get(at), after.fields.get(at)) else { continue };
        if now.group.as_ref().is_none_or(|group| group.range.is_none()) || group_items(was) == group_items(now) || field.items.is_empty() {
            continue;
        }
        // As many ranges as before keep their places, whatever they are called now.
        let same = group_items(was).len() == group_items(now).len();
        let place = |old: u32| {
            if same {
                return Some(old as usize);
            }
            let label = group_items(was).get(old as usize)?;
            group_items(now).iter().position(|item| item == label)
        };
        let chosen = table.page_fields.iter().find(|page| page.field as usize == at).and_then(|page| page.selected_item)
            .and_then(|chosen| field.items.get(chosen as usize)?.index).and_then(place);
        let (data, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut field.items).into_iter().partition(|item| item.kind == "data");
        let mut kept: Vec<PivotFieldItem> = data.into_iter().filter_map(|item| {
            let place = place(item.index?)?;
            Some(PivotFieldItem { index: Some(place as u32), ..item })
        }).collect();
        let old: BTreeSet<_> = kept.iter().filter_map(|item| item.index).collect();
        kept.extend((0..group_items(now).len()).filter(|index| !old.contains(&(*index as u32))).map(data_item));
        for page in table.page_fields.iter_mut().filter(|page| page.field as usize == at) {
            page.selected_item = chosen.and_then(|chosen| kept.iter().position(|item| item.index == Some(chosen as u32))).map(|at| at as u32);
        }
        field.items = kept.into_iter().chain(rest).collect();
    }
}

/// The tables that read the cache `cache`.
pub(crate) fn tables(state: &mut PivotState, cache: u32) -> impl Iterator<Item = &mut PivotTable> {
    state.sheets.values_mut().flat_map(|sheet| &mut sheet.tables).filter(move |table| table.cache_id == cache)
}

/// Takes grouped fields out of the cache and its tables. The fields after them get lower numbers.
pub(crate) fn drop_fields(state: &mut PivotState, cache: &mut PivotCache, gone: &BTreeSet<usize>) {
    if gone.is_empty() {
        return;
    }
    let mut next = 0..;
    let map: Vec<Option<usize>> = (0..cache.fields.len()).map(|field| if gone.contains(&field) { None } else { next.next() }).collect();
    let to = |field: usize| map.get(field).copied().flatten();
    let kept = |at: &mut usize| {
        let own = *at;
        *at += 1;
        Some(map[own].is_some())
    };
    let mut fields = std::mem::take(&mut cache.fields).into_iter();
    cache.fields = map.iter().zip(&mut fields).filter(|(to, _)| to.is_some()).map(|(_, field)| field).collect();
    let renumber = |attributes: &mut BTreeMap<String, String>, name: &str| -> bool {
        let Some(old) = attributes.get(name).and_then(|field| field.parse::<usize>().ok()) else { return true };
        match to(old) {
            Some(field) => { attributes.insert(name.into(), field.to_string()); true }
            None if old < map.len() => { attributes.remove(name); false }
            None => true,
        }
    };
    for field in &mut cache.fields {
        if let Some(group) = &mut field.group {
            renumber(&mut group.attributes, "par");
            if group.attributes.is_empty() {
                field.group = None;
            }
        }
    }
    for table in tables(state, cache.id) {
        let mut at = 0;
        table.fields.retain(|_| kept(&mut at).unwrap_or(true));
        let axis = |fields: &mut Vec<i32>| {
            *fields = fields.iter().filter_map(|&field| if field < 0 { Some(field) } else { to(field as usize).map(|field| field as i32) }).collect();
        };
        axis(&mut table.row_fields);
        axis(&mut table.column_fields);
        table.page_fields.retain_mut(|page| to(page.field as usize).map(|field| page.field = field as u32).is_some());
        table.filters.retain_mut(|filter| to(filter.field as usize).map(|field| filter.field = field as u32).is_some());
        let stays: Vec<bool> = table.data_fields.iter().map(|data| to(data.field as usize).is_some()).collect();
        if stays.contains(&false) {
            crate::pivot::follow_values(table, |measure| {
                let measure = measure as usize;
                stays.get(measure)?.then(|| stays[..measure].iter().filter(|stays| **stays).count() as u32)
            });
        }
        table.data_fields.retain_mut(|data| {
            let Some(field) = to(data.field as usize) else { return false };
            data.field = field as u32;
            data.attributes.insert("fld".into(), field.to_string());
            if !renumber(&mut data.attributes, "baseField") {
                // Without its field the value is shown as it is.
                data.attributes.remove("showDataAs");
                data.extended_show = None;
                data.attributes.insert("baseField".into(), "0".into());
                data.attributes.insert("baseItem".into(), "0".into());
            }
            true
        });
        table.formats.retain_mut(|format| format.area.as_mut().is_none_or(|area| {
            renumber(&mut area.attributes, "field") && area.references.iter_mut().all(|reference| renumber(&mut reference.attributes, "field"))
        }));
        for field in &mut table.fields {
            if field.sort_at.iter().any(|(other, _)| to(*other as usize).is_none()) {
                (field.sort_measure, field.sort_at) = (None, Vec::new());
                field.attributes.remove("sortType");
            }
            for (other, _) in &mut field.sort_at {
                *other = to(*other as usize).unwrap_or_default() as u32;
            }
        }
        if table.data_fields.len() < 2 {
            table.row_fields.retain(|&field| field != -2);
            table.column_fields.retain(|&field| field != -2);
        }
    }
}

/// Adds a grouped field over `base` and gives its number.
fn add_field(state: &mut PivotState, cache: &mut PivotCache, name: String, like: usize, group: PivotCacheGroup, items: Vec<PivotItem>) -> usize {
    let at = cache.fields.len();
    cache.fields.push(PivotCacheField {
        shared_items: None,
        group: Some(group),
        items,
        unused_items: Vec::new(),
        formula_items: Vec::new(),
        attributes: BTreeMap::from([("name".into(), name.clone()), ("numFmtId".into(), "0".into()), ("databaseField".into(), "0".into())]),
        name,
    });
    let form = ["compact", "outline", "showAll", "subtotalTop", "insertBlankRow", "defaultSubtotal", "includeNewItemsInFilter"];
    for table in tables(state, cache.id) {
        let attributes = table.fields[like].attributes.iter().filter(|(name, _)| form.contains(&name.as_str())).map(|(name, value)| (name.clone(), value.clone())).collect();
        table.fields.push(PivotField { attributes, ..PivotField::default() });
    }
    at
}

/// The items of a field in their own order, and the automatic subtotal.
fn listed(count: usize) -> Vec<PivotFieldItem> {
    (0..count).map(data_item).chain([PivotFieldItem { index: None, kind: "default".into(), ..data_item(0) }]).collect()
}

pub(crate) fn mark_axes(table: &mut PivotTable) {
    for field in &mut table.fields {
        field.attributes.remove("axis");
    }
    let page: Vec<_> = table.page_fields.iter().map(|page| page.field as i32).collect();
    for (fields, name) in [(&table.row_fields, "axisRow"), (&table.column_fields, "axisCol"), (&page, "axisPage")] {
        for &field in fields.iter().filter(|field| **field >= 0) {
            table.fields[field as usize].attributes.insert("axis".into(), name.into());
        }
    }
    // Which axis holds Values and at which place is written with the layout.
    crate::pivot::place_values(table);
}

/// The grouped fields of dates over the source field `base`, from the finest.
fn period_fields(cache: &PivotCache, base: usize) -> Vec<(GroupUnit, usize)> {
    cache.fields.iter().enumerate().filter(|(at, _)| *at != base).filter_map(|(at, field)| {
        let group = field.group.as_ref().filter(|group| group.base() == Some(base))?;
        Some((group.range()?.unit, at))
    }).collect()
}

/// The field whose values the groups of `field` divide.
fn root(cache: &PivotCache, field: usize) -> usize {
    cache.fields[field].group.as_ref().and_then(PivotCacheGroup::base).unwrap_or(field)
}

/// Whether the values of a field are dates.
fn is_dated(host: &HostState, cache: &PivotCache, table: &PivotTable, base: usize) -> bool {
    let own = &cache.fields[base];
    if own.items.iter().any(|item| matches!(item, PivotItem::Date(_))) || cache.snapshot.iter().flat_map(|found| &found.records).any(|record| matches!(record.get(base), Some(PivotItem::Date(_)))) {
        return true;
    }
    // A workbook of the 1904 system keeps its dates as numbers.
    host.declared_date1904() && crate::pivot::source_area(host, cache, table.area.first()).is_ok_and(|area| {
        CellKey::new(area.sheet(), area.first().row() + 1, area.first().column() + base as u32).is_ok_and(|at| crate::pivot::has_date_format(host, at))
    })
}

/// The length of a range that Excel proposes: the power of ten at or below a third of the span, and 0.1 for one value alone
/// (45 columns of numbers in Excel 16.0.20729, dc-2y7n7).
fn usual_step(low: f64, high: f64) -> f64 {
    let span = high - low;
    if span > 0. { crate::chart::power_of_ten(libm::log10(span / 3.).floor() as i32) } else { 0.1 }
}

/// What the ranges of a field are asked to be, with what the records say where nothing is asked.
fn asked_ranges(cache: &PivotCache, base: usize, dates: bool, shift: f64, asked: &PivotRanges) -> Result<Vec<GroupRange>, String> {
    let values = values(cache, base, if dates { shift } else { 0. }).ok_or(CANNOT)?;
    let unit = if dates { GroupUnit::Days } else { GroupUnit::Range };
    let (low, high) = bounds(&values, unit).ok_or(CANNOT)?;
    let shift = if dates { shift } else { 0. };
    let (start, end) = (asked.start.map_or(low, |start| start + shift), asked.end.map_or(high, |end| end + shift));
    if asked.step.is_some_and(|step| step <= 0. || !step.is_finite()) {
        return Err(STEP.into());
    }
    if start > end || start == end && (asked.start.is_some() || asked.end.is_some()) {
        return Err(ORDER.into());
    }
    let range = |unit, step| GroupRange { unit, start, end, step, auto_start: asked.start.is_none(), auto_end: asked.end.is_none() };
    let found = if dates {
        let mut periods = asked.periods.clone().unwrap_or_else(|| vec![GroupUnit::Months]);
        periods.sort();
        periods.dedup();
        if periods.is_empty() || periods.contains(&GroupUnit::Range) {
            return Err(fail("Choose at least one period to group the dates by"));
        }
        // Only days alone are counted.
        let step = if periods[..] == [GroupUnit::Days] { asked.step.unwrap_or(1.) } else { 1. };
        periods.into_iter().map(|unit| range(unit, step)).collect()
    } else {
        vec![range(GroupUnit::Range, asked.step.unwrap_or_else(|| usual_step(start, end)))]
    };
    if found.iter().any(|range: &GroupRange| !range.is_valid()) {
        return unmodelled("These bounds give more ranges than a PivotTable's field can hold");
    }
    Ok(found)
}

fn put_ranges(
    host: &HostState,
    state: &mut PivotState,
    cache: &mut PivotCache,
    part: &str,
    base: usize,
    ranges: &[GroupRange],
) -> Result<Vec<usize>, String> {
    let of_base = BTreeMap::from([("base".to_owned(), base.to_string())]);
    let grouped = |range: &GroupRange| PivotCacheGroup { attributes: of_base.clone(), range: Some(range.attributes()), discrete: None, numeric_items: None, places: Vec::new() };
    if let [range] = ranges && range.unit == GroupUnit::Range {
        cache.fields[base].group = Some(grouped(range));
        settle(host, cache, false)?;
        let count = group_items(&cache.fields[base]).len();
        for table in tables(state, cache.id) {
            if !table.fields[base].items.is_empty() {
                table.fields[base].items = listed(count);
            }
        }
        return Ok(vec![base]);
    }
    let old = period_fields(cache, base);
    // What a table shows of a period stays when the dates are grouped by it again.
    let mut looks: Vec<BTreeMap<GroupUnit, PivotField>> = Vec::new();
    // Where the first period or the dates themselves stand on each axis.
    let mut places: Vec<[Option<usize>; 2]> = Vec::new();
    for table in tables(state, cache.id) {
        looks.push(old.iter().map(|&(unit, at)| (unit, table.fields[at].clone())).collect());
        let own = table.part == part;
        let place = |axis: &[i32]| {
            let periods = axis.iter().position(|field| old.iter().any(|(_, at)| *at as i32 == *field));
            let dates = axis.iter().position(|field| *field == base as i32);
            if own { [periods, dates].into_iter().flatten().min() } else { periods.or(dates) }
        };
        places.push([place(&table.row_fields), place(&table.column_fields)]);
    }
    drop_fields(state, cache, &old.iter().map(|(_, at)| *at).collect());
    let mut added = Vec::new();
    for range in ranges {
        let title = format!("{}{}", range.unit.name()[..1].to_uppercase(), &range.unit.name()[1..]);
        let name = free_name(cache, &format!("{title} ({})", cache.fields[base].name));
        added.push(add_field(state, cache, name, base, grouped(range), Vec::new()));
    }
    if cache.fields[base].group.as_ref().is_some_and(|group| group.range.is_some()) {
        tables(state, cache.id).for_each(|table| table.fields[base].items.clear());
    }
    let coarsest = *added.last().ok_or(CANNOT)?;
    cache.fields[base].group = Some(PivotCacheGroup {
        attributes: BTreeMap::from([("par".into(), coarsest.to_string())]), range: None, discrete: None, numeric_items: None, places: Vec::new(),
    });
    settle(host, cache, false)?;
    for ((table, looks), places) in tables(state, cache.id).zip(looks).zip(places) {
        for (range, &at) in ranges.iter().zip(&added) {
            let count = cache.fields[at].items.len();
            match looks.get(&range.unit) {
                Some(look) if look.items.iter().filter(|item| item.kind == "data").count() == count => table.fields[at] = look.clone(),
                _ => table.fields[at].items = listed(count),
            }
        }
        let own = table.part == part;
        // Rows before columns; the fields do not stand on both.
        let on = places.iter().position(Option::is_some);
        for (axis, fields) in [&mut table.row_fields, &mut table.column_fields].into_iter().enumerate() {
            let Some(place) = places[axis].filter(|_| on == Some(axis)) else { continue };
            // What stood before the place is still there: only periods and the dates went.
            let place = place.min(fields.len());
            fields.splice(place..place, added.iter().rev().map(|&at| at as i32));
        }
        if own {
            table.row_fields.retain(|&field| field != base as i32);
            table.column_fields.retain(|&field| field != base as i32);
            // Every date shows again (after-hidden-date of Excel's answers).
            for item in &mut table.fields[base].items {
                item.hidden = false;
            }
        }
        mark_axes(table);
    }
    Ok(added)
}

/// `name`, or with the first number after it that makes it the only one in the cache.
fn free_name(cache: &PivotCache, name: &str) -> String {
    let taken = |name: &str| cache.fields.iter().any(|field| crate::pivot::text_equal(&field.name, name));
    if !taken(name) {
        return name.to_owned();
    }
    (2..).map(|number| format!("{name}{number}")).find(|name| !taken(name)).unwrap_or_default()
}

/// The fields that group items by hand over `base`, with the base itself, each under the one that groups it.
fn levels(cache: &PivotCache, base: usize) -> Vec<usize> {
    let mut found = vec![base];
    while let Some(parent) = found.last().and_then(|&at| cache.fields[at].group.as_ref()?.parent()).filter(|parent| !found.contains(parent)) {
        found.push(parent);
    }
    found
}

/// The item of `field` that each item of its base belongs to.
fn members(cache: &PivotCache, field: usize) -> Vec<u32> {
    match cache.fields[field].group.as_ref().and_then(|group| group.discrete.clone()) {
        Some(members) => members,
        None => (0..cache.fields[field].items.len() as u32).collect(),
    }
}

/// The items of the field under `field`, for each of its own.
fn under(cache: &PivotCache, child: usize, field: usize) -> BTreeMap<u32, BTreeSet<u32>> {
    let mut found = BTreeMap::<u32, BTreeSet<u32>>::new();
    for (below, above) in members(cache, child).into_iter().zip(members(cache, field)) {
        found.entry(above).or_default().insert(below);
    }
    found
}

/// Whether an item of a field grouped by hand is a group, and not an item that stands for itself.
fn is_group(cache: &PivotCache, child: usize, field: usize, item: u32, below: &BTreeSet<u32>) -> bool {
    below.len() != 1 || below.first().and_then(|below| cache.fields[child].items.get(*below as usize)) != cache.fields[field].items.get(item as usize)
}

/// Gives the field `field`, which groups `child`, these items; each is a set of items of `child` with its label. Its tables
/// list them in the order of the first item under each.
fn put_items(state: &mut PivotState, cache: &mut PivotCache, child: usize, field: usize, groups: Vec<(PivotItem, BTreeSet<u32>)>) -> Result<(), String> {
    let old = under(cache, child, field);
    let was: BTreeMap<BTreeSet<u32>, u32> = old.into_iter().map(|(item, below)| (below, item)).collect();
    let place: BTreeMap<u32, u32> = (0..).zip(&groups).flat_map(|(at, (_, below))| below.iter().map(move |below| (*below, at))).collect();
    let mapped = members(cache, child).iter().map(|below| place.get(below).copied()).collect::<Option<Vec<_>>>().ok_or(CANNOT)?;
    group_mut(cache, field)?.discrete = Some(mapped);
    cache.fields[field].items = groups.iter().map(|(label, _)| label.clone()).collect();
    for table in tables(state, cache.id) {
        let own = std::mem::take(&mut table.fields[field].items);
        let below: Vec<PivotFieldItem> = table.fields[child].items.iter().filter(|item| item.kind == "data").cloned().collect();
        if below.is_empty() && own.is_empty() {
            continue;
        }
        let first = |items: &BTreeSet<u32>| below.iter().position(|item| item.index.is_some_and(|index| items.contains(&index))).unwrap_or(usize::MAX);
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|&at| (first(&groups[at].1), at));
        let mut items: Vec<PivotFieldItem> = order.into_iter().map(|at| {
            let items = &groups[at].1;
            // The item keeps its caption and what is folded under it.
            let kept = was.get(items).and_then(|old| own.iter().find(|item| item.index == Some(*old)));
            let single = below.iter().find(|item| items.len() == 1 && item.index == items.first().copied());
            let mut item = kept.cloned().unwrap_or_else(|| PivotFieldItem { caption: single.filter(|_| cache.fields[child].items.get(*items.first().unwrap_or(&0) as usize) == Some(&groups[at].0)).and_then(|item| item.caption.clone()), ..data_item(at) });
            item.index = Some(at as u32);
            let mut under = below.iter().filter(|item| item.index.is_some_and(|index| items.contains(&index))).peekable();
            item.hidden = under.peek().is_some() && under.all(|item| item.hidden);
            item
        }).collect();
        items.push(PivotFieldItem { index: None, kind: "default".into(), ..data_item(0) });
        table.fields[field].items = items;
    }
    fill_records(cache)
}

fn group_by_hand(state: &mut PivotState, cache: &mut PivotCache, field: usize, chosen: &BTreeSet<u32>) -> Result<(), String> {
    let base = root(cache, field);
    if cache.fields[field].group.as_ref().is_some_and(|group| group.range.is_some())
        || cache.fields[base].group.as_ref().is_some_and(|group| group.range.is_some()) || !period_fields(cache, base).is_empty()
    {
        return unmodelled("Grouping chosen ranges or periods once more is not modelled");
    }
    if chosen.len() < 2 {
        return Err(CANNOT.into());
    }
    let taken = |name: &str| levels(cache, base).into_iter().any(|at| cache.fields[at].items.iter().any(|item| matches!(item, PivotItem::Text(text) if crate::pivot::text_equal(text, name))));
    let label = PivotItem::Text((1..).map(|number| format!("Group{number}")).find(|name| !taken(name)).unwrap_or_default());
    let parent = cache.fields[field].group.as_ref().and_then(PivotCacheGroup::parent);
    let mut groups: Vec<(PivotItem, BTreeSet<u32>)> = match parent {
        Some(parent) => {
            let below = under(cache, field, parent);
            (0..).zip(&cache.fields[parent].items).filter_map(|(at, label)| Some((label.clone(), below.get(&at)?.difference(chosen).copied().collect()))).collect()
        }
        None => (0..).zip(&cache.fields[field].items).filter(|(at, _)| !chosen.contains(at)).map(|(at, label)| (label.clone(), BTreeSet::from([at]))).collect(),
    };
    groups.retain(|(_, below)| !below.is_empty());
    groups.push((label, chosen.clone()));
    let parent = match parent {
        Some(parent) => parent,
        None => {
            let name = (2..).map(|number| format!("{}{number}", cache.fields[base].name))
                .find(|name| !cache.fields.iter().any(|field| crate::pivot::text_equal(&field.name, name))).unwrap_or_default();
            // Until the items are put, each stands for itself.
            let group = PivotCacheGroup {
                attributes: BTreeMap::from([("base".into(), base.to_string())]), range: None, discrete: Some(members(cache, field)), numeric_items: None, places: Vec::new(),
            };
            let items = cache.fields[field].items.clone();
            let parent = add_field(state, cache, name, field, group, items);
            cache.fields[field].group.get_or_insert_with(|| PivotCacheGroup { attributes: BTreeMap::new(), range: None, discrete: None, numeric_items: None, places: Vec::new() })
                .attributes.insert("par".into(), parent.to_string());
            for table in tables(state, cache.id) {
                for axis in [&mut table.row_fields, &mut table.column_fields] {
                    if let Some(place) = axis.iter().position(|&placed| placed == field as i32) {
                        axis.insert(place, parent as i32);
                    }
                }
                mark_axes(table);
            }
            parent
        }
    };
    put_items(state, cache, field, parent, groups)
}

fn ungroup(state: &mut PivotState, cache: &mut PivotCache, part: &str, field: usize, chosen: &BTreeSet<u32>) -> Result<(), String> {
    let base = root(cache, field);
    let periods = period_fields(cache, base);
    if periods.is_empty() && cache.fields[field].group.as_ref().is_some_and(|group| group.discrete.is_some()) {
        let child = levels(cache, base).windows(2).find(|pair| pair[1] == field).map(|pair| pair[0]).ok_or(CANNOT)?;
        let below = under(cache, child, field);
        let groups = |item: u32| below.get(&item).is_some_and(|below| is_group(cache, child, field, item, below));
        let open: BTreeSet<u32> = chosen.iter().copied().filter(|&item| groups(item)).collect();
        if open.is_empty() {
            return Err(CANNOT.into());
        }
        if (0..cache.fields[field].items.len() as u32).all(|item| open.contains(&item) || !groups(item)) {
            let parent = cache.fields[field].group.as_ref().and_then(PivotCacheGroup::parent);
            let group = group_mut(cache, child)?;
            match parent {
                Some(parent) => group.attributes.insert("par".into(), parent.to_string()),
                None => group.attributes.remove("par"),
            };
            if group.attributes.is_empty() {
                cache.fields[child].group = None;
            }
            drop_fields(state, cache, &BTreeSet::from([field]));
            tables(state, cache.id).for_each(mark_axes);
            return fill_records(cache);
        }
        let mut now: Vec<(PivotItem, BTreeSet<u32>)> = (0..).zip(&cache.fields[field].items).filter(|(item, _)| !open.contains(item))
            .filter_map(|(item, label)| Some((label.clone(), below.get(&item)?.clone()))).collect();
        for item in open.iter().filter_map(|item| below.get(item)).flatten() {
            now.push((cache.fields[child].items.get(*item as usize).cloned().ok_or(CANNOT)?, BTreeSet::from([*item])));
        }
        return put_items(state, cache, child, field, now);
    }
    if !cache.fields[base].group.as_ref().is_some_and(|group| group.range.is_some()) && periods.is_empty() {
        return Err(CANNOT.into());
    }
    let own_ranges = cache.fields[base].group.as_ref().is_some_and(|group| group.range.is_some());
    let mut places = Vec::new();
    for table in tables(state, cache.id) {
        let of = |axis: &[i32]| axis.iter().position(|field| periods.iter().any(|(_, at)| *at as i32 == *field));
        let clicked = |axis: &[i32]| axis.iter().position(|placed| *placed == field as i32).filter(|_| table.part == part);
        places.push([clicked(&table.row_fields).or(of(&table.row_fields)), clicked(&table.column_fields).or(of(&table.column_fields))]);
    }
    // How many of the periods stand before a place goes off it.
    for (table, places) in tables(state, cache.id).zip(&mut places) {
        for (axis, place) in [&table.row_fields, &table.column_fields].into_iter().zip(places) {
            if let Some(place) = place {
                *place -= axis[..*place].iter().filter(|field| periods.iter().any(|(_, at)| *at as i32 == **field)).count();
            }
        }
    }
    drop_fields(state, cache, &periods.iter().map(|(_, at)| *at).collect());
    cache.fields[base].group = None;
    for (table, places) in tables(state, cache.id).zip(places) {
        if own_ranges {
            // The items stand in ascending order again.
            table.fields[base].items.clear();
        }
        let placed = table.row_fields.contains(&(base as i32)) || table.column_fields.contains(&(base as i32)) || table.page_fields.iter().any(|page| page.field as usize == base);
        if !placed {
            // From the axis that was clicked, or else the rows first.
            let own = table.part == part;
            let on = if own && places[1].is_some() && places[0].is_none() { 1 } else { usize::from(places[0].is_none()) };
            if let Some(place) = places[on] {
                [&mut table.row_fields, &mut table.column_fields][on].insert(place, base as i32);
            }
        }
        mark_axes(table);
    }
    fill_records(cache)
}

fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at) && !table.collapsed)
}

/// The field whose column of row labels `at` is in, also on a line that shows nothing there. A grand total has none.
fn row_field(table: &PivotTable, at: CellKey) -> Option<usize> {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let row = (at.row() - table.area.first().row()).checked_sub(number("firstDataRow")?)?;
    let column = at.column() - table.area.first().column();
    if column >= number("firstDataCol")? || matches!(table.row_items.get(row as usize)?.kind.as_str(), "grand" | "blank") {
        return None;
    }
    let level = crate::pivot_cell::row_label_columns(table).iter().rposition(|place| *place == column)?;
    usize::try_from(*table.row_fields.get(level)?).ok()
}

/// Whether a cell belongs to a field's items, and is not a heading, a grand total or a value.
pub(crate) fn is_item_cell(host: &HostState, at: CellKey) -> bool {
    table_at(host, at).is_some_and(|table| label_place(table, at).is_some() || row_field(table, at).is_some())
}

/// The field whose labels are chosen and its chosen items, by their numbers in the cache. Every cell must belong to an
/// item, all of one field; a line that shows nothing under its item adds nothing.
fn chosen_items(table: &PivotTable, areas: &[GridArea]) -> Result<(usize, BTreeSet<u32>), String> {
    let mut field = None;
    let mut found = BTreeSet::new();
    for area in areas {
        if area.cell_count() > 1_000_000 {
            return Err(CANNOT.into());
        }
        for row in area.first().row()..=area.last().row() {
            for column in area.first().column()..=area.last().column() {
                let at = CellKey::new(area.sheet(), row, column).map_err(|_| CANNOT)?;
                let label = label_place(table, at);
                let own = label.as_ref().map(|label| label.field).or_else(|| row_field(table, at)).ok_or(CANNOT)?;
                if *field.get_or_insert(own) != own {
                    return Err(CANNOT.into());
                }
                found.extend(label.and_then(|label| table.fields[own].items[label.position].index));
            }
        }
    }
    Ok((field.ok_or(CANNOT)?, found))
}

/// Changes the groups of the field whose labels are chosen.
pub fn prepare_pivot_group(host: &HostState, areas: &[GridArea], edit: &PivotGroupEdit) -> Result<Vec<CellEdit>, String> {
    let at = areas.first().ok_or(CANNOT)?.first();
    let table = table_at(host, at).ok_or("Select a cell of a PivotTable first")?;
    let (field, chosen) = chosen_items(table, areas)?;
    // Ranges and Ungroup need no item, only the field.
    if chosen.is_empty() && *edit == PivotGroupEdit::Items {
        return Err(CANNOT.into());
    }
    group_field(host, table, field, &chosen, edit)
}

pub(crate) fn group_field(host: &HostState, table: &PivotTable, field: usize, chosen: &BTreeSet<u32>, edit: &PivotGroupEdit) -> Result<Vec<CellEdit>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let pivots = host.model().definitions().pivots();
    let saved = pivots.caches.caches.get(&table.cache_id).ok_or_else(|| fail("The source cache is unavailable"))?;
    let base = root(saved, field);
    relayout_all(host, pivots, table, Some(base), |state, cache| match edit {
        PivotGroupEdit::Ranges(asked) => {
            if !cache.calculated_items.is_empty() {
                return Err(crate::pivot_calculated::GROUPED.into());
            }
            if levels(cache, base).len() > 1 && period_fields(cache, base).is_empty() {
                // Excel 16.0.20729 refuses it on the group, its items and the others.
                return Err(CANNOT.into());
            }
            let ranges = asked_ranges(cache, base, is_dated(host, cache, table, base), shift(host), asked)?;
            put_ranges(host, state, cache, &table.part, base, &ranges).map(|_| ())
        }
        PivotGroupEdit::Items => group_by_hand(state, cache, field, chosen),
        PivotGroupEdit::Ungroup => ungroup(state, cache, &table.part, field, chosen),
    })
}

/// The periods by which Excel groups dates itself (16.0.20729, dc-2y7n7): whole years take years, and what is shorter takes
/// the two periods below the longest one that differs. Days of one month stay as they are, unless they have times.
fn automatic_periods(dates: &[f64]) -> Vec<GroupUnit> {
    use GroupUnit::{Days, Hours, Minutes, Months, Quarters, Years};
    let of = |at: f64| calc_doc_model::pivot::date_of(at.floor() as i64);
    let (Some(low), Some(high)) = (dates.iter().copied().reduce(f64::min), dates.iter().copied().reduce(f64::max)) else { return Vec::new() };
    let timed = dates.iter().any(|at| at.fract() != 0.);
    let ((year, month, _), (last_year, last_month, _)) = (of(low), of(high));
    if year != last_year {
        vec![Months, Quarters, Years]
    } else if month != last_month {
        vec![Days, Months]
    } else if !timed {
        Vec::new()
    } else if low.floor() != high.floor() {
        vec![Hours, Days]
    } else {
        vec![Minutes, Hours]
    }
}

/// `PivotField.AutoGroup`: dates by their periods, folded, with the dates left under them. Other values stay as they are.
pub(crate) fn auto_group(host: &HostState, table: &PivotTable, field: usize) -> Result<Option<Vec<CellEdit>>, String> {
    let pivots = host.model().definitions().pivots();
    let saved = pivots.caches.caches.get(&table.cache_id).ok_or_else(|| fail("The source cache is unavailable"))?;
    if saved.fields[field].group.is_some() || !is_dated(host, saved, table, field) {
        return Ok(None);
    }
    let periods = automatic_periods(&values(saved, field, shift(host)).ok_or(CANNOT)?);
    if periods.is_empty() {
        return Ok(None);
    }
    relayout_all(host, pivots, table, Some(field), |state, cache| {
        let periods = Some(periods);
        let ranges = asked_ranges(cache, field, true, shift(host), &PivotRanges { periods, ..PivotRanges::default() })?;
        let hidden: Vec<PivotFieldItem> = table.fields[field].items.clone();
        let added = put_ranges(host, state, cache, &table.part, field, &ranges)?;
        for own in tables(state, cache.id).filter(|own| own.part == table.part) {
            own.fields[field].items.clone_from(&hidden);
            for axis in [&mut own.row_fields, &mut own.column_fields] {
                if let Some(last) = axis.iter().rposition(|at| added.contains(&(*at as usize))) {
                    axis.insert(last + 1, field as i32);
                }
            }
            for &at in &added {
                own.fields[at].items.iter_mut().filter(|item| item.kind == "data").for_each(|item| item.collapsed = true);
            }
            mark_axes(own);
        }
        Ok(())
    }).map(Some)
}

/// What Group starts from at the label `at`, for a field of numbers or dates; `None` where only chosen items can be
/// grouped.
pub fn pivot_grouping(host: &HostState, at: CellKey) -> Option<PivotGrouping> {
    let table = table_at(host, at)?;
    let field = label_place(table, at)?.field;
    let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id)?;
    let base = root(cache, field);
    let periods = period_fields(cache, base);
    if levels(cache, base).len() > 1 && periods.is_empty() {
        return None;
    }
    let dates = is_dated(host, cache, table, base);
    let shift = if dates { shift(host) } else { 0. };
    let values = values(cache, base, shift)?;
    let (first, last) = bounds(&values, if dates { GroupUnit::Days } else { GroupUnit::Range })?;
    let own = periods.first().map_or(base, |(_, at)| *at);
    let now = match cache.fields[own].group.as_ref().and_then(PivotCacheGroup::range) {
        Some(range) => PivotRanges {
            start: (!range.auto_start).then_some(range.start - shift),
            end: (!range.auto_end).then_some(range.end - shift),
            step: Some(range.step),
            periods: dates.then(|| periods.iter().map(|(unit, _)| *unit).collect()),
        },
        None => PivotRanges { start: None, end: None, step: Some(if dates { 1. } else { usual_step(first, last) }), periods: dates.then(|| vec![GroupUnit::Months]) },
    };
    Some(PivotGrouping { dates, first: first - shift, last: last - shift, now })
}

/// A bound or a step as a person can type it again.
pub fn pivot_bound_text(host: &HostState, number: f64, date: bool) -> String {
    if date {
        return crate::pivot_filter::shown_date(host, &number.to_string());
    }
    let profile = host.entry_environment().profile.unwrap_or_else(|| calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs));
    calc_func::general_format(&profile, number)
}

/// The number of a bound or a step that a person typed, a date as a serial number of the workbook's date system.
pub fn typed_pivot_bound(host: &HostState, text: &str, date: bool) -> Result<f64, String> {
    if date {
        return crate::pivot_filter::typed_date(host, text).ok_or_else(|| format!("\u{201c}{text}\u{201d} is not a date."));
    }
    match crate::interpret_entry_in(text.trim(), Some(&host.entry_environment())) {
        Ok(Some(calc_doc_model::CellInput::Number(number))) => Ok(number.get()),
        _ => Err(format!("\u{201c}{text}\u{201d} is not a number.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn the_usual_step_is_excels() {
        for (low, high, step) in [
            (0., 1000., 100.), (0., 250., 10.), (0., 45., 10.), (0., 0.5, 0.1), (0., 295., 10.), (0., 300., 100.), (0., 28., 1.), (0., 30., 10.),
            (0., 2.8, 0.1), (0., 3.1, 1.), (0., 2600., 100.), (200., 520., 100.), (-160., 160., 100.), (100., 360., 10.), (5., 5., 0.1), (5., 100., 10.),
        ] {
            assert_eq!(usual_step(low, high), step, "{low} to {high}");
        }
    }
}
