//! The UI-free command set of a [`crate::HostSession`] (HOSTING_API.md 3, dc-nm4hb).
//!
//! A [`SessionCommand`] is what an embedder asks of a workbook session: edits, entries,
//! calculation and its modes, undo and redo. It carries no selection, no view subscription and no
//! macro-checkpoint identity: those are the skin's ([`crate::SkinIntent::Select`],
//! [`crate::SkinIntent::SetInterest`], [`crate::SkinIntent::EnterSelection`],
//! [`crate::SkinIntent::RestoreMacroCheckpoint`]). Every command converts into the
//! `SkinIntent` of the same name, so the two faces share one commit path.
use crate::{CellEdit, SkinIntent};
use calc_doc::CalcMode;
use calc_doc_model::value::{CellKey, GridArea};
use calc_doc_model::{AxisEdit, FormulaForm};

/// One typed request to a session that needs no user interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionCommand {
    /// A typed workbook command, prepared and committed entirely by the host.
    Command(crate::WorkbookCommand),
    /// Text entered into a cell, read as Excel reads a cell entry.
    EnterCell {
        /// Cell receiving the edit.
        at: CellKey,
        /// Raw Excel cell entry.
        text: String,
    },
    /// One validated entry and its layout metadata in the same undo group.
    EnterCellAndLayout {
        /// The worksheet cell receiving the entry.
        at: CellKey,
        /// Raw cell entry.
        text: String,
        /// Layout edits committed in the same transaction as the entry.
        layout: Vec<calc_doc_model::SkinLayoutEdit>,
    },
    /// Entries over areas, each interpreted at its own starting cell; one transaction.
    EnterEntries {
        /// Areas and their entries.
        entries: Vec<(GridArea, crate::ProgramEntry)>,
        /// The evaluation dialect selected by the automation member.
        form: FormulaForm,
        /// Whether texts read under the user's region (Range.Formula2Local), not as US English.
        regional: bool,
    },
    /// Values that a program puts into the cells of `entered`: the edits as one transaction, then what a table does
    /// after an entry there.
    EnterValues {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
        /// The cells that got the values.
        entered: GridArea,
    },
    /// Cell edits applied in order as one transaction and one undo step.
    Edit {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
    },
    /// [`Self::Edit`] with formulas that come from the cells of `sources`: under Manual calculation they show the values
    /// of those cells.
    EditFrom {
        /// Authored model edits in application order.
        edits: Vec<CellEdit>,
        /// Where their formulas come from.
        sources: Vec<crate::ShownFrom>,
    },
    /// Inserts or deletes rows or columns of a sheet.
    EditAxis(AxisEdit),
    /// Copies (or, with `cut`, moves) the cells of `from` into `to`.
    Copy {
        /// Source cells.
        from: GridArea,
        /// Destination.
        to: GridArea,
        /// Whether to move the cells and update references to them.
        cut: bool,
    },
    /// Takes back the last edit not yet undone.
    Undo,
    /// Commits again the last edit undone.
    Redo,
    /// Recalculates the workbook now, whatever the calculation mode.
    Recalculate,
    /// Force workbook calculation and retain the evaluator entries of this command.
    CalculateObserved,
    /// Rebuild formula bindings and dependencies, then force every workbook formula.
    Rebuild,
    /// Explicit exact-area calculation.
    CalculateRange {
        /// Explicit worksheet areas to calculate.
        areas: Vec<GridArea>,
    },
    /// Explicit scope and selection.
    Calculate {
        /// Exact calculation scope requested by the caller.
        scope: calc_engine::CalcScope,
        /// How eligible formulas within the scope are selected.
        selection: calc_engine::EvalSelection,
    },
    /// Sets the calculation mode; leaving manual mode recalculates.
    SetCalcMode(CalcMode),
    /// Sets `Application.CalculateBeforeSave`.
    SetCalculateBeforeSave(bool),
    /// Calculates under this numeric mode from now on. Another mode than the one in force calculates every
    /// formula again, whatever the calculation mode (dc-vnkxi).
    SetNumericMode(calc_doc_model::value::NumericMode),
    /// Answers as this version of Excel from now on. Another version than the one in force calculates every
    /// formula again, whatever the calculation mode.
    SetExcelVersion(calc_func::ExcelVersion),
    /// Reads and shows numbers and dates in this region from now on. Another one than the one in force calculates every
    /// formula again.
    SetRegion(crate::FormatProfile),
    /// Counts the workbook's dates from 1904, or from 1900, from now on (`Workbook.Date1904`).
    SetDate1904(bool),
    /// Sets `Workbook.PrecisionAsDisplayed` to false.
    SetFullPrecision,
    /// Enables `Workbook.PrecisionAsDisplayed` and rounds the workbook's numeric inputs.
    SetDisplayedPrecision,
}

