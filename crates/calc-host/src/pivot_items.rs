//! What the right-click menu of an item's label does with a PivotTable: the item takes another place, it alone stays or
//! goes, and its whole field expands or collapses (Excel 16.0.20625, dc-2y7n7).
use crate::pivot_expand::{is_off, label_place};
use crate::pivot_filter::{field_choices, show_items, sorted_by};
use crate::{CellEdit, HostState, PivotSort, pivot::relayout_one};
use calc_doc_model::pivot::PivotTable;
use calc_value::{CellKey, GridArea};

/// Where an item goes among those of its field that the table shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotItemMove {
    Beginning,
    /// Before the one that now stands before it.
    Back,
    Forward,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotItemEdit {
    Move(PivotItemMove),
    /// Keep Only Selected Items.
    Keep,
    /// Hide Selected Items.
    Hide,
    /// Show or hide what is under every item of the field.
    ExpandField(bool),
}

/// The item whose row or column label a cell shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotItemLabel {
    pub name: String,
    /// Whether the items under it show; nothing for an item of the innermost field.
    pub expanded: Option<bool>,
    /// Whether an item stands before it, and whether one stands after it. Neither where it cannot move.
    pub moves: (bool, bool),
    /// Its field has a filter.
    pub filtered: bool,
}

fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    host.model().definitions().pivots().sheet(at.sheet())?.tables.iter().find(|table| table.area.contains(at) && !table.collapsed)
}

/// Whether a report filter, a kept format or the base of a calculation names an item of `field` by its place.
pub(crate) fn is_held(table: &PivotTable, field: usize) -> bool {
    let based = |attribute: &str| table.data_fields.iter().any(|data| data.attributes.get(attribute).is_some_and(|value| *value == field.to_string()));
    !table.formats.is_empty()
        || table.page_fields.iter().any(|page| page.field as usize == field)
        || based("baseField") && table.data_fields.iter().any(|data| data.attributes.contains_key("showDataAs") || data.extended_show.is_some())
}

/// Whether an item of `field` can move from its label. A sorted field shows its items in another order than their own.
fn can_move(table: &PivotTable, field: usize) -> bool {
    table.fields.get(field).is_some_and(|saved| sorted_by(saved) == PivotSort::Manual) && !is_held(table, field)
}

/// The item at the place `from` of `field` goes to the place `to`. A sorted field is sorted no more (Excel 16.0.20729,
/// dc-2y7n7.1).
pub(crate) fn move_item(host: &HostState, table: &PivotTable, field: usize, from: usize, to: usize) -> Result<Vec<CellEdit>, String> {
    relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        let saved = &mut changed.fields[field];
        saved.attributes.remove("sortType");
        (saved.sort_measure, saved.sort_at) = (None, Vec::new());
        let items = &mut saved.items;
        let item = items.remove(from);
        items.insert(to, item);
        Ok(())
    })
}

/// The items of `field` that the table shows, by their places.
fn shown(table: &PivotTable, field: usize) -> Vec<usize> {
    table.fields[field].items.iter().enumerate().filter(|(_, item)| item.kind == "data" && !item.hidden).map(|(at, _)| at).collect()
}

pub fn pivot_item_label(host: &HostState, at: CellKey) -> Option<PivotItemLabel> {
    let table = table_at(host, at)?;
    let place = label_place(table, at)?;
    let choices = field_choices(host, table, place.field, &[place.field]).ok()?;
    let name = choices.items.iter().find(|item| item.0 == place.position)?.1.clone();
    let shown = shown(table, place.field);
    let own = shown.iter().position(|item| *item == place.position)?;
    let moves = if can_move(table, place.field) { (own > 0, own + 1 < shown.len()) } else { (false, false) };
    let expanded = (!place.innermost() && !is_off(table.attributes.get("enableDrill")))
        .then(|| !table.fields[place.field].items[place.position].collapsed);
    let filtered = choices.items.iter().any(|item| !item.2) || table.filters.iter().any(|filter| filter.field as usize == place.field);
    Some(PivotItemLabel { name, expanded, moves, filtered })
}

/// Changes the items of the field whose label `at` is; Keep and Hide take the labels in `areas`. `None` when nothing
/// changes.
pub fn prepare_pivot_items(host: &HostState, at: CellKey, areas: &[GridArea], edit: PivotItemEdit) -> Result<Option<Vec<CellEdit>>, String> {
    let table = table_at(host, at).ok_or("Select a cell of a PivotTable first")?;
    let place = label_place(table, at).ok_or("Select a row or column label of the PivotTable")?;
    let field = place.field;
    let edits = match edit {
        PivotItemEdit::Move(to) => {
            if !can_move(table, field) {
                return Err("The items of a sorted field, or of one that a filter, a format or a calculation holds on to, do not move this way in DNA Calc".into());
            }
            let shown = shown(table, field);
            let own = shown.iter().position(|item| *item == place.position).ok_or("The PivotTable does not show the item")?;
            let to = match to {
                PivotItemMove::Beginning => shown.first(),
                PivotItemMove::Back => own.checked_sub(1).and_then(|own| shown.get(own)),
                PivotItemMove::Forward => shown.get(own + 1),
                PivotItemMove::End => shown.last(),
            };
            match to {
                Some(&to) if to != place.position => move_item(host, table, field, place.position, to)?,
                _ => return Ok(None),
            }
        }
        PivotItemEdit::Keep | PivotItemEdit::Hide => {
            let chosen: Vec<usize> = areas.iter().filter(|area| area.sheet() == at.sheet())
                .filter_map(|area| table.area.intersection(*area))
                .flat_map(|area| (area.first().row()..=area.last().row()).flat_map(move |row| {
                    (area.first().column()..=area.last().column()).filter_map(move |column| CellKey::new(area.sheet(), row, column).ok())
                }))
                .filter_map(|cell| label_place(table, cell))
                .filter(|label| label.field == field)
                .map(|label| label.position)
                .chain([place.position])
                .collect();
            let choices = field_choices(host, table, field, &[field])?;
            let kept: Vec<usize> = choices.items.iter()
                .filter(|(position, _, shown)| *shown && chosen.contains(position) == (edit == PivotItemEdit::Keep))
                .map(|item| item.0).collect();
            return show_items(host, table, field, &kept, &choices);
        }
        PivotItemEdit::ExpandField(expand) => {
            if place.innermost() {
                return Err("The items of the innermost field have nothing under them".into());
            }
            if table.fields[field].items.iter().filter(|item| item.kind == "data").all(|item| item.collapsed != expand) {
                return Ok(None);
            }
            relayout_one(host, host.model().definitions().pivots(), table, Some(at.sheet()), None, |changed, _| {
                // The subtotal's item opens and closes with the others, as in Excel's files.
                for item in &mut changed.fields[field].items {
                    item.collapsed = !expand;
                }
                Ok(())
            })?
        }
    };
    Ok(Some(edits))
}
