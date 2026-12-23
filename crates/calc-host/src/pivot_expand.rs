//! Expanding and collapsing the items of a PivotTable's rows, and the field that Excel's dialog Show Detail puts under
//! them (Excel 16.0.20625, docs/research/show-details-2026-12-23, dc-b4k8c).
use crate::{CellEdit, HostState, pivot::relayout_one};
use calc_doc_model::pivot::PivotTable;
use calc_value::CellKey;

const OWNER: &str = "dc-b4k8c";

/// The item whose label is in a cell of a PivotTable's rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotLabel {
    /// Whether the items under it show, or nothing when it is an item of the innermost field.
    pub expanded: Option<bool>,
    /// For an item of the innermost field, the source fields Excel offers to show under it, each with its name.
    pub fields: Vec<(usize, String)>,
    field: usize,
    position: usize,
}

fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at))
}

fn is_off(value: Option<&String>) -> bool {
    value.is_some_and(|value| value == "0" || value == "false")
}

/// The item whose row label `at` is, in a compact PivotTable that lets a person show details.
pub fn pivot_label(host: &HostState, at: CellKey) -> Option<PivotLabel> {
    let table = table_at(host, at)?;
    let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
    if table.collapsed
        || at.column() != table.area.first().column()
        || number("firstDataCol") != Some(1)
        || is_off(table.attributes.get("enableDrill"))
        || is_off(table.attributes.get("compact"))
    {
        return None;
    }
    let row = at.row().checked_sub(table.area.first().row() + number("firstDataRow")?)?;
    let item = table.row_items.get(row as usize)?;
    // In a compact table every row names one item: the outer fields' items stand in rows of their own.
    let ([position], "data") = (item.indexes.as_slice(), item.kind.as_str()) else { return None };
    let level = item.repeat as usize;
    let field = usize::try_from(*table.row_fields.get(level)?).ok()?;
    let held = table.fields.get(field)?.items.get(*position as usize)?;
    let innermost = level + 1 == table.row_fields.len();
    let fields = if innermost {
        let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id)?;
        let count = crate::pivot::worksheet_field_count(cache).unwrap_or(0);
        (0..count).filter(|field| !table.row_fields.contains(&(*field as i32)))
            .map(|field| (field, cache.fields[field].name.clone()))
            .collect()
    } else {
        Vec::new()
    };
    Some(PivotLabel { expanded: (!innermost).then_some(!held.collapsed), fields, field, position: *position as usize })
}

fn not_here() -> String {
    "Choose a row label of the PivotTable".into()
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

/// Put the source field `field` under the label at `at`, as the innermost field of the rows. A field that is on the
/// columns leaves them. Only the items under this label show; those under the others of its field are hidden.
pub fn prepare_pivot_inner_field(host: &HostState, at: CellKey, field: usize) -> Result<Vec<CellEdit>, String> {
    let label = pivot_label(host, at).ok_or_else(not_here)?;
    if !label.fields.iter().any(|(offered, _)| *offered == field) {
        return Err("Choose a field that is not on the rows".into());
    }
    let table = table_at(host, at).ok_or_else(not_here)?;
    if table.page_fields.iter().any(|page| page.field as usize == field) {
        return Err(format!("Moving a report filter to the rows this way is not modelled ({OWNER})"));
    }
    relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), Some(field), |changed, _| {
        changed.column_fields.retain(|column| *column != field as i32);
        changed.row_fields.push(field as i32);
        changed.fields[field].attributes.insert("axis".into(), "axisRow".into());
        for (position, item) in changed.fields[label.field].items.iter_mut().enumerate() {
            item.collapsed = item.kind == "data" && position != label.position;
        }
        Ok(())
    })
}
