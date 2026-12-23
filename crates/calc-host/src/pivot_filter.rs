//! The filter arrows of a PivotTable: which cells have one, what each list shows, and a choice from it.
use crate::{CellEdit, HostState, pivot::relayout_one};
use crate::ColumnContent;
use calc_doc_model::pivot::{PivotCache, PivotItem, PivotTable};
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
    // Report filters: one row each above the table and a blank row under them. Excel can also lay them out in
    // several columns.
    let pages = table.page_fields.len() as u32;
    if pages > 0
        && number(table, "colPageCount").is_none_or(|columns| columns == 1)
        && number(table, "rowPageCount").is_none_or(|rows| rows == pages)
    {
        for (index, page) in table.page_fields.iter().enumerate() {
            arrow(first.row().checked_sub(pages + 1 - index as u32), first.column() + 1, vec![page.field as usize]);
        }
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

fn arrow_at(host: &HostState, at: CellKey) -> Option<(&PivotTable, PivotArrow)> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter()
        .find_map(|table| Some((table, table_arrows(table).into_iter().find(|arrow| arrow.at == at)?)))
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
    let cache = cache_of(host, table)?;
    let field = field.unwrap_or(arrow.fields[0]);
    if !arrow.fields.contains(&field) {
        return Err("The PivotTable's arrow does not filter this field".into());
    }
    let page = table.page_fields.iter().find(|page| page.field as usize == field);
    let named = |field: usize| {
        table.fields.get(field).and_then(|field| field.attributes.get("name").cloned())
            .or_else(|| cache.fields.get(field).map(|field| field.name.clone()))
            .unwrap_or_default()
    };
    let saved = table.fields.get(field).ok_or("The PivotTable's field is unavailable")?;
    let mut items = Vec::new();
    for (position, item) in saved.items.iter().enumerate().filter(|(_, item)| item.kind == "data") {
        let text = calc_engine::pivot::item_label(table, cache, field, position).map_err(|issue| issue.detail)?;
        let chosen = page.and_then(|page| page.selected_item).is_none_or(|only| only as usize == position);
        items.push((position, text, chosen && !item.hidden));
    }
    let measures = table.data_fields.iter()
        .map(|data| data.name.clone().unwrap_or_else(|| named(data.field as usize)))
        .collect();
    Ok(PivotFieldChoices {
        fields: arrow.fields.iter().map(|&field| (field, named(field))).collect(),
        field,
        items,
        content: content(table, cache, field),
        sort: page.is_none().then(|| PivotSort::of(saved)),
        measures,
    })
}

/// Numbers or dates where every item is one, apart from a blank.
fn content(table: &PivotTable, cache: &PivotCache, field: usize) -> ColumnContent {
    let source = &cache.fields[field];
    if source.group.is_some() {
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
    let now = choices.sort.ok_or("A report filter's items have no order in the PivotTable")?;
    if let PivotSort::Sorted { by: Some(measure), .. } = sort
        && measure as usize >= choices.measures.len()
    {
        return Err("The PivotTable has no such value field".into());
    }
    if now == sort {
        return Ok(None);
    }
    let (table, _) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), None, |changed, _| {
        let saved = &mut changed.fields[field];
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

/// Show the items of `field` at the positions `shown` and hide its others, from the arrow at `at`. The table is laid
/// out again from the records it was last refreshed with, as Excel does. `None` when nothing changes.
pub fn prepare_pivot_filter(
    host: &HostState,
    at: CellKey,
    field: usize,
    shown: &[usize],
) -> Result<Option<Vec<CellEdit>>, String> {
    if host.protection_refuses(at.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let choices = pivot_field_choices(host, at, Some(field))?;
    if shown.iter().any(|position| !choices.items.iter().any(|item| item.0 == *position)) {
        return Err("The PivotTable's field has no such item".into());
    }
    // Excel's OK is grey while nothing is ticked.
    if shown.is_empty() {
        return Err("Choose at least one item to show in the PivotTable".into());
    }
    if choices.items.iter().all(|(position, _, now)| shown.contains(position) == *now) {
        return Ok(None);
    }
    let (table, _) = arrow_at(host, at).ok_or("Select a PivotTable's filter arrow first")?;
    let page = table.page_fields.iter().position(|page| page.field as usize == field);
    let all = shown.len() == choices.items.len();
    // A report filter with one item keeps it as its choice; with several it hides the others.
    let single = (page.is_some() && !all && shown.len() == 1).then(|| shown[0]);
    let mut edits = relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), None, |changed, _| {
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
    if page.is_some() {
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
