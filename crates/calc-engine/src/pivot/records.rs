use super::*;

/// Convert supported pivot cache items to worksheet values.
pub fn item_value(item: &PivotItem) -> Result<CalcValue, PivotIssue> {
    Ok(match item {
        PivotItem::Missing => CalcValue::empty(),
        PivotItem::Text(s) => {
            CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()))
        }
        PivotItem::Number(s) => CalcValue::number(
            s.parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| refusal("pivot", "Invalid numeric cache item"))?,
        ),
        PivotItem::Boolean(b) => CalcValue::logical(*b),
        PivotItem::Error(s) => CalcValue::error(
            WorksheetErrorCode::all()
                .into_iter()
                .find(|e| e.excel_spelling() == s)
                .ok_or_else(|| refusal("pivot", "Unknown cache error"))?,
        ),
        PivotItem::Date(_) => CalcValue::number(
            item.date_serial()
                .ok_or_else(|| refusal("pivot", "Invalid date cache item"))?,
        ),
        _ => {
            return Err(refusal(
                "pivot",
                "Grouped, date and unknown cache items need measured refresh semantics",
            ));
        }
    })
}
pub(super) fn compare(a: &PivotItem, b: &PivotItem) -> Option<Ordering> {
    use PivotItem::*;
    let rank = |x: &PivotItem| match x {
        Number(_) | Date(_) => 0,
        Text(_) => 1,
        Boolean(_) => 2,
        Error(_) => 3,
        Missing => 4,
        _ => 5,
    };
    if rank(a) != rank(b) {
        return Some(rank(a).cmp(&rank(b)));
    }
    match (a, b) {
        (Number(_) | Date(_), Number(_) | Date(_)) => {
            let value = |x: &PivotItem| match x {
                Number(n) => n.parse::<f64>().ok(),
                other => other.date_serial(),
            };
            value(a)?.partial_cmp(&value(b)?)
        }
        (Text(a), Text(b)) => calc_fml::text_order(
            &a.encode_utf16().collect::<Vec<_>>(),
            &b.encode_utf16().collect::<Vec<_>>(),
        ),
        (Boolean(a), Boolean(b)) => Some(a.cmp(b)),
        (Error(a), Error(b)) => Some(a.cmp(b)),
        (Missing, Missing) => Some(Ordering::Equal),
        _ => None,
    }
}
pub(super) fn resolve<'a>(
    cache: &'a PivotCache,
    record: &'a [PivotItem],
    field: usize,
) -> Result<&'a PivotItem, PivotIssue> {
    let value = record
        .get(field)
        .ok_or_else(|| refusal(&cache.part, "A cache record has too few fields"))?;
    match value {
        PivotItem::Index(i) => cache
            .fields
            .get(field)
            .and_then(|f| f.items.get(*i as usize))
            .ok_or_else(|| refusal(&cache.part, "A cache record index is out of bounds")),
        _ => Ok(value),
    }
}
/// The axis label and saved item index for one source record. Numeric groups keep their
/// original numeric cache items for value calculations and use separate axis labels.
pub(super) fn axis_value<'a>(
    cache: &'a PivotCache,
    record: &'a [PivotItem],
    field: usize,
) -> Result<(&'a PivotItem, u32), PivotIssue> {
    let bad = |why: &str| refusal(&cache.part, why);
    let saved = cache
        .fields
        .get(field)
        .ok_or_else(|| bad("Invalid axis field"))?;
    if let Some(group) = saved
        .group
        .as_ref()
        .filter(|group| group.numeric_items.is_some())
    {
        let labels = group.numeric_items.as_deref().unwrap_or_default();
        let own = record
            .get(field)
            .ok_or_else(|| bad("Invalid axis record"))?;
        let index = match own {
            PivotItem::Index(item) => group.places.get(*item as usize).copied(),
            own => group
                .range()
                .and_then(|range| range.places(std::slice::from_ref(own), labels.len(), 0.))
                .map(|places| places[0]),
        };
        let index = index
            .filter(|&index| (index as usize) < labels.len())
            .ok_or_else(|| bad("A value has no group"))?;
        return Ok((&labels[index as usize], index));
    }
    let PivotItem::Index(index) = record
        .get(field)
        .ok_or_else(|| bad("Invalid axis record"))?
    else {
        return Err(bad("An axis item needs a shared cache index"));
    };
    Ok((resolve(cache, record, field)?, *index))
}
pub(super) fn axis_items(cache: &PivotCache, field: usize) -> &[PivotItem] {
    let field = &cache.fields[field];
    field
        .group
        .as_ref()
        .and_then(|group| group.numeric_items.as_deref())
        .unwrap_or(&field.items)
}
/// The captured no-data layout has one field on each axis and one selected page item.
pub(super) fn show_all_mode(table: &PivotTable) -> bool {
    if table.row_fields.len() != 1
        || table.column_fields.len() != 1
        || table.page_fields.len() != 1
        || table.page_fields[0].selected_item.is_none()
        || !table.filters.is_empty()
        || table.data_fields.len() != 1
        || table.data_fields[0].subtotal != "sum"
        || table.data_fields[0].extended_show.is_some()
        || table.data_fields[0]
            .attributes
            .get("showDataAs")
            .is_some_and(|v| v != "normal")
        || (truthy(table.attributes.get("showMissing"), false)
            && !table.attributes.contains_key("missingCaption"))
    {
        return false;
    }
    table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .all(|field| {
            usize::try_from(*field)
                .ok()
                .and_then(|i| table.fields.get(i))
                .is_some_and(|field| {
                    truthy(field.attributes.get("showAll"), true)
                        && field.sort_measure.is_none()
                        && field.items.iter().all(|item| !item.hidden)
                })
        })
}
/// The captured tabular no-data case has two row fields and one selected page item.
pub(super) fn show_all_rows_mode(table: &PivotTable) -> bool {
    if table.row_fields.len() != 2
        || !table.column_fields.is_empty()
        || table.page_fields.len() != 1
        || table.page_fields[0].selected_item.is_none()
        || !table.filters.is_empty()
        || table.data_fields.len() != 1
        || table.data_fields[0].subtotal != "sum"
        || table.data_fields[0].extended_show.is_some()
        || table.data_fields[0]
            .attributes
            .get("showDataAs")
            .is_some_and(|v| v != "normal")
        || table.attributes.contains_key("missingCaption")
        || truthy(table.attributes.get("showMissing"), false)
    {
        return false;
    }
    table.row_fields.iter().all(|field| {
        usize::try_from(*field)
            .ok()
            .and_then(|i| table.fields.get(i))
            .is_some_and(|field| {
                truthy(field.attributes.get("showAll"), true)
                    && !truthy(field.attributes.get("compact"), true)
                    && !truthy(field.attributes.get("outline"), true)
                    && truthy(field.attributes.get("defaultSubtotal"), true)
                    && !truthy(field.attributes.get("insertBlankRow"), false)
                    && field.sort_measure.is_none()
                    && field.items.iter().all(|item| !item.hidden)
            })
    })
}
/// What a total counts as when items are sorted by it. Going up, an error stands after all numbers (Excel 16.0.20729,
/// dc-2y7n7.1); nobody asked Excel the other way.
pub(super) fn score(total: &CalcValue, ascending: bool) -> Option<f64> {
    match total.core_ref() {
        calc_value::CoreRef::Number(number) if number.is_finite() => Some(number),
        calc_value::CoreRef::Error(_) if ascending => Some(f64::INFINITY),
        _ => None,
    }
}

