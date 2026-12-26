//! The filter arrows of a PivotTable: which cells have one, what each list shows, and a choice from it.
use crate::{CellEdit, HostState, pivot::relayout_one};
use crate::ColumnContent;
use calc_doc_model::pivot::{PivotCache, PivotCondition, PivotFilter, PivotFilterKind, PivotItem, PivotTable, PivotTop};
use calc_value::{CellKey, SheetId};

/// A cell of a PivotTable with a filter arrow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotArrow {
    /// The cell the arrow is in.
    pub at: CellKey,
    /// The source fields its list filters. A compact table has one arrow for all the fields of its rows.
    pub fields: Vec<usize>,
}

/// What an arrow's list shows for one field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotFieldChoices {
    /// The fields the arrow filters, each with its name.
    pub fields: Vec<(usize, String)>,
    /// The field these items are of.
    pub field: usize,
    /// Each item's position in the field, its text and whether the table shows it.
    pub items: Vec<(usize, String, bool)>,
    /// What the items are, which names the ways to sort them.
    pub content: ColumnContent,
    /// How the table orders the items; `None` for a report filter, which has no order.
    pub sort: Option<PivotSort>,
    /// The value fields the items can be sorted by, by name.
    pub measures: Vec<String>,
    /// Whether the items can be filtered by their labels. Dates have filters of their own.
    pub by_label: bool,
    /// Whether the items can be filtered by their dates.
    pub by_date: bool,
    /// Whether the items can be filtered by a value field.
    pub by_value: bool,
    /// The field's filters by labels and values.
    pub rules: Vec<PivotRule>,
}

/// A filter of a PivotTable's field by its labels or dates, or by the totals of the value field at `measure`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotRule {
    /// By the labels of the items.
    Label(PivotCondition),
    /// By the dates of the items, each end a date as typed.
    Date(PivotCondition),
    /// By a period of dates, by its name in a file.
    Period(String),
    /// By the items' totals, compared with numbers.
    Value {
        /// The place of the value field among the table's value fields.
        measure: u32,
        /// What the total is compared with.
        condition: PivotCondition,
    },
    /// The items with the largest or smallest totals.
    Top {
        /// The place of the value field among the table's value fields.
        measure: u32,
        /// What `amount` counts.
        by: PivotTop,
        /// Keep the smallest totals.
        smallest: bool,
        /// How many items, what percentage or what total to keep.
        amount: String,
    },
}

impl PivotRule {
    fn of(filter: &PivotFilter) -> Option<Self> {
        Some(match (&filter.kind, filter.measure) {
            (PivotFilterKind::Label(condition), _) => Self::Label(condition.clone()),
            (PivotFilterKind::Date(condition), _) => Self::Date(condition.clone()),
            (PivotFilterKind::Period { period, .. }, _) => Self::Period(period.clone()),
            (PivotFilterKind::Value(condition), Some(measure)) => Self::Value { measure, condition: condition.clone() },
            (PivotFilterKind::Top { by, smallest, amount }, Some(measure)) => {
                Self::Top { measure, by: *by, smallest: *smallest, amount: amount.clone() }
            }
            _ => return None,
        })
    }

    /// Whether it looks at the items themselves, not at their totals. A field has one filter of each sort.
    fn is_label(&self) -> bool {
        matches!(self, Self::Label(_) | Self::Date(_) | Self::Period(_))
    }

