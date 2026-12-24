//! The commands that are one edit of what is selected, or one setting of its sheet: what each of them does. Every
//! window uses this table, the page and the terminal alike, so that a command does the same in all of them.
//!
//! A rule sees only what the window knows already, and does nothing itself. A command that first asks something is not
//! here, only what it does with the answer. A command's name, condition and keys are where it is registered.

use crate::number_format::{self, COMMA_STYLE, CURRENCY_STYLE};
use crate::movement::{LAST_COLUMN, LAST_ROW};
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    BorderSide, BorderStroke, CellFormatFacts, CellFormatting, ClearWhat, DeleteShift, FillDirection, FreezeBand,
    HorizontalAlignment, InsertShift, ModelChange, NumberFormatShortcut, Operation, TextOrientation, UnderlineStyle,
    VerticalAlignment, WorkbookId,
};

/// What a command works on.
#[derive(Clone, Copy, Debug)]
pub struct Given<'a> {
    pub workbook: WorkbookId,
    /// The sheet that shows.
    pub sheet: Option<Sheet>,
    /// The active cell.
    pub at: Option<Key>,
    /// The selected cells. Empty when the selection is of something else.
    pub selected: &'a [Area],
    /// The window does not start at the sheet's first cell. `None` while it reads the sheet.
    pub off_origin: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Change(ModelChange),
    /// The person looks at the outcome before it is made.
    Review(ModelChange),
    Operate(Operation),
}

pub enum Rule {
    /// The edit for what is selected, or the reason that there is none.
    Make(fn(&Given) -> Result<Edit, &'static str>),
    /// One format for the selected cells.
    Format(CellFormatting),
    /// A format that depends on the one the cells have, which the window asks for first. See [`next_format`].
    Step(Step),
}

/// The format to give cells that have the first one. `None` where they differ in what it depends on.
pub type Step = fn(&CellFormatting, &CellFormatFacts) -> Option<CellFormatting>;

/// The format of a step for the selected cells. Where they differ, all of them get the opposite of the active cell's:
/// Bold, Italic, Underline, Strikethrough and Wrap Text all do in Excel 16.0.20625 (dc-28yxi).
pub fn next_format(step: Step, facts: &CellFormatFacts) -> Option<CellFormatting> {
    step(&facts.common, facts).or_else(|| facts.active_format.as_deref().and_then(|format| step(format, facts)))
}

/// The rule of a command. `None` for a command that is no such edit.
pub fn rule(command: &str) -> Option<Rule> {
    make(command).map(Rule::Make)
        .or_else(|| format(command).map(Rule::Format))
        .or_else(|| step(command).map(Rule::Step))
}

/// What the undo list calls the step of a command: its own label, except where Excel has one name for several.
pub fn step_name<'a>(command: &str, label: &'a str) -> &'a str {
    match command {
        "grid.new-worksheet" => "Insert Worksheet",
        "classic.insert-rows" | "classic.insert-columns" => "Insert",
        "classic.delete-rows" | "classic.delete-columns" => "Delete",
        _ => label,
    }
}

fn make(command: &str) -> Option<fn(&Given) -> Result<Edit, &'static str>> {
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

        // The host steps each cell from its own level.
        "grid.increase-indent" => |given| indent(given, true),
        "grid.decrease-indent" => |given| indent(given, false),

        "grid.hide-rows" => |given| hide(given, true, true),
        "grid.unhide-rows" => |given| hide(given, true, false),
        "grid.hide-columns" => |given| hide(given, false, true),
        "grid.unhide-columns" => |given| hide(given, false, false),

        "grid.freeze-panes" => |given| freeze(given, None),
        "grid.freeze-top-row" => |given| freeze(given, Some(FreezeBand::TopRow)),
        "grid.freeze-first-column" => |given| freeze(given, Some(FreezeBand::FirstColumn)),
        "grid.toggle-formulas" => |given| {
            let at = given.at.ok_or("No worksheet is selected.")?;
            Ok(Edit::Operate(Operation::ToggleFormulas { workbook: given.workbook, sheet: Sheet(at.0, at.1) }))
        },

        "classic.insert-rows" => |given| insert(given, InsertShift::EntireRow),
        "classic.insert-columns" => |given| insert(given, InsertShift::EntireColumn),
        "classic.delete-rows" => |given| delete(given, DeleteShift::EntireRow),
        "classic.delete-columns" => |given| delete(given, DeleteShift::EntireColumn),
        // Excel shows the worksheet it inserts. The host does, and its reply says so.
        "grid.insert-worksheet" => |given| {
            Ok(Edit::Change(ModelChange::InsertWorksheetBefore { before: given.sheet.ok_or(NO_SHEET)? }))
        },
        "grid.new-worksheet" => |given| {
            Ok(Edit::Change(ModelChange::InsertWorksheetAfter { after: given.sheet.ok_or(NO_SHEET)? }))
        },
        _ => return None,
    })
}