/// Orders `items` by their totals as Excel 16.0.20625 does, which matters where totals are equal: a quicksort with the
/// middle item as its pivot. Going up, an item stands before the pivot when its total is smaller; going down, when it
/// is larger or equal. It reproduces all 29 orders taken on 23 December 2026 (dc-2y7n7).
pub(super) fn by_value<T>(items: &mut [T], total: impl Fn(&T) -> f64, descending: bool) {
    let mut ranges = vec![(0, items.len())];
    while let Some((from, end)) = ranges.pop() {
        if end - from < 2 {
            continue;
        }
        items.swap(from, (from + end - 1) / 2);
        let pivot = total(&items[from]);
        let mut last = from;
        for at in from + 1..end {
            let item = total(&items[at]);
            if if descending {
                item >= pivot
            } else {
                item < pivot
            } {
                last += 1;
                items.swap(last, at);
            }
        }
        items.swap(from, last);
        ranges.extend([(from, last), (last + 1, end)]);
    }
}

/// The number format of a field's labels on an axis: the one its PivotTable field states, or for dates the one of the
/// source (Excel writes it in both places, calc-host's fixtures m1-calculation and m8-axes).
pub fn label_format(table: &PivotTable, cache: &PivotCache, field: usize) -> Option<u32> {
    let source = cache.fields.get(field)?;
    let stated = |attributes: &std::collections::BTreeMap<String, String>| {
        attributes
            .get("numFmtId")?
            .parse::<u32>()
            .ok()
            .filter(|&id| id != 0)
    };
    stated(&table.fields.get(field)?.attributes).or_else(|| {
        let dated = !source.is_grouped()
            && source
                .items
                .iter()
                .any(|item| matches!(item, PivotItem::Date(_)));
        stated(&source.attributes).filter(|_| dated)
    })
}