    /// The rule as the file holds it, its numbers read in the workbook's region.
    fn checked(self, host: &HostState, measures: usize) -> Result<(Option<u32>, PivotFilterKind), String> {
        let number = |text: &str| {
            let environment = host.entry_environment();
            let units: Vec<u16> = text.trim().encode_utf16().collect();
            calc_func::read_number_text(&units, &environment).ok().flatten()
                .or_else(|| text.trim().parse().ok())
                .filter(|number: &f64| number.is_finite())
                .ok_or("Enter a number")
        };
        let known = |measure: u32| {
            ((measure as usize) < measures).then_some(measure).ok_or("The PivotTable has no such value field")
        };
        Ok(match self {
            Self::Label(condition) => {
                if condition.operand.is_empty() || condition.upper.as_ref().is_some_and(String::is_empty) {
                    return Err("Enter the text to compare the labels with".into());
                }
                if condition.test.is_range() != condition.upper.is_some() {
                    return Err("Between needs two ends".into());
                }
                (None, PivotFilterKind::Label(condition))
            }
            Self::Date(mut condition) => {
                if condition.test.is_pattern() || condition.test.is_range() != condition.upper.is_some() {
                    return Err("The date filter does not fit its test".into());
                }
                let date = |text: &str| {
                    typed_date(host, text).map(|serial| serial.to_string()).ok_or("Enter a date")
                };
                condition.operand = date(&condition.operand)?;
                condition.upper = condition.upper.as_deref().map(date).transpose()?;
                if condition.whole_days {
                    let day = |text: &String| text.parse::<f64>().map(|serial| serial.floor().to_string()).unwrap_or_else(|_| text.clone());
                    condition.operand = day(&condition.operand);
                    condition.upper = condition.upper.as_ref().map(day);
                }
                (None, PivotFilterKind::Date(condition))
            }
            // Its days come when the table is laid out.
            Self::Period(period) => {
                if calc_doc_model::pivot::period_months(&period).is_none()
                    && calc_doc_model::pivot::period_days(&period, 61).is_none()
                {
                    return Err("The date filter's period is unknown".into());
                }
                (None, PivotFilterKind::Period { period, days: None })
            }
            Self::Value { measure, mut condition } => {
                if condition.test.is_pattern() || condition.test.is_range() != condition.upper.is_some() {
                    return Err("The value filter does not fit its test".into());
                }
                condition.operand = number(&condition.operand)?.to_string();
                condition.upper = condition.upper.as_deref().map(number).transpose()?.map(|upper| upper.to_string());
                (Some(known(measure)?), PivotFilterKind::Value(condition))
            }
            Self::Top { measure, by, smallest, amount } => {
                let amount = number(&amount)?;
                let fits = match by {
                    PivotTop::Items => amount.fract() == 0.0 && (1.0..=2_147_483_647.0).contains(&amount),
                    PivotTop::Percent => (0.0..=100.0).contains(&amount),
                    PivotTop::Sum => true,
                };
                if !fits {
                    return Err(match by {
                        PivotTop::Percent => "Enter a percentage from 0 to 100",
                        _ => "Enter a whole number of items, from 1",
                    }.into());
                }
                (Some(known(measure)?), PivotFilterKind::Top { by, smallest, amount: amount.to_string() })
            }
        })
    }
}

/// The serial number of a date as typed in the workbook's region.
pub(crate) fn typed_date(host: &HostState, text: &str) -> Option<f64> {
    let number = match crate::interpret_entry_in(text.trim(), Some(&host.entry_environment())) {
        Ok(Some(calc_doc_model::CellInput::Number(number))) => number.get(),
        _ => text.trim().parse().ok()?,
    };
    (0. ..2_958_466.).contains(&number).then_some(number)
}

/// The date a filter holds, as it can be typed again: the region's short date, with the time where it has one.
pub(crate) fn shown_date(host: &HostState, kept: &str) -> String {
    let Ok(serial) = kept.parse::<f64>() else { return kept.to_owned() };
    let value = calc_value::CalcValue::number(serial);
    [14, 22].into_iter()
        .filter_map(calc_doc_model::builtin_number_format)
        .chain(["yyyy-mm-dd", "yyyy-mm-dd hh:mm:ss"])
        .filter_map(|code| crate::automation::WorkbookAutomation::value_in_format(host, &value, Some(code), None).ok())
        .find(|text| typed_date(host, text) == Some(serial))
        .unwrap_or_else(|| kept.to_owned())
}

