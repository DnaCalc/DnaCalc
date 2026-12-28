//! Resolve a pivot request to a displayed cell; values still come from the ordinary cell reader.
use super::*;
use calc_fml::PivotLookup as Lookup;
use calc_value::CoreRef;

fn equal(a: &str, b: &str) -> Option<bool> {
    calc_fml::text_order(
        &a.encode_utf16().collect::<Vec<_>>(),
        &b.encode_utf16().collect::<Vec<_>>(),
    )
    .map(|order| order == Ordering::Equal)
}

/// `shown` is the text of a date's label in its number format. A text is compared with it (Excel 16.0.20625, dc-2y7n7);
/// before the first layout of the session it is not known, and the date itself stands in.
fn matches_item(item: &PivotItem, shown: Option<&str>, value: &CalcValue) -> Option<bool> {
    match (item, value.core_ref()) {
        (PivotItem::Missing, CoreRef::Text(s)) => {
            Some(String::from_utf16(s.utf16_code_units()).ok()? == "(blank)")
        }
        (PivotItem::Text(a), CoreRef::Text(b)) => {
            equal(a, &String::from_utf16(b.utf16_code_units()).ok()?)
        }
        (PivotItem::Number(a), CoreRef::Text(b)) => {
            Some(*a == String::from_utf16(b.utf16_code_units()).ok()?)
        }
        (PivotItem::Date(a), CoreRef::Text(b)) => equal(
            shown.map_or_else(|| a.split('T').next(), Some)?,
            &String::from_utf16(b.utf16_code_units()).ok()?,
        ),
        (PivotItem::Number(a), CoreRef::Number(b)) => Some(a.parse::<f64>().ok()? == b),
        (PivotItem::Date(_), CoreRef::Number(b)) => Some(item.date_serial()? == b),
        (PivotItem::Boolean(a), CoreRef::Logical(b)) => Some(*a == b),
        (PivotItem::Other { .. } | PivotItem::Index(_), _) => None,
        _ => Some(false),
    }
}

/// The label of the date item at `index` of a field's items, as the host wrote it for the last layout.
fn date_text(table: &PivotTable, field: usize, index: u32) -> Option<&str> {
    let field = table.fields.get(field)?;
    field
        .date_texts
        .get(&field.items.get(index as usize)?.index?)
        .map(String::as_str)
}

fn visible_item<'a>(
    table: &PivotTable,
    cache: &'a PivotCache,
    field: usize,
    index: u32,
) -> Result<Option<&'a PivotItem>, ()> {
    let item = table
        .fields
        .get(field)
        .and_then(|f| f.items.get(index as usize))
        .ok_or(())?;
    if item.hidden || item.kind != "data" {
        return Ok(None);
    }
    item.index
        .and_then(|i| cache.fields.get(field)?.items.get(i as usize))
        .map(Some)
        .ok_or(())
}