fn format(command: &str) -> Option<CellFormatting> {
    let (code, number_shortcut) = match command {
        "grid.format-general" => (number_format::GENERAL, None),
        "grid.format-number" => ("#,##0.00", None),
        "grid.format-percentage" => ("0%", None),
        "grid.format-scientific" => ("0.00E+00", None),
        // The host puts its regional code in place of a shortcut's.
        "grid.format-currency" => ("$#,##0.00_);($#,##0.00)", Some(NumberFormatShortcut::Currency)),
        "grid.format-date" => ("d-mmm-yy", Some(NumberFormatShortcut::Date)),
        "grid.format-time" => ("h:mm AM/PM", Some(NumberFormatShortcut::Time)),
        "grid.currency-style" => (CURRENCY_STYLE, None),
        "grid.comma-style" => (COMMA_STYLE, None),
        _ => return None,
    };
    Some(CellFormatting { number_format: Some(code.into()), number_shortcut, ..Default::default() })
}

fn step(command: &str) -> Option<Step> {
    Some(match command {
        "grid.bold" => |now, _| Some(CellFormatting { bold: Some(!now.bold?), ..Default::default() }),
        "grid.italic" => |now, _| Some(CellFormatting { italic: Some(!now.italic?), ..Default::default() }),
        "grid.strikethrough" => |now, _| Some(CellFormatting { strikethrough: Some(!now.strikethrough?), ..Default::default() }),
        "grid.wrap-text" => |now, _| Some(CellFormatting { wrap: Some(!now.wrap?), ..Default::default() }),
        "grid.lock-cell" => |now, _| Some(CellFormatting { locked: Some(!now.locked?), ..Default::default() }),
        "grid.underline" => |now, _| underlined(match now.underline? {
            UnderlineStyle::None => UnderlineStyle::Single,
            _ => UnderlineStyle::None,
        }),
        "grid.double-underline" => |now, _| underlined(match now.underline? {
            UnderlineStyle::Double => UnderlineStyle::None,
            _ => UnderlineStyle::Double,
        }),
        "grid.increase-font-size" => |_, facts| stepped_size(facts, true),
        "grid.decrease-font-size" => |_, facts| stepped_size(facts, false),
        "grid.align-left" => |now, _| Some(aligned(now, HorizontalAlignment::Left)),
        "grid.align-center" => |now, _| Some(aligned(now, HorizontalAlignment::Center)),
        "grid.align-right" => |now, _| Some(aligned(now, HorizontalAlignment::Right)),
        "grid.center-across-selection" => |now, _| Some(aligned(now, HorizontalAlignment::CenterAcrossSelection)),
        "grid.align-top" => |now, _| Some(upright(now, VerticalAlignment::Top)),
        "grid.align-middle" => |now, _| Some(upright(now, VerticalAlignment::Center)),
        "grid.align-bottom" => |now, _| Some(upright(now, VerticalAlignment::Bottom)),
        "grid.angle-counterclockwise" => |now, _| Some(turned(now, TextOrientation::Degrees(45))),
        "grid.angle-clockwise" => |now, _| Some(turned(now, TextOrientation::Degrees(-45))),
        "grid.vertical-text" => |now, _| Some(turned(now, TextOrientation::Stacked)),
        "grid.rotate-text-up" => |now, _| Some(turned(now, TextOrientation::Degrees(90))),
        "grid.rotate-text-down" => |now, _| Some(turned(now, TextOrientation::Degrees(-90))),
        "grid.increase-decimal" => |_, facts| decimals(facts, true),
        "grid.decrease-decimal" => |_, facts| decimals(facts, false),
        _ => return None,
    })
}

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

const TO_FILL: &str = "Select one worksheet range to fill.";
const TO_BORDER: &str = "Select one worksheet range to format.";
const TO_CLEAR: &str = "Select worksheet cells to clear.";
pub const TO_FORMAT: &str = "Select worksheet cells to format.";
const TO_SHIFT: &str = "This action won't work on multiple selections.";
const NO_SHEET: &str = "Select a sheet first.";

/// The sizes of the Font Size box. Increase and Decrease Font Size go from one to the next.
const FONT_SIZES: [f64; 16] = [8., 9., 10., 11., 12., 14., 16., 18., 20., 22., 24., 26., 28., 36., 48., 72.];
const LARGEST_FONT: f64 = 409.;

impl Given<'_> {
    fn one(&self, refusal: &'static str) -> Result<Area, &'static str> {
        match self.selected {
            [area] => Ok(*area),
            _ => Err(refusal),
        }
    }

    fn some(&self, refusal: &'static str) -> Result<Vec<Area>, &'static str> {
        if self.selected.is_empty() { Err(refusal) } else { Ok(self.selected.to_vec()) }
    }
}

fn fill(given: &Given, direction: FillDirection) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::FillRange { selected: given.one(TO_FILL)?, direction }))
}

