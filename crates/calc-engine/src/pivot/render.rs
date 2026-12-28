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
    if let Some(unsorted) = without_circular_sorts(table) {
        return self::layout(&unsorted, cache);
    }
    // The measured shapes know no sort by the values of one row or column.
    // One chosen subtotal on the line of its item came later than they did (dc-2y7n7).
    // What stands in the cells without records (dc-2y7n7) neither.
    let captioned = !truthy(table.attributes.get("showMissing"), true)
        || empty_cell(table, "sum").is_some_and(|value| !matches!(value.core_ref(), calc_value::CoreRef::Number(number) if number == 0.0));
    // Calculated fields are laid out field by field only.
    let calculated = table.data_fields.iter().any(|data| {
        cache
            .fields
            .get(data.field as usize)
            .is_some_and(|field| field.attributes.contains_key("formula"))
    });
    // Values shown as a calculation follow one set of rules in every layout; the measured shapes keep only what those refuse.
    let shown_as = table.data_fields.iter().any(|data| {
        data.extended_show.is_some()
            || data
                .attributes
                .get("showDataAs")
                .is_some_and(|show| show != "normal")
    });
    let one_line = captioned
        || calculated
        || table.fields.iter().any(|field| {
            let on = |name: &str| truthy(field.attributes.get(name), true);
            !field.sort_at.is_empty()
                || (on("outline")
                    && on("subtotalTop")
                    && axis::CUSTOM_SUBTOTALS
                        .iter()
                        .filter(|(flag, ..)| truthy(field.attributes.get(*flag), false))
                        .count()
                        == 1)
        });
    // Items without records stay in the lists of their fields. Two axes of one field each were measured with them.
    if let Some((bare, used)) = retained::without(table, cache) {
        if !one_line
            && !shown_as
            && let Ok(layout) = measured(table, cache, snapshot)
        {
            return Ok(layout);
        }
        let mut layout = self::layout(&bare, &used)?;
        retained::restore(table, cache, &mut layout);
        return Ok(layout);
    }
    let ruled = (shown_as && !one_line)
        .then(|| plain::layout(table, cache, snapshot).ok())
        .flatten();
    let mut layout = match if let Some(layout) = ruled {
        Ok(layout)
    } else if one_line {
        plain::layout(table, cache, snapshot)
    } else {
        measured(table, cache, snapshot)
    } {
        Ok(layout) => layout,
        // What the measured shapes leave is laid out field by field.
        Err(issue) if one_line => return Err(issue),
        Err(issue) => plain::layout(table, cache, snapshot).map_err(|_| issue)?,
    };
    keep_bases(table, &mut layout.table);
    if truthy(table.attributes.get("showError"), false) {
        // Without a caption the cell is empty (Excel 16.0.20625).
        let shown = match table
            .attributes
            .get("errorCaption")
            .filter(|caption| !caption.is_empty())
        {
            Some(caption) => CalcValue::text(ExcelText::from_utf16_code_units(
                caption.encode_utf16().collect(),
            )),
            None => CalcValue::empty(),
        };
        for value in layout.cells.values_mut() {
            if matches!(value.core_ref(), calc_value::CoreRef::Error(_)) {
                *value = shown.clone();
            }
        }
    }
    Ok(layout)
}

/// The table without the sorts by a value that is itself compared with the item before or after: Excel does not
/// keep such a sort, whatever the base field is, and its files have none (16.0.20729, dc-2y7n7). `None` when there is none.
fn without_circular_sorts(table: &PivotTable) -> Option<PivotTable> {
    let circular = |measure: u32| {
        table.data_fields.get(measure as usize).is_some_and(|data| {
            matches!(
                data.attributes.get("showDataAs").map(String::as_str),
                Some("difference" | "percent" | "percentDiff")
            ) && data
                .attributes
                .get("baseItem")
                .is_some_and(|item| matches!(item.as_str(), "1048828" | "1048829"))
        })
    };
    let sorted = |field: &PivotField| field.sort_measure.is_some_and(circular);
    table.fields.iter().any(sorted).then(|| {
        let mut table = table.clone();
        for field in table.fields.iter_mut().filter(|field| sorted(field)) {
            (field.sort_measure, field.sort_at) = (None, Vec::new());
            field.attributes.remove("sortType");
        }
        table
    })
}