/// Decode the compressed axis paths and find the displayed subtotal or item for the requested
/// prefix. An omitted inner field requires its visible subtotal, not a fresh calculation.
fn axis_position(
    table: &PivotTable,
    cache: &PivotCache,
    fields: &[i32],
    items: &[PivotAxisItem],
    wanted: &BTreeMap<usize, CalcValue>,
    measure: usize,
) -> Result<Option<usize>, ()> {
    if fields.is_empty() {
        return Ok(Some(0));
    }
    // Where a field has the number 5 and the text 5, "5" is the text (Excel 16.0.20625, pivot-edges.tsv).
    let texts: std::collections::BTreeSet<usize> = wanted
        .iter()
        .filter(|(field, value)| {
            matches!(value.core_ref(), CoreRef::Text(_))
                && cache.fields.get(**field).is_some_and(|field| {
                    field.items.iter().any(|item| {
                        matches!(item, PivotItem::Text(_))
                            && matches_item(item, None, value) == Some(true)
                    })
                })
        })
        .map(|(field, _)| *field)
        .collect();
    let mut prefix = Vec::<u32>::new();
    let mut found = None;
    for (position, axis) in items.iter().enumerate() {
        let repeat = axis.repeat as usize;
        if repeat > prefix.len() {
            return Err(());
        }
        prefix.truncate(repeat);
        prefix.extend_from_slice(&axis.indexes);
        if axis.kind == "grand" {
            if fields
                .iter()
                .filter(|&&f| f >= 0)
                .any(|f| wanted.contains_key(&(*f as usize)))
            {
                continue;
            }
            if fields.contains(&-2) && axis.data_index as usize != measure {
                continue;
            }
        } else {
            if axis.kind != "data" && axis.kind != "default" {
                continue;
            }
            if fields.iter().any(|&field| field >= 0)
                && !fields
                    .iter()
                    .any(|&field| field >= 0 && wanted.contains_key(&(field as usize)))
            {
                continue;
            }
            let mut matched = true;
            for (level, field) in fields.iter().enumerate() {
                if *field == -2 {
                    if prefix.get(level).copied().map(|value| value as usize) != Some(measure) {
                        matched = false;
                        break;
                    }
                    continue;
                }
                let field = usize::try_from(*field).map_err(|_| ())?;
                match (wanted.get(&field), prefix.get(level)) {
                    (None, None) => {}
                    (None, Some(_)) => {
                        matched = false;
                        break;
                    }
                    (Some(_), None) => {
                        matched = false;
                        break;
                    }
                    (Some(value), Some(index)) => {
                        let Some(key) = visible_item(table, cache, field, *index)? else {
                            matched = false;
                            break;
                        };
                        if matches!(key, PivotItem::Number(_)) && texts.contains(&field)
                            || !matches_item(key, date_text(table, field, *index), value)
                                .ok_or(())?
                        {
                            matched = false;
                            break;
                        }
                    }
                }
            }
            if !matched {
                continue;
            }
        }
        if found.replace(position).is_some() {
            return Err(());
        }
    }
    Ok(found)
}

/// The arguments that retrieve one visible worksheet PivotTable result.
#[derive(Clone, Debug)]
pub struct DataReference {
    /// The first cell of the PivotTable's output area.
    pub anchor: CellKey,
    /// The displayed value field's caption.
    pub measure: String,
    /// Ordered row and column field items, with subtotal and total fields omitted.
    pub items: Vec<(String, CalcValue)>,
}

// An item's repeat count keeps a prefix from the previous position. Walk back only as far
// as needed to recover that prefix, without decoding unrelated earlier paths in the axis.
fn path_at(items: &[PivotAxisItem], position: usize) -> Option<Vec<u32>> {
    let item = items.get(position)?;
    let mut path: Vec<_> = item.indexes.iter().rev().copied().collect();
    let mut needed = item.repeat as usize;
    for previous in items[..position].iter().rev() {
        if needed == 0 {
            break;
        }
        let repeat = previous.repeat as usize;
        if repeat <= needed {
            path.extend(
                previous
                    .indexes
                    .get(..needed - repeat)?
                    .iter()
                    .rev()
                    .copied(),
            );
            needed = repeat;
        }
    }
    path.reverse();
    (needed == 0).then_some(path)
}

fn pointed_axis(
    table: &PivotTable,
    cache: &PivotCache,
    fields: &[i32],
    items: &[PivotAxisItem],
    position: usize,
    filters: &mut Vec<(String, CalcValue)>,
) -> Option<Option<usize>> {
    if fields.is_empty() {
        return (position == 0).then_some(None);
    }
    let item = items.get(position)?;
    let has_measures = fields.contains(&-2);
    if item.kind == "grand" {
        return Some(has_measures.then_some(item.data_index as usize));
    }
    if !matches!(item.kind.as_str(), "data" | "default") {
        return None;
    }
    let path = path_at(items, position)?;
    if path.len() > fields.len() {
        return None;
    }
    let measure = if let Some(level) = fields.iter().position(|&field| field == -2) {
        Some(*path.get(level)? as usize)
    } else {
        None
    };
    let start = filters.len();
    for (&field, index) in fields.iter().zip(path) {
        if field == -2 {
            continue;
        }
        let field = usize::try_from(field).ok()?;
        let key = visible_item(table, cache, field, index).ok()??;
        let name = table.fields[field]
            .attributes
            .get("name")
            .unwrap_or(&cache.fields.get(field)?.name);
        let value = match key {
            PivotItem::Missing => CalcValue::text(ExcelText::from_interop_assignment("(blank)")),
            PivotItem::Number(_)
            | PivotItem::Text(_)
            | PivotItem::Date(_)
            | PivotItem::Boolean(_) => item_value(key).ok()?,
            _ => return None,
        };
        filters.push((name.clone(), value));
    }
    // A heading for an axis of ordinary fields can have no path. It holds no measure.
    if filters.len() == start && fields.iter().any(|&field| field >= 0) {
        return None;
    }
    Some(measure)
}

