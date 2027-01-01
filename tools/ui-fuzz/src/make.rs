//! What a person might do next, drawn from choices with the simplest first, so that the choices shrink.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::*;
use serde::{Deserialize, Serialize};
use smart_fuzz::choices::Choices;

/// One thing a view sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Commit(Vec<Change>),
    /// The same, made against the workbook as it was `behind` accepted edits ago.
    CommitLate {
        changes: Vec<Change>,
        behind: usize,
    },
    Preview(Vec<Change>),
    Run(Operation),
    Select(Key),
    Look(Box<WorkbookQuery>),
}

/// The part of a sheet that steps use. What they push out of it is read too ([`crate::state`]).
const ROWS: u64 = 8;
const COLUMNS: u64 = 6;

const TEXTS: [&str; 24] = [
    "1",
    "2",
    "",
    "x",
    "=A1",
    "=A1+B2",
    "=SUM(A1:B3)",
    "2.5",
    "TRUE",
    "=SEQUENCE(3)",
    "=1/0",
    "'5",
    "1/2",
    "10%",
    "=Rate*2",
    "=SUM(A:A)",
    "=B2:B4",
    "=SUBTOTAL(109,A1:A6)",
    "=Table1",
    "=IF(A1>1,\"big\",A2)",
    "=A1&\"x\"",
    "2026-12-23",
    "=",
    "=SUM(",
];
const NAMES: [&str; 5] = ["Rate", "Total", "Other name", "A1", ""];
const FORMULAS: [&str; 4] = ["=5", "=Sheet1!$A$1", "=Sheet1!$A$1:$B$3", "=1+"];
const SHEET_NAMES: [&str; 5] = ["Data", "My sheet", "Sheet1", "a/b", ""];

/// The sheets a step can name.
pub struct Maker<'a> {
    pub choices: &'a mut Choices,
    pub sheets: &'a [Sheet],
}

