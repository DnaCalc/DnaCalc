//! What fills, borders, clears, filters and sorts the selected cells, and what inserts and deletes them.

use crate::movement::{LAST_COLUMN, LAST_ROW};
use super::{Edit, Given, Made, Make, SELECT_CELL, TO_FORMAT};
use calc_skin::grid::Area;
use calc_skin::{
    BorderSide, BorderStroke, CellFilter, CheckboxChange, ClearWhat, DeleteShift, FillDirection, InsertShift, ModelChange,
};

pub(super) fn make(command: &str) -> Option<Make> {
    Some(match command {
        "grid.fill-down" => |given| fill(given, FillDirection::Down),
        "grid.fill-right" => |given| fill(given, FillDirection::Right),
        "grid.fill-up" => |given| fill(given, FillDirection::Up),
        "grid.fill-left" => |given| fill(given, FillDirection::Left),
        "grid.flash-fill" => |given| Ok(Edit::Review(ModelChange::FlashFill { selected: given.one(TO_FILL)? })),

        "grid.all-borders" => |given| border(given, |selected| ModelChange::SetAllBorders { selected }),
        "grid.outline-border" => |given| border(given, |selected| ModelChange::SetOutlineBorder { selected }),
        "grid.thick-outside-borders" => |given| border(given, |selected| ModelChange::SetThickOutlineBorder { selected }),
        "grid.no-border" => |given| border(given, |selected| ModelChange::ClearBorders { selected }),
        "grid.top-border" => |given| side(given, BorderSide::Top),
        "grid.bottom-border" => |given| side(given, BorderSide::Bottom),
        "grid.left-border" => |given| side(given, BorderSide::Left),
        "grid.right-border" => |given| side(given, BorderSide::Right),
        "grid.double-bottom-border" => |given| across(given, false, BorderStroke::Double),
        "grid.thick-bottom-border" => |given| across(given, false, BorderStroke::Thick),
        "grid.top-bottom-border" => |given| across(given, true, BorderStroke::Thin),
        "grid.top-thick-bottom-border" => |given| across(given, true, BorderStroke::Thick),
        "grid.top-double-bottom-border" => |given| across(given, true, BorderStroke::Double),

        "grid.clear-contents" => |given| Ok(Edit::Change(ModelChange::ClearContents { areas: given.some(TO_CLEAR)? })),
        "grid.clear-all" => |given| clear(given, ClearWhat::All),
        "grid.clear-formats" => |given| clear(given, ClearWhat::Formats),
        "grid.clear-rules" => |given| clear(given, ClearWhat::ConditionalRules),

        "grid.clear-notes" => |given| clear(given, ClearWhat::Notes),
        "grid.clear-hyperlinks" => |given| clear(given, ClearWhat::Links),
        "grid.remove-hyperlinks" => |given| clear(given, ClearWhat::LinksAndFormats),

        // The host steps each cell from its own level.
        "grid.increase-indent" => |given| indent(given, true),
        "grid.decrease-indent" => |given| indent(given, false),
        "grid.insert-checkboxes" => |given| {
            let areas = given.some("Select worksheet cells first.")?;
            Ok(Edit::Change(ModelChange::Checkboxes { areas, change: CheckboxChange::Insert }))
        },

        "classic.insert" => |given| shift(given, INSERT),
        "classic.delete" => |given| shift(given, DELETE),
        "classic.insert-rows" => |given| insert(given, InsertShift::EntireRow),
        "classic.insert-columns" => |given| insert(given, InsertShift::EntireColumn),
        "classic.delete-rows" => |given| delete(given, DeleteShift::EntireRow),
        "classic.delete-columns" => |given| delete(given, DeleteShift::EntireColumn),

        "grid.toggle-filter" => |given| {
            let selected = given.one("Select one worksheet range to filter.")?;
            Ok(Edit::Change(ModelChange::ToggleAutoFilter { selected }))
        },
        "grid.reapply-filter" => |given| Ok(Edit::Change(ModelChange::ReapplyFilter { at: given.cell(SELECT_CELL)? })),
        "grid.clear-filter" => |given| Ok(Edit::Change(ModelChange::ClearFilter { at: given.cell(SELECT_CELL)? })),
        "grid.filter-cell-value" => |given| filter(given, CellFilter::Value),
        "grid.filter-cell-color" => |given| filter(given, CellFilter::Fill),
        "grid.filter-font-color" => |given| filter(given, CellFilter::Font),
        "grid.filter-icon" => |given| filter(given, CellFilter::Icon),
        "grid.sort-fill" => |given| on_top(given, CellFilter::Fill),
        "grid.sort-font" => |given| on_top(given, CellFilter::Font),
        "grid.sort-icon" => |given| on_top(given, CellFilter::Icon),
        _ => return None,
    })
}