/// The number format of one item's label: the field's, or for a date whose field states none, because the source shows its
/// dates in several, the system's short date, with the time where the date has one (Excel 16.0.20625, 23 December 2026,
/// dc-2y7n7).
pub fn item_format(
    table: &PivotTable,
    cache: &PivotCache,
    field: usize,
    shared: u32,
) -> Option<u32> {
    label_format(table, cache, field).or_else(|| {
        let source = cache
            .fields
            .get(field)
            .filter(|source| !source.is_grouped())?;
        let serial = source.items.get(shared as usize)?.date_serial()?;
        Some(if serial.fract() == 0. {
            SHORT_DATE
        } else {
            SHORT_DATE_AND_TIME
        })
    })
}

/// Built-in formats that follow the region.
pub const SHORT_DATE: u32 = 14;
pub const SHORT_DATE_AND_TIME: u32 = 22;

/// The distinct labels of one row field in their final order (hidden items included and
/// flagged), each with the totals of its records. The order is the saved manual order, or the
/// shared text comparator ascending or descending.
pub(super) fn field_groups(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
    row: usize,
    measure: Option<usize>,
) -> Result<Vec<Group>, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let field = &table.fields[row];
    let measure = if let Some(index) = field.sort_measure {
        let data = table
            .data_fields
            .get(index as usize)
            .ok_or_else(|| bad("Invalid value-sort measure"))?;
        Some(data.field as usize)
    } else {
        measure
    };
    if field
        .attributes
        .get("showAll")
        .is_none_or(|v| v != "0" && v != "false")
        && !show_all_mode(table)
        && !show_all_rows_mode(table)
    {
        return Err(bad(
            "Showing items without source data needs measured layout semantics",
        ));
    }
    // A sort by value counts the shown records alone, and an item without one takes no part in it.
    let hidden: std::collections::BTreeSet<(usize, u32)> = if field.sort_measure.is_some() {
        table
            .row_fields
            .iter()
            .chain(&table.column_fields)
            .filter_map(|&axis| usize::try_from(axis).ok())
            .filter_map(|axis| Some((axis, table.fields.get(axis)?)))
            .flat_map(|(axis, saved)| {
                saved
                    .items
                    .iter()
                    .filter(|item| item.hidden)
                    .filter_map(move |item| Some((axis, item.index?)))
            })
            .collect()
    } else {
        Default::default()
    };
    let hidden_fields: std::collections::BTreeSet<usize> =
        hidden.iter().map(|&(axis, _)| axis).collect();
    let mut present = std::collections::BTreeSet::new();
    let mut order: Vec<_> = (0..snapshot.records.len()).collect();
    let mut undecided = false;
    for r in &snapshot.records {
        if r.len() != cache.fields.len() {
            return Err(bad("A source record does not match the cache fields"));
        }
        let key = axis_value(cache, r, row)?.0;
        if compare(key, key).is_none() {
            return Err(bad("The shared comparator cannot order this pivot label"));
        }
        if let Some(measure) = measure {
            resolve(cache, r, measure)?;
        }
    }
    order.sort_by(|&a, &b| {
        compare(
            axis_value(cache, &snapshot.records[a], row).unwrap().0,
            axis_value(cache, &snapshot.records[b], row).unwrap().0,
        )
        .unwrap_or_else(|| {
            undecided = true;
            Ordering::Equal
        })
    });
    if undecided {
        return Err(bad("The shared comparator cannot order these pivot labels"));
    }
    let mut calculated = measure
        .map(|measure| super::formula::Sums::of(table, cache, measure))
        .transpose()?
        .flatten();
    let mut groups = Vec::<Group>::new();
    for source in order {
        let record = &snapshot.records[source];
        let (key, shared) = axis_value(cache, record, row)?;
        if groups
            .last()
            .is_none_or(|g| compare(&g.key, key) != Some(Ordering::Equal))
        {
            groups.push(Group {
                key: key.clone(),
                shared,
                first: source,
                total: Total::default(),
                old: usize::MAX,
                hidden: false,
                caption: None,
                text: field.date_texts.get(&shared).cloned(),
                format: item_format(table, cache, row, shared),
            });
        }
        let group = groups.last_mut().unwrap();
        let mut counts = true;
        for &axis in &hidden_fields {
            counts &= !hidden.contains(&(axis, axis_value(cache, record, axis)?.1));
        }
        if let Some(measure) = measure
            && counts
            && page_allows(table, cache, record)?
        {
            match &mut calculated {
                Some(sums) => sums.add(group.shared, cache, record)?,
                None => group.total.push(resolve(cache, record, measure)?)?,
            }
            present.insert(group.shared);
        }
    }
    if let Some(sums) = calculated.filter(|_| field.sort_measure.is_some()) {
        for group in &mut groups {
            group.total = sums.total(&group.shared, cache, &snapshot.numeric)?;
        }
    }
    // Grouped fields retain boundary items, and calculated items have no source records.
    let grouped = cache.fields[row]
        .group
        .as_ref()
        .is_some_and(|group| group.range.is_some());
    // A group whose items have no records any more stays too.
    let grouped_by_hand = cache.fields[row]
        .group
        .as_ref()
        .is_some_and(|group| group.discrete.is_some());
    if grouped || grouped_by_hand || !cache.fields[row].formula_items.is_empty() {
        let mut extras = Vec::new();
        let mut indexes = std::collections::BTreeSet::new();
        for item in field.items.iter().filter(|item| item.kind == "data") {
            let shared = item
                .index
                .ok_or_else(|| bad("A grouped item has no cache index"))?;
            if !indexes.insert(shared) {
                return Err(bad("A grouped item is repeated"));
            }
            let key = axis_items(cache, row)
                .get(shared as usize)
                .ok_or_else(|| bad("A grouped item index is invalid"))?;
            let mut unknown = false;
            let found = groups
                .binary_search_by(|group| {
                    compare(&group.key, key).unwrap_or_else(|| {
                        unknown = true;
                        Ordering::Equal
                    })
                })
                .is_ok();
            if unknown || compare(key, key).is_none() {
                return Err(bad("Grouped items cannot be compared"));
            }
            if !found
                && (grouped || grouped_by_hand || cache.fields[row].formula_items.contains(&shared))
            {
                extras.push(Group {
                    key: key.clone(),
                    shared,
                    first: usize::MAX,
                    total: Total::default(),
                    old: usize::MAX,
                    hidden: false,
                    caption: None,
                    text: field.date_texts.get(&shared).cloned(),
                    format: item_format(table, cache, row, shared),
                });
            }
        }
        groups.extend(extras);
        let mut unknown = false;
        groups.sort_by(|a, b| {
            compare(&a.key, &b.key).unwrap_or_else(|| {
                unknown = true;
                Ordering::Equal
            })
        });
        if unknown
            || groups
                .windows(2)
                .any(|pair| compare(&pair[0].key, &pair[1].key) == Some(Ordering::Equal))
        {
            return Err(bad("Grouped items cannot be ordered uniquely"));
        }
    }
    for (position, item) in field.items.iter().enumerate() {
        if item.kind != "data" {
            continue;
        }
        let Some(key) = item
            .index
            .and_then(|i| axis_items(cache, row).get(i as usize))
        else {
            return Err(bad("A saved field item has an invalid cache index"));
        };
        let mut unknown = false;
        let found = groups.binary_search_by(|g| {
            compare(&g.key, key).unwrap_or_else(|| {
                unknown = true;
                Ordering::Equal
            })
        });
        if unknown {
            return Err(bad(
                "The shared comparator cannot compare the saved item to current labels",
            ));
        }
        if let Ok(i) = found {
            groups[i].old = groups[i].old.min(position);
            groups[i].hidden |= item.hidden;
            if groups[i].caption.is_none() {
                groups[i].caption = item.caption.clone();
            }
        } else if show_all_mode(table) || show_all_rows_mode(table) {
            return Err(bad(
                "Retained items absent from the source are not modelled",
            ));
        }
    }
    if let Some(index) = field.sort_measure {
        let kind = table
            .data_fields
            .get(index as usize)
            .ok_or_else(|| bad("Invalid value-sort measure"))?
            .subtotal
            .as_str();
        let ascending = match field.attributes.get("sortType").map(String::as_str) {
            Some("ascending") => true,
            Some("descending") => false,
            _ => return Err(bad("Invalid value-sort direction")),
        };
        // What is not shown is left out before the sort, so equal totals can fall otherwise (Excel, dc-2y7n7).
        let (shown, mut rest): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|group| !group.hidden && present.contains(&group.shared));
        rest.sort_by_key(|group| (group.old, group.first));
        let mut scored = shown
            .into_iter()
            .map(|group| {
                let score = score(&group.total.result(kind), ascending)
                    .ok_or_else(|| bad("A nonnumeric value-sort total is not modelled"))?;
                Ok((group, score))
            })
            .collect::<Result<Vec<_>, PivotIssue>>()?;
        // The saved item list keeps the order of a field sorted by hand, and every sort by value starts from it.
        scored.sort_by_key(|(group, _)| (group.old, group.first));
        by_value(&mut scored, |(_, score)| *score, !ascending);
        return Ok(scored
            .into_iter()
            .map(|(group, _)| group)
            .chain(rest)
            .collect());
    }
    let sort = field
        .attributes
        .get("sortType")
        .map(String::as_str)
        .unwrap_or("manual");
    // The ww10 month captions follow Excel's built-in list under caption sorting.
    if matches!(sort, "ascending" | "descending")
        && !grouped
        && table
            .attributes
            .get("customListSort")
            .is_none_or(|enabled| !matches!(enabled.as_str(), "0" | "false"))
    {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = |group: &Group| match &group.key {
            PivotItem::Text(label) => MONTHS
                .iter()
                .position(|name| label.eq_ignore_ascii_case(name)),
            _ => None,
        };
        if groups.iter().all(|group| month(group).is_some()) {
            groups.sort_by_key(month);
        }
    }
    // A field placed on an axis for the first time has no saved item list: Excel lists its items in ascending order
    // (a new pivot, m5 base and ovl-move-location-onto-pivot: East, North, South from North, South, East). Items
    // a refresh finds later go after the saved ones (tbl-grow-new-product: Epsilon after Gamma).
    let first_placement =
        sort == "manual" && !field.items.iter().any(|item| item.kind == "data") && !grouped;
    if first_placement {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        // Whether custom lists order a new field's month captions is not measured.
        if groups.len() > 1
            && groups.iter().all(|group| {
                matches!(&group.key, PivotItem::Text(label)
                    if MONTHS.iter().any(|m| label.eq_ignore_ascii_case(m)))
            })
        {
            return Err(PivotIssue {
                part: table.part.clone(),
                detail: "The first order of month captions on a new axis field is not modelled"
                    .into(),
                owner: "dc-8wp.15",
            });
        }
        // Texts and logical values stand before dates, not after them as with numbers (Excel 16.0.20729, date-with-text).
        if groups
            .iter()
            .any(|group| matches!(group.key, PivotItem::Date(_)))
        {
            groups.sort_by_key(|group| {
                !matches!(group.key, PivotItem::Text(_) | PivotItem::Boolean(_))
            });
        }
        return Ok(groups);
    }
    if sort != "manual" && groups.iter().any(|group| group.caption.is_some()) {
        return Err(PivotIssue {
            part: table.part.clone(),
            detail: "Sorting renamed pivot items is not modelled".into(),
            owner: "dc-8wp.16",
        });
    }
    // Ranges stand in their own order: Jan before Feb, 5-14 before 15-24. What is before the start and after the end follows
    // the months (apart-months of Excel's answers); for other ranges that is not measured.
    if grouped {
        let last = axis_items(cache, row).len().saturating_sub(1) as u32;
        groups.sort_by_key(|group| (group.shared == 0 || group.shared == last, group.shared));
    }
    match sort {
        "manual" => groups.sort_by_key(|g| (g.old, g.first)),
        "ascending" => {}
        "descending" => groups.reverse(),
        _ => return Err(bad("Unknown pivot sort order")),
    }
    Ok(groups)
}
/// The item lists of the page fields after a refresh. A page field showing (All) filters
/// nothing, so its item list follows the cache. Selected or hidden page items keep their saved
/// positions, which the page field uses to identify its selection.
pub(super) fn page_field_items(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
    measure: Option<usize>,
    next: &mut PivotTable,
) -> Result<(), PivotIssue> {
    for selection in &table.page_fields {
        let page = selection.field as usize;
        if selection.selected_item.is_some()
            || table
                .fields
                .get(page)
                .is_some_and(|f| f.items.iter().any(|i| i.hidden))
        {
            // Selected positions refer to the preserved list. Reordering that list would change
            // the selection written in the original pageField XML.
            if page >= cache.fields.len() || page >= next.fields.len() {
                return Err(refusal(
                    &table.part,
                    "An invalid page field is not modelled",
                ));
            }
            let indices: std::collections::BTreeSet<u32> = table.fields[page]
                .items
                .iter()
                .filter(|item| item.kind == "data")
                .filter_map(|item| item.index)
                .collect();
            for record in &snapshot.records {
                let key = page_value(cache, record, page)?;
                let known = matches!(record.get(page), Some(PivotItem::Index(i)) if indices.contains(i))
                    || indices
                        .iter()
                        .filter_map(|i| axis_items(cache, page).get(*i as usize))
                        .any(|item| compare(item, key) == Some(Ordering::Equal));
                if !known {
                    return Err(refusal(
                        &table.part,
                        "A new item in a filtered page field is not modelled",
                    ));
                }
            }
            continue;
        }
        if page >= cache.fields.len()
            || page >= next.fields.len()
            || table.fields[page].items.iter().any(|i| i.hidden)
        {
            return Err(refusal(
                &table.part,
                "A filtered or invalid page field is not modelled",
            ));
        }
        let groups = field_groups(table, cache, snapshot, page, measure)?;
        let mut items = groups
            .iter()
            .filter(|g| !g.hidden)
            .map(|g| PivotFieldItem {
                index: Some(g.shared),
                kind: "data".into(),
                hidden: false,
                missing: false,
                calculated: false,
                collapsed: false,
                caption: g.caption.clone(),
            })
            .collect::<Vec<_>>();
        items.push(PivotFieldItem {
            index: None,
            kind: "default".into(),
            hidden: false,
            missing: false,
            calculated: false,
            collapsed: false,
            caption: None,
        });
        next.fields[page].items = items;
    }
    Ok(())
}