/// Moves the periods of `table`'s date filters to today, as Excel does each time it lays a table out anew, though not
/// when it opens or moves one (Excel 16.0.20625, 23 December 2026, dc-2y7n7).
pub(crate) fn move_periods(host: &HostState, table: &mut PivotTable) -> Result<(), String> {
    for filter in &mut table.filters {
        if let PivotFilterKind::Period { period, days } = &mut filter.kind
            && calc_doc_model::pivot::period_months(period).is_none()
        {
            let now = host.entry_environment().now.ok_or("A date filter needs today's date, and no clock is set")?;
            *days = calc_doc_model::pivot::period_days(period, now.floor() as i64);
        }
    }
    Ok(())
}

/// How a PivotTable orders the items of a field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivotSort {
    /// As they stand.
    #[default]
    Manual,
    /// By their own labels, or by the total of the value field at `by`.
    Sorted { descending: bool, by: Option<u32> },
}

impl PivotSort {
    fn of(field: &calc_doc_model::pivot::PivotField) -> Self {
        match field.attributes.get("sortType").map(String::as_str) {
            Some(order @ ("ascending" | "descending")) => {
                Self::Sorted { descending: order == "descending", by: field.sort_measure }
            }
            _ => Self::Manual,
        }
    }
}

fn on(attributes: &std::collections::BTreeMap<String, String>, name: &str, default: bool) -> bool {
    attributes.get(name).map_or(default, |value| value != "0" && value != "false")
}

fn number(table: &PivotTable, name: &str) -> Option<u32> {
    table.location.get(name).and_then(|value| value.parse().ok())
}

fn table_arrows(table: &PivotTable) -> Vec<PivotArrow> {
    let first = table.area.first();
    let mut arrows = Vec::new();
    if table.collapsed {
        return arrows;
    }
    let mut arrow = |row: Option<u32>, column: u32, fields: Vec<usize>| {
        if let Some(at) = row.and_then(|row| CellKey::new(first.sheet(), row, column).ok())
            && !fields.is_empty()
        {
            arrows.push(PivotArrow { at, fields });
        }
    };
    let source = |fields: &[i32]| fields.iter().filter_map(|&field| usize::try_from(field).ok()).collect::<Vec<_>>();
    // Report filters: above the table with a blank row under them.
    let (places, (rows, _)) = table.page_places(table.page_fields.len() as u32);
    for ((row, column), page) in places.into_iter().zip(&table.page_fields) {
        arrow((first.row() + row).checked_sub(rows + 1), first.column() + column * 3 + 1, vec![page.field as usize]);
    }
    let (Some(first_row), Some(labels)) = (number(table, "firstDataRow"), number(table, "firstDataCol")) else {
        return arrows;
    };
    if !on(&table.attributes, "showHeaders", true) {
        return arrows;
    }
    let row = (first.row() + first_row).checked_sub(1);
    if labels == 1 {
        arrow(row, first.column(), source(&table.row_fields));
    } else if labels as usize == table.row_fields.len() {
        for (level, &field) in table.row_fields.iter().enumerate() {
            arrow(row, first.column() + level as u32, source(&[field]));
        }
    }
    if on(&table.attributes, "compact", true) {
        arrow(Some(first.row()), first.column() + labels, source(&table.column_fields));
    } else {
        for (level, &field) in table.column_fields.iter().enumerate() {
            arrow(Some(first.row()), first.column() + labels + level as u32, source(&[field]));
        }
    }
    arrows
}

/// The filter arrows of the PivotTables on `sheet`.
pub fn pivot_arrows(host: &HostState, sheet: SheetId) -> Vec<PivotArrow> {
    host.model().definitions().pivots().sheet(sheet).into_iter()
        .flat_map(|pivots| &pivots.tables)
        .flat_map(table_arrows)
        .collect()
}

/// The arrow at `at`, or what it would list for the field whose label is there: Excel's right-click menu of a label has
/// the same filters.
fn arrow_at(host: &HostState, at: CellKey) -> Option<(&PivotTable, PivotArrow)> {
    let tables = &host.model().definitions().pivots().sheet(at.sheet())?.tables;
    tables.iter().find_map(|table| Some((table, table_arrows(table).into_iter().find(|arrow| arrow.at == at)?)))
        .or_else(|| tables.iter().find_map(|table| {
            let label = crate::pivot_expand::label_place(table, at)?;
            Some((table, PivotArrow { at, fields: vec![label.field] }))
        }))
}