fn border(given: &Given, change: fn(Area) -> ModelChange) -> Result<Edit, &'static str> {
    Ok(Edit::Change(change(given.one(TO_BORDER)?)))
}

fn side(given: &Given, side: BorderSide) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::SetSideBorder { selected: given.one(TO_BORDER)?, side }))
}

fn across(given: &Given, top: bool, bottom: BorderStroke) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::SetHorizontalBorders { selected: given.one(TO_BORDER)?, top, bottom }))
}

fn clear(given: &Given, what: ClearWhat) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::Clear { areas: given.some(TO_CLEAR)?, what }))
}

fn indent(given: &Given, more: bool) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::StepIndent { areas: given.some(TO_FORMAT)?, more }))
}

fn hide(given: &Given, rows: bool, hidden: bool) -> Result<Edit, &'static str> {
    let areas = given.some("Select worksheet cells first.")?;
    let sheet = Sheet(areas[0].0.0, areas[0].0.1);
    let bands = areas.iter().map(|Area(first, last)| if rows { (first.2, last.2) } else { (first.3, last.3) }).collect();
    Ok(Edit::Change(if rows {
        ModelChange::SetRowsHidden { sheet, bands, hidden }
    } else {
        ModelChange::SetColumnsHidden { sheet, bands, hidden }
    }))
}

fn freeze(given: &Given, band: Option<FreezeBand>) -> Result<Edit, &'static str> {
    let at = given.at.ok_or("No worksheet cell is selected.")?;
    let off_origin = given.off_origin.ok_or("The worksheet is still being read.")?;
    let workbook = given.workbook;
    Ok(Edit::Operate(match band {
        Some(band) => Operation::FreezeLeadingBand { workbook, at, band, off_origin },
        None => Operation::ToggleFreezePanes { workbook, at, off_origin },
    }))
}

fn insert(given: &Given, shift: InsertShift) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::InsertCells { selected: given.one(TO_SHIFT)?, shift }))
}

fn delete(given: &Given, shift: DeleteShift) -> Result<Edit, &'static str> {
    Ok(Edit::Change(ModelChange::DeleteCells { selected: given.one(TO_SHIFT)?, shift }))
}

fn underlined(to: UnderlineStyle) -> Option<CellFormatting> {
    Some(CellFormatting { underline: Some(to), ..Default::default() })
}

/// A second press gives the cells Excel's default again.
fn upright(now: &CellFormatting, to: VerticalAlignment) -> CellFormatting {
    let to = if now.vertical == Some(to) { VerticalAlignment::Bottom } else { to };
    CellFormatting { vertical: Some(to), ..Default::default() }
}

fn turned(now: &CellFormatting, to: TextOrientation) -> CellFormatting {
    let to = if now.orientation == Some(to) { TextOrientation::Degrees(0) } else { to };
    CellFormatting { orientation: Some(to), ..Default::default() }
}

/// The button of the alignment the cells already have gives them General again.
fn aligned(now: &CellFormatting, to: HorizontalAlignment) -> CellFormatting {
    let to = if now.horizontal == Some(to) { HorizontalAlignment::General } else { to };
    let keeps_indent = matches!(to, HorizontalAlignment::Left | HorizontalAlignment::Right);
    CellFormatting { horizontal: Some(to), indent: (!keeps_indent).then_some(0), ..Default::default() }
}

/// The active cell's whole format, one decimal more or less, goes to every selected cell. Where it cannot step,
/// as in a date, no cell changes (Excel 16.0.20625, dc-ellhu).
fn decimals(facts: &CellFormatFacts, more: bool) -> Option<CellFormatting> {
    let active = facts.active_format.as_deref().unwrap_or(&facts.common);
    let code = active.number_format.as_deref()?;
    let next = number_format::stepped(code, &facts.sample_text, more);
    Some(CellFormatting { number_format: (next != code).then_some(next), ..Default::default() })
}

/// The active cell's font size, one step on, for every selected cell.
fn stepped_size(facts: &CellFormatFacts, more: bool) -> Option<CellFormatting> {
    let active = facts.active_format.as_deref().unwrap_or(&facts.common);
    let now = active.font_size.as_deref()?.parse().ok()?;
    let next = next_size(now, more);
    Some(CellFormatting { font_size: (next != now).then(|| next.to_string()), ..Default::default() })
}

