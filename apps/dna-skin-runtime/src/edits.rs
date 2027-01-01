//! What each command does that is one change to the workbook, for every window: the page and the terminal alike, so that
//! a command does the same in all of them.
//!
//! A rule sees only what the window knows already, and does nothing itself. Where a command asks something first, the
//! rule names the command that asks ([`Edit::Ask`]). A command's label, condition and keys are where it is registered.
//!
//! Not here: what a dialog's OK or a drag does, and the commands of PivotTables, charts and other objects, whose rules
//! need more than the selected cells.

mod cells;
mod formats;
mod merge;
mod page;
mod paste;
mod sheet;
mod tables;
mod texts;

pub use cells::{shifts_sideways, whole_rows};
pub use formats::{choices, color, number};
pub use merge::{Merge, Plan, WARNING as MERGE_WARNING, merge, plan};
pub use page::{PAPERS, PrintArea, absolute, print_area};
pub use paste::{pasted, special};
pub use sheet::outlined;
pub use texts::{NO_TEXT, as_format, in_common, on_objects};
use formats::NO_COLOR;

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{
    CalculationMode, CellFormatFacts, CellFormatting, ModelChange, Operation, SourceRef, SpecialCells, ValueKinds, WorkbookId,
    WorksheetGeometry,
};
use serde_json::Value;
use std::borrow::Cow;

/// What a command works on.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub workbook: WorkbookId,
    /// The sheet that shows.
    pub sheet: Option<Sheet>,
    /// The active cell.
    pub at: Option<Key>,
    /// The selected cells. Empty when the selection is of something else.
    pub selected: &'a [Area],
    /// The command's argument, `null` for none.
    pub args: &'a Value,
    /// The window does not start at the sheet's first cell. `None` where the window does not say.
    pub off_origin: Option<bool>,
    /// The sheet's sizes, tables and page setup. `None` while the window reads them.
    pub geometry: &'a dyn Fn() -> Option<WorksheetGeometry>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// All is so already.
    Nothing,
    Change(ModelChange),
    Operate(Operation),
    /// The command to run instead: it asks the person what this one cannot know.
    Ask(&'static str),
}

/// The edit for what is given, or the reason that there is none.
pub type Made = Result<Edit, Cow<'static, str>>;
pub type Make = fn(&Given) -> Made;

pub enum Rule {
    Make(Make),
    /// One format for the selected cells.
    Format(CellFormatting),
    /// A format that depends on the one the cells have, which the window asks for first. See [`next_format`].
    Step(Step),
    /// The same whatever is selected.
    Operate(Operation),
}

/// The format to give cells that have the first one. `None` where they differ in what it depends on.
pub type Step = fn(&CellFormatting, &CellFormatFacts) -> Option<CellFormatting>;

/// The format of a step for the selected cells. Where they differ, all of them get the opposite of the active cell's:
/// Bold, Italic, Underline, Strikethrough and Wrap Text all do in Excel 16.0.20625 (dc-28yxi).
pub fn next_format(step: Step, facts: &CellFormatFacts) -> Option<CellFormatting> {
    step(&facts.common, facts).or_else(|| facts.active_format.as_deref().and_then(|format| step(format, facts)))
}

/// The rule of a command. `None` for a command that is not of this table.
pub fn rule(command: &str) -> Option<Rule> {
    [cells::make, formats::make, page::make, sheet::make, tables::make].iter().find_map(|make| make(command)).map(Rule::Make)
        .or_else(|| formats::format(command).map(Rule::Format))
        .or_else(|| formats::step(command).map(Rule::Step))
        .or_else(|| calculation(command).map(Rule::Operate))
}

/// What the undo list calls the step of a command: its own label, except where Excel has one name for several.
pub fn step_name<'a>(command: &str, label: &'a str) -> &'a str {
    match command {
        "grid.new-worksheet" => "Insert Worksheet",
        "classic.insert-rows" | "classic.insert-columns" => "Insert",
        "classic.delete-rows" | "classic.delete-columns" => "Delete",
        "grid.cell-style" => "Cell Style",
        "grid.table-style" | "grid.table-style-clear" => "Table Style",
        "grid.insert-checkboxes" => "Checkbox",
        _ => label,
    }
}

/// The cells that a command of Go To Special selects.
pub fn special_cells(command: &str) -> Option<SpecialCells> {
    const ALL: ValueKinds = ValueKinds { numbers: true, text: true, logicals: true, errors: true };
    Some(match command {
        "grid.select-all" => SpecialCells::CurrentRegionOrSheet,
        "grid.select-current-region" => SpecialCells::CurrentRegion,
        "grid.select-visible" => SpecialCells::VisibleCellsOnly,
        "grid.select-formulas" => SpecialCells::Formulas(ALL),
        "grid.select-constants" => SpecialCells::Constants(ALL),
        "grid.select-notes" => SpecialCells::Notes,
        "grid.select-array" => SpecialCells::CurrentArray,
        "grid.select-row-differences" => SpecialCells::RowDifferences,
        "grid.select-column-differences" => SpecialCells::ColumnDifferences,
        "grid.select-conditional-formats" => SpecialCells::ConditionalFormats { same: false },
        "grid.select-validation" => SpecialCells::DataValidation { same: false },
        "grid.select-direct-precedents" => SpecialCells::Precedents { all_levels: false },
        "grid.select-all-precedents" => SpecialCells::Precedents { all_levels: true },
        "grid.select-direct-dependents" => SpecialCells::Dependents { all_levels: false },
        "grid.select-all-dependents" => SpecialCells::Dependents { all_levels: true },
        _ => return None,
    })
}