/// The cache of the PivotTable whose filter arrow is at `at`.
pub fn pivot_cache_at(host: &HostState, at: CellKey) -> Option<u32> {
    arrow_at(host, at).map(|(table, _)| table.cache_id)
}

fn cache_of<'a>(host: &'a HostState, table: &PivotTable) -> Result<&'a PivotCache, String> {
    host.model().definitions().pivots().caches.caches.get(&table.cache_id)
        .map(|cache| &**cache)
        .ok_or_else(|| "The source cache is unavailable (dc-8wp)".into())
}

/// The list of the arrow at `at`: the items of `field`, or of the arrow's first field.
pub fn pivot_field_choices(host: &HostState, at: CellKey, field: Option<usize>) -> Result<PivotFieldChoices, String> {
    let (table, arrow) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    let field = field.unwrap_or(arrow.fields[0]);
    if !arrow.fields.contains(&field) {
        return Err("The PivotTable's arrow does not filter this field".into());
    }
    field_choices(host, table, field, &arrow.fields)
}

/// The items of `field`, its order and its filters. `fields` are those the same list can show.
pub(crate) fn field_choices(host: &HostState, table: &PivotTable, field: usize, fields: &[usize]) -> Result<PivotFieldChoices, String> {
    let cache = cache_of(host, table)?;
    let page = table.page_fields.iter().find(|page| page.field as usize == field);
    let named = |field: usize| {
        table.fields.get(field).and_then(|field| field.attributes.get("name").cloned())
            .or_else(|| cache.fields.get(field).map(|field| field.name.clone()))
            .unwrap_or_default()
    };
    let saved = table.fields.get(field).ok_or("The PivotTable's field is unavailable")?;
    let mut items = Vec::new();
    for (position, item) in saved.items.iter().enumerate().filter(|(_, item)| item.kind == "data") {
        let text = match date_text(host, table, cache, field, item) {
            Some(text) => text,
            None => calc_engine::pivot::item_label(table, cache, field, position).map_err(|issue| issue.detail)?,
        };
        let chosen = page.and_then(|page| page.selected_item).is_none_or(|only| only as usize == position);
        items.push((position, text, chosen && !item.hidden));
    }
    let measures: Vec<String> = table.data_fields.iter()
        .map(|data| data.name.clone().unwrap_or_else(|| named(data.field as usize)))
        .collect();
    let content = content(table, cache, field);
    let dated = cache.fields[field].group.as_ref().is_some_and(|group| group.range.is_some() && group.numeric_items.is_none());
    let shown = |condition: PivotCondition| PivotCondition {
        operand: shown_date(host, &condition.operand),
        upper: condition.upper.as_deref().map(|upper| shown_date(host, upper)),
        ..condition
    };
    let rules = table.filters.iter().filter(|filter| filter.field as usize == field).filter_map(PivotRule::of)
        .map(|rule| match rule {
            PivotRule::Date(condition) => PivotRule::Date(shown(condition)),
            rule => rule,
        })
        .collect();
    Ok(PivotFieldChoices {
        by_label: page.is_none() && !dated && content != ColumnContent::Date,
        by_date: page.is_none() && content == ColumnContent::Date,
        by_value: page.is_none() && !measures.is_empty(),
        rules,
        fields: fields.iter().map(|&field| (field, named(field))).collect(),
        field,
        items,
        content,
        sort: page.is_none().then(|| PivotSort::of(saved)),
        measures,
    })
}

/// Writes the date labels of the fields in use as text, for the captions of their subtotals and for GETPIVOTDATA.
pub(crate) fn write_date_texts(host: &HostState, table: &mut PivotTable, cache: &PivotCache) {
    date_texts(&DateLook { styles: host.styles(), builtin: &host.builtin_formats, locale: host.entry_environment().profile, date1904: host.declared_date1904() }, table, cache);
}