impl From<SessionCommand> for SkinIntent {
    fn from(command: SessionCommand) -> Self {
        match command {
            SessionCommand::Command(c) => SkinIntent::Command(c),
            SessionCommand::EnterCell { at, text } => SkinIntent::EnterCell { at, text },
            SessionCommand::EnterCellAndLayout { at, text, layout } => {
                SkinIntent::EnterCellAndLayout { at, text, layout }
            }
            SessionCommand::EnterEntries { entries, form, regional } => {
                SkinIntent::EnterEntries { entries, form, regional }
            }
            SessionCommand::EnterValues { edits, entered } => SkinIntent::EnterValues { edits, entered },
            SessionCommand::Edit { edits } => SkinIntent::Edit { edits },
            SessionCommand::EditFrom { edits, sources } => SkinIntent::EditFrom { edits, sources },
            SessionCommand::EditAxis(edit) => SkinIntent::EditAxis(edit),
            SessionCommand::Copy { from, to, cut } => SkinIntent::Copy { from, to, cut },
            SessionCommand::Undo => SkinIntent::Undo,
            SessionCommand::Redo => SkinIntent::Redo,
            SessionCommand::Recalculate => SkinIntent::Recalculate,
            SessionCommand::CalculateObserved => SkinIntent::CalculateObserved,
            SessionCommand::Rebuild => SkinIntent::Rebuild,
            SessionCommand::CalculateRange { areas } => SkinIntent::CalculateRange { areas },
            SessionCommand::Calculate { scope, selection } => {
                SkinIntent::Calculate { scope, selection }
            }
            SessionCommand::SetCalcMode(mode) => SkinIntent::SetCalcMode(mode),
            SessionCommand::SetCalculateBeforeSave(on) => SkinIntent::SetCalculateBeforeSave(on),
            SessionCommand::SetNumericMode(mode) => SkinIntent::SetNumericMode(mode),
            SessionCommand::SetExcelVersion(version) => SkinIntent::SetExcelVersion(version),
            SessionCommand::SetRegion(region) => SkinIntent::SetRegion(region),
            SessionCommand::SetDate1904(on) => SkinIntent::SetDate1904(on),
            SessionCommand::SetFullPrecision => SkinIntent::SetFullPrecision,
            SessionCommand::SetDisplayedPrecision => SkinIntent::SetDisplayedPrecision,
        }
    }
}

impl SkinIntent {
    /// The UI-free command this intent is, or `None` for the skin-only intents (selection, view
    /// interest, selection-relative entry, macro-checkpoint restore).
    pub fn into_session_command(self) -> Option<SessionCommand> {
        Some(match self {
            SkinIntent::Command(c) => SessionCommand::Command(c),
            SkinIntent::EnterCell { at, text } => SessionCommand::EnterCell { at, text },
            SkinIntent::EnterCellAndLayout { at, text, layout } => {
                SessionCommand::EnterCellAndLayout { at, text, layout }
            }
            SkinIntent::EnterEntries { entries, form, regional } => {
                SessionCommand::EnterEntries { entries, form, regional }
            }
            SkinIntent::EnterValues { edits, entered } => SessionCommand::EnterValues { edits, entered },
            SkinIntent::Edit { edits } => SessionCommand::Edit { edits },
            SkinIntent::EditFrom { edits, sources } => SessionCommand::EditFrom { edits, sources },
            SkinIntent::EditAxis(edit) => SessionCommand::EditAxis(edit),
            SkinIntent::Copy { from, to, cut } => SessionCommand::Copy { from, to, cut },
            SkinIntent::Undo => SessionCommand::Undo,
            SkinIntent::Redo => SessionCommand::Redo,
            SkinIntent::Recalculate => SessionCommand::Recalculate,
            SkinIntent::CalculateObserved => SessionCommand::CalculateObserved,
            SkinIntent::Rebuild => SessionCommand::Rebuild,
            SkinIntent::CalculateRange { areas } => SessionCommand::CalculateRange { areas },
            SkinIntent::Calculate { scope, selection } => {
                SessionCommand::Calculate { scope, selection }
            }
            SkinIntent::SetCalcMode(mode) => SessionCommand::SetCalcMode(mode),
            SkinIntent::SetCalculateBeforeSave(on) => SessionCommand::SetCalculateBeforeSave(on),
            SkinIntent::SetNumericMode(mode) => SessionCommand::SetNumericMode(mode),
            SkinIntent::SetExcelVersion(version) => SessionCommand::SetExcelVersion(version),
            SkinIntent::SetRegion(region) => SessionCommand::SetRegion(region),
            SkinIntent::SetDate1904(on) => SessionCommand::SetDate1904(on),
            SkinIntent::SetFullPrecision => SessionCommand::SetFullPrecision,
            SkinIntent::SetDisplayedPrecision => SessionCommand::SetDisplayedPrecision,
            SkinIntent::EnterSelection { .. }
            | SkinIntent::RestoreMacroCheckpoint(_)
            | SkinIntent::Select(_)
            | SkinIntent::SetInterest { .. } => return None,
        })
    }
}
