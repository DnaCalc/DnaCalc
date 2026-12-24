use super::*;

/// Render the supported row and column layouts from an explicit source snapshot.
pub fn layout(table: &PivotTable, cache: &PivotCache) -> Result<PivotLayout, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| bad("No explicit source refresh has run"))?;
    if !table.unsupported.is_empty() || !cache.unsupported.is_empty() {
        return Err(bad(
            "Grouped, calculated, filtered or extended pivot layouts are not modelled",
        ));
    }
    if table.is_frame() {
        return plain::frame(table, cache, snapshot);
    }
    // The measured shapes know no sort by the values of one row or column.
    let one_line = table.fields.iter().any(|field| !field.sort_at.is_empty());
    let mut layout = match if one_line { plain::layout(table, cache, snapshot) } else { measured(table, cache, snapshot) } {
        Ok(layout) => layout,
        // What the measured shapes leave is laid out field by field.
        Err(issue) if one_line => return Err(issue),
        Err(issue) => plain::layout(table, cache, snapshot).map_err(|_| issue)?,
    };
    if truthy(table.attributes.get("showError"), false) {
        let caption = table
            .attributes
            .get("errorCaption")
            .ok_or_else(|| bad("An error caption is required for this display setting"))?;
        for value in layout.cells.values_mut() {
            if matches!(value.core_ref(), calc_value::CoreRef::Error(_)) {
                *value = CalcValue::text(ExcelText::from_utf16_code_units(
                    caption.encode_utf16().collect(),
                ));
            }
        }
    }
    Ok(layout)
}

/// The shapes that were measured one by one.
fn measured(table: &PivotTable, cache: &PivotCache, snapshot: &PivotSnapshot) -> Result<PivotLayout, PivotIssue> {
    if !truthy(table.attributes.get("showHeaders"), true) {
        return Err(refusal(&table.part, "Hidden field headers are laid out field by field"));
    }
    // M7 captures a compact labels-only report with one field on each axis.
    if table.data_fields.is_empty()
        && (table.row_fields.len() != 1
            || table.row_fields[0] < 0
            || table.column_fields.len() != 1
            || table.column_fields[0] < 0
            || !truthy(table.attributes.get("compact"), true)
            || !table.page_fields.is_empty()
            || !table.formats.is_empty()
            || !cache.calculated_items.is_empty()
            || cache
                .fields
                .iter()
                .any(|field| field.group.is_some() || field.attributes.contains_key("formula"))
            || table.fields.iter().any(|field| {
                field.sort_measure.is_some() || field.items.iter().any(|item| item.hidden)
            }))
    {
        return Err(refusal(&table.part, "This labels-only pivot layout is not modelled"));
    }
    render_axes(table, cache, snapshot)
}

pub(super) fn truthy(value: Option<&String>, default: bool) -> bool {
    value.map_or(default, |v| v != "0" && v != "false")
}
pub(super) fn label_text(group: &Group) -> Result<String, PivotIssue> {
    match group.caption.as_ref().or(group.text.as_ref()) {
        Some(caption) => Ok(caption.clone()),
        None => item_text(&group.key),
    }
}

/// The text the table shows for the item at `position` of a field's item list.
pub fn item_label(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
    position: usize,
) -> Result<String, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let item = table
        .fields
        .get(field)
        .filter(|_| field < cache.fields.len())
        .and_then(|field| field.items.get(position))
        .ok_or_else(|| bad("Invalid pivot item"))?;
    if let Some(caption) = &item.caption {
        return Ok(caption.clone());
    }
    let key = item
        .index
        .and_then(|index| super::records::axis_items(cache, field).get(index as usize))
        .ok_or_else(|| bad("A pivot item has no cache item"))?;
    item_text(key)
}

/// The number of the item at `position`, where it is one and has no caption of its own.
pub fn item_number(table: &PivotTable, cache: &PivotCache, field: usize, position: usize) -> Option<f64> {
    let item = table.fields.get(field).filter(|_| field < cache.fields.len())?.items.get(position)?;
    match super::records::axis_items(cache, field).get(item.index? as usize)? {
        PivotItem::Number(number) if item.caption.is_none() => number.parse().ok(),
        _ => None,
    }
}

fn item_text(key: &PivotItem) -> Result<String, PivotIssue> {
    Ok(match key {
        PivotItem::Missing => "(blank)".into(),
        PivotItem::Text(s) | PivotItem::Number(s) | PivotItem::Error(s) => s.clone(),
        PivotItem::Boolean(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        _ => {
            return Err(refusal(
                "pivot",
                "Grouped, date and unknown cache items need measured refresh semantics",
            ));
        }
    })
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    Compact,
    Outline,
    Tabular,
}