/// Gives the item that a value is compared with its new place in the list of its field. `was` is the table before its items
/// changed, with the same fields. An item that is gone leaves a place that no item has, which a layout refuses.
pub fn keep_bases(was: &PivotTable, now: &mut PivotTable) {
    for data in &mut now.data_fields {
        if !matches!(
            data.attributes.get("showDataAs").map(String::as_str),
            Some("difference" | "percent" | "percentDiff")
        ) {
            continue;
        }
        let number = |name: &str| {
            data.attributes
                .get(name)
                .and_then(|number| number.parse::<usize>().ok())
        };
        let (Some(field), Some(place)) = (number("baseField"), number("baseItem")) else {
            continue;
        };
        // The numbers for the item before and the one after stay.
        if matches!(place, 1_048_828 | 1_048_829) {
            continue;
        }
        let (Some(old), Some(new)) = (was.fields.get(field), now.fields.get(field)) else {
            continue;
        };
        if old.items == new.items {
            continue;
        }
        let shared = old
            .items
            .get(place)
            .filter(|item| item.kind == "data")
            .and_then(|item| item.index);
        let place = shared.and_then(|shared| {
            new.items
                .iter()
                .position(|item| item.kind == "data" && item.index == Some(shared))
        });
        data.attributes.insert(
            "baseItem".into(),
            place.map_or(NO_ITEM, |place| place as u32).to_string(),
        );
    }
}
const NO_ITEM: u32 = 1_048_830;

/// What a cell of the values shows that no record falls into, for the summary `subtotal` (Excel 16.0.20625): its caption,
/// where "-" and "0" are the number 0, nothing without one, and the summary of no records where "For empty cells show" is
/// off.
pub(super) fn empty_cell(table: &PivotTable, subtotal: &str) -> Option<CalcValue> {
    if !truthy(table.attributes.get("showMissing"), true) {
        return Some(match subtotal {
            "average" | "stdDev" | "stdDevp" | "var" | "varp" => {
                CalcValue::error(calc_value::WorksheetErrorCode::Div0)
            }
            _ => CalcValue::number(0.0),
        });
    }
    let caption = table
        .attributes
        .get("missingCaption")
        .filter(|caption| !caption.is_empty())?;
    Some(match caption.as_str() {
        "-" => CalcValue::number(0.0),
        text => match text.parse::<f64>() {
            Ok(number) if number.is_finite() => CalcValue::number(number),
            _ => CalcValue::text(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            )),
        },
    })
}

/// The shapes that were measured one by one.
fn measured(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
) -> Result<PivotLayout, PivotIssue> {
    if !truthy(table.attributes.get("showHeaders"), true) {
        return Err(refusal(
            &table.part,
            "Hidden field headers are laid out field by field",
        ));
    }
    // M7 captures a compact labels-only report with one field on each axis.
    if table.data_fields.is_empty()
        && (table.row_fields.len() != 1
            || table.row_fields[0] < 0
            || table.column_fields.len() != 1
            || table.column_fields[0] < 0
            || !truthy(table.attributes.get("compact"), true)
            || !table.page_fields.is_empty()
            || !table.slicers.is_empty()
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
        return Err(refusal(
            &table.part,
            "This labels-only pivot layout is not modelled",
        ));
    }
    render_axes(table, cache, snapshot)
}

pub(super) fn truthy(value: Option<&String>, default: bool) -> bool {
    value.map_or(default, |v| v != "0" && v != "false")
}
/// The name that the table shows for a field: its own, or that of the source's column.
pub(super) fn field_name<'a>(
    table: &'a PivotTable,
    cache: &'a PivotCache,
    field: usize,
) -> &'a str {
    let own = table
        .fields
        .get(field)
        .and_then(|field| field.attributes.get("name"));
    own.unwrap_or(&cache.fields[field].name)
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

/// The items of a field that no table lists yet, each with its number in the cache: from the smallest to the largest.
pub fn cache_items(cache: &PivotCache, field: usize) -> Result<Vec<(u32, String)>, PivotIssue> {
    let items = super::records::axis_items(cache, field);
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| {
        super::records::compare(&items[a], &items[b]).unwrap_or(std::cmp::Ordering::Equal)
    });
    order
        .into_iter()
        .map(|at| Ok((at as u32, item_text(&items[at])?)))
        .collect()
}

/// The value of an item of a field as text. `None` for a date, which needs a number format.
pub fn cache_text(cache: &PivotCache, field: usize, index: u32) -> Option<String> {
    item_text(super::records::axis_items(cache, field).get(index as usize)?).ok()
}

/// The number of the item at `position`, where it is one and has no caption of its own.
pub fn item_number(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
    position: usize,
) -> Option<f64> {
    let item = table
        .fields
        .get(field)
        .filter(|_| field < cache.fields.len())?
        .items
        .get(position)?;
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