const TO_FILL: &str = "Select one worksheet range to fill.";
const TO_BORDER: &str = "Select one worksheet range to format.";
const TO_CLEAR: &str = "Select worksheet cells to clear.";

/// The rows (`true`) or the columns (`false`) that a range is, whole. The entire sheet is neither: Insert and Delete ask.
pub fn whole_rows(area: &Area) -> Option<bool> {
    let rows = (area.0.3, area.1.3) == (1, LAST_COLUMN);
    let columns = (area.0.2, area.1.2) == (1, LAST_ROW);
    (rows != columns).then_some(rows)
}

/// A range with more rows than columns shifts sideways unless told otherwise, any other up or down.
pub fn shifts_sideways(area: &Area) -> bool {
    area.1.2 - area.0.2 > area.1.3 - area.0.3
}

fn fill(given: &Given, direction: FillDirection) -> Made {
    Ok(Edit::Change(ModelChange::FillRange { selected: given.one(TO_FILL)?, direction }))
}

fn border(given: &Given, change: fn(Area) -> ModelChange) -> Made {
    Ok(Edit::Change(change(given.one(TO_BORDER)?)))
}

fn side(given: &Given, side: BorderSide) -> Made {
    Ok(Edit::Change(ModelChange::SetSideBorder { selected: given.one(TO_BORDER)?, side }))
}

fn across(given: &Given, top: bool, bottom: BorderStroke) -> Made {
    Ok(Edit::Change(ModelChange::SetHorizontalBorders { selected: given.one(TO_BORDER)?, top, bottom }))
}

fn clear(given: &Given, what: ClearWhat) -> Made {
    Ok(Edit::Change(ModelChange::Clear { areas: given.some(TO_CLEAR)?, what }))
}

fn indent(given: &Given, more: bool) -> Made {
    Ok(Edit::Change(ModelChange::StepIndent { areas: given.some(TO_FORMAT)?, more }))
}

fn insert(given: &Given, shift: InsertShift) -> Made {
    Ok(Edit::Change(ModelChange::InsertCells { selected: moved(given)?, shift }))
}

fn delete(given: &Given, shift: DeleteShift) -> Made {
    Ok(Edit::Change(ModelChange::DeleteCells { selected: moved(given)?, shift }))
}

fn moved(given: &Given) -> Result<Area, &'static str> {
    given.some("Select worksheet cells first.")?;
    given.one("This action won't work on multiple selections.")
}

/// A command for whole rows, the one for whole columns, and the one that asks how the cells around any other range move.
type Shifts = (Make, Make, &'static str);

const INSERT: Shifts =
    (|given| insert(given, InsertShift::EntireRow), |given| insert(given, InsertShift::EntireColumn), "classic.insert-cells");
const DELETE: Shifts =
    (|given| delete(given, DeleteShift::EntireRow), |given| delete(given, DeleteShift::EntireColumn), "classic.delete-cells");

fn shift(given: &Given, (rows, columns, ask): Shifts) -> Made {
    match whole_rows(&moved(given)?) {
        Some(true) => rows(given),
        Some(false) => columns(given),
        None => Ok(Edit::Ask(ask)),
    }
}

fn filter(given: &Given, by: CellFilter) -> Made {
    Ok(Edit::Change(ModelChange::FilterByCell { at: given.cell(SELECT_CELL)?, by }))
}

fn on_top(given: &Given, by: CellFilter) -> Made {
    let selected = given.one("Select one range to sort.")?;
    Ok(Edit::Review(ModelChange::SortOnTop { selected, at: given.cell(SELECT_CELL)?, by }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::Key;

    #[test]
    fn whole_rows_and_columns_need_no_question() {
        let area = |rows: (u32, u32), columns: (u32, u32)| Area(Key(1, 0, rows.0, columns.0), Key(1, 0, rows.1, columns.1));
        assert_eq!(whole_rows(&area((2, 3), (1, LAST_COLUMN))), Some(true));
        assert_eq!(whole_rows(&area((1, LAST_ROW), (2, 2))), Some(false));
        assert_eq!(whole_rows(&area((1, LAST_ROW), (1, LAST_COLUMN))), None);
        assert_eq!(whole_rows(&area((2, 3), (1, 5))), None);
        assert!(shifts_sideways(&area((1, 3), (1, 2))) && !shifts_sideways(&area((1, 2), (1, 2))));
    }
}