fn data_offset(table: &PivotTable, dimension: &str) -> Option<u32> {
    table.location.get(dimension)?.parse().ok()
}

/// Resolve a clicked worksheet PivotTable data cell into GETPIVOTDATA arguments.
pub fn data_reference(state: &PivotState, at: CellKey) -> Option<DataReference> {
    let mut tables = state
        .sheet(at.sheet())?
        .tables
        .iter()
        .filter(|table| table.area.contains(at));
    let table = tables.next()?;
    if table.collapsed
        || !table.unsupported.is_empty()
        || tables.next().is_some()
        || table
            .fields
            .iter()
            .any(|field| field.items.iter().any(|item| item.caption.is_some()))
    {
        return None;
    }
    let cache = state.caches.caches.get(&table.cache_id)?;
    if cache.source_type != "worksheet" || !cache.unsupported.is_empty() {
        return None;
    }
    let anchor = table.area.first();
    let row = at.row().checked_sub(
        anchor
            .row()
            .checked_add(data_offset(table, "firstDataRow")?)?,
    )?;
    let column = at.column().checked_sub(
        anchor
            .column()
            .checked_add(data_offset(table, "firstDataCol")?)?,
    )?;
    let mut items = Vec::new();
    let row = pointed_axis(
        table,
        cache,
        &table.row_fields,
        &table.row_items,
        row as usize,
        &mut items,
    )?;
    let column = pointed_axis(
        table,
        cache,
        &table.column_fields,
        &table.col_items,
        column as usize,
        &mut items,
    )?;
    let measure = match (row, column) {
        (Some(_), Some(_)) => return None,
        (Some(index), None) | (None, Some(index)) => index,
        (None, None) if table.data_fields.len() == 1 => 0,
        (None, None) => return None,
    };
    let data = table.data_fields.get(measure)?;
    let name = data
        .name
        .as_deref()
        .unwrap_or(&cache.fields.get(data.field as usize)?.name);
    (items.len() <= 126).then(|| DataReference {
        anchor,
        measure: name.into(),
        items,
    })
}

/// The source rows behind one value of a PivotTable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueDetail {
    /// The caption of the value field.
    pub measure: String,
    /// The fields that pick the rows, each with the text of its item: the row fields, the column fields, then the
    /// report filters. A filter with several items ticked has ` (+)` after the first of them.
    pub items: Vec<(String, String)>,
    /// The positions of the rows in the cache's records, in the order of the items on the rows and then the columns.
    pub records: Vec<usize>,
}

/// The field and item pairs that lead to one position of an axis, and the value field it names.
#[allow(clippy::type_complexity)]
fn axis_path(
    fields: &[i32],
    items: &[PivotAxisItem],
    position: usize,
) -> Option<(Vec<(usize, u32)>, Option<usize>)> {
    if fields.is_empty() {
        return (position == 0).then_some((Vec::new(), None));
    }
    let item = items.get(position)?;
    let has_measures = fields.contains(&-2);
    if item.kind == "grand" {
        return Some((Vec::new(), has_measures.then_some(item.data_index as usize)));
    }
    if !matches!(item.kind.as_str(), "data" | "default") {
        return None;
    }
    let path = path_at(items, position)?;
    let measure = match fields.iter().position(|&field| field == -2) {
        Some(level) => Some(*path.get(level)? as usize),
        None => None,
    };
    let steps: Vec<_> = fields
        .iter()
        .zip(path)
        .filter_map(|(&field, index)| Some((usize::try_from(field).ok()?, index)))
        .collect();
    // The heading of an axis with ordinary fields holds no value.
    (!steps.is_empty() || fields.iter().all(|&field| field < 0)).then_some((steps, measure))
}

