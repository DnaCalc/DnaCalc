//! Calculated items: items of a row or column field whose formula reads the values of other items of the field.
//!
//! What Excel 16.0.20729 shows (dc-2y7n7): the formula is worked out in every cell of the innermost lines, over what the
//! value field gives there, and the totals add up these cells with the others. So a table with calculated items is the
//! plain layout of one record for each of its innermost cells, with records of their own for the calculated ones.
use super::formula::{ItemFormula, ItemRead};
use super::*;
use std::collections::BTreeSet;

/// Excel's words for a value that can't stand beside calculated items.
pub const NO_AVERAGES: &str = "Averages, standard deviations, and variances are not supported when a PivotTable report has calculated items.";

/// Excel's words for chosen subtotals beside them (16.0.20729, dc-2y7n7).
pub const NO_CHOSEN_SUBTOTALS: &str = "Calculated items do not work with custom subtotals.";

/// Whether a field of the table has chosen subtotals in place of the automatic one.
pub fn has_chosen_subtotals(table: &PivotTable) -> bool {
    table.fields.iter().any(|field| {
        axis::CUSTOM_SUBTOTALS
            .iter()
            .any(|(flag, ..)| truthy(field.attributes.get(*flag), false))
    })
}

/// One value that the records of the innermost cells hold.
struct Column {
    /// The field of the source, and the function that puts its records together.
    field: usize,
    function: String,
    /// The field of the new records that holds it.
    target: usize,
}

struct Leaf {
    values: Vec<CalcValue>,
    record: Vec<PivotItem>,
}

/// The items of the axis fields of one innermost cell.
type Place = Vec<u32>;

struct Calculated {
    /// The place of its field in a [`Place`].
    at: usize,
    item: u32,
    formula: Option<ItemFormula>,
    /// The shown items of its field in their order.
    listed: Vec<u32>,
}

/// The values of the innermost cells.
struct Cells<'a> {
    cache: &'a PivotCache,
    numeric: &'a calc_value::NumericMode,
    calculated: Vec<Calculated>,
    leaves: BTreeMap<Place, Leaf>,
    known: BTreeMap<(Place, usize), CalcValue>,
    open: BTreeSet<(Place, usize)>,
}

impl Cells<'_> {
    /// The value of a column at a place. Where two calculated items meet, the one that comes last in the solve order gives
    /// it, and reads what the other one gives.
    fn value(&mut self, place: &Place, column: usize) -> Result<CalcValue, PivotIssue> {
        let Some(last) = self
            .calculated
            .iter()
            .rposition(|own| place[own.at] == own.item)
        else {
            return Ok(self
                .leaves
                .get(place)
                .map_or_else(CalcValue::empty, |leaf| leaf.values[column].clone()));
        };
        let key = (place.clone(), column);
        if let Some(value) = self.known.get(&key) {
            return Ok(value.clone());
        }
        let Some(formula) = &self.calculated[last].formula else {
            return Ok(CalcValue::empty());
        };
        if !self.open.insert(key.clone()) {
            // Formulas that read each other in a circle.
            return Ok(CalcValue::error(WorksheetErrorCode::Ref));
        }
        let (at, own) = (self.calculated[last].at, self.calculated[last].item);
        let mut values = Vec::new();
        for read in formula.reads.clone() {
            let listed = &self.calculated[last].listed;
            let nth = |place: Option<i64>| {
                place
                    .and_then(|place| listed.get(usize::try_from(place).ok()?.checked_sub(1)?))
                    .copied()
            };
            let item = match read {
                ItemRead::Item(item) => Some(item),
                ItemRead::Place(place) => nth(Some(place)),
                ItemRead::Beside(distance) => {
                    let here = listed
                        .iter()
                        .position(|item| *item == own)
                        .map(|here| here as i64 + 1);
                    nth(here.and_then(|here| here.checked_add(distance)))
                }
            };
            let value = match item {
                Some(item) => {
                    let mut read = place.clone();
                    read[at] = item;
                    self.value(&read, column)?
                }
                None => CalcValue::error(WorksheetErrorCode::Ref),
            };
            // An empty cell counts as zero.
            values.push(if matches!(value.core_ref(), calc_value::CoreRef::Empty) {
                CalcValue::number(0.0)
            } else {
                value
            });
        }
        let Some(formula) = &self.calculated[last].formula else {
            return Ok(CalcValue::empty());
        };
        let value = formula.value(self.cache, &values, self.numeric)?;
        self.open.remove(&key);
        self.known.insert(key, value.clone());
        Ok(value)
    }
}

