//! What a cell of a PivotTable says for the right-click menu: the value field it shows, and what Sort orders from
//! there. Microsoft's page "Sort data in a PivotTable or PivotChart" describes it: from a value, the items of its row by
//! the values of its column.
use crate::pivot_filter::{field_choices, field_content, set_sort, sorted_by};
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
    /// The field whose items take another order, or from the name of one of several value fields the one it sums up: then
    /// the value fields take another order.
    pub field: usize,
    /// What decides the order: a value field's numbers, or the kind of the field's labels.
    pub content: ColumnContent,
    /// Whether the field is sorted this way now, and then whether from the largest down.
    pub sorted: Option<bool>,
}

/// One direction of Excel's window Sort By Value, for a cell with a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotValueSort {
    /// Left to Right: the items of the columns by the values of this row, and not those of the rows by this column.
    pub across: bool,
    /// The field whose items take another order.
    pub field: usize,
    /// Whether it is sorted this way now, and then whether from the largest down.
    pub sorted: Option<bool>,
    /// The items of the column or row whose values decide, from the outermost; none for the totals.
    pub items: Vec<String>,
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

/// What Left to Right orders from the total at `at`: the innermost items of its column by the values of its row.
fn across(table: &PivotTable, at: CellKey) -> Option<Order> {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let row = (at.row() - table.area.first().row()).checked_sub(number("firstDataRow")?)?;
    let column = (at.column() - table.area.first().column()).checked_sub(number("firstDataCol")?)?;
    let measure = read(table, at)?.0?;
    let at = if table.row_fields.is_empty() { Vec::new() } else { named(table, &table.row_fields, &path(&table.row_items, row as usize)?)? };
    let &(field, _) = named(table, &table.column_fields, &path(&table.col_items, column as usize)?)?.last()?;
    Some(Order { field: field as usize, measure: Some(measure), at })
}