/// What the text of a date depends on.
struct DateLook<'a> {
    styles: &'a calc_doc_model::StyleTable,
    /// The built-in formats that follow the region.
    builtin: &'a std::collections::BTreeMap<u32, String>,
    locale: Option<calc_func::locale::FormatProfile>,
    date1904: bool,
}

/// The model of an opened workbook with the date labels of its PivotTables, which GETPIVOTDATA reads before any layout.
pub(crate) fn with_date_texts(model: std::sync::Arc<calc_doc_model::ModelRoot>, options: &crate::HostOptions, date1904: bool) -> std::sync::Arc<calc_doc_model::ModelRoot> {
    let pivots = model.definitions().pivots();
    let dated = |cache: &PivotCache| cache.fields.iter().any(|field| field.items.iter().any(|item| matches!(item, PivotItem::Date(_))));
    if !pivots.caches.caches.values().any(|cache| dated(cache)) {
        return model;
    }
    let mut state = (**pivots).clone();
    let builtin = crate::format::builtin_formats(options);
    let look = DateLook { styles: model.definitions().styles(), builtin: &builtin, locale: options.locale, date1904 };
    for table in state.sheets.values_mut().flat_map(|sheet| &mut sheet.tables) {
        if let Some(cache) = pivots.caches.caches.get(&table.cache_id) {
            date_texts(&look, table, cache);
        }
    }
    model.with_initial_pivots(state)
}

fn date_texts(look: &DateLook<'_>, table: &mut PivotTable, cache: &PivotCache) {
    let axes: Vec<_> = table.row_fields.iter().chain(&table.column_fields).filter_map(|&field| usize::try_from(field).ok())
        .chain(table.page_fields.iter().map(|page| page.field as usize))
        .filter(|&field| field < table.fields.len() && field < cache.fields.len())
        .collect();
    for field in &mut table.fields {
        field.date_texts.0.clear();
    }
    for field in axes {
        table.fields[field].date_texts.0 = (0..cache.fields[field].items.len() as u32)
            .filter_map(|item| Some((item, item_date_text(look, table, cache, field, item)?)))
            .collect();
    }
}

/// The text of a date item without a caption of its own, in the number format of its labels.
pub(crate) fn date_text(host: &HostState, table: &PivotTable, cache: &PivotCache, field: usize, item: &calc_doc_model::pivot::PivotFieldItem) -> Option<String> {
    let look = DateLook { styles: host.styles(), builtin: &host.builtin_formats, locale: host.entry_environment().profile, date1904: host.declared_date1904() };
    item_date_text(&look, table, cache, field, item.index.filter(|_| item.caption.is_none())?)
}

fn item_date_text(look: &DateLook<'_>, table: &PivotTable, cache: &PivotCache, field: usize, item: u32) -> Option<String> {
    let source = cache.fields.get(field).filter(|source| !source.is_grouped())?;
    let serial = source.items.get(item as usize)?.date_serial()?;
    let id = calc_engine::pivot::item_format(table, cache, field, item)?;
    let code = look.styles.number_formats.iter().find(|format| format.id == id).map(|format| format.code.as_str())
        .or_else(|| look.builtin.get(&id).map(String::as_str))
        .or_else(|| calc_doc_model::builtin_number_format(id))?;
    let value = calc_value::CalcValue::number(serial);
    // A session without a regional profile shows numbers as en-US does.
    let fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    let profile = look.locale.as_ref().unwrap_or(&fallback);
    let system = if look.date1904 { calc_func::locale::DateSystem::System1904 } else { calc_func::locale::DateSystem::System1900 };
    if code.eq_ignore_ascii_case("general") {
        return Some(calc_func::general_format(profile, serial));
    }
    Some(calc_func::cell_text(profile, system, &value, code).unwrap_or_else(|_| calc_func::general_format(profile, serial)))
}