fn as_item(value: &CalcValue) -> Result<PivotItem, PivotIssue> {
    Ok(match value.core_ref() {
        calc_value::CoreRef::Number(number) => PivotItem::Number(number.to_string()),
        calc_value::CoreRef::Error(error) => PivotItem::Error(error.excel_spelling().into()),
        calc_value::CoreRef::Empty => PivotItem::Missing,
        _ => {
            return Err(refusal(
                "pivot",
                "This value of a calculated item is not modelled",
            ));
        }
    })
}

/// The layout of `table`, with its calculated items.
pub(super) fn layout(table: &PivotTable, cache: &PivotCache) -> Result<PivotLayout, PivotIssue> {
    if cache.calculated_items.is_empty() {
        if table
            .fields
            .iter()
            .any(|field| field.items.iter().any(|item| item.calculated))
        {
            if cache
                .fields
                .iter()
                .any(|field| !field.formula_items.is_empty())
            {
                return Err(refusal(
                    &table.part,
                    "The calculated item definition is unavailable",
                ));
            }
            // A refresh found the name of the item among the records.
            let mut plain = table.clone();
            plain
                .fields
                .iter_mut()
                .flat_map(|field| &mut field.items)
                .for_each(|item| item.calculated = false);
            return filter::layout(&plain, cache);
        }
        return filter::layout(table, cache);
    }
    let unsorted = without_circular_sorts(table, cache)?;
    let table = unsorted.as_ref().unwrap_or(table);
    let (plain, records) = with_records(table, cache)?;
    let mut layout = filter::layout(&plain, &records)?;
    let next = &mut layout.table;
    next.fields.truncate(table.fields.len());
    for (field, source) in next.fields.iter_mut().zip(&cache.fields) {
        for item in &mut field.items {
            item.calculated = item.kind == "data"
                && item
                    .index
                    .is_some_and(|index| source.formula_items.contains(&index));
        }
    }
    for (data, own) in next.data_fields.iter_mut().zip(&table.data_fields) {
        data.field = own.field;
        data.name.clone_from(&own.name);
        data.subtotal.clone_from(&own.subtotal);
    }
    Ok(layout)
}