fn read(table: &PivotTable, at: CellKey) -> Option<(Option<u32>, Option<Order>)> {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    let (row, column) = (at.row() - table.area.first().row(), at.column() - table.area.first().column());
    let (data_row, data_column) = (number("firstDataRow")?, number("firstDataCol")?);
    let by_label = |field: i32| u32::try_from(field).ok().map(|field| Order { field: field as usize, measure: None, at: Vec::new() });
    let labels = |line: &PivotAxisItem| line.kind == "data";
    match (row.checked_sub(data_row), column.checked_sub(data_column)) {
        (Some(row), Some(column)) if !table.data_fields.is_empty() => {
            // A table made here without fields on an axis keeps no line for its only row or column.
            let only = |fields: &[i32], items: &[PivotAxisItem], at: u32| fields.is_empty() && items.is_empty() && at == 0;
            let line = |fields: &[i32], items: &[PivotAxisItem], at: u32| {
                if only(fields, items, at) { Some(0) } else { items.get(at as usize).map(|item| item.data_index) }
            };
            let path = |fields: &[i32], items: &[PivotAxisItem], at: u32| {
                if only(fields, items, at) { Some(Vec::new()) } else { path(items, at as usize) }
            };
            let measure = if table.row_fields.contains(&-2) { line(&table.row_fields, &table.row_items, row)? } else { line(&table.column_fields, &table.col_items, column)? };
            let down = named(table, &table.row_fields, &path(&table.row_fields, &table.row_items, row)?)?;
            let across = named(table, &table.column_fields, &path(&table.column_fields, &table.col_items, column)?)?;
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
    // One value field's name sorts the items of one row field by its values, and with several row fields nothing (Excel
    // 16.0.20625 and 16.0.20729, dc-2y7n7). `sorts_values` has the case of several value fields.
    let order = match table.row_fields[..] {
        [field] if field >= 0 && table.data_fields.len() == 1 && table.column_fields.iter().all(|&field| field == -2) => named.map(|value| Order { field: field as usize, measure: Some(value), at: Vec::new() }),
        _ => None,
    };
    (named, named.is_some(), order)
}

/// From the name of one of several value fields, Sort puts the value fields themselves in the order of their names, and
/// sorts no other field (Excel 16.0.20729, dc-2y7n7).
fn sorts_values(table: &PivotTable, heading: bool) -> bool {
    heading && table.data_fields.len() > 1
}

/// The places of the value fields in the order of their names.
fn values_by_name(table: &PivotTable, descending: bool) -> Vec<usize> {
    let name = |at: usize| table.data_fields[at].name.as_deref().unwrap_or_default().encode_utf16().collect::<Vec<_>>();
    let mut order: Vec<usize> = (0..table.data_fields.len()).collect();
    order.sort_by(|&one, &other| {
        let (one, other) = (name(one), name(other));
        let order = calc_fml::text_order(&one, &other).unwrap_or_else(|| one.cmp(&other));
        if descending { order.reverse() } else { order }
    });
    order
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
    let sort = sort.or_else(|| {
        let field = table.data_fields.get(value? as usize).filter(|_| sorts_values(table, heading))?.field as usize;
        let sorted = [false, true].into_iter().find(|&descending| values_by_name(table, descending).is_sorted());
        Some(PivotCellSort { field, content: ColumnContent::Number, sorted })
    });
    Some(PivotCell { value, heading, label, sort })
}

/// The ways to sort from the total that the cell `at` shows, Top to Bottom first. Empty for another cell.
pub fn pivot_value_sorts(host: &HostState, at: CellKey) -> Vec<PivotValueSort> {
    let Some(table) = table_at(host, at) else { return Vec::new() };
    let (Some(_), false, down) = shown(host, table, at) else { return Vec::new() };
    let column = at.column() - table.area.first().column();
    let first = table.location.get("firstDataCol").and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
    // From the row of grand totals, Sort orders the columns.
    let down = down.filter(|down| table.row_fields.contains(&(down.field as i32)) && column >= first);
    [(false, down), (true, across(table, at))].into_iter().filter_map(|(across, order)| {
        let order = order?;
        let sorted = match sorted_by(table.fields.get(order.field)?) {
            PivotSort::Sorted { descending, by } if by == order.measure && table.fields[order.field].sort_at == order.at => Some(descending),
            _ => None,
        };
        let items = order.at.iter().map(|&(field, item)| {
            let field = field as usize;
            let place = table.fields.get(field)?.items.iter().position(|own| own.kind == "data" && own.index == Some(item))?;
            field_choices(host, table, field, &[field]).ok()?.items.into_iter().find(|own| own.0 == place).map(|own| own.1)
        }).collect::<Option<_>>()?;
        Some(PivotValueSort { across, field: order.field, sorted, items })
    }).collect()
}

/// Left to Right of Sort By Value: the items of the column of the total at `at` by the values of its row.
pub fn prepare_pivot_sort_across(host: &HostState, at: CellKey, descending: bool) -> Result<Option<Vec<CellEdit>>, String> {
    let table = table_at(host, at).ok_or("Select a cell of a PivotTable first")?;
    let order = across(table, at).ok_or("Select a value under a label of the columns")?;
    set_sort(host, table, order.field, PivotSort::Sorted { descending, by: order.measure }, order.at)
}

/// Sort from the cell `at` of a PivotTable: from a value, the items of its row by the values of its column; from a
/// label, the items of its field by their labels. `None` when nothing changes.
pub fn prepare_pivot_sort_from(host: &HostState, at: CellKey, descending: bool) -> Result<Option<Vec<CellEdit>>, String> {
    let table = table_at(host, at).ok_or("Select a cell of a PivotTable first")?;
    let (_, heading, order) = shown(host, table, at);
    if sorts_values(table, heading) {
        if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
            return Err("The worksheet is protected without Use PivotTable reports".into());
        }
        let order = values_by_name(table, descending);
        if order.is_sorted() {
            return Ok(None);
        }
        let values = order.into_iter().map(|at| {
            let data = &table.data_fields[at];
            crate::PivotValueField { existing: u32::try_from(at).ok(), field: data.field, subtotal: data.subtotal.clone(), caption: data.name.clone().unwrap_or_default() }
        }).collect();
        let pages = table.page_fields.iter().map(|page| page.field).collect();
        return crate::pivot::prepare_set_layout(
            host, table.area.sheet(), host.revision().get(), &table.part, table.row_fields.clone(), table.column_fields.clone(), pages, Some(values),
        ).map(Some);
    }
    let order = order.ok_or("Select a value or a label of the PivotTable to sort")?;
    set_sort(host, table, order.field, PivotSort::Sorted { descending, by: order.measure }, order.at)
}