/// The rows of `cache` behind the value at `at` (Excel 16.0.20625, dc-b4k8c); `None` for a cell of the table that is
/// no value. The cache must hold its records. Rows of an item that is hidden on an axis or left out by a report
/// filter are no part of any value.
pub fn value_detail(
    table: &PivotTable,
    cache: &PivotCache,
    at: CellKey,
) -> Result<Option<ValueDetail>, PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let first = table.area.first();
    let offset = |from: u32, to: u32, name| {
        data_offset(table, name).and_then(|skip| to.checked_sub(from.checked_add(skip)?))
    };
    let (Some(row), Some(column)) = (
        offset(first.row(), at.row(), "firstDataRow"),
        offset(first.column(), at.column(), "firstDataCol"),
    ) else {
        return Ok(None);
    };
    if table.collapsed || !table.area.contains(at) {
        return Ok(None);
    }
    let (Some((rows, by_row)), Some((columns, by_column))) = (
        axis_path(&table.row_fields, &table.row_items, row as usize),
        axis_path(&table.column_fields, &table.col_items, column as usize),
    ) else {
        return Ok(None);
    };
    let measure = match (by_row, by_column) {
        (Some(index), None) | (None, Some(index)) => index,
        (None, None) if table.data_fields.len() == 1 => 0,
        _ => return Ok(None),
    };
    let named = |field: usize| {
        table
            .fields
            .get(field)
            .and_then(|field| field.attributes.get("name"))
            .or_else(|| cache.fields.get(field).map(|field| &field.name))
            .cloned()
            .ok_or_else(|| bad("Invalid pivot field"))
    };
    let data = table
        .data_fields
        .get(measure)
        .ok_or_else(|| bad("Invalid value field"))?;
    let measure = data
        .name
        .clone()
        .map_or_else(|| named(data.field as usize), Ok)?;
    let mut items = Vec::new();
    for &(field, index) in rows.iter().chain(&columns) {
        items.push((
            named(field)?,
            super::item_label(table, cache, field, index as usize)?,
        ));
    }
    for page in &table.page_fields {
        let field = page.field as usize;
        let listed = &table
            .fields
            .get(field)
            .ok_or_else(|| bad("Invalid page field"))?
            .items;
        let mut shown = listed
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == "data" && !item.hidden);
        if let Some(only) = page.selected_item {
            items.push((
                named(field)?,
                super::item_label(table, cache, field, only as usize)?,
            ));
        } else if listed.iter().any(|item| item.hidden)
            && let Some((position, _)) = shown.next()
        {
            let more = if shown.next().is_some() { " (+)" } else { "" };
            items.push((
                named(field)?,
                super::item_label(table, cache, field, position)? + more,
            ));
        }
    }
    let axes: Vec<usize> = table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter_map(|&field| usize::try_from(field).ok())
        .collect();
    let folded = super::filter::one_spelling(table, cache);
    let cache = folded.as_ref().unwrap_or(cache);
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| bad("The source rows are not available"))?;
    let mut found = Vec::new();
    let passing = super::filter::passing(table, cache, snapshot)?;
    'records: for (index, record) in snapshot.records.iter().enumerate() {
        if !passing[index] || !super::records::page_allows(table, cache, record)? {
            continue;
        }
        let mut place = Vec::with_capacity(axes.len());
        for &field in &axes {
            let (_, shared) = super::records::axis_value(cache, record, field)?;
            let position = table
                .fields
                .get(field)
                .ok_or_else(|| bad("Invalid axis field"))?
                .items
                .iter()
                .position(|item| item.kind == "data" && item.index == Some(shared))
                .ok_or_else(|| bad("A source row has an item that the PivotTable does not list"))?;
            if table.fields[field].items[position].hidden
                || rows
                    .iter()
                    .chain(&columns)
                    .any(|&(on, wanted)| on == field && wanted as usize != position)
            {
                continue 'records;
            }
            place.push(position);
        }
        found.push((place, index));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let records = found.into_iter().map(|(_, index)| index).collect();
    Ok(Some(ValueDetail {
        measure,
        items,
        records,
    }))
}