/// The table and the cache with a record for each innermost cell, among them those of the calculated items.
fn with_records(
    table: &PivotTable,
    cache: &PivotCache,
) -> Result<(PivotTable, PivotCache), PivotIssue> {
    let bad = |why: &str| refusal(&table.part, why);
    let mut plain = table.clone();
    for item in plain.fields.iter_mut().flat_map(|field| &mut field.items) {
        item.calculated = false;
    }
    let mut next = PivotCache {
        calculated_items: Vec::new(),
        ..cache.clone()
    };
    let snapshot = cache
        .snapshot
        .as_ref()
        .ok_or_else(|| bad("No explicit source refresh has run"))?;
    if table.fields.len() != cache.fields.len() {
        return Err(bad("Invalid pivot fields"));
    }
    // A group that stands beside the field it groups follows that field's items.
    let on_axes: Vec<usize> = table
        .row_fields
        .iter()
        .chain(&table.column_fields)
        .filter_map(|&field| usize::try_from(field).ok())
        .collect();
    if on_axes.iter().any(|&field| field >= cache.fields.len()) {
        return Err(bad("Invalid axis field"));
    }
    let groups = |field: usize| {
        cache.fields[field]
            .group
            .as_ref()
            .filter(|group| group.discrete.is_some())
            .and_then(|group| Some((group.base()?, group)))
    };
    let follows = |field: usize| {
        groups(field).is_some_and(|(base, _)| base != field && on_axes.contains(&base))
    };
    let axes: Vec<usize> = on_axes
        .iter()
        .copied()
        .filter(|&field| !follows(field))
        .collect();
    let rows = table
        .row_fields
        .iter()
        .filter(|&&field| usize::try_from(field).is_ok_and(|field| !follows(field)))
        .count();
    let used: Vec<&PivotCalculatedItem> = cache
        .calculated_items
        .iter()
        .filter(|item| axes.contains(&(item.field as usize)))
        .collect();
    if used.is_empty() {
        return Ok((plain, next));
    }
    if has_chosen_subtotals(table) {
        return Err(bad(NO_CHOSEN_SUBTOTALS));
    }

    // The values that the cells need: those of the value fields, and the sums that calculated fields read.
    let mut columns = Vec::<Column>::new();
    let mut width = cache.fields.len();
    for data in &mut plain.data_fields {
        let field = data.field as usize;
        let source = cache
            .fields
            .get(field)
            .ok_or_else(|| bad("Invalid value field"))?;
        if source.attributes.contains_key("formula") {
            for field in formula::FieldFormula::of(cache, field, table.area.first())?.reads {
                if !columns.iter().any(|column| column.target == field) {
                    columns.push(Column {
                        field,
                        function: "sum".into(),
                        target: field,
                    });
                }
            }
            continue;
        }
        let totals = match data.subtotal.as_str() {
            "sum" | "count" | "countNums" => "sum",
            own @ ("max" | "min" | "product") => own,
            _ => return Err(refusal(&table.part, NO_AVERAGES)),
        };
        if data.subtotal == "sum" {
            if !columns.iter().any(|column| column.target == field) {
                columns.push(Column {
                    field,
                    function: "sum".into(),
                    target: field,
                });
            }
            continue;
        }
        columns.push(Column {
            field,
            function: data.subtotal.clone(),
            target: width,
        });
        data.name.get_or_insert_with(|| source.name.clone());
        (data.field, data.subtotal) = (width as u32, totals.into());
        next.fields.push(PivotCacheField {
            name: format!("{}\u{1}{width}", source.name),
            shared_items: None,
            group: None,
            items: Vec::new(),
            unused_items: Vec::new(),
            formula_items: Vec::new(),
            attributes: [("databaseField".to_owned(), "0".to_owned())].into(),
        });
        plain.fields.push(PivotField::default());
        width += 1;
    }

    let folded = filter::one_spelling(table, cache);
    let source = folded
        .as_ref()
        .and_then(|cache| cache.snapshot.as_ref())
        .unwrap_or(snapshot);
    let (mut records, mut order) = (Vec::new(), Vec::<Place>::new());
    let mut totals = BTreeMap::<Place, (Vec<Total>, Vec<PivotItem>)>::new();
    // How the records name each item of the axes.
    let mut spelled = BTreeMap::<(usize, u32), PivotItem>::new();
    for record in &source.records {
        if !page_allows(table, cache, record)? {
            // It counts nowhere, but its items stay in the lists.
            let mut record = record.clone();
            record.resize(width, PivotItem::Missing);
            records.push(record);
            continue;
        }
        let mut place = Place::with_capacity(axes.len());
        for (at, &field) in axes.iter().enumerate() {
            let shared = records::axis_value(cache, record, field)?.1;
            spelled
                .entry((at, shared))
                .or_insert_with(|| record[field].clone());
            place.push(shared);
        }
        let (sums, _) = totals.entry(place.clone()).or_insert_with(|| {
            order.push(place);
            (vec![Total::default(); columns.len()], record.clone())
        });
        for (sum, column) in sums.iter_mut().zip(&columns) {
            sum.push(resolve(cache, record, column.field)?)?;
        }
    }
    let mut leaves = BTreeMap::new();
    for (place, (totals, record)) in totals {
        let unsafe_product = |(total, column): (&Total, &Column)| {
            !total.supports(&column.function) || !total.supports_grouped_product(&column.function)
        };
        if totals.iter().zip(&columns).any(unsafe_product) {
            return Err(bad(
                "This numeric input for the value function is not modelled",
            ));
        }
        let values = totals
            .iter()
            .zip(&columns)
            .map(|(total, column)| total.result(&column.function))
            .collect();
        leaves.insert(place, Leaf { values, record });
    }

    let mut calculated = Vec::new();
    for item in used {
        let field = item.field as usize;
        let formula = ItemFormula::of(cache, item, table.area.first())?;
        let by_place = formula.as_ref().is_some_and(|formula| {
            formula
                .reads
                .iter()
                .any(|read| !matches!(read, ItemRead::Item(_)))
        });
        let listed = if by_place {
            shown_items(table, cache, snapshot, field)?
        } else {
            Vec::new()
        };
        let at = axes
            .iter()
            .position(|&axis| axis == field)
            .unwrap_or_default();
        spelled.insert((at, item.item), PivotItem::Index(item.item));
        calculated.push(Calculated {
            at,
            item: item.item,
            formula,
            listed,
        });
    }
    // A calculated item stands wherever one of its field does, inside the same items of the fields around it.
    let lines = |across: std::ops::Range<usize>| {
        let mut lines: BTreeSet<Place> = leaves
            .keys()
            .map(|place| place[across.clone()].to_vec())
            .collect();
        for own in calculated.iter().filter(|own| across.contains(&own.at)) {
            let added: Vec<Place> = lines
                .iter()
                .map(|line| {
                    let mut line = line.clone();
                    line[own.at - across.start] = own.item;
                    line
                })
                .collect();
            lines.extend(added);
        }
        lines
    };
    let (down, across) = (lines(0..rows), lines(rows..axes.len()));
    if down.len() as u64 * across.len() as u64 > 500_000 {
        return Err(bad("The pivot has too many row and column combinations"));
    }
    let mut cells = Cells {
        cache,
        numeric: &snapshot.numeric,
        calculated,
        leaves,
        known: BTreeMap::new(),
        open: BTreeSet::new(),
    };
    let mut made = Vec::new();
    for down in &down {
        for across in &across {
            let place = [down.as_slice(), across].concat();
            if cells.calculated.iter().any(|own| place[own.at] == own.item) {
                made.push(place);
            }
        }
    }
    let pattern = order
        .first()
        .and_then(|place| cells.leaves.get(place))
        .map(|leaf| leaf.record.clone());
    for (place, new) in order
        .into_iter()
        .map(|place| (place, false))
        .chain(made.into_iter().map(|place| (place, true)))
    {
        let own = if new {
            None
        } else {
            cells.leaves.get(&place).map(|leaf| leaf.record.clone())
        };
        let Some(mut record) = own.or_else(|| pattern.clone()) else {
            continue;
        };
        record.resize(width, PivotItem::Missing);
        for (at, column) in columns.iter().enumerate() {
            record[column.target] = as_item(&cells.value(&place, at)?)?;
        }
        if new {
            for (at, &field) in axes.iter().enumerate() {
                record[field] = spelled
                    .get(&(at, place[at]))
                    .cloned()
                    .ok_or_else(|| bad("A pivot item has no cache item"))?;
            }
            for field in on_axes.iter().copied().filter(|&field| follows(field)) {
                let member = groups(field).and_then(|(base, group)| {
                    let at = axes.iter().position(|&axis| axis == base)?;
                    group.members()?.get(place[at] as usize).copied()
                });
                record[field] =
                    PivotItem::Index(member.ok_or_else(|| bad("A calculated item has no group"))?);
            }
        }
        records.push(record);
    }
    next.snapshot = Some(std::sync::Arc::new(PivotSnapshot {
        records,
        ..PivotSnapshot::clone(snapshot)
    }));
    Ok((plain, next))
}

