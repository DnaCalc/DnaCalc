//! What a cell of a PivotTable says for the right-click menu: the value field it shows, and what Sort orders from
//! there. Microsoft's page "Sort data in a PivotTable or PivotChart" describes it: from a value, the items of its row by
//! the values of its column.
use crate::pivot_filter::{field_content, set_sort, sorted_by};
use crate::{CellEdit, ColumnContent, HostState, PivotSort};
use calc_doc_model::pivot::{PivotAxisItem, PivotTable};
use calc_value::CellKey;

/// A cell of a PivotTable, without its report filters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotCell {
    /// The value field whose total the cell shows, by its place among them.
    pub value: Option<u32>,
    /// The cell shows that value field's name and not a total.
    pub heading: bool,
    /// The source field of a row or a column whose label the cell shows.
    pub label: Option<u32>,
    pub sort: Option<PivotCellSort>,
}

/// What Sort orders from a cell of a PivotTable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotCellSort {
    /// The field whose items take another order.
    pub field: usize,
    /// What decides the order: a value field's numbers, or the kind of the field's labels.
    pub content: ColumnContent,
    /// Whether the field is sorted this way now, and then whether from the largest down.
    pub sorted: Option<bool>,
}

/// The order that Sort from a cell sets.
struct Order {
    field: usize,
    measure: Option<u32>,
    /// `PivotField::sort_at`.
    at: Vec<(u32, u32)>,
}

/// The items that a line of an axis stands for, from the outermost field inwards.
pub(crate) fn path(items: &[PivotAxisItem], at: usize) -> Option<Vec<u32>> {
    let mut path = Vec::new();
    for item in items.get(..=at)? {
        path.truncate(item.repeat as usize);
        path.extend(&item.indexes);
    }
    match items[at].kind.as_str() {
        "grand" => Some(Vec::new()),
        "blank" => None,
        _ => Some(path),
    }
}

/// The source fields on the axis that `path` names, each with its item in the cache.
fn named(table: &PivotTable, axis: &[i32], path: &[u32]) -> Option<Vec<(u32, u32)>> {
    axis.iter().zip(path).filter(|(field, _)| **field >= 0).map(|(&field, &place)| {
        Some((field as u32, table.fields.get(field as usize)?.items.get(place as usize)?.index?))
    }).collect()
}

/// The column of each row field's labels, from the table's first one. Fields in compact form share theirs with the next.
pub(crate) fn row_label_columns(table: &PivotTable) -> Vec<u32> {
    let mut next = 0;
    table.row_fields.iter().map(|&field| {
        let place = next;
        let compact = usize::try_from(field).ok().and_then(|field| table.fields.get(field))
            .is_none_or(|field| ["compact", "outline"].iter().all(|flag| field.attributes.get(*flag).is_none_or(|value| value != "0" && value != "false")));
        next += u32::from(!compact);
        place
    }).collect()
}

/// The row field whose label the line shows in this column of the table, by its place on the axis: the innermost one
/// where several share the column.
pub(crate) fn row_label_level(table: &PivotTable, line: &PivotAxisItem, column: u32) -> Option<usize> {
    let shown = line.repeat as usize..line.repeat as usize + line.indexes.len();
    row_label_columns(table).iter().enumerate().rev().find(|&(level, &place)| place == column && shown.contains(&level)).map(|(level, _)| level)
}

