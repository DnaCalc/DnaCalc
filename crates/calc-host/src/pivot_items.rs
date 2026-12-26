//! What the right-click menu of an item's label does with a PivotTable: the item takes another place, it alone stays or
//! goes, and its whole field expands or collapses (Excel 16.0.20625, dc-2y7n7).
use crate::pivot_expand::{Place, is_off, label_place};
use crate::pivot_filter::{field_choices, show_items};
use crate::{CellEdit, HostState, pivot::relayout_one};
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
    /// Expand to, or Collapse to: the item shows down to the items of this field, which are closed. A field at or above the
    /// label closes the item of it that the cell stands in.
    To(u32),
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

/// The item at the place `from` of `field` goes to the place `to`. A sorted field is sorted no more (Excel 16.0.20729,
/// dc-2y7n7.1).
pub(crate) fn move_item(host: &HostState, table: &PivotTable, field: usize, from: usize, to: usize) -> Result<Vec<CellEdit>, String> {
    let mut order: Vec<usize> = (0..table.fields[field].items.len()).collect();
    let item = order.remove(from);
    order.insert(to, item);
    relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        let saved = &mut changed.fields[field];
        saved.attributes.remove("sortType");
        (saved.sort_measure, saved.sort_at) = (None, Vec::new());
        saved.items = order.iter().map(|&at| saved.items[at].clone()).collect();
        Ok(())
    })
}

/// The items that stand beside the one at `place`, under the same item of the field before, in the order shown.
fn beside(table: &PivotTable, place: &Place<'_>) -> Vec<usize> {
    let lines = if place.columns { &table.col_items } else { &table.row_items };
    let lines = lines.iter().filter(|line| line.kind == "data");
    let mut groups = vec![Vec::new()];
    for line in lines {
        // A line names the levels that differ from the line before it.
        let same = line.repeat as usize;
        if same < place.level {
            groups.push(Vec::new());
        }
        if let Some(&item) = place.level.checked_sub(same).and_then(|at| line.indexes.get(at)) && let Some(group) = groups.last_mut() {
            group.push((std::ptr::from_ref(line), item as usize));
        }
    }
    groups.into_iter().find(|group| group.iter().any(|(line, _)| std::ptr::eq(*line, place.line)))
        .map(|group| group.into_iter().map(|(_, item)| item).collect()).unwrap_or_default()
}

/// Closes (`true`) or opens items, each a field and the place in its list. The subtotal's item goes with its whole field, as
/// in Excel's files. `None` when nothing changes.
fn turn(host: &HostState, table: &PivotTable, items: Vec<(usize, usize, bool)>) -> Result<Option<Vec<CellEdit>>, String> {
    let differs = |&(field, item, closed): &(usize, usize, bool)| {
        let item = &table.fields[field].items[item];
        item.kind == "data" && item.collapsed != closed
    };
    if !items.iter().any(differs) {
        return Ok(None);
    }
    relayout_one(host, host.model().definitions().pivots(), table, Some(table.area.sheet()), None, |changed, _| {
        for (field, item, closed) in items {
            changed.fields[field].items[item].collapsed = closed;
        }
        Ok(())
    }).map(Some)
}

pub fn pivot_item_label(host: &HostState, at: CellKey) -> Option<PivotItemLabel> {
    let table = table_at(host, at)?;
    let place = label_place(table, at)?;
    let choices = field_choices(host, table, place.field, &[place.field]).ok()?;
    let name = choices.items.iter().find(|item| item.0 == place.position)?.1.clone();
    let shown = beside(table, &place);
    let own = shown.iter().position(|item| *item == place.position)?;
    let moves = if is_held(table, place.field) { (false, false) } else { (own > 0, own + 1 < shown.len()) };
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
            if is_held(table, field) {
                return Err("The items of a field that a filter, a format or a calculation holds on to do not move this way in DNA Calc".into());
            }
            let shown = beside(table, &place);
            let own = shown.iter().position(|item| *item == place.position).ok_or("The PivotTable does not show the item")?;
            let to = match to {
                PivotItemMove::Beginning => shown.first(),
                PivotItemMove::Back => own.checked_sub(1).and_then(|own| shown.get(own)),
                PivotItemMove::Forward => shown.get(own + 1),
                PivotItemMove::End => shown.last(),
            };
            match to {
                Some(&to) if to != place.position => {
                    // The neighbour is the one that shows, and its place the one in the list of the field, whose order
                    // comes back when a sort ends (Excel 16.0.20729, dc-2y7n7).
                    move_item(host, table, field, place.position, to)?
                }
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
            // On the innermost field, Collapse takes the field above it.
            let field = match place.innermost() {
                false => field,
                true if expand => return Err("The items of the innermost field have nothing under them".into()),
                true => place.above(table).ok_or("The PivotTable has no field above this one")?.0,
            };
            let turned = (0..table.fields[field].items.len()).map(|item| (field, item, !expand)).collect();
            return turn(host, table, turned);
        }
        PivotItemEdit::To(to) => {
            let to = place.level_of(to as usize).ok_or("The PivotTable has no such field on this axis")?;
            let inner = place.innermost_at(to);
            if to <= place.level {
                // Nothing is under an item of the innermost field.
                let closed = place.item_at(table, to).filter(|_| !inner).map(|(field, item)| (field, item, true));
                return turn(host, table, closed.into_iter().collect());
            }
            // The item opens, with every item between it and the field, and those of the field close.
            let mut turned = vec![(field, place.position, false)];
            for level in place.level + 1..=to {
                let Some(field) = place.field_at(level).filter(|_| !inner || level < to) else { continue };
                turned.extend((0..table.fields[field].items.len()).map(|item| (field, item, level == to)));
            }
            return turn(host, table, turned);
        }
    };
    Ok(Some(edits))
}
