//! Expanding and collapsing the items on a PivotTable's rows and columns, and the field that Excel's dialog Show Detail puts under
//! them (Excel 16.0.20625, docs/research/show-details-2026-12-23, dc-b4k8c).
use crate::{CellEdit, HostState, pivot::relayout_one, pivot_cell::{row_label_columns, row_label_level}};
use calc_doc_model::pivot::{PivotAxisItem, PivotTable};
use calc_value::CellKey;

const OWNER: &str = "dc-b4k8c";

/// The item whose label is in a cell of a PivotTable's rows or columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotLabel {
    /// Whether the items under it show, or nothing when it is an item of the innermost field.
    pub expanded: Option<bool>,
    /// For an item of the innermost field, the source fields Excel offers to show under it, each with its name.
    pub fields: Vec<(usize, String)>,
    field: usize,
    position: usize,
    columns: bool,
}

fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at))
}

pub(crate) fn is_off(value: Option<&String>) -> bool {
    value.is_some_and(|value| value == "0" || value == "false")
}

/// An item's place on an axis of its table.
pub(crate) struct Place<'a> {
    axis: &'a [i32],
    pub(crate) level: usize,
    pub(crate) field: usize,
    pub(crate) position: usize,
    pub(crate) columns: bool,
    /// The line of the axis that shows it.
    pub(crate) line: &'a PivotAxisItem,
}

impl Place<'_> {
    pub(crate) fn innermost(&self) -> bool {
        self.innermost_at(self.level)
    }

    /// Whether no field follows that of `level`: the names of the values are none.
    pub(crate) fn innermost_at(&self, level: usize) -> bool {
        !self.axis[level + 1..].iter().any(|&inner| inner >= 0)
    }

    pub(crate) fn level_of(&self, field: usize) -> Option<usize> {
        self.axis.iter().position(|&own| own == field as i32)
    }

    pub(crate) fn field_at(&self, level: usize) -> Option<usize> {
        usize::try_from(*self.axis.get(level)?).ok()
    }

    /// The field at `level` and the item of it that the label stands under, or is.
    pub(crate) fn item_at(&self, table: &PivotTable, level: usize) -> Option<(usize, usize)> {
        let lines = if self.columns { &table.col_items } else { &table.row_items };
        let own = lines.iter().position(|line| std::ptr::eq(line, self.line))?;
        // The last line that names an item of the level is the one: the lines after it repeat it.
        let item = lines[..=own].iter().rev().find_map(|line| line.indexes.get(level.checked_sub(line.repeat as usize)?))?;
        Some((self.field_at(level)?, *item as usize))
    }

    /// The field above that of the label, with the item that it stands under.
    pub(crate) fn above(&self, table: &PivotTable) -> Option<(usize, usize)> {
        (0..self.level).rev().find(|&level| self.field_at(level).is_some()).and_then(|level| self.item_at(table, level))
    }
}

/// The item whose row or column label `at` is, in a PivotTable that lets a person show details.
fn place(table: &PivotTable, at: CellKey) -> Option<Place<'_>> {
    label_place(table, at).filter(|_| !is_off(table.attributes.get("enableDrill")))
}

/// The item whose row or column label `at` is.
pub(crate) fn label_place(table: &PivotTable, at: CellKey) -> Option<Place<'_>> {
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    if table.collapsed || !table.area.contains(at) {
        return None;
    }
    let row = at.row() - table.area.first().row();
    let column = at.column() - table.area.first().column();
    let (data_row, data_column) = (number("firstDataRow")?, number("firstDataCol")?);
    let columns = column >= data_column;
    let (axis, level, position, line) = if columns {
        if row >= data_row {
            return None;
        }
        // Every column field has a header row of its own; an item names the levels that differ from the last one.
        let level = row.checked_sub(number("firstHeaderRow")?)? as usize;
        let item = table.col_items.get((column - data_column) as usize).filter(|item| item.kind == "data")?;
        (&table.column_fields, level, *item.indexes.get(level.checked_sub(item.repeat as usize)?)?, item)
    } else {
        let item = table.row_items.get(row.checked_sub(data_row)? as usize).filter(|item| item.kind == "data")?;
        let level = row_label_level(table, item, column)?;
        (&table.row_fields, level, *item.indexes.get(level - item.repeat as usize)?, item)
    };
    let (field, position) = (usize::try_from(*axis.get(level)?).ok()?, position as usize);
    table.fields.get(field)?.items.get(position)?;
    Some(Place { axis, level, field, position, columns, line })
}