/// Numbers or dates where every item is one, apart from a blank.
fn content(table: &PivotTable, cache: &PivotCache, field: usize) -> ColumnContent {
    let source = &cache.fields[field];
    if source.is_grouped() {
        return ColumnContent::Text;
    }
    let mut items = table.fields[field].items.iter()
        .filter_map(|item| source.items.get(item.index? as usize))
        .filter(|item| !matches!(item, PivotItem::Missing))
        .peekable();
    if items.peek().is_none() {
        return ColumnContent::Text;
    }
    let items: Vec<_> = items.collect();
    if items.iter().all(|item| matches!(item, PivotItem::Number(_))) {
        ColumnContent::Number
    } else if items.iter().all(|item| matches!(item, PivotItem::Date(_))) {
        ColumnContent::Date
    } else {
        ColumnContent::Text
    }
}

/// Order the items of `field`, from the arrow at `at`. `None` when nothing changes.
pub fn prepare_pivot_sort(
    host: &HostState,
    at: CellKey,
    field: usize,
    sort: PivotSort,
) -> Result<Option<Vec<CellEdit>>, String> {
    if host.protection_refuses(at.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let choices = pivot_field_choices(host, at, Some(field))?;
    choices.sort.ok_or("A report filter's items have no order in the PivotTable")?;
    if let PivotSort::Sorted { by: Some(measure), .. } = sort
        && measure as usize >= choices.measures.len()
    {
        return Err("The PivotTable has no such value field".into());
    }
    let (table, _) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    set_sort(host, table, field, sort, Vec::new())
}

pub(crate) fn sorted_by(field: &calc_doc_model::pivot::PivotField) -> PivotSort {
    PivotSort::of(field)
}

/// What the labels of `field` are.
pub(crate) fn field_content(host: &HostState, table: &PivotTable, field: usize) -> Option<ColumnContent> {
    Some(content(table, cache_of(host, table).ok()?, field))
}

/// Sort a field of the rows or columns; by a value field, `sort_at` names the one column whose values count.
/// `None` when nothing changes.
pub(crate) fn set_sort(
    host: &HostState,
    table: &PivotTable,
    field: usize,
    sort: PivotSort,
    sort_at: Vec<(u32, u32)>,
) -> Result<Option<Vec<CellEdit>>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let saved = table.fields.get(field).ok_or("The PivotTable's field is unavailable")?;
    if PivotSort::of(saved) == sort && saved.sort_at == sort_at {
        return Ok(None);
    }
    relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        let saved = &mut changed.fields[field];
        saved.sort_at = sort_at;
        match sort {
            PivotSort::Manual => {
                saved.attributes.remove("sortType");
                saved.sort_measure = None;
            }
            PivotSort::Sorted { descending, by } => {
                let order = if descending { "descending" } else { "ascending" };
                saved.attributes.insert("sortType".into(), order.into());
                saved.sort_measure = by;
            }
        }
        Ok(())
    }).map(Some)
}

/// Drops the filters of `field` that `keep` refuses, and adds one.
fn set_rules(
    table: &mut PivotTable,
    field: usize,
    keep: impl Fn(&PivotRule) -> bool,
    added: Option<(Option<u32>, PivotFilterKind)>,
) {
    table.filters.retain(|filter| {
        filter.field as usize != field || PivotRule::of(filter).as_ref().is_some_and(&keep)
    });
    if let Some((measure, kind)) = added {
        let id = table.filters.iter().map(|filter| filter.id).max().unwrap_or(0) + 1;
        table.filters.push(PivotFilter { field: field as u32, measure, id, kind });
    }
    let measured = table.filters.iter().any(|filter| filter.field as usize == field && filter.measure.is_some());
    let attributes = &mut table.fields[field].attributes;
    if measured {
        attributes.insert("measureFilter".into(), "1".into());
    } else {
        attributes.remove("measureFilter");
    }
}