/// The next size of the Font Size box. Between two of its sizes it is the nearer one on that side, below the
/// smallest it is a point less, and above the largest it goes by tens.
fn next_size(now: f64, more: bool) -> f64 {
    let largest = FONT_SIZES[FONT_SIZES.len() - 1];
    if more {
        FONT_SIZES.iter().copied().find(|size| *size > now).unwrap_or_else(|| ((now / 10.).floor() * 10. + 10.).min(LARGEST_FONT))
    } else if now > largest {
        ((now / 10.).ceil() * 10. - 10.).max(largest)
    } else {
        FONT_SIZES.iter().copied().rfind(|size| *size < now).unwrap_or_else(|| (now.ceil() - 1.).max(1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(top: u32, bottom: u32) -> Area {
        Area(Key(1, 0, top, 1), Key(1, 0, bottom, 2))
    }

    fn edit(command: &str, selected: &[Area]) -> Result<Edit, &'static str> {
        let at = selected.first().map(|area| area.0);
        let sheet = at.map(|at| Sheet(at.0, at.1));
        let Some(Rule::Make(make)) = rule(command) else { panic!("{command}") };
        make(&Given { workbook: WorkbookId(1), sheet, at, selected, off_origin: None })
    }

    #[test]
    fn an_edit_takes_the_selection_it_can_work_on_and_refuses_another() {
        let (one, two) = ([area(1, 4)], [area(1, 4), area(7, 8)]);
        assert_eq!(
            edit("grid.fill-down", &one),
            Ok(Edit::Change(ModelChange::FillRange { selected: one[0], direction: FillDirection::Down })),
        );
        assert_eq!(edit("grid.fill-down", &two), Err("Select one worksheet range to fill."));
        assert_eq!(edit("grid.top-border", &[]), Err("Select one worksheet range to format."));
        assert_eq!(edit("grid.clear-contents", &two), Ok(Edit::Change(ModelChange::ClearContents { areas: two.to_vec() })));
        assert_eq!(edit("grid.clear-all", &[]), Err("Select worksheet cells to clear."));
        assert!(matches!(edit("grid.flash-fill", &one), Ok(Edit::Review(_))));
        assert!(rule("grid.move-down").is_none());
    }

    #[test]
    fn whole_rows_and_columns_need_no_question() {
        let area = |rows: (u32, u32), columns: (u32, u32)| Area(Key(1, 0, rows.0, columns.0), Key(1, 0, rows.1, columns.1));
        assert_eq!(whole_rows(&area((2, 3), (1, LAST_COLUMN))), Some(true));
        assert_eq!(whole_rows(&area((1, LAST_ROW), (2, 2))), Some(false));
        assert_eq!(whole_rows(&area((1, LAST_ROW), (1, LAST_COLUMN))), None);
        assert_eq!(whole_rows(&area((2, 3), (1, 5))), None);
        assert!(shifts_sideways(&area((1, 3), (1, 2))) && !shifts_sideways(&area((1, 2), (1, 2))));
    }

    #[test]
    fn a_step_goes_by_the_active_cell_where_the_cells_differ() {
        let bold = |on| CellFormatting { bold: Some(on), ..Default::default() };
        let Some(Rule::Step(step)) = rule("grid.bold") else { panic!("a step") };
        let mut facts: CellFormatFacts = serde_json::from_value(serde_json::json!({
            "common": {}, "active": Key(1, 0, 1, 1), "sample": calc_skin::RawValue::Blank, "sample_text": "",
            "custom_formats": [], "normal_font": ["Calibri", "11"], "date1904": false,
        })).unwrap();
        assert_eq!(next_format(step, &facts), None);
        facts.active_format = Some(Box::new(bold(true)));
        assert_eq!(next_format(step, &facts), Some(bold(false)));
        facts.common = bold(false);
        assert_eq!(next_format(step, &facts), Some(bold(true)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__a_font_size_steps_along_the_boxs_sizes() {
        for (size, more, less) in [
            (11., 12., 10.), (10.5, 11., 10.), (72., 80., 48.), (8., 9., 7.), (85., 90., 80.), (80., 90., 72.), (409., 409., 400.), (1., 8., 1.),
        ] {
            assert_eq!((next_size(size, true), next_size(size, false)), (more, less), "{size}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ellhu__alignment_turns_on_and_off_and_keeps_an_indent_where_it_can() {
        use HorizontalAlignment::{Center, General, Left};
        let now = |horizontal, indent| CellFormatting { horizontal: Some(horizontal), indent: Some(indent), ..Default::default() };
        let is = |format: Option<CellFormatting>| format.map(|format| (format.horizontal.unwrap(), format.indent));
        assert_eq!(is(Some(aligned(&now(General, 0), Left))), Some((Left, None)));
        assert_eq!(is(Some(aligned(&now(Left, 2), Left))), Some((General, Some(0))));
        assert_eq!(is(Some(aligned(&now(Left, 2), Center))), Some((Center, Some(0))));
    }
}
