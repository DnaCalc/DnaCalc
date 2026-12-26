//! `Range.PivotCell` and what `Range.PivotField`, `PivotItem` and `LocationInTable` say of a cell of a PivotTable
//! (dc-3zb90).
use super::pivot_macros::{VALUE_ITEMS, number_of};
use super::report::report;
use super::*;
use crate::pivot_cell::{path, row_label_columns, row_label_level};
use InvokeKind::{Get, Method};
use calc_doc_model::pivot::{PivotAxisItem, PivotTable};
use calc_object_model::{PivotFieldKey, ReportItem};

/// `XlPivotCellType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Value = 0,
    Item = 1,
    Subtotal = 2,
    GrandTotal = 3,
    DataField = 4,
    Field = 5,
    PageItem = 6,
    CustomSubtotal = 7,
    DataPivotField = 8,
    Blank = 9,
}

/// `XlLocationInTable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Location {
    RowHeader = -4153,
    ColumnHeader = -4110,
    PageHeader = 2,
    DataHeader = 3,
    RowItem = 4,
    ColumnItem = 5,
    PageItem = 6,
    DataItem = 7,
    TableBody = 8,
}

/// The item of a report filter that shows all of them.
const ALL: u32 = u32::MAX;

/// A source field with the place of one of its items.
type Item = (u32, u32);

/// Which line of an axis a cell is on. The names of the fields have one that is no line of the PivotTable (Excel
/// 16.0.20729: its LineType is error 5).
type Line = (bool, Option<u32>);

/// What a cell of a PivotTable is, as Excel 16.0.20729 answered for sixteen layouts.
#[derive(Clone, Debug)]
struct Place {
    kind: Kind,
    location: Option<Location>,
    field: Option<PivotFieldKey>,
    item: Option<Item>,
    /// The items that a value stands for. Labels have none to give.
    items: Option<[Vec<Item>; 2]>,
    lines: [Option<Line>; 2],
    /// The function of a subtotal that is not the automatic one.
    function: Option<i32>,
}

fn blank() -> Place {
    Place { kind: Kind::Blank, location: None, field: None, item: None, items: None, lines: [None, None], function: None }
}

/// A cell that belongs to a value field: its name, a total's name or a value. The value field counts as an item here.
fn of_value(kind: Kind, location: Location, data: Option<u32>) -> Place {
    Place { kind, location: Some(location), field: data.map(PivotFieldKey::Data), item: data.map(|data| (VALUE_ITEMS, data)), ..blank() }
}

/// The items of the source fields that line `at` of an axis stands for.
fn items(table: &PivotTable, axis: &[i32], lines: &[PivotAxisItem], at: usize) -> Vec<Item> {
    axis.iter().zip(path(lines, at).unwrap_or_default())
        .filter_map(|(&field, place)| u32::try_from(field).ok().map(|field| (field, place)))
        .filter(|(field, place)| table.fields.get(*field as usize).is_some_and(|held| (*place as usize) < held.items.len()))
        .collect()
}