/// What stands before a label of a PivotTable's rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotButton {
    /// A minus sign: the items under it show.
    Expanded,
    /// A plus sign: they are hidden.
    Collapsed,
    /// Nothing, but the text stands as far in as that of the labels with a button.
    Room,
}

/// The button before the label at `at`, where the table shows them (PivotTable Options, Show expand/collapse buttons).
pub fn pivot_button(host: &HostState, at: CellKey) -> Option<PivotButton> {
    let table = table_at(host, at)?;
    if !crate::pivot_design::on(&table.attributes, "showDrill", true) {
        return None;
    }
    let place = place(table, at)?;
    match place.innermost() {
        true => {
            let columns = if place.columns { Vec::new() } else { row_label_columns(table) };
            (place.level > 0 && !place.columns && columns[place.level - 1] == columns[place.level]).then_some(PivotButton::Room)
        }
        false if table.fields[place.field].items[place.position].collapsed => Some(PivotButton::Collapsed),
        false => Some(PivotButton::Expanded),
    }
}

/// The item whose row or column label `at` is, and what it can do.
pub fn pivot_label(host: &HostState, at: CellKey) -> Option<PivotLabel> {
    let table = table_at(host, at)?;
    let place = place(table, at)?;
    let innermost = place.innermost();
    let Place { axis, level, field, position, columns, .. } = place;
    let held = &table.fields[field].items[position];
    // Excel was asked for the fields under an innermost label in compact tables only.
    if innermost && (level + 1 < axis.len() || is_off(table.attributes.get("compact"))
        || table.location.get("firstDataCol").is_none_or(|count| count != "1"))
    {
        return None;
    }
    let fields = if innermost {
        let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id)?;
        let count = crate::pivot::worksheet_field_count(cache).unwrap_or(0);
        (0..count).filter(|field| !axis.contains(&(*field as i32)))
            .map(|field| (field, cache.fields[field].name.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let expanded = (!innermost).then_some(!held.collapsed);
    Some(PivotLabel { expanded, fields, field, position, columns })
}

fn not_here() -> String {
    "Choose a row or column label of the PivotTable".into()
}

/// Show or hide the items under the label at `at`. Nothing to do gives no edits.
pub fn prepare_pivot_expand(host: &HostState, at: CellKey, expand: bool) -> Result<Vec<CellEdit>, String> {
    let label = pivot_label(host, at).ok_or_else(not_here)?;
    let expanded = label.expanded.ok_or_else(not_here)?;
    if expanded == expand {
        return Ok(Vec::new());
    }
    let table = table_at(host, at).ok_or_else(not_here)?;
    relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), None, |changed, _| {
        changed.fields[label.field].items[label.position].collapsed = !expand;
        Ok(())
    })
}

/// Put the source field `field` under the label at `at`, as the innermost field of its axis. A field that is on the
/// other axis leaves it. Only the items under this label show; those under the others of its field are hidden.
pub fn prepare_pivot_inner_field(host: &HostState, at: CellKey, field: usize) -> Result<Vec<CellEdit>, String> {
    let label = pivot_label(host, at).ok_or_else(not_here)?;
    if !label.fields.iter().any(|(offered, _)| *offered == field) {
        return Err("Choose a field that is not on this axis".into());
    }
    let table = table_at(host, at).ok_or_else(not_here)?;
    if table.page_fields.iter().any(|page| page.field as usize == field) {
        return Err(format!("Moving a report filter this way is not modelled ({OWNER})"));
    }
    relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), Some(field), |changed, _| {
        let (from, to, axis) = if label.columns {
            (&mut changed.row_fields, &mut changed.column_fields, "axisCol")
        } else {
            (&mut changed.column_fields, &mut changed.row_fields, "axisRow")
        };
        from.retain(|other| *other != field as i32);
        to.push(field as i32);
        changed.fields[field].attributes.insert("axis".into(), axis.into());
        for (position, item) in changed.fields[label.field].items.iter_mut().enumerate() {
            // The subtotal's item is closed with the others, as in Excel's files.
            item.collapsed = position != label.position;
        }
        Ok(())
    })
}
