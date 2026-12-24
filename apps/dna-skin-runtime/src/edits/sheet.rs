//! Rows and columns, the look of the sheet in the window, its outline, and the sheets of the workbook.

use super::cells::whole_rows;
use super::formats::number;
use super::{Edit, Given, Made, Make, READING};
use crate::colors;
use crate::movement::LAST_COLUMN;
use calc_skin::grid::{Area, Sheet};
use calc_skin::{FreezeBand, ModelChange, Operation, SheetViewMode, SourceRef, WorkbookId};
use serde_json::Value;

pub(super) fn make(command: &str) -> Option<Make> {
    Some(match command {
        "grid.hide-rows" => |given| hide(given, true, true),
        "grid.unhide-rows" => |given| hide(given, true, false),
        "grid.hide-columns" => |given| hide(given, false, true),
        "grid.unhide-columns" => |given| hide(given, false, false),

        "grid.freeze-panes" => |given| freeze(given, None),
        "grid.freeze-top-row" => |given| freeze(given, Some(FreezeBand::TopRow)),
        "grid.freeze-first-column" => |given| freeze(given, Some(FreezeBand::FirstColumn)),
        "grid.toggle-formulas" => |given| view(given, |workbook, sheet| Operation::ToggleFormulas { workbook, sheet }),
        "grid.toggle-gridlines" => |given| view(given, |workbook, sheet| Operation::ToggleGridlines { workbook, sheet }),
        "grid.toggle-headings" => |given| view(given, |workbook, sheet| Operation::ToggleHeadings { workbook, sheet }),
        "grid.toggle-outline-symbols" => |given| {
            view(given, |workbook, sheet| Operation::ToggleOutlineSymbols { workbook, sheet })
        },
        "grid.view-normal" => |given| mode(given, SheetViewMode::Normal),
        "grid.view-page-layout" => |given| mode(given, SheetViewMode::PageLayout),
        "grid.view-page-break-preview" => |given| mode(given, SheetViewMode::PageBreakPreview),
        "grid.zoom-in" => |given| zoom_step(given, true),
        "grid.zoom-out" => |given| zoom_step(given, false),
        "grid.zoom" => |given| {
            let (percent, sheet) = (percent(given.args)?, given.worksheet(NO_WORKSHEET)?);
            Ok(Edit::Operate(Operation::SetWorksheetZoom { workbook: given.workbook, sheet, percent }))
        },

        "grid.group" => |given| outline(given, "classic.group-cells"),
        "grid.ungroup" => |given| outline(given, "classic.ungroup-cells"),
        "grid.show-detail" => |given| outline(given, "classic.show-detail-cells"),
        "grid.hide-detail" => |given| outline(given, "classic.hide-detail-cells"),
        "grid.clear-outline" => |given| Ok(Edit::Change(ModelChange::ClearOutline { sheet: given.worksheet(OPEN)? })),
        "grid.auto-outline" => |given| {
            // One cell stands for the whole worksheet.
            let area = given.selected.first().copied().filter(|area| area.0 != area.1);
            Ok(Edit::Change(ModelChange::AutoOutline { sheet: given.worksheet(OPEN)?, area }))
        },
        // Keeping none of the rules removes them all.
        "grid.clear-sheet-rules" => |given| {
            Ok(Edit::Change(ModelChange::ArrangeConditionalRules { sheet: given.worksheet(OPEN)?, order: Vec::new() }))
        },

        // Excel shows the worksheet it inserts. The host does, and its reply says so.
        "grid.insert-worksheet" => |given| {
            Ok(Edit::Change(ModelChange::InsertWorksheetBefore { before: given.sheet.ok_or(NO_SHEET)? }))
        },
        "grid.new-worksheet" => |given| {
            Ok(Edit::Change(ModelChange::InsertWorksheetAfter { after: given.sheet.ok_or(NO_SHEET)? }))
        },
        "classic.hide-sheet" => |given| {
            Ok(Edit::Change(ModelChange::SetSheetHidden { sheet: given.sheet.ok_or(NO_SHEET)?, hidden: true }))
        },
        // A color as the palette states it, or automatic for none.
        "classic.set-tab-color" => |given| {
            let color = match given.args.as_str().unwrap_or_default() {
                "automatic" => None,
                value => Some(colors::parse(value.trim_start_matches('#')).ok_or(super::formats::NO_COLOR)?),
            };
            Ok(Edit::Change(ModelChange::SetTabColor { sheet: given.sheet.ok_or(NO_SHEET)?, color }))
        },

        "calc.calculate-sheet" => |given| {
            let sheet = given.worksheet("Select a worksheet cell.")?;
            Ok(Edit::Operate(Operation::Calculate { scope: SourceRef::Sheet(sheet) }))
        },
        "calc.refresh-all" => |given| Ok(Edit::Operate(Operation::RefreshAll { workbook: given.workbook })),
        _ => return None,
    })
}