/// The table without the sorts by a value of fields whose calculated items read others by their place in the order: Excel
/// keeps no such sort, and the items stay where they are. `None` when there is none.
fn without_circular_sorts(
    table: &PivotTable,
    cache: &PivotCache,
) -> Result<Option<PivotTable>, PivotIssue> {
    let mut unsorted = None;
    for item in &cache.calculated_items {
        let at = item.field as usize;
        if table
            .fields
            .get(at)
            .is_none_or(|field| field.sort_measure.is_none())
        {
            continue;
        }
        let by_place = |formula: ItemFormula| {
            formula
                .reads
                .iter()
                .any(|read| !matches!(read, ItemRead::Item(_)))
        };
        if ItemFormula::of(cache, item, table.area.first())?.is_some_and(by_place) {
            let field = &mut unsorted.get_or_insert_with(|| table.clone()).fields[at];
            (field.sort_measure, field.sort_at) = (None, Vec::new());
            field.attributes.remove("sortType");
        }
    }
    Ok(unsorted)
}

/// The items of a field that show, in their order.
fn shown_items(
    table: &PivotTable,
    cache: &PivotCache,
    snapshot: &PivotSnapshot,
    field: usize,
) -> Result<Vec<u32>, PivotIssue> {
    if table.fields[field].sort_measure.is_some() {
        let data = |item: &&PivotFieldItem| item.kind == "data" && !item.hidden && !item.missing;
        return Ok(table.fields[field]
            .items
            .iter()
            .filter(data)
            .filter_map(|item| item.index)
            .collect());
    }
    let mut listed = table.clone();
    listed.fields[field]
        .attributes
        .insert("showAll".into(), "0".into());
    let groups = field_groups(&listed, cache, snapshot, field, None)?;
    Ok(groups
        .into_iter()
        .filter(|group| !group.hidden)
        .map(|group| group.shared)
        .collect())
}