/// Resolve measured errors for model pivots. Successful requests
/// still need the model-pivot walk and must not read the saved output cells as results.
pub(crate) fn invalid_model_request(
    state: &PivotState,
    data: &calc_doc_model::DataModel,
    model: &calc_fml::CubeModel,
    data_field: &str,
    reference: &[GridArea],
    filters: &[(String, CalcValue)],
) -> Option<Lookup> {
    if data.model_connection.is_none() || !data.other_connections.is_empty() {
        return None;
    }
    let mut tables = state
        .tables()
        .filter(|t| reference.iter().any(|a| a.intersection(t.area).is_some()));
    let table = tables.next()?;
    let &[row] = table.row_fields.as_slice() else {
        return None;
    };
    let column = match (model.tables.len(), table.column_fields.as_slice()) {
        (1, &[column]) if column >= 0 && column != row => Some(column),
        // M6 has one row hierarchy over a two-table model. Only its one-member errors
        // are resolved here. A successful lookup requires the model-pivot output.
        (2, []) if filters.len() == 1 => None,
        _ => return None,
    };
    if tables.next().is_some()
        || !table.unsupported.is_empty()
        || row < 0
        || table.data_fields.len() != 1
        || !table.page_fields.is_empty()
        || !table.filters.is_empty()
    {
        return None;
    }
    let cache = state.caches.caches.get(&table.cache_id)?;
    if cache.source_type != "external"
        || cache.source_connection_id.is_none()
        || cache.source_connection_id != data.model_connection_id
        || cache.unsupported.iter().any(|item| {
            !matches!(
                item.as_str(),
                "cacheHierarchies" | "dimensions" | "measureGroups" | "maps"
            )
        })
    {
        return None;
    }
    let quote = |name: &str| format!("[{}]", name.replace(']', "]]"));
    for index in std::iter::once(row)
        .chain(column)
        .map(|field| field as usize)
    {
        let field = cache.fields.get(index)?;
        if table
            .fields
            .get(index)
            .is_none_or(|field| field.items.is_empty())
            || !model.tables.iter().any(|source| {
                source.columns.iter().any(|member| {
                    let member = quote(&member.name);
                    let hierarchy = format!("{}.{member}", quote(&source.name));
                    equal(&field.name, &format!("{hierarchy}.{member}")) == Some(true)
                        && (column.is_some() || equal(&hierarchy, &filters[0].0) == Some(true))
                })
            })
        {
            return None;
        }
    }
    if table
        .fields
        .get(table.data_fields[0].field as usize)
        .is_none()
    {
        return None;
    }
    let offset = |name: &str| {
        table
            .location
            .get(name)
            .and_then(|value| value.parse::<u32>().ok())
    };
    if offset("firstDataRow")
        .and_then(|row| table.area.first().row().checked_add(row))
        .is_none_or(|row| row > table.area.last().row())
        || offset("firstDataCol")
            .and_then(|col| table.area.first().column().checked_add(col))
            .is_none_or(|col| col > table.area.last().column())
    {
        return None;
    }
    // The source connection and saved value field must both identify this retained model.
    let field = cache.fields.get(table.data_fields[0].field as usize)?;
    let held = model.pivot_measure(&field.name).ok()?;
    let missing = Lookup::Error(WorksheetErrorCode::Ref);
    let requested = match model.pivot_measure(data_field) {
        Ok(measure) => measure,
        Err(calc_fml::CubeFailure::Error(WorksheetErrorCode::Ref)) if column.is_some() => {
            return Some(missing);
        }
        Err(_) => return None,
    };
    if requested != held {
        return column.is_some().then_some(missing);
    }
    for (hierarchy, value) in filters {
        // A held CUBE member, or a non-text argument, may have separate Excel rules.
        if value.cube_value().is_some() {
            return None;
        }
        let CoreRef::Text(text) = value.core_ref() else {
            return None;
        };
        let Ok(text) = String::from_utf16(text.utf16_code_units()) else {
            return None;
        };
        match model.pivot_key(hierarchy, &text) {
            Ok(_) => {}
            Err(calc_fml::CubeFailure::Error(WorksheetErrorCode::Ref)) => return Some(missing),
            Err(_) => return None,
        }
    }
    None
}