const NO_SHEET: &str = "Select a sheet first.";
const NO_WORKSHEET: &str = "No worksheet is selected.";
const OPEN: &str = "Open a worksheet first.";
const TO_OUTLINE: &str = "Select worksheet rows or columns first.";

/// The answer to the question of a command that asks "rows or columns?" for a range of cells, such as
/// `classic.group-cells`. `None` for a command that doesn't ask it.
pub fn outlined(ask: &str, area: Area, rows: bool) -> Option<ModelChange> {
    let Area(from, to) = area;
    let (sheet, (first, last)) = (Sheet(from.0, from.1), if rows { (from.2, to.2) } else { (from.3, to.3) });
    Some(match ask {
        "classic.group-cells" => ModelChange::GroupBands { sheet, rows, first, last, group: true },
        "classic.ungroup-cells" => ModelChange::GroupBands { sheet, rows, first, last, group: false },
        "classic.show-detail-cells" => ModelChange::OutlineDetail { sheet, rows, first, last, show: true },
        "classic.hide-detail-cells" => ModelChange::OutlineDetail { sheet, rows, first, last, show: false },
        _ => return None,
    })
}

fn outline(given: &Given, ask: &'static str) -> Made {
    given.some(TO_OUTLINE)?;
    let area = given.one("Group or ungroup one range of whole rows or whole columns at a time.")?;
    // The whole sheet counts as its rows.
    let rows = if (area.0.3, area.1.3) == (1, LAST_COLUMN) { Some(true) } else { whole_rows(&area) };
    Ok(rows.and_then(|rows| outlined(ask, area, rows)).map_or(Edit::Ask(ask), Edit::Change))
}

fn view(given: &Given, operation: fn(WorkbookId, Sheet) -> Operation) -> Made {
    Ok(Edit::Operate(operation(given.workbook, given.worksheet(NO_WORKSHEET)?)))
}

fn mode(given: &Given, mode: SheetViewMode) -> Made {
    Ok(Edit::Operate(Operation::SetSheetView { workbook: given.workbook, sheet: given.worksheet(NO_WORKSHEET)?, mode }))
}

fn zoom_step(given: &Given, inward: bool) -> Made {
    let sheet = given.worksheet("No worksheet cell is selected.")?;
    Ok(Edit::Operate(Operation::StepWorksheetZoom { workbook: given.workbook, sheet, inward }))
}

fn percent(args: &Value) -> Result<u16, String> {
    let bare = args.as_str().map(|text| Value::from(text.trim().trim_end_matches('%')));
    number(bare.as_ref().unwrap_or(args))
        .filter(|percent| (10. ..=400.).contains(percent) && percent.fract() == 0.)
        .map(|percent| percent as u16)
        .ok_or_else(|| "Zoom must be between 10% and 400%.".into())
}

fn hide(given: &Given, rows: bool, hidden: bool) -> Made {
    let areas = given.some("Select worksheet cells first.")?;
    let sheet = Sheet(areas[0].0.0, areas[0].0.1);
    let bands = areas.iter().map(|Area(first, last)| if rows { (first.2, last.2) } else { (first.3, last.3) }).collect();
    Ok(Edit::Change(if rows {
        ModelChange::SetRowsHidden { sheet, bands, hidden }
    } else {
        ModelChange::SetColumnsHidden { sheet, bands, hidden }
    }))
}

fn freeze(given: &Given, band: Option<FreezeBand>) -> Made {
    let at = given.at.ok_or("No worksheet cell is selected.")?;
    let off_origin = given.off_origin.ok_or(READING)?;
    let workbook = given.workbook;
    Ok(Edit::Operate(match band {
        Some(band) => Operation::FreezeLeadingBand { workbook, at, band, off_origin },
        None => Operation::ToggleFreezePanes { workbook, at, off_origin },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_zoom_is_a_whole_percentage_from_10_to_400() {
        assert_eq!((percent(&json!("75%")), percent(&json!(400))), (Ok(75), Ok(400)));
        assert!(percent(&json!("5%")).is_err() && percent(&json!("Selection")).is_err());
    }
}