fn place(table: &PivotTable, at: CellKey) -> Place {
    if !table.area.contains(at) {
        return page_place(table, at);
    }
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
    let (row, column) = (at.row() - table.area.first().row(), at.column() - table.area.first().column());
    let (header, data_row, data_column) = (number("firstHeaderRow"), number("firstDataRow"), number("firstDataCol"));
    let (rows, columns) = (&table.row_items, &table.col_items);
    if empty(table) {
        return blank();
    }
    let single = (table.data_fields.len() == 1).then_some(0);
    let values_on = |axis: &[i32]| axis.contains(&-2);
    let source = |field: i32| u32::try_from(field).map_or(PivotFieldKey::Values, PivotFieldKey::Source);
    let (down, across) = (row.checked_sub(data_row).map(|down| down as usize), column.checked_sub(data_column).map(|across| across as usize));
    match (down, across) {
        (Some(down), Some(across)) => {
            let data = if values_on(&table.row_fields) { rows.get(down).map(|line| line.data_index) } else { columns.get(across).map(|line| line.data_index) };
            let mut place = of_value(Kind::Value, Location::TableBody, data.or(single));
            if [rows.get(down), columns.get(across)].into_iter().flatten().any(|line| line.kind == "blank") {
                place.kind = Kind::Blank;
                return place;
            }
            place.items = Some([items(table, &table.row_fields, rows, down), items(table, &table.column_fields, columns, across)]);
            place.lines = [
                values_on(&table.row_fields).then_some((false, Some(down as u32))),
                values_on(&table.column_fields).then_some((true, Some(across as u32))),
            ];
            place
        }
        (Some(down), None) => {
            let level = row_label_columns(table).iter().rposition(|held| *held == column);
            label(table, false, down, row_label_level(table, rows.get(down).unwrap_or(&PivotAxisItem::default()), column).or(level), Location::RowItem)
        }
        (None, Some(_)) if table.column_fields.is_empty() => of_value(Kind::DataField, Location::DataItem, single),
        (None, Some(across)) => match row.checked_sub(header) {
            Some(level) => label(table, true, across, Some(level as usize), Location::ColumnItem),
            None => {
                // The names of the column fields stand over their items.
                let Some(field) = table.column_fields.get(across).filter(|_| across == 0 || !compact(table)) else { return blank() };
                let mut place = named(table, source(*field), Location::ColumnHeader);
                place.lines[1] = Some((true, None));
                place
            }
        },
        (None, None) => {
            let level = row_label_columns(table).iter().position(|held| *held == column);
            if row + 1 == data_row && let Some(field) = level.and_then(|level| table.row_fields.get(level)) {
                let mut place = named(table, source(*field), Location::RowHeader);
                place.lines[0] = Some((false, None));
                return place;
            }
            if values_on(&table.row_fields) || values_on(&table.column_fields) {
                let mut place = named(table, PivotFieldKey::Values, Location::DataHeader);
                place.kind = Kind::Blank;
                place.lines[usize::from(!values_on(&table.row_fields))] = Some((!values_on(&table.row_fields), None));
                return place;
            }
            of_value(if (row, column) == (0, 0) { Kind::DataField } else { Kind::Blank }, Location::DataItem, single)
        }
    }
}

fn empty(table: &PivotTable) -> bool {
    table.data_fields.is_empty() && table.row_fields.is_empty() && table.column_fields.is_empty()
}

fn compact(table: &PivotTable) -> bool {
    table.attributes.get("compact").is_none_or(|value| value != "0" && value != "false")
}

/// The name of a field. "Row Labels" and "Column Labels" are no field's own name, so they count as blank.
fn named(table: &PivotTable, field: PivotFieldKey, location: Location) -> Place {
    let (kind, location) = match field {
        PivotFieldKey::Values => (Kind::DataPivotField, Location::DataHeader),
        _ if compact(table) => (Kind::Blank, location),
        _ => (Kind::Field, location),
    };
    Place { kind, location: Some(location), field: Some(field), ..blank() }
}

/// A label of an axis: an item, the name of a value field, or a total.
fn label(table: &PivotTable, across: bool, at: usize, level: Option<usize>, location: Location) -> Place {
    let (axis, lines) = if across { (&table.column_fields, &table.col_items) } else { (&table.row_fields, &table.row_items) };
    let Some(line) = lines.get(at).filter(|line| line.kind != "blank") else { return blank() };
    let values = axis.contains(&-2);
    let data = values.then_some(line.data_index).or((table.data_fields.len() == 1).then_some(0));
    let own = Some((across, Some(at as u32)));
    let mut place = if line.kind == "grand" {
        of_value(Kind::GrandTotal, Location::DataItem, data)
    } else if level.is_some_and(|level| axis.get(level) == Some(&-2)) && line.kind == "data" {
        of_value(Kind::DataField, Location::DataItem, data)
    } else {
        let held = items(table, axis, lines, at);
        let field = level.and_then(|level| axis.get(level)).and_then(|field| u32::try_from(*field).ok());
        let Some(item) = held.iter().find(|item| Some(item.0) == field).or(held.last()).copied() else { return blank() };
        let (kind, function) = match line.kind.as_str() {
            "data" => (Kind::Item, None),
            "default" => (Kind::Subtotal, None),
            kind => (Kind::CustomSubtotal, subtotal_function(kind)),
        };
        Place { kind, location: Some(location), field: Some(PivotFieldKey::Source(item.0)), item: Some(item), function, ..blank() }
    };
    if values || !matches!(place.kind, Kind::GrandTotal | Kind::DataField) {
        place.lines[usize::from(across)] = own;
    }
    place
}