/// Find the output cell for a data field and its field-item filters.
pub fn data_cell(
    state: &PivotState,
    data_field: &str,
    reference: &[GridArea],
    filters: &[(String, CalcValue)],
) -> Lookup {
    let missing = Lookup::Error(WorksheetErrorCode::Ref);
    let mut tables = state
        .tables()
        .filter(|t| reference.iter().any(|a| a.intersection(t.area).is_some()));
    let Some(table) = tables.next() else {
        return if state.sheets.values().any(|s| !s.issues.is_empty()) {
            Lookup::NotModelled
        } else {
            missing
        };
    };
    if tables.next().is_some() {
        return missing;
    }
    if !table.unsupported.is_empty() {
        return Lookup::NotModelled;
    }
    // Whether GETPIVOTDATA names a renamed item by its caption or its source value is not measured (dc-8wp.16).
    if table
        .fields
        .iter()
        .any(|field| field.items.iter().any(|item| item.caption.is_some()))
    {
        return Lookup::NotModelled;
    }
    if table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter(|&&f| f >= 0)
        .any(|&f| {
            table
                .fields
                .get(f as usize)
                .is_none_or(|field| field.items.is_empty())
        })
    {
        return Lookup::NotModelled;
    }
    let Some(cache) = state.caches.caches.get(&table.cache_id) else {
        return Lookup::NotModelled;
    };
    if !cache.unsupported.is_empty() {
        return Lookup::NotModelled;
    }
    let mut measure = None;
    for (i, data) in table.data_fields.iter().enumerate() {
        let Some(field) = cache.fields.get(data.field as usize) else {
            return Lookup::NotModelled;
        };
        match equal(data_field, data.name.as_deref().unwrap_or(&field.name)) {
            Some(true) => {
                measure = Some(i);
                break;
            }
            Some(false) => {}
            None => return Lookup::NotModelled,
        }
    }
    if measure.is_none() {
        for (i, data) in table.data_fields.iter().enumerate() {
            let Some(field) = cache.fields.get(data.field as usize) else {
                return Lookup::NotModelled;
            };
            match equal(data_field, &field.name) {
                Some(true) => {
                    measure = Some(i);
                    break;
                }
                Some(false) => {}
                None => return Lookup::NotModelled,
            }
        }
    }
    let Some(measure) = measure else {
        return missing;
    };
    let mut wanted: BTreeMap<usize, CalcValue> = BTreeMap::new();
    for (name, value) in filters {
        if matches!(value.core_ref(), CoreRef::Error(_)) {
            return missing;
        }
        let mut field = None;
        for (i, f) in cache.fields.iter().enumerate() {
            let base = equal(name, &f.name);
            let caption = table
                .fields
                .get(i)
                .and_then(|f| f.attributes.get("name"))
                .map(|caption| equal(name, caption))
                .unwrap_or(Some(false));
            if base == Some(true) || caption == Some(true) {
                field = Some(i);
                break;
            }
            if base.is_none() || caption.is_none() {
                return Lookup::NotModelled;
            }
        }
        let Some(field) = field else {
            return missing;
        };
        if let Some(previous) = wanted.get(&field) {
            let same = match (previous, value.core_ref()) {
                (v, CoreRef::Text(b)) => match v.core_ref() {
                    CoreRef::Text(a) => {
                        match calc_fml::text_order(a.utf16_code_units(), b.utf16_code_units()) {
                            Some(order) => order == Ordering::Equal,
                            None => return Lookup::NotModelled,
                        }
                    }
                    _ => false,
                },
                (v, CoreRef::Number(b)) => matches!(v.core_ref(), CoreRef::Number(a) if a == b),
                _ => false,
            };
            if !same {
                return missing;
            }
        } else {
            wanted.insert(field, value.clone());
        }
    }
    for page in &table.page_fields {
        if let Some(value) = wanted.remove(&(page.field as usize)) {
            let Some(item) = page
                .selected_item
                .and_then(|i| table.fields.get(page.field as usize)?.items.get(i as usize))
            else {
                return Lookup::NotModelled;
            };
            let Some(key) = item
                .index
                .and_then(|i| cache.fields.get(page.field as usize)?.items.get(i as usize))
            else {
                return Lookup::NotModelled;
            };
            match matches_item(
                key,
                date_text(
                    table,
                    page.field as usize,
                    page.selected_item.unwrap_or_default(),
                ),
                &value,
            ) {
                Some(true) => {}
                Some(false) => return missing,
                None => return Lookup::NotModelled,
            }
        }
    }
    if wanted.keys().any(|f| {
        !table.row_fields.contains(&(*f as i32)) && !table.column_fields.contains(&(*f as i32))
    }) {
        return missing;
    }
    let row = match axis_position(
        table,
        cache,
        &table.row_fields,
        &table.row_items,
        &wanted,
        measure,
    ) {
        Ok(Some(p)) => p,
        Ok(None) => return missing,
        Err(()) => return Lookup::NotModelled,
    };
    let col = match axis_position(
        table,
        cache,
        &table.column_fields,
        &table.col_items,
        &wanted,
        measure,
    ) {
        Ok(Some(p)) => p,
        Ok(None) => return missing,
        Err(()) => return Lookup::NotModelled,
    };
    let Some(r) = data_offset(table, "firstDataRow")
        .and_then(|r| table.area.first().row().checked_add(r))
        .and_then(|r| r.checked_add(row as u32))
    else {
        return Lookup::NotModelled;
    };
    let Some(c) = data_offset(table, "firstDataCol")
        .and_then(|c| table.area.first().column().checked_add(c))
        .and_then(|c| c.checked_add(col as u32))
    else {
        return Lookup::NotModelled;
    };
    match CellKey::new(table.area.sheet(), r, c) {
        Ok(at) if table.area.contains(at) => Lookup::Cell(at),
        _ => Lookup::NotModelled,
    }
}