/// What a report filter compares: the value of a record in the filter's field, or the group it belongs to.
fn page_value<'a>(
    cache: &'a PivotCache,
    record: &'a [PivotItem],
    field: usize,
) -> Result<&'a PivotItem, PivotIssue> {
    match cache
        .fields
        .get(field)
        .and_then(|field| field.group.as_ref())
    {
        Some(group) if group.numeric_items.is_some() => {
            axis_value(cache, record, field).map(|(item, _)| item)
        }
        _ => resolve(cache, record, field),
    }
}
/// Select source records for report-filter fields without changing the shared source snapshot.
pub(super) fn page_allows(
    table: &PivotTable,
    cache: &PivotCache,
    record: &[PivotItem],
) -> Result<bool, PivotIssue> {
    if !table.slicers.is_empty() && !super::slicers::slicers_allow(table, cache, record)? {
        return Ok(false);
    }
    for page in &table.page_fields {
        let index = page.field as usize;
        let field = table
            .fields
            .get(index)
            .ok_or_else(|| refusal(&table.part, "Invalid page field"))?;
        if index >= cache.fields.len() {
            return Err(refusal(&table.part, "Invalid page cache field"));
        }
        let key = page_value(cache, record, index)?;
        let equal = |item: &PivotFieldItem| -> Result<bool, PivotIssue> {
            let saved = item
                .index
                .and_then(|i| axis_items(cache, index).get(i as usize))
                .ok_or_else(|| refusal(&table.part, "Invalid page item"))?;
            compare(saved, key)
                .map(|o| o == Ordering::Equal)
                .ok_or_else(|| refusal(&table.part, "A page item cannot be compared"))
        };
        if let Some(position) = page.selected_item {
            let item = field
                .items
                .get(position as usize)
                .filter(|i| i.kind == "data" && !i.hidden)
                .ok_or_else(|| refusal(&table.part, "Invalid selected page item"))?;
            if !equal(item)? {
                return Ok(false);
            }
        } else if field.items.iter().any(|i| i.hidden) {
            let mut found = None;
            for item in field.items.iter().filter(|i| i.kind == "data") {
                if equal(item)? {
                    if found.is_some_and(|hidden| hidden != item.hidden) {
                        return Err(refusal(
                            &table.part,
                            "Conflicting page item visibility is not modelled",
                        ));
                    }
                    found = Some(item.hidden);
                }
            }
            match found {
                Some(true) => return Ok(false),
                Some(false) => {}
                None => {
                    return Err(refusal(
                        &table.part,
                        "A new item in a filtered page field is not modelled",
                    ));
                }
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Orders that Excel 16.0.20625 gave on 23 December 2026 (dc-2y7n7).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_2y7n7__equal_totals_stand_in_the_order_of_excel() {
        for (hand, totals, up, down) in [
            ("abcde", "35559", "acdbe", "edbca"),
            ("edcba", "95553", "acbde", "ebdca"),
            ("caebd", "53955", "acdbe", "ebdca"),
            (
                "abcdefghijkl",
                "555555555555",
                "fgbhdiajekcl",
                "hljbgcidkeaf",
            ),
            ("abcdefghij", "4241241241", "djgebhcifa", "faichbedjg"),
        ] {
            let items: Vec<(char, f64)> = hand
                .chars()
                .zip(totals.chars().map(|digit| f64::from(digit as u32)))
                .collect();
            for (descending, expected) in [(false, up), (true, down)] {
                let mut sorted = items.clone();
                by_value(&mut sorted, |item| item.1, descending);
                assert_eq!(
                    sorted.iter().map(|item| item.0).collect::<String>(),
                    expected,
                    "{hand} {descending}"
                );
            }
        }
    }
}