fn calculation(command: &str) -> Option<Operation> {
    Some(match command {
        "calc.calculate" => Operation::Calculate { scope: SourceRef::Workbook },
        "calc.calculate-full" => Operation::CalculateFull,
        "calc.calculate-rebuild" => Operation::CalculateRebuild,
        "calc.automatic" => Operation::SetCalculation(CalculationMode::Automatic),
        "calc.partial" => Operation::SetCalculation(CalculationMode::ExceptTables),
        "calc.manual" => Operation::SetCalculation(CalculationMode::Manual),
        _ => return None,
    })
}

pub const TO_FORMAT: &str = "Select worksheet cells to format.";
const SELECT_CELL: &str = "Select a worksheet cell.";
const READING: &str = "The worksheet is still being read.";

impl Given<'_> {
    /// The one selected range.
    fn one(&self, refusal: &'static str) -> Result<Area, &'static str> {
        match self.selected {
            [area] => Ok(*area),
            _ => Err(refusal),
        }
    }

    /// The selected ranges, at least one.
    fn some(&self, refusal: &'static str) -> Result<Vec<Area>, &'static str> {
        if self.selected.is_empty() { Err(refusal) } else { Ok(self.selected.to_vec()) }
    }

    /// The active cell.
    fn cell(&self, refusal: &'static str) -> Result<Key, &'static str> {
        self.at.ok_or(refusal)
    }

    /// The worksheet of the active cell. A chart sheet has none.
    fn worksheet(&self, refusal: &'static str) -> Result<Sheet, &'static str> {
        self.cell(refusal).map(|at| Sheet(at.0, at.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::FillDirection;
    use serde_json::json;

    fn area(top: u32, bottom: u32) -> Area {
        Area(Key(1, 0, top, 1), Key(1, 0, bottom, 2))
    }

    fn made(command: &str, selected: &[Area], args: Value) -> Made {
        let at = selected.first().map(|area| area.0);
        let sheet = at.map(|at| Sheet(at.0, at.1));
        let Some(Rule::Make(make)) = rule(command) else { panic!("{command}") };
        make(&Given { workbook: WorkbookId(1), sheet, at, selected, args: &args, off_origin: None, geometry: &|| None })
    }

    fn edit(command: &str, selected: &[Area]) -> Made {
        made(command, selected, Value::Null)
    }

    #[test]
    fn an_edit_takes_the_selection_it_can_work_on_and_refuses_another() {
        let (one, two) = ([area(1, 4)], [area(1, 4), area(7, 8)]);
        assert_eq!(
            edit("grid.fill-down", &one),
            Ok(Edit::Change(ModelChange::FillRange { selected: one[0], direction: FillDirection::Down })),
        );
        assert_eq!(edit("grid.fill-down", &two), Err("Select one worksheet range to fill.".into()));
        assert_eq!(edit("grid.top-border", &[]), Err("Select one worksheet range to format.".into()));
        assert_eq!(edit("grid.clear-contents", &two), Ok(Edit::Change(ModelChange::ClearContents { areas: two.to_vec() })));
        assert_eq!(edit("grid.clear-all", &[]), Err("Select worksheet cells to clear.".into()));
        assert!(matches!(edit("grid.flash-fill", &one), Ok(Edit::Change(ModelChange::FlashFill { .. }))));
        assert!(rule("grid.move-down").is_none());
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

    #[test]
    fn a_rule_names_the_command_that_asks_what_it_cannot_know() {
        let cells = [area(2, 3)];
        for (command, ask) in [
            ("classic.insert", "classic.insert-cells"), ("classic.delete", "classic.delete-cells"), ("grid.group", "classic.group-cells"),
        ] {
            assert_eq!(edit(command, &cells), Ok(Edit::Ask(ask)));
        }
        assert_eq!(made("grid.number-format", &cells, json!("more")), Ok(Edit::Ask("classic.format-cells-number")));
        let rows = [Area(Key(1, 0, 2, 1), Key(1, 0, 3, crate::movement::LAST_COLUMN))];
        let group = ModelChange::GroupBands { sheet: Sheet(1, 0), rows: true, first: 2, last: 3, group: true };
        assert_eq!(edit("grid.group", &rows), Ok(Edit::Change(group.clone())));
        assert_eq!(outlined("classic.group-cells", cells[0], true), Some(group));
    }

    #[test]
    fn a_value_is_read_before_the_selection_and_refused_with_its_limits() {
        assert_eq!(made("grid.zoom", &[area(1, 1)], json!("900")), Err("Zoom must be between 10% and 400%.".into()));
        assert_eq!(made("grid.font-size", &[], json!("0")).unwrap_err(), made("grid.font-size", &[area(1, 1)], json!("0")).unwrap_err());
        assert!(made("grid.data-bar", &[area(1, 1)], json!(choices("grid.data-bar").unwrap()[0])).is_ok());
        assert!(made("grid.data-bar", &[area(1, 1)], json!("plaid")).is_err());
        assert_eq!(edit("classic.page-portrait", &[area(1, 1)]), Err("The page setup is not known yet.".into()));
    }
}