/// Filter `field` by its labels, its dates or a value field, from the arrow at `at`. Without a rule, clear all the field's
/// filters, and show the items that were hidden in its list. Unless the table allows several filters for a field, the
/// rule takes the place of the others. `None` when nothing changes.
pub fn prepare_pivot_rule(
    host: &HostState,
    at: CellKey,
    field: usize,
    rule: Option<PivotRule>,
) -> Result<Option<Vec<CellEdit>>, String> {
    if host.protection_refuses(at.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let choices = pivot_field_choices(host, at, Some(field))?;
    let Some(rule) = rule else {
        if choices.rules.is_empty() {
            let all: Vec<_> = choices.items.iter().map(|item| item.0).collect();
            return prepare_pivot_filter(host, at, field, &all);
        }
        return changed_rules(host, at, |table| {
            set_rules(table, field, |_| false, None);
            show_all(table, field);
        });
    };
    let fits = match &rule {
        PivotRule::Label(_) => choices.by_label,
        PivotRule::Date(_) | PivotRule::Period(_) => choices.by_date,
        PivotRule::Value { .. } | PivotRule::Top { .. } => choices.by_value,
    };
    if !fits {
        return Err("The PivotTable's field has no such filter".into());
    }
    let checked = rule.checked(host, choices.measures.len())?;
    changed_rules(host, at, |table| add_rule(table, field, checked))
}

/// Adds a filter in the place of the field's others, or of the one of its sort where the table allows several.
/// Adds a filter by labels or by a value in place of one of its own kind and, unless `beside`, of the other kind.
fn set_rule_beside(table: &mut PivotTable, field: usize, added: (Option<u32>, PivotFilterKind), beside: bool) {
    let label = added.0.is_none();
    set_rules(table, field, |other| beside && other.is_label() != label, Some(added));
}

fn add_rule(table: &mut PivotTable, field: usize, added: (Option<u32>, PivotFilterKind)) {
    let several = on(&table.attributes, "multipleFieldFilters", true);
    set_rule_beside(table, field, added, several);
    if !several {
        show_all(table, field);
    }
}

/// Filter `field` as a macro does it, with the operands of `kind` already read.
pub(crate) fn add_filter(host: &HostState, table: &PivotTable, field: usize, measure: Option<u32>, kind: PivotFilterKind) -> Result<Vec<CellEdit>, String> {
    let choices = field_choices(host, table, field, &[field])?;
    let fits = match &kind {
        PivotFilterKind::Label(_) => choices.by_label,
        PivotFilterKind::Date(_) | PivotFilterKind::Period { .. } => choices.by_date,
        _ => choices.by_value,
    };
    if !fits {
        return Err("The PivotTable's field has no such filter".into());
    }
    change_filters(host, table, field, |_| true, Some((measure, kind)))
}

/// Keep the filters of the table that `keep` accepts, and add one to `field`.
pub(crate) fn change_filters(
    host: &HostState, table: &PivotTable, field: usize, keep: impl Fn(&PivotFilter) -> bool, added: Option<(Option<u32>, PivotFilterKind)>,
) -> Result<Vec<CellEdit>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        changed.filters.retain(|filter| keep(filter));
        match added {
            // A macro's filter by a value stands beside one by labels, also where the table allows one filter for a field
            // (Excel 16.0.20729, dc-2y7n7.1).
            Some(added) => {
                set_rule_beside(changed, field, added, true);
                if !on(&changed.attributes, "multipleFieldFilters", true) {
                    show_all(changed, field);
                }
            }
            None => set_rules(changed, field, |_| true, None),
        }
        Ok(())
    })
}

fn show_all(table: &mut PivotTable, field: usize) {
    for item in &mut table.fields[field].items {
        item.hidden = false;
    }
}

fn changed_rules(
    host: &HostState,
    at: CellKey,
    change: impl FnOnce(&mut PivotTable),
) -> Result<Option<Vec<CellEdit>>, String> {
    let (table, _) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), None, |changed, _| {
        change(changed);
        Ok(())
    }).map(Some)
}

/// Show the items of `field` at the positions `shown` and hide its others, from the arrow at `at`. The table is laid
/// out again from the records it was last refreshed with, as Excel does. `None` when nothing changes.
pub fn prepare_pivot_filter(
    host: &HostState,
    at: CellKey,
    field: usize,
    shown: &[usize],
) -> Result<Option<Vec<CellEdit>>, String> {
    let (table, _) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    show_items(host, table, field, shown, &pivot_field_choices(host, at, Some(field))?)
}