/// `XlConsolidationFunction` of a subtotal's line.
fn subtotal_function(kind: &str) -> Option<i32> {
    Some(match kind {
        "sum" => -4157,
        "countA" => -4112,
        "avg" => -4106,
        "max" => -4136,
        "min" => -4139,
        "product" => -4149,
        "count" => -4113,
        "stdDev" => -4155,
        "stdDevP" => -4156,
        "var" => -4164,
        "varP" => -4165,
        _ => return None,
    })
}

/// A report filter: its name, or the item it shows.
fn page_place(table: &PivotTable, at: CellKey) -> Place {
    let (places, (rows, _)) = table.page_places(table.page_fields.len() as u32);
    let first = table.area.first();
    let Some(row) = (at.row() + rows + 1).checked_sub(first.row()) else { return blank() };
    let Some(column) = at.column().checked_sub(first.column()) else { return blank() };
    let Some((page, right)) = places.iter().position(|own| own.0 == row && own.1 == column / 3).filter(|_| column % 3 < 2).map(|index| (&table.page_fields[index], column % 3 == 1)) else {
        return blank();
    };
    let field = Some(PivotFieldKey::Source(page.field));
    if right {
        let item = Some((page.field, page.selected_item.unwrap_or(ALL)));
        Place { kind: Kind::PageItem, location: Some(Location::PageItem), field, item, ..blank() }
    } else {
        Place { kind: Kind::Field, location: Some(Location::PageHeader), field, ..blank() }
    }
}

fn unable(member: &str, class: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to get the {member} property of the {class} class"))
}

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() { Ok(()) } else { Err(geometry::bad_count()) }
}