/// The legacy form GETPIVOTDATA(pivot_table, name): a name is words naming the data field and
/// items of the one pivot table `reference` touches. A name that holds none of the pivot's names
/// (a data field's, a field's, an item's), as a run of whole words, names no cell: #N/A (Excel
/// 16.0.20527, the M3 oracle: at PvOne, "Row Labels", "[Region].[East]" and
/// "[Measures].[Sum of Amount]"). Whether a name that holds them finds its cell, and how its words
/// are read, is not measured: not modelled. An apostrophe ending a word is not counted in it, so
/// that a quoted item is still seen.
pub fn legacy_cell(state: &PivotState, name: &str, reference: &[GridArea]) -> Lookup {
    let mut tables = state
        .tables()
        .filter(|t| reference.iter().any(|a| a.intersection(t.area).is_some()));
    let (Some(table), None) = (tables.next(), tables.next()) else {
        return Lookup::NotModelled;
    };
    let Some(cache) = state.caches.caches.get(&table.cache_id) else {
        return Lookup::NotModelled;
    };
    if !table.unsupported.is_empty() || !cache.unsupported.is_empty() {
        return Lookup::NotModelled;
    }
    let words = |text: &str| -> Vec<String> {
        text.split(' ')
            .map(|w| w.trim_matches('\'').to_owned())
            .filter(|w| !w.is_empty())
            .collect()
    };
    let asked = words(name);
    // Some(true) when `pivot_name`'s words stand together in the name, None when the
    // comparison cannot say.
    let held = |pivot_name: &str| -> Option<bool> {
        let part = words(pivot_name);
        if part.is_empty() {
            return Some(false);
        }
        let mut found = false;
        for run in asked.windows(part.len()) {
            let mut all = true;
            for (a, b) in run.iter().zip(&part) {
                all &= equal(a, b)?;
            }
            found |= all;
        }
        Some(found)
    };
    let mut names: Vec<String> = cache.fields.iter().map(|f| f.name.clone()).collect();
    names.extend(table.data_fields.iter().filter_map(|d| d.name.clone()));
    names.extend(
        table
            .fields
            .iter()
            .filter_map(|f| f.attributes.get("name").cloned()),
    );
    let placed = table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter_map(|&f| usize::try_from(f).ok())
        .chain(table.page_fields.iter().map(|p| p.field as usize));
    for f in placed {
        let Some(field) = cache.fields.get(f) else {
            return Lookup::NotModelled;
        };
        if field.group.is_some() {
            return Lookup::NotModelled;
        }
        for item in &field.items {
            names.push(match item {
                PivotItem::Text(text) => text.clone(),
                PivotItem::Missing => "(blank)".to_owned(),
                PivotItem::Boolean(b) => (if *b { "TRUE" } else { "FALSE" }).to_owned(),
                // How a number, date or error item is spelled in a name is not measured.
                _ => return Lookup::NotModelled,
            });
        }
        if let Some(view) = table.fields.get(f) {
            names.extend(view.items.iter().filter_map(|item| item.caption.clone()));
        }
    }
    names.push("Grand Total".to_owned());
    for pivot_name in &names {
        match held(pivot_name) {
            Some(false) => {}
            _ => return Lookup::NotModelled,
        }
    }
    Lookup::Error(WorksheetErrorCode::NA)
}