/// [`prepare_pivot_filter`] for a field with these `choices`, also of a table that shows no arrows.
pub(crate) fn show_items(
    host: &HostState,
    table: &PivotTable,
    field: usize,
    shown: &[usize],
    choices: &PivotFieldChoices,
) -> Result<Option<Vec<CellEdit>>, String> {
    show_items_as(host, table, field, shown, choices, false)
}

/// The same where a macro ticks the items one by one: a report filter then stands on several items, also when one is
/// left. It says so until the same ticks are set once more, and then names the item (Excel 16.0.20625, dc-2y7n7.1).
pub(crate) fn tick_items(
    host: &HostState, table: &PivotTable, field: usize, shown: &[usize], choices: &PivotFieldChoices,
) -> Result<Option<Vec<CellEdit>>, String> {
    show_items_as(host, table, field, shown, choices, true)
}

fn show_items_as(
    host: &HostState,
    table: &PivotTable,
    field: usize,
    shown: &[usize],
    choices: &PivotFieldChoices,
    ticks: bool,
) -> Result<Option<Vec<CellEdit>>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    if shown.iter().any(|position| !choices.items.iter().any(|item| item.0 == *position)) {
        return Err("The PivotTable's field has no such item".into());
    }
    // Excel's OK is grey while nothing is ticked.
    if shown.is_empty() {
        return Err("Choose at least one item to show in the PivotTable".into());
    }
    let same = choices.items.iter().all(|(position, _, now)| shown.contains(position) == *now);
    let page = table.page_fields.iter().position(|page| page.field as usize == field);
    let all = shown.len() == choices.items.len();
    let only = (page.is_some() && !all && shown.len() == 1).then(|| shown[0]);
    let named_again = ticks && same && only.is_some() && page.is_some_and(|page| table.page_fields[page].selected_item.is_none());
    if same && !named_again {
        return Ok(None);
    }
    // A report filter with one item keeps it as its choice; with several it hides the others.
    let single = only.filter(|_| !ticks);
    let mut edits = relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        if !on(&changed.attributes, "multipleFieldFilters", true) {
            set_rules(changed, field, |_| false, None);
        }
        let saved = &mut changed.fields[field];
        for (position, item) in saved.items.iter_mut().enumerate().filter(|(_, item)| item.kind == "data") {
            item.hidden = single.is_none() && !shown.contains(&position);
        }
        if let Some(page) = page {
            changed.page_fields[page].selected_item = single.and_then(|position| u32::try_from(position).ok());
            if single.is_none() && !all {
                saved.attributes.insert("multipleItemSelectionAllowed".into(), "1".into());
            } else {
                saved.attributes.remove("multipleItemSelectionAllowed");
            }
        }
        Ok(())
    })?;
    // The cell of the report filter, where its arrow is afterwards: a table without room shows no filters.
    let now = edits.iter().rev().find_map(|edit| match edit {
        CellEdit::Pivots(after) => after.tables().find(|now| now.part == table.part),
        _ => None,
    });
    let arrow = now.map(table_arrows).unwrap_or_default().into_iter().find(|arrow| page.is_some() && arrow.fields == [field]);
    if let Some(PivotArrow { at, .. }) = arrow {
        let single = single.or(only.filter(|_| named_again));
        let text = match single {
            Some(only) => choices.items.iter().find(|item| item.0 == only).map(|item| item.1.as_str()).unwrap_or_default(),
            None if all => "(All)",
            None => "(Multiple Items)",
        };
        // Excel puts a numeric item in the cell as a number (Excel 16.0.20625, dc-b4k8c).
        let number = single
            .and_then(|only| calc_engine::pivot::item_number(table, cache_of(host, table).ok()?, field, only))
            .and_then(calc_doc_model::FiniteNumber::new);
        let input = match number {
            Some(number) => calc_doc_model::CellInput::Number(number),
            None => calc_doc_model::CellText::new(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()))
                .map(calc_doc_model::CellInput::Text)
                .ok_or("The report filter's item is too long")?,
        };
        edits.push(CellEdit::Set { at, input });
    }
    Ok(Some(edits))
}