impl WorkbookAutomation {
    pub(super) fn register_pivot_cells(handlers: &mut Handlers<Self>) {
        for member in ["PivotCell", "PivotField", "PivotItem", "LocationInTable"] {
            handlers.on("Range", member, Get, Self::pivot_place_of_range);
        }
        for member in [
            "PivotCellType", "DataField", "PivotField", "PivotItem", "PivotTable", "RowItems", "ColumnItems", "Range",
            "CustomSubtotalFunction", "PivotRowLine", "PivotColumnLine", "CellChanged", "DataSourceValue", "MDX",
        ] {
            handlers.on("PivotCell", member, Get, Self::pivot_cell_member);
        }
        handlers.on("PivotItemList", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.cell_items(t, |items| Ok(AutoValue::I4(items.len() as i32)))
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("PivotItemList", member, kind, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let at = geometry::integer(index)?;
                m.cell_items(t, |items| {
                    usize::try_from(at - 1).ok().and_then(|at| items.get(at)).cloned().map(AutoValue::Object).ok_or_else(|| unable("Item", "PivotItemList"))
                })
            });
        }
        for member in ["LineType", "Position"] {
            handlers.on("PivotLine", member, Get, |m, t, c| {
                no_args(c)?;
                let ReportItem::PivotLine(_, across, at) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                m.read_table_any(t, |_, table| {
                    let lines = if across { &table.col_items } else { &table.row_items };
                    let line = at.and_then(|at| lines.get(at as usize)).ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))?;
                    Ok(AutoValue::I4(match (c.member.name.as_str(), line.kind.as_str()) {
                        ("Position", _) => at.unwrap_or(0) as i32 + 1,
                        (_, "data") => 0,
                        (_, "grand") => 2,
                        (_, "blank") => 3,
                        _ => 1,
                    }))
                })
            });
        }
    }

    fn pivot_place_of_range(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_range(target, |_, meta, range, _| {
            let at = range.areas()[0].first();
            let refused = || AutoError::excel(1004, "Application-defined or object-defined error");
            let tables = super::pivot_tables::pivot_tables_on(meta.model.definitions().pivots(), at.sheet())?;
            let table = tables.iter().find(|table| on_table(table, at)).ok_or_else(refused)?;
            if call.member.name == "PivotCell" {
                return Ok(report(meta.workbook, at.sheet(), "PivotCell", ReportItem::PivotCell(table.part.clone(), at)));
            }
            Self::pivot_part_of(table, &place(table, at), meta.workbook, at, &call.member.name).ok_or_else(refused)
        })
    }

    /// The field, the item or the location that a cell has.
    fn pivot_part_of(table: &PivotTable, place: &Place, workbook: u64, at: CellKey, member: &str) -> Option<AutoValue> {
        match member {
            "LocationInTable" => Some(AutoValue::I4(place.location? as i32)),
            "PivotField" => Some(report(workbook, at.sheet(), "PivotField", ReportItem::PivotField(table.part.clone(), place.field?))),
            "PivotItem" => Self::pivot_item_of(table, place.item?, workbook, at),
            _ => None,
        }
    }

    fn pivot_item_of(table: &PivotTable, (field, item): Item, workbook: u64, at: CellKey) -> Option<AutoValue> {
        let number = match (field, item) {
            (VALUE_ITEMS, data) => Some(data),
            (_, ALL) => None,
            _ => Some(number_of(table, field, item as usize)?),
        };
        Some(report(workbook, at.sheet(), "PivotItem", ReportItem::PivotItem(table.part.clone(), field, number)))
    }

    fn pivot_cell_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (workbook, sheet, ReportItem::PivotCell(part, at)) = Self::report_key(target)? else { return Err(geometry::type_mismatch()) };
        let member = call.member.name.as_str();
        if member == "Range" {
            return self.with_target(target, |access, _| self.acquire(access, &ReferenceLike::cell(at), RangeAxis::Cells));
        }
        self.read_table_any(target, |_, table| {
            let place = place(table, at);
            let missing = || AutoError::excel(1004, "Application-defined or object-defined error");
            let line = |line: Option<Line>| {
                let (across, at) = line.ok_or_else(missing)?;
                Ok(report(workbook, sheet, "PivotLine", ReportItem::PivotLine(part.clone(), across, at)))
            };
            Ok(match member {
                "PivotCellType" => AutoValue::I4(place.kind as i32),
                "PivotTable" => report(workbook, sheet, "PivotTable", ReportItem::PivotTable(part.clone())),
                "DataField" => match place.field {
                    Some(field @ PivotFieldKey::Data(_)) => report(workbook, sheet, "PivotField", ReportItem::PivotField(part.clone(), field)),
                    _ => return Err(missing()),
                },
                "RowItems" | "ColumnItems" if place.items.is_some() => {
                    report(workbook, sheet, "PivotItemList", ReportItem::PivotItemList(part.clone(), at, member == "ColumnItems"))
                }
                "CustomSubtotalFunction" => AutoValue::I4(place.function.ok_or_else(missing)?),
                "PivotRowLine" => return line(place.lines[0]),
                "PivotColumnLine" => return line(place.lines[1]),
                // A value of a table that no OLAP source stands behind has no query (Excel 16.0.20729).
                "MDX" if empty(table) && at.row() > table.area.first().row() => AutoValue::text(" () "),
                "MDX" if place.kind == Kind::Value => return Err(AutoError::excel(440, "Automation error")),
                // The value field is an item to Range.PivotItem alone.
                "PivotItem" if place.item.is_some_and(|item| item.0 == VALUE_ITEMS) => return Err(missing()),
                _ => Self::pivot_part_of(table, &place, workbook, at, member).ok_or_else(missing)?,
            })
        })
    }

    fn cell_items(&self, target: &ObjectRef, mut read: impl FnMut(&[ObjectRef]) -> Reply) -> Reply {
        let (workbook, _, ReportItem::PivotItemList(_, at, across)) = Self::report_key(target)? else { return Err(geometry::type_mismatch()) };
        self.read_table_any(target, |_, table| {
            let [rows, columns] = place(table, at).items.unwrap_or_default();
            let held: Vec<_> = if across { columns } else { rows }.into_iter()
                .filter_map(|item| match Self::pivot_item_of(table, item, workbook, at)? {
                    AutoValue::Object(object) => Some(object),
                    _ => None,
                }).collect();
            read(&held)
        })
    }
}

/// Whether the cell is one of the PivotTable's own: in it, or a report filter over it.
pub(super) fn on_table(table: &PivotTable, at: CellKey) -> bool {
    table.area.contains(at) || page_place(table, at).kind != Kind::Blank
}