fn read(table: &PivotTable, at: CellKey) -> Option<(Option<u32>, Option<Order>)> {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let (row, column) = (at.row() - table.area.first().row(), at.column() - table.area.first().column());
    let (data_row, data_column) = (number("firstDataRow")?, number("firstDataCol")?);
    let by_label = |field: i32| u32::try_from(field).ok().map(|field| Order { field: field as usize, measure: None, at: Vec::new() });
    let labels = |line: &PivotAxisItem| line.kind == "data";
    match (row.checked_sub(data_row), column.checked_sub(data_column)) {
        (Some(row), Some(column)) if !table.data_fields.is_empty() => {
            let line = |items: &[PivotAxisItem], at: u32| items.get(at as usize).map(|item| item.data_index);
            let measure = if table.row_fields.contains(&-2) { line(&table.row_items, row)? } else { line(&table.col_items, column)? };
            let down = named(table, &table.row_fields, &path(&table.row_items, row as usize)?)?;
            let across = named(table, &table.column_fields, &path(&table.col_items, column as usize)?)?;
            // A row's innermost item is ordered with those beside it. The grand total row orders the columns.
            let order = match (down.last(), across.last()) {
                (Some(&(field, _)), _) => Some(Order { field: field as usize, measure: Some(measure), at: across }),
                (None, Some(&(field, _))) => Some(Order { field: field as usize, measure: Some(measure), at: Vec::new() }),
                (None, None) => None,
            };
            Some((Some(measure), order))
        }
        (Some(row), None) => {
            let line = table.row_items.get(row as usize)?;
            let level = Some(line).filter(|line| labels(line)).and_then(|line| row_label_level(table, line, column));
            Some((None, level.and_then(|level| by_label(table.row_fields[level]))))
        }
        (None, Some(column)) => {
            let line = table.col_items.get(column as usize)?;
            let level = number("firstHeaderRow").and_then(|first| row.checked_sub(first));
            let field = level.filter(|&level| labels(line) && (line.repeat..line.repeat + line.indexes.len() as u32).contains(&level))
                .and_then(|level| table.column_fields.get(level as usize));
            Some((None, field.and_then(|&field| by_label(field))))
        }
        _ => Some((None, None)),
    }
}

fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at) && !table.collapsed)
}

/// What `at` shows: a value field's total or, for `true`, its name, and what Sort orders from there.
fn shown(host: &HostState, table: &PivotTable, at: CellKey) -> (Option<u32>, bool, Option<Order>) {
    let (value, order) = read(table, at).unwrap_or_default();
    if value.is_some() || order.is_some() {
        return (value, false, order);
    }
    // A name of a value field is that of no other field, but an item can read the same.
    let named = crate::tables::cell_text(host, at).ok()
        .and_then(|text| table.data_fields.iter().position(|data| data.name.as_ref() == Some(&text)))
        .and_then(|value| u32::try_from(value).ok());
    // Excel 16.0.20625 sorts the items of one row field by the values under the name. With several fields it is not
    // known which of them (dc-2y7n7).
    let order = match table.row_fields[..] {
        [field] if field >= 0 && table.column_fields.iter().all(|&field| field == -2) => named.map(|value| Order { field: field as usize, measure: Some(value), at: Vec::new() }),
        _ => None,
    };
    (named, named.is_some(), order)
}

/// What the cell `at` of a PivotTable shows and sorts.
pub fn pivot_cell(host: &HostState, at: CellKey) -> Option<PivotCell> {
    let table = table_at(host, at)?;
    let (value, heading, order) = shown(host, table, at);
    let label = order.as_ref().filter(|order| order.measure.is_none()).and_then(|order| u32::try_from(order.field).ok());
    let sort = order.and_then(|order| {
        let saved = table.fields.get(order.field)?;
        let sorted = match sorted_by(saved) {
            PivotSort::Sorted { descending, by } if by == order.measure && saved.sort_at == order.at => Some(descending),
            _ => None,
        };
        let content = if order.measure.is_some() { ColumnContent::Number } else { field_content(host, table, order.field)? };
        Some(PivotCellSort { field: order.field, content, sorted })
    });
    Some(PivotCell { value, heading, label, sort })
}

/// Sort from the cell `at` of a PivotTable: from a value, the items of its row by the values of its column; from a
/// label, the items of its field by their labels. `None` when nothing changes.
pub fn prepare_pivot_sort_from(host: &HostState, at: CellKey, descending: bool) -> Result<Option<Vec<CellEdit>>, String> {
    let table = table_at(host, at).ok_or("Select a cell of a PivotTable first")?;
    let (.., order) = shown(host, table, at);
    let order = order.ok_or("Select a value or a label of the PivotTable to sort")?;
    set_sort(host, table, order.field, PivotSort::Sorted { descending, by: order.measure }, order.at)
}