impl Maker<'_> {
    fn flag(&mut self) -> bool {
        self.choices.below(2) == 1
    }

    fn sheet(&mut self) -> Sheet {
        *self.choices.pick(self.sheets)
    }

    fn text(&mut self) -> String {
        (*self.choices.pick(&TEXTS)).to_owned()
    }

    fn key_on(&mut self, sheet: Sheet) -> Key {
        let (row, column) = (self.choices.below(ROWS), self.choices.below(COLUMNS));
        Key(sheet.0, sheet.1, row as u32 + 1, column as u32 + 1)
    }

    fn key(&mut self) -> Key {
        let sheet = self.sheet();
        self.key_on(sheet)
    }

    fn area_on(&mut self, sheet: Sheet) -> Area {
        let first = self.key_on(sheet);
        let (rows, columns) = (self.choices.below(4) as u32, self.choices.below(3) as u32);
        Area(
            first,
            Key(sheet.0, sheet.1, first.2 + rows, first.3 + columns),
        )
    }

    fn area(&mut self) -> Area {
        let sheet = self.sheet();
        self.area_on(sheet)
    }

    /// One area of at least two rows, with labels in mind.
    fn list(&mut self) -> Area {
        let mut area = self.area();
        area.1.2 += 2;
        area
    }

    fn bands(&mut self) -> Vec<(u32, u32)> {
        let first = self.choices.below(6) as u32 + 1;
        vec![(first, first + self.choices.below(3) as u32)]
    }

    fn format(&mut self) -> CellFormatting {
        let mut format = CellFormatting::default();
        match self.choices.below(8) {
            0 => format.bold = Some(!self.flag()),
            1 => {
                format.number_format = Some(
                    (*self
                        .choices
                        .pick(&["0.00", "0%", "@", "General", "yyyy-mm-dd"]))
                    .to_owned(),
                )
            }
            2 => format.merge = Some(!self.flag()),
            3 => format.wrap = Some(!self.flag()),
            4 => format.italic = Some(!self.flag()),
            5 => format.font_size = Some((*self.choices.pick(&["14", "8", "0"])).to_owned()),
            6 => format.indent = Some(self.choices.below(4) as u16),
            _ => format.shrink = Some(!self.flag()),
        }
        format
    }

    fn name_change(&mut self) -> ModelChange {
        let scope = if self.choices.below(4) == 3 {
            NameScope::Sheet(self.sheet())
        } else {
            NameScope::Workbook
        };
        let name = (*self.choices.pick(&NAMES)).to_owned();
        let formula = (*self.choices.pick(&FORMULAS)).to_owned();
        let change = match self.choices.below(4) {
            0 => NameChange::Define {
                name,
                formula,
                comment: None,
            },
            1 => NameChange::SetFormula {
                name,
                formula,
                comment: None,
            },
            2 => NameChange::Rename {
                name,
                to: (*self.choices.pick(&NAMES)).to_owned(),
            },
            _ => NameChange::Remove { name },
        };
        ModelChange::Name { scope, change }
    }

    fn sheet_change(&mut self) -> ModelChange {
        let sheet = self.sheet();
        match self.choices.below(8) {
            0 => ModelChange::InsertWorksheetAfter { after: sheet },
            1 => ModelChange::RenameSheet {
                sheet,
                name: (*self.choices.pick(&SHEET_NAMES)).to_owned(),
            },
            2 => ModelChange::DeleteSheet {
                sheet,
                confirmed: !self.flag(),
            },
            3 => ModelChange::CopySheet {
                sheet,
                before: None,
            },
            4 => ModelChange::MoveSheet {
                sheet,
                position: self.choices.below(4) as u32,
            },
            5 => ModelChange::SetSheetHidden {
                sheet,
                hidden: !self.flag(),
            },
            6 => ModelChange::SetTabColor {
                sheet,
                color: Some(PaletteColor::Rgb("FF0000".into())),
            },
            _ => ModelChange::InsertWorksheetBefore { before: sheet },
        }
    }

    fn table_change(&mut self) -> ModelChange {
        match self.choices.below(6) {
            0 | 1 => ModelChange::CreateTable {
                selected: self.list(),
                headers: self.flag(),
                style: None,
                name: None,
            },
            2 => {
                let at = self.key();
                let change = match self.choices.below(4) {
                    0 => TableEdit::Rename(
                        (*self.choices.pick(&["Sales", "Table1", "A1"])).to_owned(),
                    ),
                    1 => TableEdit::Resize(self.area_on(Sheet(at.0, at.1))),
                    2 => TableEdit::ConvertToRange,
                    _ => TableEdit::Set {
                        option: *self.choices.pick(&[
                            TableOption::TotalRow,
                            TableOption::HeaderRow,
                            TableOption::BandedRows,
                        ]),
                        on: self.flag(),
                    },
                };
                ModelChange::ChangeTable { at, change }
            }
            3 => ModelChange::ShiftTable {
                selected: self.area(),
                shift: *self.choices.pick(&[
                    TableShift::RowsAbove,
                    TableShift::DeleteRows,
                    TableShift::ColumnsLeft,
                    TableShift::DeleteColumns,
                    TableShift::RowBelow,
                    TableShift::ColumnRight,
                ]),
            },
            4 => ModelChange::ToggleAutoFilter {
                selected: self.list(),
            },
            _ => ModelChange::FilterByCell {
                at: self.key(),
                by: CellFilter::Value,
            },
        }
    }

    fn row_change(&mut self) -> ModelChange {
        let (sheet, rows, hidden) = (self.sheet(), self.flag(), !self.flag());
        let bands = self.bands();
        let (first, last) = bands[0];
        match self.choices.below(6) {
            0 => ModelChange::SetRowsHidden {
                sheet,
                bands,
                hidden,
            },
            1 => ModelChange::SetColumnsHidden {
                sheet,
                bands,
                hidden,
            },
            2 => ModelChange::SetAxisSize {
                sheet,
                rows,
                bands,
                size: 10.0 + self.choices.below(40) as f64,
            },
            3 => ModelChange::GroupBands {
                sheet,
                rows,
                first,
                last,
                group: hidden,
            },
            4 => ModelChange::OutlineLevel {
                sheet,
                rows,
                level: self.choices.below(3) as u8 + 1,
            },
            _ => ModelChange::ClearOutline { sheet },
        }
    }

    fn moving_change(&mut self) -> ModelChange {
        let sheet = self.sheet();
        let from = self.area_on(sheet);
        let to = {
            let first = self.key();
            let (rows, columns) = (from.1.2 - from.0.2, from.1.3 - from.0.3);
            Area(
                first,
                Key(first.0, first.1, first.2 + rows, first.3 + columns),
            )
        };
        match self.choices.below(8) {
            0 => ModelChange::CopyRange {
                from,
                to,
                alert_before_overwriting: false,
            },
            1 => ModelChange::MoveRange {
                from,
                to,
                alert_before_overwriting: false,
            },
            2 => ModelChange::FillRange {
                selected: from,
                direction: *self.choices.pick(&[
                    FillDirection::Down,
                    FillDirection::Right,
                    FillDirection::Up,
                    FillDirection::Left,
                ]),
            },
            3 => ModelChange::InsertCells {
                selected: from,
                shift: *self.choices.pick(&[
                    InsertShift::EntireRow,
                    InsertShift::EntireColumn,
                    InsertShift::Down,
                    InsertShift::Right,
                ]),
            },
            4 => ModelChange::DeleteCells {
                selected: from,
                shift: *self.choices.pick(&[
                    DeleteShift::EntireRow,
                    DeleteShift::EntireColumn,
                    DeleteShift::Up,
                    DeleteShift::Left,
                ]),
            },
            5 => ModelChange::CopyRangeContents {
                from,
                to,
                contents: self
                    .choices
                    .pick(&[
                        PasteContents::Values,
                        PasteContents::Formulas,
                        PasteContents::Link,
                    ])
                    .clone(),
                alert_before_overwriting: false,
            },
            6 => ModelChange::InsertRange {
                from,
                to,
                shift: InsertShift::Down,
                copy: !self.flag(),
            },
            _ => ModelChange::ExtendFill {
                from,
                to: Area(from.0, Key(from.1.0, from.1.1, from.1.2 + 2, from.1.3)),
                invert_series: self.flag(),
                lists: Vec::new(),
            },
        }
    }

    fn data_change(&mut self) -> ModelChange {
        let selected = self.list();
        let column = selected.0.3;
        match self.choices.below(6) {
            0 => ModelChange::SortRows {
                selected,
                keys: vec![RowSort {
                    column,
                    descending: self.flag(),
                }],
                header: self.flag(),
                case_sensitive: false,
                orders: Vec::new(),
            },
            1 => ModelChange::RemoveDuplicates {
                selected,
                columns: vec![column],
                header: None,
            },
            2 => ModelChange::Subtotal {
                selected,
                by: column,
                function: SubtotalFunction::Sum,
                columns: vec![selected.1.3],
                replace: true,
                page_breaks: false,
                below: true,
            },
            3 => ModelChange::RemoveSubtotals { selected },
            4 => ModelChange::DataTable {
                area: selected,
                row_input: None,
                column_input: Some(self.key()),
            },
            _ => ModelChange::GoalSeek {
                target: self.key(),
                goal: "5".into(),
                changing: self.key(),
                found: None,
            },
        }
    }

    fn look_change(&mut self) -> ModelChange {
        let selected = self.area();
        match self.choices.below(8) {
            0..=2 => ModelChange::FormatCells {
                areas: vec![selected],
                format: Box::new(self.format()),
            },
            3 => ModelChange::Clear {
                areas: vec![selected],
                what: *self
                    .choices
                    .pick(&[ClearWhat::All, ClearWhat::Formats, ClearWhat::Notes]),
            },
            4 => ModelChange::MergeAcross {
                areas: vec![selected],
            },
            5 => ModelChange::SetAllBorders { selected },
            6 => ModelChange::ApplyCellStyle {
                areas: vec![selected],
                style: (*self.choices.pick(&["Good", "Percent", "No such style"])).to_owned(),
            },
            _ => ModelChange::StepIndent {
                areas: vec![selected],
                more: !self.flag(),
            },
        }
    }

    pub fn change(&mut self) -> Change {
        Change::Model(match self.choices.below(16) {
            0..=3 => ModelChange::Enter {
                at: self.key(),
                text: self.text(),
                over: false,
            },
            4 => ModelChange::ClearContents {
                areas: vec![self.area()],
            },
            5 => {
                let area = self.area();
                ModelChange::EnterSelection {
                    at: area.0,
                    areas: vec![area],
                    text: self.text(),
                    over: false,
                }
            }
            6 => ModelChange::PasteText {
                at: self.key(),
                text: (*self.choices.pick(&["1\t2\n3\t4", "a\tb", "=A1\t5"])).to_owned(),
            },
            7 | 8 => self.look_change(),
            9 | 10 => self.moving_change(),
            11 => self.table_change(),
            12 => self.name_change(),
            13 => self.sheet_change(),
            14 => self.row_change(),
            _ => self.data_change(),
        })
    }

    fn look(&mut self) -> WorkbookQuery {
        let (sheet, at) = (self.sheet(), self.key());
        let area = self.area_on(sheet);
        match self.choices.below(10) {
            0 => WorkbookQuery::Formula { at },
            1 => WorkbookQuery::SelectionStats { areas: vec![area] },
            2 => WorkbookQuery::CellFormat {
                areas: vec![area],
                active: area.0,
            },
            3 => WorkbookQuery::ExpressionTree { at },
            4 => WorkbookQuery::EvaluateDraftPart {
                at,
                formula: "=A1+1".into(),
                start: 1,
                len: 4,
                calls: true,
            },
            5 => WorkbookQuery::PrintPreview { sheet },
            6 => WorkbookQuery::Statistics { sheet },
            7 => WorkbookQuery::DuplicateRows {
                selected: area,
                columns: vec![area.0.3],
                header: None,
            },
            8 => WorkbookQuery::TableStyles { at },
            _ => WorkbookQuery::DependencyAtlas,
        }
    }

    fn operation(&mut self) -> Operation {
        match self.choices.below(10) {
            0..=2 => Operation::Undo,
            3 | 4 => Operation::Redo,
            5 => Operation::SetCalculation(
                *self
                    .choices
                    .pick(&[CalculationMode::Automatic, CalculationMode::Manual]),
            ),
            6 => Operation::CalculateFull,
            7 => Operation::SetProcessor(*self.choices.pick(&[Processor::Intel, Processor::Amd])),
            8 => Operation::SetExcelVersion(*self.choices.pick(&[2609, 2611, 2612])),
            _ => Operation::CalculateRebuild,
        }
    }

    pub fn step(&mut self) -> Step {
        match self.choices.below(20) {
            0..=10 => Step::Commit(vec![self.change()]),
            11 | 12 => {
                let mut changes = vec![self.change()];
                while changes.len() < 4 && self.choices.more(60) {
                    changes.push(self.change());
                }
                Step::Commit(changes)
            }
            13 => Step::CommitLate {
                changes: vec![self.change()],
                behind: self.choices.below(3) as usize + 1,
            },
            14 => Step::Preview(vec![self.change()]),
            15 => Step::Select(self.key()),
            16 => Step::Look(Box::new(self.look())),
            _ => Step::Run(self.operation()),
        }
    }
}
