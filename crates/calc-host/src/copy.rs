//! Copy and paste, fill, and cut and paste (dc-09v): the cell edits a copy or a move of one area
//! into another makes, as Excel's copy and paste writes them.
//!
//! A copy:
//! - copies a value as it is, and a formula relocated, its relative references keeping their
//!   offsets and its absolute ones staying ([`calc_engine::relocate_formula`]); an empty source
//!   cell clears its target;
//! - copies a legacy (Ctrl+Shift+Enter) array formula whole: its formula relocated, authored as
//!   an array over the same shape at the target; a source that holds only part of one is refused,
//!   as Excel refuses to change part of an array;
//! - leaves the target of a cell a dynamic array spilled into empty (the anchor copied with it spills
//!   again at the target); Paste Values brings the value;
//! - fills a target that is a whole multiple of the source's shape by repeating the source (a fill
//!   down or right is the copy of its first row or column over the rest); a single target cell
//!   takes the source's shape;
//! - copies each cell's format (its cell format, the `s` of the file) with it.
//!
//! A cut (a move) puts the source's cells and their formats at the target, on the same sheet or
//! another, and empties the source, whose cells return to the default format. Every formula of
//! the workbook (the moved ones included) is adjusted as Excel's move adjusts it
//! ([`calc_engine::move_references`], measured in Excel: calc-host's
//! tests/fixtures/dc_gf0/cut-excel.json): a reference to moved cells follows them, one to cells
//! the paste writes over is `#REF!`, and a formula moved to another sheet keeps reading the cells
//! it read. Each defined name whose reference is absolute follows the moved cells too
//! ([`calc_engine::move_name`]), and scoped graph watches rebind the formulas that use it, so
//! they are bound to its new formula; a legacy array moves whole (dc-09v, dc-gf0).
//!
//! Every edit is read from the revision before the copy, so a target that overlaps its source
//! copies what the source held, and the edits commit as one transaction and one undo step.
//!
//! Left as Excel does differently, for now: a sheet-scoped name used without its sheet in a
//! formula that moves to another sheet is not given its sheet.

use crate::command::CellEdit;
use crate::state::HostState;
use calc_doc_model::value::{CalcValue, CellKey, CoreRef, GridArea, SheetId, fold_defined_name};
use calc_func::locale::DateSystem;
use calc_func::{FillAsk, FillLine, FillShown, FillValue};
use calc_doc_model::{ArrayFormula, ArrayKind, CellInput, CellText, FiniteNumber};
use std::rc::Rc;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

/// Why a copy made no edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyRefusal {
    /// The affected workbook metadata cannot be copied or moved by this operation.
    Metadata(&'static str),
    /// The source and the target are on sheets the workbook does not hold.
    UnknownSheet,
    /// The selected areas cannot collapse to one rectangular block.
    MultipleSelections,
    /// The target is not a whole multiple of the source's shape (Excel: "the copy area and the
    /// paste area are not the same size"); for a cut, not the source's shape.
    Shape {
        /// Height and width of the source range.
        source: (u32, u32),
        /// Height and width of the destination range.
        target: (u32, u32),
    },
    /// The target reaches past the grid.
    PastTheGrid,
    /// The copy would make more edits than a copy takes at once.
    TooLarge {
        /// Number of cells the operation would write.
        cells: u64,
    },
    /// A source formula's text does not parse, so it cannot be relocated.
    Unrelocatable {
        /// Cell containing the formula that could not be relocated.
        at: CellKey,
    },
    /// The source holds part of a legacy array formula, which is copied or moved only whole.
    PartOfArray {
        /// Anchor of the legacy array at the source.
        anchor: CellKey,
    },
    /// A cut holds a part of a PivotTable, which moves only whole, with its report filters.
    PartOfPivot,
    /// A PivotTable cannot move to the target, with the reason.
    Pivot(String),
    /// A chart that shows cells of the cut cannot follow them, with the reason.
    Chart(String),
    /// The cells captured for a cut have since changed.
    SourceChanged,
    /// Captured format definitions belong to another workbook or unsupported source records.
    StyleDefinitionsChanged,
    /// A value required for the paste is unavailable in the current calculation.
    UnavailableValue {
        /// Cell whose current value is unavailable.
        at: CellKey,
    },
    /// The destination worksheet is protected.
    Protected,
    /// The destination would change only part of an existing array.
    PartialSpill {
        /// Anchor of the array at the destination.
        anchor: CellKey,
    },
    /// The requested series cannot be filled from the supplied seed.
    Series,
    /// A fill would use a legacy array as its source.
    LegacyFill,
    /// Transposition was requested for a cut.
    TransposeCut,
    /// Transposition was requested for array formulas.
    TransposeArray,
    /// The transposed source intersects a table.
    TransposeTable,
    /// Transposition was requested for a fill.
    TransposeFill,
}

impl fmt::Display for CopyRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metadata(reason)=>write!(f,"{reason} (dc-971p); nothing changed"),
            Self::MultipleSelections => f.write_str("That command cannot be used on multiple selections."),
            Self::TransposeCut => f.write_str("Transposing a cut is not modelled (dc-971p); use Copy first"),
            Self::TransposeTable => f.write_str("Transposing table cells is not modelled (dc-971p); copy their Values to an ordinary range first"),
            Self::TransposeArray => f.write_str("Transposing formulas entered with Ctrl+Shift+Enter is not modelled (dc-971p); choose Values or Cell formats instead"),
            Self::TransposeFill => f.write_str("Transposing a fill is not modelled (dc-971p); copy the cells and use Paste instead"),
            Self::LegacyFill => f.write_str(
                "fill from a legacy array is not modelled; copy its whole extent instead",
            ),
            Self::PartOfPivot => f.write_str(crate::tables::says::PART_OF_A_PIVOT),
            Self::Pivot(reason) => f.write_str(reason),
            Self::SourceChanged => {
                f.write_str("the cut source changed; cut it again before moving it")
            }
            Self::StyleDefinitionsChanged => f.write_str(
                "the copied styles belong to another workbook or have unsupported source changes (dc-971p); copy the source again",
            ),
            Self::UnavailableValue { at } => write!(
                f,
                "row {} column {} has no current calculated value; calculate before copying values",
                at.row(),
                at.column()
            ),
            Self::Protected => {
                f.write_str("pasting into a protected sheet is not modelled; nothing was changed")
            }
            Self::PartialSpill { anchor } => write!(
                f,
                "the edit would change part of the array at row {} column {}; select its whole extent",
                anchor.row(),
                anchor.column()
            ),
            Self::Series => f.write_str(
                "this series needs one date, numbered text or evenly spaced numeric seeds in each row or column",
            ),
            CopyRefusal::UnknownSheet => {
                f.write_str("the copy names a sheet the workbook does not hold")
            }
            CopyRefusal::Shape { source, target } => write!(
                f,
                "the paste area ({} by {}) is not a whole multiple of the copy area ({} by {})",
                target.0, target.1, source.0, source.1
            ),
            CopyRefusal::PastTheGrid => f.write_str("the paste area reaches past the grid"),
            CopyRefusal::TooLarge { cells } => {
                write!(
                    f,
                    "the paste area holds {cells} cells, more than a copy writes at once"
                )
            }
            CopyRefusal::Chart(reason) => f.write_str(reason),
            CopyRefusal::Unrelocatable { at } => write!(
                f,
                "the formula at row {} column {} does not parse, so it cannot be copied",
                at.row(),
                at.column()
            ),
            CopyRefusal::PartOfArray { anchor } => write!(
                f,
                "the copy holds part of the array formula anchored at row {} column {}; an array is copied whole",
                anchor.row(),
                anchor.column()
            ),
        }
    }
}

impl std::error::Error for CopyRefusal {}

/// The most cells one copy writes.
pub use calc_value::COPY_LIMIT;

/// Paste Special's independent content/format choices. Formulas includes literal inputs, as Excel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteMode {
    /// Paste cell contents and formats.
    All,
    /// Paste values without formulas or formats.
    Values,
    /// Paste authored formulas and literal inputs without formats.
    Formulas,
    /// Paste cell formats only.
    Formats,
    /// Paste the source's data validation rules only (xlPasteValidation).
    Validation,
    /// Paste the source's notes and threaded comments only (xlPasteComments).
    Comments,
    /// Paste everything but the border: the destination keeps its own border (xlPasteAllExceptBorders).
    AllExceptBorders,
    /// Paste formulas and literal inputs with the source's number format (xlPasteFormulasAndNumberFormats).
    FormulasAndNumberFormats,
    /// Paste values with the source's number format (xlPasteValuesAndNumberFormats).
    ValuesAndNumberFormats,
    /// Paste everything and keep the destination's overlapping conditional rules, the source's rules first
    /// (xlPasteAllMergingConditionalFormats).
    AllMergingConditionalFormats,
    /// As `All`, by a macro's PasteSpecial: it writes the rows that a filter hides, too.
    AllSpecial,
}

impl PasteMode {
    /// The content and metadata mode a mix is built on; the style splice is `splices_formats`.
    pub(crate) fn base(self) -> Self {
        match self {
            Self::AllExceptBorders => Self::All,
            Self::FormulasAndNumberFormats => Self::Formulas,
            Self::ValuesAndNumberFormats => Self::Values,
            Self::AllMergingConditionalFormats | Self::AllSpecial => Self::All,
            other => other,
        }
    }

    /// Whether the mode splices the source's cell format into the destination's own.
    fn splices_formats(self) -> bool {
        matches!(
            self,
            Self::AllExceptBorders | Self::FormulasAndNumberFormats | Self::ValuesAndNumberFormats
        )
    }

    /// Whether the mode writes cell contents; the others write formats or metadata only.
    pub(crate) fn writes_contents(self) -> bool {
        matches!(self.base(), Self::All | Self::Values | Self::Formulas)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FillSeriesModifier {
    Default,
    Invert,
    Ask(FillAsk),
    LinearTrend,
    GrowthTrend,
}

#[derive(Clone, Copy)]
pub(crate) struct FillMode<'a> {
    pub(crate) paste: PasteMode,
    pub(crate) modifier: FillSeriesModifier,
    /// The user's own fill lists.
    pub(crate) lists: &'a [Vec<String>],
}

impl Default for FillMode<'_> {
    fn default() -> Self {
        Self {
            paste: PasteMode::All,
            modifier: FillSeriesModifier::Default,
            lists: &[],
        }
    }
}

#[derive(Clone, Copy)]
struct FillSeries<'a> {
    down: bool,
    modifier: FillSeriesModifier,
    lists: &'a [Vec<String>],
}

/// A clipboard rectangle, with optional compact axes for aligned nonadjacent cells.
/// Formulas and styles still use the original cell addresses.
#[derive(Clone, Debug)]
pub(crate) struct CopyShape {
    pub(crate) bounds: GridArea,
    axes: Option<PackedAxes>,
}

#[derive(Clone, Debug)]
struct PackedAxes {
    rows: Vec<u32>,
    columns: Vec<u32>,
}

impl CopyShape {
    pub(crate) fn rectangle(bounds: GridArea) -> Self {
        Self { bounds, axes: None }
    }

    fn pack(areas: &[GridArea]) -> Result<Self, CopyRefusal> {
        let first = areas.first().ok_or(CopyRefusal::MultipleSelections)?;
        if areas.len() == 1 {
            return Ok(Self::rectangle(*first));
        }
        let sheet = first.sheet();
        if areas.iter().any(|area| area.sheet() != sheet) {
            return Err(CopyRefusal::MultipleSelections);
        }
        let rows = Self::positions(
            areas
                .iter()
                .map(|area| (area.first().row(), area.last().row())),
        );
        let columns = Self::positions(
            areas
                .iter()
                .map(|area| (area.first().column(), area.last().column())),
        );
        let cells = (rows.len() as u64) * (columns.len() as u64);
        if cells > areas.iter().map(|area| area.cell_count()).sum::<u64>() {
            return Err(CopyRefusal::MultipleSelections);
        }
        if cells > COPY_LIMIT {
            return Err(CopyRefusal::TooLarge { cells });
        }
        let key = |row, column| CellKey::new(sheet, row, column).expect("within a selected area");
        let bounds = GridArea::new(
            key(rows[0], columns[0]),
            key(*rows.last().unwrap(), *columns.last().unwrap()),
        )
        .expect("selected cells share a worksheet");
        if cells == bounds.cell_count() && areas.iter().any(|area| *area == bounds) {
            return Ok(Self::rectangle(bounds));
        }
        let shape = Self {
            bounds,
            axes: Some(PackedAxes { rows, columns }),
        };
        // Mark the starts and ends of each rectangle in packed coordinates. A prefix sum in
        // both directions checks full coverage without visiting the same cells for every area.
        let (height, width) = shape.size();
        let width = width as usize;
        let height = height as usize;
        let mut coverage = vec![0i32; height * width];
        for area in areas {
            let packed = shape
                .project(*area)
                .expect("the shape contains the selected axes");
            let top = (packed.first().row() - bounds.first().row()) as usize;
            let bottom = (packed.last().row() - bounds.first().row()) as usize + 1;
            let left = (packed.first().column() - bounds.first().column()) as usize;
            let right = (packed.last().column() - bounds.first().column()) as usize + 1;
            coverage[top * width + left] += 1;
            if right < width {
                coverage[top * width + right] -= 1;
            }
            if bottom < height {
                coverage[bottom * width + left] -= 1;
                if right < width {
                    coverage[bottom * width + right] += 1;
                }
            }
        }
        for row in 0..height {
            let mut across = 0;
            for column in 0..width {
                let at = row * width + column;
                across += coverage[at];
                coverage[at] = across + if row == 0 { 0 } else { coverage[at - width] };
                if coverage[at] == 0 {
                    return Err(CopyRefusal::MultipleSelections);
                }
            }
        }
        if cells == bounds.cell_count() {
            Ok(Self::rectangle(bounds))
        } else {
            Ok(shape)
        }
    }

    /// Without the rows that do not show, for a copy under a filter that has chosen rows. Copied cells that all are hidden
    /// stay. Whether the rows that are left have gaps.
    fn leave_out_hidden_rows(&mut self, host: &HostState) -> bool {
        let sheet = self.bounds.sheet();
        let layouts = host.model.definitions().visible_axis_layouts_for(sheet);
        let first = self.bounds.first();
        let rows: Vec<u32> = match &self.axes {
            Some(axes) => axes.rows.clone(),
            None => (first.row()..=self.bounds.last().row()).collect(),
        };
        let shown: Vec<u32> =
            rows.iter().copied().filter(|&row| !layouts.get(sheet, calc_doc_model::Axis::Rows, row).hidden()).collect();
        let (Some(&top), Some(&bottom)) = (shown.first(), shown.last()) else { return false };
        if shown.len() == rows.len() {
            return false;
        }
        let columns: Vec<u32> = match &self.axes {
            Some(axes) => axes.columns.clone(),
            None => (first.column()..=self.bounds.last().column()).collect(),
        };
        let key = |row, column| CellKey::new(sheet, row, column).expect("within the copied cells");
        self.bounds = GridArea::new(key(top, first.column()), key(bottom, self.bounds.last().column())).expect("one worksheet");
        let gaps = shown.len() as u64 != u64::from(self.bounds.row_count());
        let whole = !gaps && columns.len() as u64 == u64::from(self.bounds.column_count());
        self.axes = (!whole).then_some(PackedAxes { rows: shown, columns });
        gaps
    }

    /// The rows copied, in order, where the copied cells have gaps.
    pub(crate) fn packed_rows(&self) -> Option<&[u32]> {
        self.axes.as_ref().map(|axes| axes.rows.as_slice())
    }

    /// The columns copied, in order, where the copied cells have gaps.
    pub(crate) fn packed_columns(&self) -> Option<&[u32]> {
        self.axes.as_ref().map(|axes| axes.columns.as_slice())
    }

    fn positions(ranges: impl Iterator<Item = (u32, u32)>) -> Vec<u32> {
        let mut ranges: Vec<_> = ranges.collect();
        ranges.sort_unstable();
        let mut positions = Vec::new();
        for (start, end) in ranges {
            let after_last = positions.last().map_or(start, |last| *last + 1);
            positions.extend(start.max(after_last)..=end);
        }
        positions
    }

    pub(crate) fn is_packed(&self) -> bool {
        self.axes.is_some()
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.axes.as_ref().map_or(
            (self.bounds.row_count(), self.bounds.column_count()),
            |axes| (axes.rows.len() as u32, axes.columns.len() as u32),
        )
    }

    pub(crate) fn source(&self, row: u32, column: u32) -> CellKey {
        let first = self.bounds.first();
        let (row, column) = self.axes.as_ref().map_or_else(
            || (first.row() + row, first.column() + column),
            |axes| (axes.rows[row as usize], axes.columns[column as usize]),
        );
        CellKey::new(first.sheet(), row, column).expect("within the clipboard shape")
    }

    pub(crate) fn compact(&self) -> GridArea {
        let first = self.bounds.first();
        let (height, width) = self.size();
        let last = CellKey::new(
            first.sheet(),
            first.row() + height - 1,
            first.column() + width - 1,
        )
        .expect("packing never widens the selected bounds");
        GridArea::new(first, last).expect("both corners share a worksheet")
    }

    /// Intersect with the selected cells and collapse gaps on each axis.
    pub(crate) fn project(&self, area: GridArea) -> Option<GridArea> {
        let area = self.bounds.intersection(area)?;
        let Some(axes) = self.axes.as_ref() else {
            return Some(area);
        };
        let ranks = |positions: &[u32], start, end, origin| {
            let low = positions.partition_point(|&value| value < start);
            let high = positions.partition_point(|&value| value <= end);
            (low < high).then(|| (origin + low as u32, origin + high as u32 - 1))
        };
        let (first, last) = (area.first(), area.last());
        let ((top, bottom), (left, right)) = (
            ranks(
                &axes.rows,
                first.row(),
                last.row(),
                self.bounds.first().row(),
            )?,
            ranks(
                &axes.columns,
                first.column(),
                last.column(),
                self.bounds.first().column(),
            )?,
        );
        let key = |row, column| {
            CellKey::new(first.sheet(), row, column).expect("inside the compact bounds")
        };
        GridArea::new(key(top, left), key(bottom, right)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn packed_copy_requires_full_coverage_after_closing_axis_gaps() {
        let sheet = calc_value::SheetId::from_parts(0, 0);
        let key = |row, col| CellKey::new(sheet, row, col).unwrap();
        let area = |top, left, bottom, right| {
            GridArea::new(key(top, left), key(bottom, right)).unwrap()
        };
        let b2 = GridArea::cell(key(2, 2));
        let d2 = GridArea::cell(key(2, 4));
        let b4 = GridArea::cell(key(4, 2));
        let d4 = GridArea::cell(key(4, 4));
        let shape = CopyShape::pack(&[d4, d2, b4, b2, b2]).unwrap();
        assert_eq!(shape.size(), (2, 2));
        assert_eq!(shape.source(1, 1), key(4, 4));
        assert_eq!(shape.project(d4), Some(GridArea::cell(key(3, 3))));
        assert_eq!(shape.project(GridArea::cell(key(3, 3))), None);
        let overlapping = [area(2, 2, 3, 3), area(2, 3, 2, 4)];
        assert!(matches!(
            CopyShape::pack(&overlapping),
            Err(CopyRefusal::MultipleSelections)
        ));
    }
}

/// An immutable copy of authored content, cell formats and current values. It stays in the host;
/// the page receives only a clipboard token and a text export.
#[derive(Clone, Debug)]
pub struct CopySnapshot {
    /// The cells held here: of whole columns and rows only as far as any worksheet uses them.
    shape: CopyShape,
    /// The cells that were copied, where they are more than those of `shape`.
    named: Option<CopyShape>,
    /// The copied cells have gaps between them, as rows that a filter hides or several areas: an ordinary paste brings
    /// values instead of formulas (Excel 16.0.20729, set 35 of 2 January 2027 for the areas).
    scattered: bool,
    /// The full name of the workbook, by which another one links to it.
    book: String,
    pub(crate) merges: Vec<GridArea>,
    model: Arc<calc_doc_model::ModelRoot>,
    styles: BTreeMap<CellKey, u32>,
    values: BTreeMap<CellKey, Result<Option<CellInput>, CopyRefusal>>,
    /// The cells whose format shows a date or a time.
    shown: BTreeMap<CellKey, FillShown>,
    spills: Vec<GridArea>,
    /// Where the first cell stood at the copy, when the cells were taken again since.
    at_copy: CellKey,
    /// The results that the values came from.
    results: calc_engine::contract::ReadViewId,
}

impl CopySnapshot {
    /// Whether nothing of the workbook changed since the copy, no result either.
    pub(crate) fn is_as_copied(&self, host: &HostState) -> bool {
        Arc::ptr_eq(&self.model, &host.model) && self.results == host.engine.result_view()
    }

    /// These cells, which `earlier` held too, where they stood then.
    pub(crate) fn of_copy(mut self, earlier: &Self) -> Self {
        self.at_copy = earlier.at_copy;
        self
    }

    /// Where the cell at a row and column of the copied ones stood at the copy.
    pub(crate) fn stood_at(&self, row: u32, column: u32) -> Option<CellKey> {
        let (at, now) = (self.shape.source(row, column), self.shape.bounds.first());
        let moved = |at: u32, now: u32, then: u32| (at + then).checked_sub(now);
        CellKey::new(at.sheet(), moved(at.row(), now.row(), self.at_copy.row())?, moved(at.column(), now.column(), self.at_copy.column())?).ok()
    }

    /// Whether the cells are of the workbook `host` holds.
    pub fn is_of(&self, host: &HostState) -> bool {
        self.model.same_lineage(&host.model)
    }

    /// Which of `copied`, the cells of a group of worksheets, each of the worksheets `targets` of `host` gets (Excel
    /// 16.0.20729, 1 January 2027). On the worksheets that they came from each gets its own. In another workbook worksheets
    /// that stand side by side go to the selected ones in their order. Of worksheets with others between them, the first
    /// one goes to every selected one of the same workbook.
    pub fn for_group<'c>(copied: &'c [Self], host: &HostState, targets: &[SheetId]) -> Result<Vec<&'c Self>, &'static str> {
        if copied.len() != targets.len() {
            return Err("You can't paste this here because the Copy area and paste area aren't the same size.");
        }
        let tab = |model: &calc_doc_model::ModelRoot, sheet| model.sheets().iter().position(|entry| entry.id() == sheet);
        let mut copied: Vec<_> = copied.iter().map(|cells| (tab(&cells.model, cells.area().sheet()), cells)).collect();
        copied.sort_by_key(|(tab, _)| *tab);
        let here = copied[0].1.is_of(host);
        if here {
            let own = |sheet: &SheetId| copied.iter().find(|(_, cells)| cells.area().sheet() == *sheet).map(|(_, cells)| *cells);
            if let Some(own) = targets.iter().map(own).collect() {
                return Ok(own);
            }
        }
        let side_by_side = copied.windows(2).all(|pair| pair[1].0 == pair[0].0.map(|tab| tab + 1));
        match (here, side_by_side) {
            (true, false) => Ok(vec![copied[0].1; targets.len()]),
            (true, true) => Err("Select the worksheets you copied from."),
            (false, false) => Err("This action won't work on multiple selections."),
            (false, true) => {
                let mut order: Vec<_> = targets.iter().map(|sheet| tab(&host.model, *sheet)).collect();
                order.sort_unstable();
                Ok(targets.iter().map(|sheet| copied[order.binary_search(&tab(&host.model, *sheet)).expect("its own place")].1).collect())
            }
        }
    }

    /// Whether `host` still holds the workbook as it was when the cells were cut.
    pub(crate) fn is_current(&self, host: &HostState) -> bool {
        host.revision() == self.model.revision()
            && self.styles.iter().all(|(&at, &style)| host.model.cell(at) == self.model.cell(at) && host.cell_style(at) == style)
    }

    /// What a formula of `host` writes before a reference to the copied worksheet.
    pub(crate) fn qualifier(&self, host: &HostState) -> Result<String, String> {
        let sheet = self.model.sheet_by_id(self.area().sheet()).ok_or("The linked worksheet is unavailable")?;
        let name = sheet.name().text().to_string_lossy();
        let name = if self.is_of(host) { name } else { format!("[{}]{name}", crate::linked_books::split(&self.book).1) };
        Ok(calc_fml::reference::sheet_qualifier(&name))
    }

    /// Capture source cells and styles at the current workbook revision.
    pub fn capture(host: &HostState, from: GridArea) -> Result<Self, CopyRefusal> {
        Self::capture_areas(host, &[from])
    }

    /// Whether the copied cells have gaps between them.
    pub(crate) fn leaves_out_rows(&self) -> bool {
        self.scattered
    }

    /// Capture aligned ranges as one clipboard grid, keeping their original cell coordinates.
    pub fn capture_areas(host: &HostState, areas: &[GridArea]) -> Result<Self, CopyRefusal> {
        Self::capture_rows(host, areas, false)
    }

    /// Capture what Copy takes of `areas`: on a worksheet where a filter has chosen rows only the rows that show, those
    /// hidden by hand and those outside the filter's range too. A paste of rows with gaps between them brings the formats
    /// and values, not the formulas, unless it is transposed (Excel 16.0.20729, engine cases ms-pastegrid-*). Cut takes
    /// every row.
    pub fn capture_copy(host: &HostState, areas: &[GridArea]) -> Result<Self, CopyRefusal> {
        let filtered = areas.first().is_some_and(|area| crate::filter::chooses_rows(host, area.sheet()));
        Self::capture_rows(host, areas, filtered)
    }

    fn capture_rows(host: &HostState, areas: &[GridArea], only_shown: bool) -> Result<Self, CopyRefusal> {
        let (mut held, mut named) = held_part(host, areas)?;
        let mut scattered = held.is_packed();
        if only_shown {
            scattered |= held.leave_out_hidden_rows(host);
            if let Some(named) = &mut named {
                named.leave_out_hidden_rows(host);
            }
        }
        let mut snapshot = Self::capture_shape(host, held)?;
        snapshot.scattered = scattered;
        // Whole columns: their format in the rows under the cells held here.
        if let Some(named) = named.as_ref().filter(|named| named.bounds.row_count() > snapshot.shape.bounds.row_count()) {
            let below = snapshot.shape.bounds.last().row() + 1;
            for column in 0..named.size().1 {
                let at = CellKey::new(named.bounds.sheet(), below, named.source(0, column).column()).expect("inside the worksheet");
                snapshot.styles.insert(at, host.cell_style(at));
            }
            // The whole worksheet: the formats of its rows beside those cells, one for each run of columns alike.
            if named.size().1 > snapshot.shape.size().1 {
                let mut before = None;
                for column in snapshot.shape.size().1..named.size().1 {
                    let column = named.source(0, column).column();
                    let own = snapshot.styles.get(&CellKey::new(named.bounds.sheet(), below, column).expect("inside the worksheet")).cloned();
                    if before.as_ref() == Some(&own) {
                        continue;
                    }
                    before = Some(own);
                    for row in 0..snapshot.shape.size().0 {
                        let at = CellKey::new(named.bounds.sheet(), snapshot.shape.source(row, 0).row(), column).expect("inside the worksheet");
                        snapshot.styles.insert(at, host.cell_style(at));
                    }
                }
            }
        }
        snapshot.named = named;
        snapshot.merges = host.merged_areas(snapshot.area().sheet()).into_iter()
            .filter(|area| snapshot.shape.project(*area).is_some())
            .collect();
        Ok(snapshot)
    }

    fn capture_shape(host: &HostState, shape: CopyShape) -> Result<Self, CopyRefusal> {
        if host.model.sheet_by_id(shape.bounds.sheet()).is_none() {
            return Err(CopyRefusal::UnknownSheet);
        }
        let (rows, columns) = shape.size();
        let count = u64::from(rows) * u64::from(columns);
        if count > COPY_LIMIT {
            return Err(CopyRefusal::TooLarge { cells: count });
        }
        let mut cells = Vec::with_capacity(count as usize);
        for row in 0..rows {
            for column in 0..columns {
                cells.push(shape.source(row, column));
            }
        }
        let page = crate::project(
            host,
            &crate::ProjectionRequest {
                cells: cells.clone(),
            },
        )
        .map_err(|_| CopyRefusal::UnknownSheet)?;
        let values =
            page.cells()
                .iter()
                .map(|cell| {
                    let unavailable = || CopyRefusal::UnavailableValue { at: cell.at() };
                    let value = match (cell.value(), cell.value().shown()) {
                        (crate::ProjectedValue::Empty, _) => Ok(None),
                        (_, Some(value)) => match value_input(&value) {
                            Some(input) => Ok(Some(input)),
                            None if matches!(value.core_ref(), CoreRef::Empty) => Ok(None),
                            None => Err(unavailable()),
                        },
                        (_, None) => Err(unavailable()),
                    };
                    (cell.at(), value)
                })
                .collect();
        let styles: BTreeMap<_, _> = cells.iter().map(|&at| (at, host.cell_style(at))).collect();
        let mut by_style = BTreeMap::new();
        let mut shown = BTreeMap::new();
        for (&at, &style) in &styles {
            let kind = *by_style
                .entry(style)
                .or_insert_with(|| fill_shown(host.style_number_format(host.styles(), style).unwrap_or("")));
            if kind != FillShown::Number {
                shown.insert(at, kind);
            }
        }
        Ok(Self {
            at_copy: shape.bounds.first(),
            shape,
            named: None,
            scattered: false,
            book: host.full_name(),
            merges: Vec::new(),
            model: Arc::clone(&host.model),
            values,
            styles,
            shown,
            spills: spill_areas(host).collect(),
            results: host.engine.result_view(),
        })
    }

    /// The format band of the source sheet's column or row `index` when the snapshot was taken.
    pub fn axis_format(
        &self,
        axis: calc_doc_model::Axis,
        index: u32,
    ) -> calc_doc_model::AxisFormat {
        self.model
            .definitions()
            .axis_layouts()
            .get(self.area().sheet(), axis, index)
    }

    /// Whether `host` still holds in the copied cells what was copied.
    pub(crate) fn holds_copied(&self, host: &HostState) -> bool {
        self.is_of(host) && host.model.cells(self.area()).into_iter().flatten().eq(self.model.cells(self.area()).into_iter().flatten())
    }

    /// Return the bounds of the worksheet cells captured in this snapshot.
    pub fn area(&self) -> GridArea {
        self.shape.bounds
    }

    pub(crate) fn shape(&self) -> &CopyShape {
        &self.shape
    }

    /// The cells of `target` that take a copied formula which fills more than its own cell, each such formula's own first.
    pub(crate) fn spilled_in(&self, target: GridArea) -> Vec<Vec<CellKey>> {
        let (rows, columns) = self.shape.size();
        let mut found = Vec::new();
        for spill in self.spills.iter().filter(|area| area.cell_count() > 1 && area.sheet() == self.area().sheet()) {
            let places = || (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
            if !places().any(|(row, column)| self.shape.source(row, column) == spill.first()) {
                continue;
            }
            let parts: Vec<_> = places().filter(|&(row, column)| spill.contains(self.shape.source(row, column))).collect();
            for down in (0..target.row_count()).step_by(rows as usize) {
                for along in (0..target.column_count()).step_by(columns as usize) {
                    let at = |&(row, column): &(u32, u32)| CellKey::new(target.sheet(), target.first().row() + down + row, target.first().column() + along + column).ok();
                    found.push(parts.iter().filter_map(at).collect());
                }
            }
        }
        found
    }

    /// The bounds of the cells that were copied, whole columns and rows included.
    pub(crate) fn named_area(&self) -> GridArea {
        self.named.as_ref().unwrap_or(&self.shape).bounds
    }

    /// The cells that a paste at `to` stands for, where `to` got the held cells ([`Self::target`]).
    pub(crate) fn named_target(&self, to: GridArea, transpose: bool) -> GridArea {
        let Some(named) = &self.named else { return to };
        let ((rows, columns), (held_rows, held_columns)) = (named.size(), self.shape.size());
        let (more_rows, more_columns) = (rows - held_rows, columns - held_columns);
        let (more_rows, more_columns) = if transpose { (more_columns, more_rows) } else { (more_rows, more_columns) };
        CellKey::new(to.sheet(), to.last().row() + more_rows, to.last().column() + more_columns)
            .and_then(|last| GridArea::new(to.first(), last))
            .unwrap_or(to)
    }

    /// Plan one atomic paste. A cut additionally verifies the source still holds the snapshot.
    pub fn edits(
        &self,
        host: &HostState,
        to: GridArea,
        mode: PasteMode,
        cut: bool,
        series: Option<bool>,
    ) -> Result<Vec<CellEdit>, CopyRefusal> {
        self.edits_oriented(host, to, mode, cut, series, false)
    }

    /// Sort cell inputs/styles through the clipboard relocator. The complete permutation
    /// applies metadata once, after every source row (or column) has been read from immutable snapshots.
    pub(crate) fn sorted_edits(
        host: &HostState,
        from: GridArea,
        to: GridArea,
    ) -> Result<Vec<CellEdit>, CopyRefusal> {
        // Sort has already checked the complete tiling. Avoid rescanning
        // every merge on the worksheet for each individual row.
        let row = Self::capture_shape(host, CopyShape::rectangle(from))?;
        let to = row.target(to)?;
        check_destination(host, to, PasteMode::All)?;
        copy_edits_from(
            host,
            from,
            to,
            false,
            Some(&row),
            PasteMode::All,
            None,
            false,
            false,
            true,
            false,
            None,
        )
    }

    pub(crate) fn edits_oriented(
        &self,
        host: &HostState,
        to: GridArea,
        mode: PasteMode,
        cut: bool,
        series: Option<bool>,
        transpose: bool,
    ) -> Result<Vec<CellEdit>, CopyRefusal> {
        if transpose && cut {
            return Err(CopyRefusal::TransposeCut);
        }
        if cut && self.shape.is_packed() {
            return Err(CopyRefusal::MultipleSelections);
        }
        let contains = |at| self.shape.project(GridArea::cell(at)).is_some();
        if transpose
            && self
                .model
                .definitions()
                .tables()
                .iter()
                .any(|table| self.shape.project(table.area).is_some())
        {
            return Err(CopyRefusal::TransposeTable);
        }
        if transpose
            && matches!(mode.base(), PasteMode::All | PasteMode::Formulas)
            // A formula that spills is turned as any other, and its result spills from there as it did (Excel
            // 16.0.20729, engine case ms-pastegrid-rotate).
            && self.model.definitions().arrays_meeting(self.area()).into_iter().any(|array| {
                array.kind() == calc_doc_model::ArrayKind::Legacy && self.shape.project(array.area()).is_some()
            })
        {
            return Err(CopyRefusal::TransposeArray);
        }
        // The caller has looked at the workbook that cells of another one were cut in.
        let foreign = !self.is_of(host);
        if cut && !foreign && !self.is_current(host) {
            return Err(CopyRefusal::SourceChanged);
        }
        let to = self.target_oriented(to, transpose)?;
        let mut whole = self.named.as_ref().map(|shape| (shape, self.named_target(to, transpose)));
        let mut to = to;
        // One row of formats on whole columns is written as far as cells are used, and under them as the columns' own.
        if mode.base() == PasteMode::Formats && !transpose && whole.is_none()
            && let Some(used) = self.used_part(host, to)
        {
            whole = Some((&self.shape, to));
            to = used;
        }
        // Whole rows are written as far as cells are used, and past them as the rows' own.
        if !transpose && !cut && whole.is_none()
            && let Some(used) = self.used_columns(host, to)
        {
            whole = Some((&self.shape, to));
            to = used;
        }
        // Whole rows and columns that are held whole.
        let bounds = self.shape.bounds;
        if whole.is_none() && !transpose && (bounds.row_count() == calc_value::MAX_ROWS || bounds.column_count() == calc_value::MAX_COLUMNS) {
            whole = Some((&self.shape, to));
        }
        check_destination(host, to, mode.base())?;
        if cut && !foreign {
            check_destination(host, self.area(), PasteMode::All)?;
            // Cells put back where they are: nothing is overwritten, so no range that reads them loses a part.
            if to == self.area() {
                return Ok(Vec::new());
            }
        }
        copy_edits_from(
            host,
            self.area(),
            to,
            cut,
            Some(self),
            mode,
            series.map(|down| FillSeries {
                down,
                modifier: FillSeriesModifier::Default,
                lists: &[],
            }),
            false,
            transpose,
            false,
            true,
            whole,
        )
    }

    /// The rows of `to`, whole columns, that some worksheet uses, when one copied row without conditional formats goes
    /// on more cells than a paste writes.
    fn used_part(&self, host: &HostState, to: GridArea) -> Option<GridArea> {
        let from = self.shape.bounds;
        let ruled = self.model.definitions().conditional_rules(from.sheet()).iter()
            .any(|rule| rule.areas.iter().any(|area| area.intersection(from).is_some()));
        if ruled || self.shape.size().0 != 1 || to.cell_count() <= COPY_LIMIT || to.last().row() != calc_value::MAX_ROWS {
            return None;
        }
        let row = used_corner(host, true).0.max(to.first().row()).min(calc_value::MAX_ROWS - 1);
        GridArea::new(to.first(), CellKey::new(to.sheet(), row, to.last().column()).ok()?).ok()
    }

    /// The columns of `to`, whole rows, that some worksheet or a conditional format of the copied rows uses: a cell to
    /// the last column each time would be millions of them.
    fn used_columns(&self, host: &HostState, to: GridArea) -> Option<GridArea> {
        use calc_value::MAX_COLUMNS;
        let from = self.shape.bounds;
        if from.column_count() != MAX_COLUMNS || from.last().row() == calc_value::MAX_ROWS || to.column_count() != MAX_COLUMNS || to.last().row() == calc_value::MAX_ROWS {
            return None;
        }
        let ruled = self.model.definitions().conditional_rules(from.sheet()).iter()
            .flat_map(|rule| &rule.areas).filter_map(|area| area.intersection(from)).map(|area| area.last().column()).max();
        // Cells of another workbook are in this copy only.
        let own = if self.is_of(host) { 1 } else {
            let end = |row| self.styles.get(&CellKey::new(from.sheet(), row, MAX_COLUMNS).expect("inside the worksheet"));
            let held = self.values.iter().filter(|(_, value)| !matches!(value, Ok(None))).map(|(at, _)| at.column());
            let formatted = self.styles.iter().filter(|(at, style)| end(at.row()) != Some(style)).map(|(at, _)| at.column());
            held.chain(formatted).max().unwrap_or(1)
        };
        let column = last_edge(host).max(ruled.unwrap_or(1)).max(own);
        if column == MAX_COLUMNS {
            return None;
        }
        GridArea::new(to.first(), CellKey::new(to.sheet(), to.last().row(), column).ok()?).ok()
    }

    /// Extend a seed rectangle along one axis, including an incomplete repetition at the far edge.
    pub fn fill_edits(
        &self,
        host: &HostState,
        to: GridArea,
        down: bool,
        series: bool,
    ) -> Result<Vec<CellEdit>, CopyRefusal> {
        self.fill_edits_with_mode(host, to, down, series, FillMode::default())
    }

    pub(crate) fn fill_edits_with_mode(
        &self,
        host: &HostState,
        to: GridArea,
        down: bool,
        series: bool,
        mode: FillMode<'_>,
    ) -> Result<Vec<CellEdit>, CopyRefusal> {
        check_destination(host, to, mode.paste.base())?;
        copy_edits_from(
            host,
            self.area(),
            to,
            false,
            Some(self),
            mode.paste,
            series.then_some(FillSeries {
                down,
                modifier: mode.modifier,
                lists: mode.lists,
            }),
            true,
            false,
            false,
            true,
            None,
        )
    }

    /// Resolve the destination range, expanding a single cell, row or column to the source dimensions.
    pub fn target(&self, to: GridArea) -> Result<GridArea, CopyRefusal> {
        self.target_oriented(to, false)
    }

    pub(crate) fn target_oriented(
        &self,
        to: GridArea,
        transpose: bool,
    ) -> Result<GridArea, CopyRefusal> {
        let turned = |(rows, columns)| if transpose { (columns, rows) } else { (rows, columns) };
        let (height, width) = turned(self.shape.size());
        let Some(named) = &self.named else { return expanded(to, height, width) };
        let (named_height, named_width) = turned(named.size());
        // Whole columns need every row under the first cell, though only the used ones are written.
        let first = to.first();
        CellKey::new(to.sheet(), first.row() + named_height - 1, first.column() + named_width - 1)
            .map_err(|_| CopyRefusal::PastTheGrid)?;
        let last = CellKey::new(
            to.sheet(),
            if named_height == height { to.last().row() } else { first.row() },
            if named_width == width { to.last().column() } else { first.column() },
        );
        expanded(last.and_then(|last| GridArea::new(first, last)).map_err(|_| CopyRefusal::PastTheGrid)?, height, width)
    }
}

/// The last row and the last column whose cells any worksheet uses, merged ones included: a hidden row or one of another
/// height has nothing to copy. The formats of whole columns count only with `whole_columns`.
fn used_corner(host: &HostState, whole_columns: bool) -> (u32, u32) {
    let mut used = (1, 1);
    for sheet in host.model.sheets() {
        let merged = host.merged_areas(sheet.id()).into_iter()
            .filter(|area| area.last().row() < calc_value::MAX_ROWS && area.last().column() < calc_value::MAX_COLUMNS);
        for area in merged.chain(host.extent_used(sheet.id(), whole_columns, false)) {
            used = (used.0.max(area.last().row()), used.1.max(area.last().column()));
        }
    }
    used
}

/// The last column of any worksheet with a cell of its own: from there on each row is one format, which may be the row's.
fn last_edge(host: &HostState) -> u32 {
    let definitions = host.model.definitions();
    let edge = |area: GridArea| match area.last().column() {
        calc_value::MAX_COLUMNS => area.first().column() - 1,
        last => last,
    };
    let mut last = definitions.styles().runs.iter().map(|run| edge(run.area)).max().unwrap_or(1);
    last = definitions.cell_formats().map(|(at, _)| at.column()).fold(last, u32::max);
    for sheet in host.model.sheets() {
        let id = sheet.id();
        last = host.merged_areas(id).into_iter().map(edge).fold(last, u32::max);
        last = last.max(host.used_area(id).map_or(1, |used| used.last().column()));
        if let Some(loaded) = host.loaded.sheet(id) {
            let moved = |area: GridArea| host.axis_edits.iter().try_fold(area, |area, edit| calc_doc_model::moved_area(*edit, area));
            let cells = loaded.explicit_styles().filter(|(row, column, style)| *style != loaded.default_style(*row, *column))
                .filter_map(|(row, column, _)| CellKey::new(id, row, column).ok().map(GridArea::cell));
            last = cells.chain(loaded.default_styles().map(|run| run.area))
                .filter_map(|area| Some(crate::facts::still_whole(area, moved(area)?))).map(edge).fold(last, u32::max);
        }
    }
    last.max(1)
}

/// The widths of whole columns and the heights of whole rows go with them, with their formats alone too (Excel
/// 16.0.20729, 26 and 27 December 2026). Each place keeps its outline level, except in a copy of a whole worksheet,
/// which brings its levels and its standard width.
fn whole_axes(host: &HostState, source: &calc_doc_model::ModelRoot, shape: &CopyShape, to: GridArea) -> Vec<CellEdit> {
    use calc_doc_model::{Axis, AxisFormatEdit};
    let (from, layouts) = (shape.bounds.sheet(), host.model().definitions().axis_layouts());
    let own = source.definitions().axis_layouts();
    let (rows, columns) = shape.size();
    let mut edits = Vec::new();
    let all = shape.bounds.column_count() == calc_value::MAX_COLUMNS && shape.bounds.row_count() == calc_value::MAX_ROWS;
    if all && own.default_column_width(from) != layouts.default_column_width(to.sheet()) {
        edits.push(CellEdit::DefaultColumnWidth { sheet: to.sheet(), width: own.default_column_width(from) });
    }
    let mut follow = |axis, index: u32, source: u32| {
        let (before, copied) = (layouts.get(to.sheet(), axis, index), own.get(from, axis, source));
        let after = before.with_size(copied.size(), copied.custom()).map(|layout| layout.with_best_fit(copied.best_fit()).with_hidden(copied.hidden()))
            .and_then(|layout| if all { layout.with_outline(copied.outline_level(), copied.collapsed()) } else { Some(layout) });
        if let Some(after) = after.filter(|after| *after != before) {
            edits.extend(AxisFormatEdit::new(to.sheet(), axis, index, after).map(CellEdit::AxisFormat));
        }
    };
    if shape.bounds.row_count() == calc_value::MAX_ROWS {
        for offset in 0..to.column_count() {
            follow(Axis::Columns, to.first().column() + offset, shape.source(0, offset % columns).column());
        }
    }
    if all {
        // The whole worksheet: only the rows that say something of their own, here or there.
        let own: BTreeSet<u32> = layouts.bands(to.sheet(), Axis::Rows).chain(source.definitions().axis_layouts().bands(from, Axis::Rows))
            .map(|(row, _)| row).collect();
        for row in own {
            follow(Axis::Rows, row, row);
        }
    } else if shape.bounds.column_count() == calc_value::MAX_COLUMNS {
        for offset in 0..to.row_count() {
            follow(Axis::Rows, to.first().row() + offset, shape.source(offset % rows, 0).row());
        }
    }
    edits
}

/// What a copy of `areas` holds, and what it was named as when that is more: whole columns are held down to the last
/// row that any worksheet uses, which empties what a paste covers there too, and whole rows, once they are too many
/// cells, to the last used column.
fn held_part(host: &HostState, areas: &[GridArea]) -> Result<(CopyShape, Option<CopyShape>), CopyRefusal> {
    use calc_value::{MAX_COLUMNS, MAX_ROWS};
    let to_the_end = areas.iter().filter(|area| area.last().row() == MAX_ROWS).count();
    let across = areas.iter().filter(|area| area.last().column() == MAX_COLUMNS).count();
    let cells = |rows: u32| areas.iter().map(|area| u64::from(area.row_count().min(rows)) * u64::from(area.column_count())).sum::<u64>();
    if areas.is_empty() || to_the_end != areas.len() && (across != areas.len() || cells(MAX_ROWS) <= COPY_LIMIT) {
        return Ok((CopyShape::pack(areas)?, None));
    }
    // Of a whole worksheet the columns under no cell go as columns.
    let used = used_corner(host, to_the_end != areas.len() || across != areas.len());
    let rows = if to_the_end == areas.len() { used.0 } else { MAX_ROWS };
    let columns = if across == areas.len() && (to_the_end == areas.len() || cells(rows) > COPY_LIMIT) {
        if to_the_end == areas.len() { used.1 } else { last_edge(host) }
    } else {
        MAX_COLUMNS
    };
    // An area that begins under the used cells keeps its first row.
    let held: Vec<GridArea> = areas.iter().map(|area| {
        let (first, last) = (area.first(), area.last());
        let last = CellKey::new(area.sheet(), last.row().min(rows.max(first.row())), last.column().min(columns.max(first.column())))
            .expect("inside the area");
        GridArea::new(first, last).expect("one worksheet")
    }).collect();
    let held = CopyShape::pack(&held)?;
    let end = |held: u32, all: bool, last: u32| if all { last } else { held };
    let bounds = held.bounds;
    let last = CellKey::new(
        bounds.sheet(),
        end(bounds.last().row(), to_the_end == areas.len(), MAX_ROWS),
        end(bounds.last().column(), across == areas.len(), MAX_COLUMNS),
    ).expect("inside the worksheet");
    let named = GridArea::new(bounds.first(), last).expect("one worksheet");
    if named == bounds {
        return Ok((held, None));
    }
    let axes = held.axes.as_ref().map(|axes| PackedAxes {
        rows: axes.rows.iter().copied().chain(bounds.last().row() + 1..=last.row()).collect(),
        columns: axes.columns.iter().copied().chain(bounds.last().column() + 1..=last.column()).collect(),
    });
    Ok((held, Some(CopyShape { bounds: named, axes })))
}

/// The cells that a copy of `height` rows and `width` columns takes when it is pasted on `to`: a side of one cell gets
/// the copy's length, so one row pasted on three cells of a column fills three rows. When a side is no whole multiple of
/// the copy's, the copy is pasted once, from the first cell on (Excel 16.0.20625, 25 December 2026, dc-p1ef1.5).
fn expanded(to: GridArea, height: u32, width: u32) -> Result<GridArea, CopyRefusal> {
    let side = |length: u32, copied: u32| if length == 1 { Some(copied) } else { (length % copied == 0).then_some(length) };
    let (rows, columns) = side(to.row_count(), height).zip(side(to.column_count(), width)).unwrap_or((height, width));
    CellKey::new(to.sheet(), to.first().row() + rows - 1, to.first().column() + columns - 1)
        .and_then(|last| GridArea::new(to.first(), last))
        .map_err(|_| CopyRefusal::PastTheGrid)
}

/// How a number format shows a value to the fill handle: the letters of its first section, outside of quotes, escapes
/// and brackets other than those of elapsed time. An `m` beside hours or seconds is minutes.
fn fill_shown(code: &str) -> FillShown {
    let mut parts = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ';' => break,
            '\\' | '_' | '*' => drop(chars.next()),
            '"' => drop(chars.by_ref().find(|&ch| ch == '"')),
            '[' => {
                let inside: String = chars.by_ref().take_while(|&ch| ch != ']').collect::<String>().to_ascii_lowercase();
                if let Some(first) = inside.chars().next().filter(|first| "hms".contains(*first) && inside.chars().all(|ch| ch == *first)) {
                    // Elapsed minutes are minutes wherever they stand.
                    parts.push(if first == 'm' { 'n' } else { first });
                }
            }
            'a' | 'A' if matches!(chars.peek(), Some('m' | 'M' | '/')) => {
                // AM/PM or A/P: alone, Excel's fill does not take it for a time.
                while chars.next_if(|ch| matches!(ch.to_ascii_lowercase(), 'a' | 'm' | 'p' | '/')).is_some() {}
            }
            _ => {
                let ch = ch.to_ascii_lowercase();
                if "dmyhs".contains(ch) && parts.last() != Some(&ch) {
                    parts.push(ch);
                }
            }
        }
    }
    let minutes = |i: usize| i > 0 && parts[i - 1] == 'h' || matches!(parts.get(i + 1), Some('s'));
    let month = (0..parts.len()).any(|i| parts[i] == 'm' && !minutes(i));
    let (day, year) = (parts.contains(&'d'), parts.contains(&'y'));
    let time = parts.iter().any(|part| matches!(part, 'h' | 's' | 'n'));
    match (day || month || year, time) {
        (true, true) => FillShown::DateTime,
        (true, false) if month && !day => FillShown::Month,
        (true, false) => FillShown::Date,
        (false, true) => FillShown::Time,
        (false, false) => FillShown::Number,
    }
}

/// Whether the fill handle takes a number of this format for a date, so that it can go on by days, weekdays, months or
/// years. A time alone is not a date.
pub fn shows_date(code: &str) -> bool {
    matches!(fill_shown(code), FillShown::Date | FillShown::Month | FillShown::DateTime)
}

pub(crate) fn date_format(code: &str) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    let mut bracket = false;
    code.chars().any(|ch| {
        if escaped {
            escaped = false;
            return false;
        }
        if ch == '\\' {
            escaped = true;
            return false;
        }
        if ch == '"' {
            quoted = !quoted;
            return false;
        }
        if !quoted && ch == '[' {
            bracket = true;
            return false;
        }
        if !quoted && ch == ']' {
            bracket = false;
            return false;
        }
        !quoted && !bracket && matches!(ch, 'd' | 'D' | 'y' | 'Y')
    })
}

/// A destructive range write never edits only part of an existing array. Formats may cover children.
pub fn check_destination(
    host: &HostState,
    to: GridArea,
    mode: PasteMode,
) -> Result<(), CopyRefusal> {
    check_destination_bounds(host, to)?;
    // What is put on a cell a dynamic array fills stands in its way, and the array shows #SPILL! (dc-v3ikr.16).
    if mode.writes_contents() {
        let legacy = host.model.definitions().arrays().filter(|array| array.kind() == calc_doc_model::ArrayKind::Legacy);
        whole_arrays(to, legacy.map(|array| array.area()), |_| false)?;
    }
    Ok(())
}

pub(crate) fn check_destination_bounds(host: &HostState, to: GridArea) -> Result<(), CopyRefusal> {
    if host.model.sheet_by_id(to.sheet()).is_none() {
        return Err(CopyRefusal::UnknownSheet);
    }
    if host
        .protection_refuses(to.sheet(), crate::ProtectedEdit::Cells(&[to]))
        .unwrap_or(true)
    {
        return Err(CopyRefusal::Protected);
    }
    if to.cell_count() > COPY_LIMIT {
        return Err(CopyRefusal::TooLarge {
            cells: to.cell_count(),
        });
    }
    Ok(())
}

// Sorting leaves hidden rows untouched. Other content writes cover the
// entire destination, so they cannot exclude any intersecting owner.
pub(crate) fn check_array_destination(
    host: &HostState,
    to: GridArea,
    untouched: impl Fn(GridArea) -> bool,
) -> Result<(), CopyRefusal> {
    let legacy = host.model.definitions().arrays().filter(|array| array.kind() == ArrayKind::Legacy);
    whole_arrays(to, spill_areas(host).chain(legacy.map(|array| array.area())), untouched)
}

/// The areas the dynamic arrays fill: the spills, and what a file holds of one that has not been calculated since.
/// A calculated one fills its spill, whatever the file held.
fn spill_areas(host: &HostState) -> impl Iterator<Item = GridArea> + '_ {
    let calculated = |at| matches!(host.engine.result(at), Some(calc_engine::FormulaResult::Calculated { .. }));
    let held = (host.model.definitions().arrays())
        .filter(move |array| array.kind() != ArrayKind::Legacy && !calculated(array.anchor()));
    (host.engine.standing_spills().map(|spill| spill.area())).chain(held.map(|array| array.area()))
}

/// Refuses `to` when it holds a part of one of `arrays` that is not left untouched.
fn whole_arrays(
    to: GridArea,
    arrays: impl Iterator<Item = GridArea>,
    untouched: impl Fn(GridArea) -> bool,
) -> Result<(), CopyRefusal> {
    for area in arrays {
        let overlaps = area.sheet() == to.sheet()
            && area.first().row() <= to.last().row()
            && to.first().row() <= area.last().row()
            && area.first().column() <= to.last().column()
            && to.first().column() <= area.last().column();
        if overlaps && !(to.contains(area.first()) && to.contains(area.last())) && !untouched(area) {
            return Err(CopyRefusal::PartialSpill {
                anchor: area.first(),
            });
        }
    }
    Ok(())
}

/// The cell `rows` and `columns` from `at`, on `sheet`.
fn offset(
    sheet: calc_doc_model::value::SheetId,
    at: CellKey,
    rows: i64,
    columns: i64,
) -> Option<CellKey> {
    let row = u32::try_from(i64::from(at.row()) + rows).ok()?;
    let column = u32::try_from(i64::from(at.column()) + columns).ok()?;
    CellKey::new(sheet, row, column).ok()
}

/// A value as the input a cell holds for it (Paste Values, and a fill from a spilled cell); `None` for a
/// value no cell holds as an input (an array, a reference, an empty value).
pub(crate) fn value_input(value: &CalcValue) -> Option<CellInput> {
    Some(match value.core_ref() {
        CoreRef::Number(number) => CellInput::Number(FiniteNumber::new(number)?),
        CoreRef::Text(text) => CellInput::Text(CellText::new(text.clone())?),
        CoreRef::Logical(logical) => CellInput::Logical(logical),
        CoreRef::Error(code) => CellInput::Error(code),
        CoreRef::Array(array) => return array.get(0, 0).and_then(value_input),
        _ => return None,
    })
}

/// The address map used by both product cut routes and their history.
pub(crate) fn move_coordinates(
    host: &HostState,
    from: GridArea,
    to: CellKey,
) -> calc_fml::reference::StructuralEdit {
    let name = |sheet| {
        host.model()
            .sheet_by_id(sheet)
            .map(|s| s.name().text().to_string_lossy())
            .unwrap_or_default()
    };
    calc_fml::reference::StructuralEdit::MoveCells {
        area: from,
        to,
        source_name: name(from.sheet()),
        target_name: name(to.sheet()),
    }
}

// Keep the immutable clipboard's definitions when Undo removes them or a history branch
// reuses their indices. Only a shared workbook lineage establishes the raw XML source.
fn restore_styles(
    before: &calc_doc_model::StyleTable,
    after: &calc_doc_model::StyleTable,
) -> Result<(calc_doc_model::StyleTable, Vec<u32>), CopyRefusal> {
    use calc_doc_model::StyleTable;
    if before.cell_style_formats != after.cell_style_formats
        || before.cell_styles != after.cell_styles
        || before.table_styles != after.table_styles
        || before.colors != after.colors
        || before.unmodelled != after.unmodelled
    {
        return Err(CopyRefusal::StyleDefinitionsChanged);
    }
    fn records<T: Clone + Eq>(
        before: &[T],
        sources: &BTreeMap<u32, u32>,
        after: &mut Vec<T>,
        after_sources: &mut BTreeMap<u32, u32>,
    ) -> Result<Vec<u32>, CopyRefusal> {
        let mut ids = Vec::with_capacity(before.len());
        for (index, record) in before.iter().enumerate() {
            let source = sources
                .get(&(index as u32))
                .map(|&old| {
                    ids.get(old as usize)
                        .copied()
                        .ok_or(CopyRefusal::StyleDefinitionsChanged)
                })
                .transpose()?;
            let matching = |i: usize, value: &T| {
                value == record && after_sources.get(&(i as u32)).copied() == source
                    // Imported records can carry distinct unknown XML even when parsed equal.
                    && (source.is_some() || i == index)
            };
            let existing = if after.get(index).is_some_and(|v| matching(index, v)) {
                Some(index as u32)
            } else {
                after
                    .iter()
                    .enumerate()
                    .find(|(i, value)| matching(*i, value))
                    .map(|(i, _)| i as u32)
            };
            let id = if let Some(id) = existing {
                id
            } else {
                // Non-derived records belong to the shared imported prefix. An empty source
                // table can also have new default records with no raw XML to preserve.
                if source.is_none() && index < after.len() {
                    return Err(CopyRefusal::StyleDefinitionsChanged);
                }
                let id =
                    u32::try_from(after.len()).map_err(|_| CopyRefusal::StyleDefinitionsChanged)?;
                after.push(record.clone());
                if let Some(source) = source {
                    after_sources.insert(id, source);
                }
                id
            };
            ids.push(id);
        }
        Ok(ids)
    }
    let mut table: StyleTable = after.clone();
    let fonts = records(
        &before.fonts,
        &before.sources.fonts,
        &mut table.fonts,
        &mut table.sources.fonts,
    )?;
    let fills = records(
        &before.fills,
        &before.sources.fills,
        &mut table.fills,
        &mut table.sources.fills,
    )?;
    let borders = records(
        &before.borders,
        &before.sources.borders,
        &mut table.borders,
        &mut table.sources.borders,
    )?;
    let mut numbers = BTreeMap::new();
    for format in &before.number_formats {
        let id = if let Some(found) = table.number_formats.iter().find(|n| *n == format) {
            // Imported equal-code records can carry different unknown XML by ID.
            found.id
        } else if let Some(found) = table.number_formats.iter().find(|n| n.code == format.code) {
            found.id
        } else {
            let mut next = format.clone();
            if table.number_formats.iter().any(|n| n.id == next.id) {
                next.id = table
                    .number_formats
                    .iter()
                    .map(|n| n.id)
                    .max()
                    .unwrap_or(163)
                    .max(163)
                    .checked_add(1)
                    .ok_or(CopyRefusal::StyleDefinitionsChanged)?;
            }
            let id = next.id;
            table.number_formats.push(next);
            id
        };
        numbers.insert(format.id, id);
    }
    let remap = |id: Option<u32>, ids: &[u32]| -> Result<Option<u32>, CopyRefusal> {
        id.map(|i| {
            ids.get(i as usize)
                .copied()
                .ok_or(CopyRefusal::StyleDefinitionsChanged)
        })
        .transpose()
    };
    let mut formats = before.cell_formats.clone();
    for xf in &mut formats {
        xf.font_id = remap(xf.font_id, &fonts)?;
        xf.fill_id = remap(xf.fill_id, &fills)?;
        xf.border_id = remap(xf.border_id, &borders)?;
        xf.number_format_id = xf
            .number_format_id
            .map(|id| numbers.get(&id).copied().unwrap_or(id));
    }
    let ids = records(
        &formats,
        &before.sources.cell_formats,
        &mut table.cell_formats,
        &mut table.sources.cell_formats,
    )?;
    Ok((table, ids))
}

/// The target's style table with the cell formats of another workbook added, and where each of them went. A
/// record the target already holds is used again; a new one has no source, because the target's own part never
/// held it. A named style is found by its name, and one the target lacks leaves its cells in Normal with their
/// looks, which the cell format holds itself.
pub(crate) fn styles_of_another_book(
    before: &calc_doc_model::StyleTable,
    after: &calc_doc_model::StyleTable,
    used: &dyn Fn(u32) -> bool,
) -> Result<(calc_doc_model::StyleTable, Vec<u32>), CopyRefusal> {
    fn place<T: Clone + PartialEq>(record: &T, table: &mut Vec<T>) -> Result<u32, CopyRefusal> {
        let at = table.iter().position(|held| held == record).unwrap_or_else(|| {
            table.push(record.clone());
            table.len() - 1
        });
        u32::try_from(at).map_err(|_| CopyRefusal::StyleDefinitionsChanged)
    }
    fn places<T: Clone + PartialEq>(records: &[T], table: &mut Vec<T>) -> Result<Vec<u32>, CopyRefusal> {
        records.iter().map(|record| place(record, table)).collect()
    }
    let mut table = after.clone();
    let fonts = places(&before.fonts, &mut table.fonts)?;
    let fills = places(&before.fills, &mut table.fills)?;
    let borders = places(&before.borders, &mut table.borders)?;
    let mut numbers = BTreeMap::new();
    for format in &before.number_formats {
        let held = table.number_formats.iter().find(|held| held.code == format.code).map(|held| held.id);
        let id = match held {
            Some(id) => id,
            None => {
                let mut next = format.clone();
                if next.id >= 164 {
                    let last = table.number_formats.iter().map(|held| held.id).max().unwrap_or(163).max(163);
                    next.id = last.checked_add(1).ok_or(CopyRefusal::StyleDefinitionsChanged)?;
                } else if table.number_formats.iter().any(|held| held.id == next.id) {
                    return Err(CopyRefusal::StyleDefinitionsChanged);
                }
                let id = next.id;
                table.number_formats.push(next);
                id
            }
        };
        numbers.insert(format.id, id);
    }
    let mut ids = Vec::with_capacity(before.cell_formats.len());
    let placed = |format: &calc_doc_model::CellFormat| {
        let mut format = format.clone();
        let moved = |id: Option<u32>, ids: &[u32]| id.and_then(|id| ids.get(id as usize).copied());
        format.font_id = moved(format.font_id, &fonts);
        format.fill_id = moved(format.fill_id, &fills);
        format.border_id = moved(format.border_id, &borders);
        format.number_format_id = format.number_format_id.map(|id| numbers.get(&id).copied().unwrap_or(id));
        format
    };
    // A cell style of the same name is the target's own; one that it lacks comes along with the cells that have it.
    let named = |id: u32, table: &mut calc_doc_model::StyleTable| -> Option<u32> {
        let style = before.cell_styles.iter().find(|style| style.xf_id == id)?;
        if let Some(held) = table.cell_styles.iter().find(|held| held.name.eq_ignore_ascii_case(&style.name)) {
            return Some(held.xf_id);
        }
        let mut format = placed(before.cell_style_formats.get(id as usize)?);
        format.xf_id = None;
        let xf_id = u32::try_from(table.cell_style_formats.len()).ok()?;
        table.cell_style_formats.push(format);
        table.cell_styles.push(calc_doc_model::CellStyle { xf_id, ..style.clone() });
        if let Some(builtin) = style.builtin_id {
            table.removed_styles.retain(|removed| *removed != builtin);
        }
        Some(xf_id)
    };
    for (index, format) in before.cell_formats.iter().enumerate() {
        let mut format = placed(format);
        // Only a format that a copied cell has brings its style.
        let id = format.xf_id.filter(|_| u32::try_from(index).is_ok_and(|index| used(index)));
        format.xf_id = id.map_or(format.xf_id.map(|_| 0), |id| Some(named(id, &mut table).unwrap_or(0)));
        ids.push(place(&format, &mut table.cell_formats)?);
    }
    Ok((table, ids))
}

/// The edits a copy (or cut) makes over the current revision of `host`.
pub(crate) fn copy_edits(
    host: &HostState,
    from: GridArea,
    to: GridArea,
    cut: bool,
) -> Result<Vec<CellEdit>, CopyRefusal> {
    let snapshot = if cut { CopySnapshot::capture(host, from) } else { CopySnapshot::capture_copy(host, &[from]) };
    snapshot?.edits(host, to, PasteMode::All, cut, None)
}

/// The cells that a copy of `from` takes formulas from ([`CopySnapshot::capture_copy`]); none under a filter that leaves
/// gaps between them.
pub(crate) fn copied_area(host: &HostState, from: GridArea) -> Option<GridArea> {
    let mut shape = CopyShape::rectangle(from);
    let gaps = crate::filter::chooses_rows(host, from.sheet()) && shape.leave_out_hidden_rows(host);
    (!gaps).then_some(shape.bounds)
}

/// Under Manual calculation Excel places a copied or filled formula together with the value its source
/// cell shows, stale or not (Excel 16.0.20625.20108, engine case manual-range-ops, states 3 to 6;
/// dc-brv78). The source's published result, for each destination cell the source tiles onto. A formula that spills
/// comes with the values of the cells copied (dc-v3ikr.43).
pub(crate) fn shown_values_of_sources(
    host: &HostState,
    from: GridArea,
    to: GridArea,
) -> (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>) {
    let (rows, columns) = (from.row_count(), from.column_count());
    // A single target cell takes the source's shape.
    let (to_rows, to_columns) = if to.row_count() == 1 && to.column_count() == 1 {
        (rows, columns)
    } else if to.row_count() % rows == 0 && to.column_count() % columns == 0 {
        (to.row_count(), to.column_count())
    } else {
        return (Vec::new(), Vec::new());
    };
    let mut held = Vec::new();
    let mut spills = Vec::new();
    for row in 0..to_rows {
        for column in 0..to_columns {
            let source = CellKey::new(
                from.sheet(),
                from.first().row() + row % rows,
                from.first().column() + column % columns,
            );
            let at = CellKey::new(
                to.sheet(),
                to.first().row() + row,
                to.first().column() + column,
            );
            let (Ok(source), Ok(at)) = (source, at) else {
                continue;
            };
            show_value_of_source(host, from, source, at, false, &mut held, &mut spills);
        }
    }
    (held, spills)
}

/// Adds to `held` and `spills` what the formula copied from `source`, one of the cells `from`, shows in `at`.
fn show_value_of_source(
    host: &HostState,
    from: GridArea,
    source: CellKey,
    at: CellKey,
    transposed: bool,
    held: &mut Vec<(CellKey, calc_engine::FormulaResult)>,
    spills: &mut Vec<calc_engine::Spill>,
) {
    use calc_engine::FormulaResult::{Calculated, FileCached};
    if let Some(spill) = host.engine.spill_covering(source).or(host.engine.cached_array_covering(source)) {
        let part = spill.area().intersection(from).filter(|part| spill.is_fixed() && part.first() == source);
        spills.extend(part.filter(|part| part.cell_count() > 1 && !transposed).and_then(|part| spill.part_at(part, at)));
        if spill.anchor() != source {
            // A part of an old array formula is copied as an array of its own, with the values it shows.
            let value = spill.value_at(source);
            let shown = match host.engine.result(spill.anchor()) {
                Some(Calculated { calculation, .. }) => {
                    Some(Calculated { value: value.clone(), calculation: calculation.clone() })
                }
                Some(FileCached(cache)) => crate::save::cached(value)
                    .map(|value| FileCached(calc_doc_model::FileCached::new(value, cache.source().clone()))),
                _ => None,
            };
            held.extend(shown.filter(|_| spill.is_fixed()).map(|shown| (at, shown)));
            return;
        }
        // Of a spill the copied cells show until the formula is calculated, and no others (engine cases
        // other-spillpaste-*).
        if !spill.is_fixed() && !transposed
            && let Some(part) = spill.area().intersection(from).filter(|part| part.cell_count() > 1 || *part == spill.area())
        {
            spills.extend(spill.part_at(part, at));
        }
    }
    if let Some(result @ (Calculated { .. } | FileCached(_))) =
        host.engine.result(source)
    {
        held.push((at, result.clone()));
    }
}

/// Where the formulas of a prepared edit come from. Under Manual calculation they show the values of those cells until
/// they are calculated (dc-brv78).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownFrom(Source);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Copied { copied: Copied, target: GridArea },
    Moved { area: GridArea, rows: BTreeMap<u32, u32> },
    MovedColumns { area: GridArea, columns: BTreeMap<u32, u32> },
}

impl ShownFrom {
    /// `copied` is pasted or filled into `target`.
    pub(crate) fn copied(copied: Copied, target: GridArea) -> Self {
        Self(Source::Copied { copied, target })
    }

    /// A sort moves the rows of `area`: the source row to the target row.
    pub(crate) fn moved(area: GridArea, rows: BTreeMap<u32, u32>) -> Self {
        Self(Source::Moved { area, rows })
    }

    /// A sort from left to right moves the columns of `area`: the source column to the target column.
    pub(crate) fn moved_columns(area: GridArea, columns: BTreeMap<u32, u32>) -> Self {
        Self(Source::MovedColumns { area, columns })
    }

    /// The cells that the edits are for.
    pub fn target(&self) -> GridArea {
        match &self.0 {
            Source::Copied { target, .. } => *target,
            Source::Moved { area, .. } | Source::MovedColumns { area, .. } => *area,
        }
    }

    /// The values for the formulas in `edits`, which are not made yet.
    pub(crate) fn values(
        &self,
        host: &HostState,
        edits: &[CellEdit],
    ) -> (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>) {
        match &self.0 {
            Source::Copied { copied, target } => {
                // What the edits write beside the target comes from elsewhere.
                let (mut held, mut spills) = copied.shown(host, edits);
                held.retain(|(at, _)| target.contains(*at));
                spills.retain(|spill| target.contains(spill.anchor()));
                (held, spills)
            }
            Source::Moved { area, rows } => shown_values_of_moved_rows(host, *area, rows, edits),
            Source::MovedColumns { area, columns } => shown_values_of_moved(host, *area, columns, true, edits),
        }
    }
}

/// Which cells a paste or a fill copies formulas from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Copied {
    pub(crate) from: GridArea,
    /// The rows of `from` that are copied, where not all are.
    pub(crate) rows: Option<Vec<u32>>,
    /// The columns of `from` that are copied, where not all are.
    pub(crate) columns: Option<Vec<u32>>,
    /// The cell that the first one of `from` is copied to, or that a fill repeats it from.
    pub(crate) start: CellKey,
    pub(crate) transposed: bool,
}

impl Copied {
    /// See [`shown_values_of_sources`], for the formulas in `edits`. A transposed one comes with its value too (Excel
    /// 16.0.20729, engine case creator-transpose-manual).
    pub(crate) fn shown(
        &self,
        host: &HostState,
        edits: &[CellEdit],
    ) -> (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>) {
        let (mut held, mut spills) = (Vec::new(), Vec::new());
        let first = self.from.first();
        let row_count = self.rows.as_ref().map_or(self.from.row_count(), |rows| rows.len() as u32);
        let column_count = self.columns.as_ref().map_or(self.from.column_count(), |columns| columns.len() as u32);
        for edit in edits {
            let at = match edit {
                CellEdit::Set { at, input: CellInput::Formula(_) } => *at,
                CellEdit::SetArray { array, .. } => array.anchor(),
                _ => continue,
            };
            let steps = |to: u32, start: u32, count: u32| (i64::from(to) - i64::from(start)).rem_euclid(i64::from(count)) as u32;
            let (row, column) = if self.transposed {
                let row = steps(at.column(), self.start.column(), row_count);
                (row, steps(at.row(), self.start.row(), column_count))
            } else {
                let row = steps(at.row(), self.start.row(), row_count);
                (row, steps(at.column(), self.start.column(), column_count))
            };
            let row = self.rows.as_ref().map_or(first.row() + row, |rows| rows[row as usize]);
            let column = self.columns.as_ref().map_or(first.column() + column, |columns| columns[column as usize]);
            let source = CellKey::new(first.sheet(), row, column);
            if at.sheet() == self.start.sheet() && let Ok(source) = source {
                show_value_of_source(host, self.from, source, at, self.transposed, &mut held, &mut spills);
            }
        }
        (held, spills)
    }
}

/// The shown values a sort moves with its formulas: the published result of each formula cell of the
/// rows in `rows` (source row to target row), for the cell the row moves it to (dc-brv78). A formula that `edits`
/// write again where it stood keeps its value too.
pub(crate) fn shown_values_of_moved_rows(
    host: &HostState,
    area: GridArea,
    rows: &BTreeMap<u32, u32>,
    edits: &[CellEdit],
) -> (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>) {
    shown_values_of_moved(host, area, rows, false, edits)
}

/// [`shown_values_of_moved_rows`], where `lines` are columns with `across`.
fn shown_values_of_moved(
    host: &HostState,
    area: GridArea,
    lines: &BTreeMap<u32, u32>,
    across: bool,
    edits: &[CellEdit],
) -> (Vec<(CellKey, calc_engine::FormulaResult)>, Vec<calc_engine::Spill>) {
    use calc_engine::FormulaResult::{Calculated, FileCached};
    let written: BTreeSet<CellKey> = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::Set { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    let (mut held, mut spills) = (Vec::new(), Vec::new());
    let (first, last) = (area.first(), area.last());
    let crossing = if across { first.row()..=last.row() } else { first.column()..=last.column() };
    let cell = |line, other| {
        let (row, column) = if across { (other, line) } else { (line, other) };
        CellKey::new(area.sheet(), row, column)
    };
    for (&from, &to) in lines {
        for other in crossing.clone() {
            let (Ok(source), Ok(at)) = (cell(from, other), cell(to, other)) else {
                continue;
            };
            if from == to && !written.contains(&at) {
                continue;
            }
            if let Some(result @ (Calculated { .. } | FileCached(_))) =
                host.engine.result(source)
            {
                held.push((at, result.clone()));
                // The cells it filled go with it (Excel 16.0.20729, engine cases ms-sortkeys-children and -legacy).
                let spill = host.engine.spill_covering(source).or(host.engine.cached_array_covering(source));
                spills.extend(spill.filter(|spill| spill.anchor() == source).and_then(|spill| spill.moved_to(at)));
            }
        }
    }
    (held, spills)
}

/// A cut moves every reference to the moved cells, in formulas outside the source and in charts as well.
pub(crate) fn move_outside_references(
    host: &HostState,
    from: GridArea,
    to: GridArea,
    moving: &calc_fml::reference::StructuralEdit,
    definitions: &calc_doc_model::Definitions,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    let model = &host.model;
    edits.extend(crate::chart::moved_sources(host, moving)?);
    let target_cells: BTreeSet<CellKey> = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::Set { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    for entry in model.sheets() {
        for (at, input) in model.sheet_cells(entry.id()).into_iter().flatten() {
            let CellInput::Formula(formula) = input else {
                continue;
            };
            if from.contains(at) || to.contains(at) || target_cells.contains(&at) {
                continue;
            }
            if let Some(moved) =
                calc_engine::move_references(model, formula, at, moving)
            {
                if let Some(array) = definitions
                    .array_containing(at)
                    .filter(|a| a.anchor() == at)
                {
                    // The size a file stored for a spill would take what is cut onto its cells (dc-v3ikr).
                    let met = array.kind() != ArrayKind::Legacy
                        && target_cells.range(array.area().first()..=array.area().last()).any(|cell| array.area().contains(*cell));
                    edits.push(CellEdit::SetArray {
                        array: if met { ArrayFormula::new(GridArea::cell(at), array.kind()) } else { *array },
                        formula: moved,
                    });
                } else {
                    edits.push(CellEdit::Set {
                        at,
                        input: CellInput::Formula(moved),
                    });
                }
            }
        }
    }
    // A what-if table follows its input cells too. They stand on its own worksheet, so one that leaves it is lost.
    for held in definitions.data_tables().iter().filter(|held| !from.contains(held.area().first()) && held.area().sheet() == from.sheet()) {
        let moved = held.moved(Some, |at| moving.cell(at).filter(|to| to.sheet() == at.sheet()));
        edits.extend(moved.filter(|moved| moved != held).map(CellEdit::SetDataTable));
    }
    crate::tables::kept_formulas_follow(host, &[from, to], edits, |at, formula| {
        Ok(calc_engine::move_references(model, formula, at, moving).map(|formula| formula.text().to_string_lossy()))
    })?;
    // Definition edits rebind their graph users through scoped name watches.
    let mut moved_names: Vec<(String, calc_doc_model::NameScope, String)> = Vec::new();
    for name in definitions.name_table().definitions() {
        if let Some(formula) =
            calc_engine::move_name(model, &name.formula, name.scope, moving)
        {
            moved_names.push((name.name.clone(), name.scope, formula.clone()));
            edits.push(CellEdit::SetName {
                name: name.name.clone(),
                scope: name.scope,
                formula: Some(formula),
            });
        }
    }
    // A formula moved to another sheet that uses a name scoped to its old sheet, without the
    // sheet, takes the name with it: the target sheet is given a name of that scope with the
    // same formula, unless it holds one already, as Excel does (Excel 16.0.20430, 2026-10-27:
    // =LocalIn*2 moved from Data to Other kept its text and Other gained LocalIn =
    // Data!$A$2; tests/fixtures/dc_gf0/cut-excel.json, local-name-to-other). A text, a name with
    // its sheet and a variable of LET take none, and where the workbook has the name, the moved
    // formula reads that one (Excel 16.0.20729, engine cases other-cutname-*).
    if from.sheet() != to.sheet() && [from, to].iter().all(|area| model.sheet_by_id(area.sheet()).is_some()) {
        let source = calc_doc_model::NameScope::Sheet(from.sheet());
        let target = calc_doc_model::NameScope::Sheet(to.sheet());
        let names = definitions.name_table();
        let local: Vec<_> = names
            .definitions()
            .filter(|name| name.scope == source)
            .filter(|name| {
                [target, calc_doc_model::NameScope::Workbook].iter().all(|scope| names.lookup(*scope, &name.name).is_none())
            })
            .filter_map(|name| Some((name, names.lookup(source, &name.name)?.id(), fold_defined_name(&name.name))))
            .collect();
        let mut used = BTreeSet::new();
        for (at, input) in model.cells(from).into_iter().flatten().filter(|_| !local.is_empty()) {
            let CellInput::Formula(formula) = input else { continue };
            let text = fold_defined_name(&formula.text().to_string_lossy());
            if !local.iter().any(|(_, id, name)| !used.contains(id) && mentions(&text, name)) {
                continue;
            }
            let Some((text, uses)) = calc_engine::cell_name_uses(model, at, &host.user_function_bindings()) else {
                continue;
            };
            let units: Vec<u16> = text.encode_utf16().collect();
            let bang = u16::from(b'!');
            let qualified = |span: calc_fml::syntax::TextSpan| {
                units[..span.start].last() == Some(&bang) || units[span.start..span.end()].contains(&bang)
            };
            used.extend(uses.into_iter().filter(|name| !qualified(name.span)).filter_map(|name| Some(name.resolved?.id)));
        }
        for (name, id, _) in local {
            if !used.contains(&id) {
                continue;
            }
            let formula = moved_names
                .iter()
                .find(|(moved, scope, _)| *scope == source && moved == &name.name)
                .map_or_else(|| name.formula.clone(), |(_, _, formula)| formula.clone());
            let formula = with_the_sheet_of_its_names(model, &formula, from.sheet(), &name.name);
            edits.push(CellEdit::SetName {
                name: name.name.clone(),
                scope: target,
                formula: Some(formula),
            });
        }
    }
    Ok(())
}

/// The formula of the name `own` of the worksheet `sheet` with that sheet before each other name of its own, so that it
/// reads the same from another sheet. A cut takes only the names that the moved formula itself uses: TotalCost
/// `=InitialCost*2` goes to the other sheet as `=Sheet1!InitialCost*2` and InitialCost stays (Excel 16.0.20729, engine
/// cases cutnested-*).
fn with_the_sheet_of_its_names(model: &calc_doc_model::ModelRoot, formula: &str, sheet: calc_value::SheetId, own: &str) -> String {
    use calc_fml::syntax::TokenKind;
    let Some(qualifier) = model.sheet_by_id(sheet).map(|sheet| calc_fml::reference::sheet_qualifier(&sheet.name().text().to_string_lossy()))
    else {
        return formula.to_owned();
    };
    let names = model.definitions().name_table();
    let scope = calc_doc_model::NameScope::Sheet(sheet);
    let mut units: Vec<u16> = formula.encode_utf16().collect();
    let tokens = calc_fml::syntax::lex(formula);
    // A worksheet, alone or first of a run, and a function can be called as a name.
    let other = |index: usize| {
        let after = |count: usize| tokens.get(index + count).map(|token| token.kind());
        match after(1) {
            Some(TokenKind::Bang) => true,
            Some(TokenKind::Colon) => after(3) == Some(TokenKind::Bang),
            Some(TokenKind::LParen) => calc_catalogue::named(&tokens[index].text().to_ascii_uppercase()).is_some(),
            _ => false,
        }
    };
    for (index, token) in tokens.iter().enumerate().rev().filter(|(_, token)| token.kind() == TokenKind::Identifier) {
        let at = token.span().start;
        if units[..at].last() != Some(&u16::from(b'!'))
            && !other(index)
            && !calc_value::defined_names_equal(token.text(), own)
            && names.lookup(scope, token.text()).is_some()
        {
            units.splice(at..at, qualifier.encode_utf16());
        }
    }
    String::from_utf16_lossy(&units)
}

/// What a table is called while its formulas go to where its copy will be.
const PASSING: &str = "_xldnaCopiedTable";

fn copy_edits_from(
    host: &HostState,
    from: GridArea,
    to: GridArea,
    cut: bool,
    snapshot: Option<&CopySnapshot>,
    mode: PasteMode,
    series: Option<FillSeries<'_>>,
    partial: bool,
    transpose: bool,
    sorted: bool,
    include_metadata: bool,
    // The whole columns and rows that the copy stands for, and where they go.
    whole: Option<(&CopyShape, GridArea)>,
) -> Result<Vec<CellEdit>, CopyRefusal> {
    let splice = mode.splices_formats();
    let spliced_mode = mode;
    let mode = mode.base();
    let restored = if splice || matches!(mode, PasteMode::All | PasteMode::Formats) {
        if let Some(snapshot) = snapshot {
            let before = snapshot.model.definitions().styles();
            if !snapshot.model.same_lineage(&host.model) {
                // Whole columns and rows have formats of their own beside those of their cells.
                let used: Option<BTreeSet<u32>> = snapshot.named.is_none().then(|| snapshot.styles.values().copied().collect());
                let used = used.as_ref();
                Some(styles_of_another_book(before, host.styles(), &|style| used.is_none_or(|used| used.contains(&style)))?)
            } else if Arc::ptr_eq(before, host.styles()) {
                None
            } else {
                Some(restore_styles(before, host.styles())?)
            }
        } else {
            None
        }
    } else {
        None
    };
    let source_model = snapshot.map_or(&host.model, |s| &s.model);
    let source_style = |at| {
        let id = snapshot
            .and_then(|s| s.styles.get(&at).copied())
            .unwrap_or_else(|| host.cell_style(at));
        restored
            .as_ref()
            .map_or(id, |(_, ids)| ids.get(id as usize).copied().unwrap_or(id))
    };
    let model = &host.model;
    if source_model.sheet_by_id(from.sheet()).is_none() || model.sheet_by_id(to.sheet()).is_none() {
        return Err(CopyRefusal::UnknownSheet);
    }
    let foreign = !source_model.same_lineage(model);
    let rectangle = CopyShape::rectangle(from);
    let shape = snapshot.map_or(&rectangle, CopySnapshot::shape);
    let values_only = mode == PasteMode::Values
        // "All except borders" pastes formulas there too (Excel 16.0.20729.20116, 1 January 2027).
        || mode == PasteMode::All && spliced_mode != PasteMode::AllExceptBorders && !transpose && snapshot.is_some_and(|snapshot| snapshot.scattered);
    let (source_rows, source_cols) = shape.size();
    let (tile_rows, tile_cols) = if transpose {
        (source_cols, source_rows)
    } else {
        (source_rows, source_cols)
    };
    // Cut cells go only to one cell or to as many as they are.
    let to = if partial || whole.is_some() || cut && to.cell_count() != 1 { to } else { expanded(to, tile_rows, tile_cols)? };
    // Of whole rows only the used columns are written here.
    let cut_short = whole.is_some_and(|(_, named)| named.column_count() > to.column_count() && named.row_count() == to.row_count());
    if (!partial && (to.row_count() % tile_rows != 0 || !cut_short && to.column_count() % tile_cols != 0))
        || (cut && (to.row_count() != source_rows || to.column_count() != source_cols))
    {
        return Err(CopyRefusal::Shape {
            source: (tile_rows, tile_cols),
            target: (to.row_count(), to.column_count()),
        });
    }
    if to.cell_count() > COPY_LIMIT {
        return Err(CopyRefusal::TooLarge {
            cells: to.cell_count(),
        });
    }
    // Cells cut in another workbook come as copies do; that workbook empties them.
    let arrives = foreign && cut;
    let cut = cut && !foreign;
    let pivot = if cut { crate::pivot::prepare_cut(host, from, to)? } else { None };
    // The legacy arrays that lie in the source whole, and those with only a part in it.
    let definitions = source_model.definitions();
    let mut legacy: Vec<ArrayFormula> = Vec::new();
    let mut parts: Vec<(ArrayFormula, GridArea)> = Vec::new();
    for array in definitions.arrays_meeting(from) {
        if values_only || !matches!(mode, PasteMode::All | PasteMode::Formulas) {
            continue;
        }
        if array.kind() != ArrayKind::Legacy {
            continue;
        }
        let area = array.area();
        let Some(selected) = shape.project(area) else {
            continue;
        };
        if selected.cell_count() != area.cell_count() {
            if cut || arrives || partial {
                return Err(CopyRefusal::PartOfArray {
                    anchor: array.anchor(),
                });
            }
            parts.push((*array, selected));
            continue;
        }
        legacy.push(*array);
    }
    if partial && !legacy.is_empty() {
        return Err(CopyRefusal::LegacyFill);
    }
    let in_legacy = |at: CellKey| legacy.iter().any(|array| array.area().contains(at));

    let mut edits = Vec::with_capacity(to.cell_count() as usize);
    // The looks of parts of a text go with a whole cell. A sort moves them itself.
    let mut texts = BTreeMap::new();
    let with_texts = include_metadata && mode == PasteMode::All && !source_model.definitions().text_sources().is_empty();
    if let Some((table, _)) = &restored {
        if table != host.styles().as_ref() {
            edits.push(CellEdit::Styles(Arc::new(table.clone())));
        }
    }
    let (top, left) = (to.first().row(), to.first().column());
    // The style table the splice appends the mixed formats to, and the mixes made so far.
    let mut spliced_table = restored
        .as_ref()
        .map_or_else(|| (**host.styles()).clone(), |(t, _)| t.clone());
    let mut mixed: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let styles_before = spliced_table.cell_formats.len();
    // A cell's format, set only where it changes.
    let restyle = |edits: &mut Vec<CellEdit>, at: CellKey, style: u32| {
        if host.cell_style(at) != style {
            edits.push(CellEdit::SetFormat {
                at,
                format: Some(style),
            });
        }
    };
    // A cut empties the source's cells the target does not cover first; the target's edits then
    // write over the rest.
    if cut {
        for row in from.first().row()..=from.last().row() {
            for column in from.first().column()..=from.last().column() {
                let at = CellKey::new(from.sheet(), row, column).expect("inside the source");
                if !to.contains(at) {
                    edits.push(CellEdit::Clear {
                        area: GridArea::cell(at),
                    });
                    restyle(&mut edits, at, 0);
                }
            }
        }
    }
    // References and rules follow the whole columns and rows that were copied.
    let (named_from, named_to) = whole.map_or((from, to), |(shape, to)| (shape.bounds, to));
    let moving = move_coordinates(host, named_from, to.first());
    let between = snapshot.filter(|_| foreign).map(|snapshot| {
        let between = crate::between_books::Between::new(host, to.sheet(), source_model, &snapshot.book, from.sheet());
        if arrives { between.cut(named_from, to.first()) } else { between }
    });
    let copies = std::cell::RefCell::new(calc_fml::reference::Relocator::default());
    let relocate = |root: &_, formula: &calc_doc_model::FormulaText, source, target| {
        if sorted {
            calc_engine::relocate_formula_sorted(&mut copies.borrow_mut(), root, formula, source, target)
        } else if transpose {
            calc_engine::relocate_formula_transposed(root, formula, from, source, target)
        } else {
            calc_engine::relocate_formula_among(&mut copies.borrow_mut(), root, formula, source, target)
        }
    };
    let placed_formula = |source: CellKey, target: CellKey, formula: &calc_doc_model::FormulaText| {
        if let Some(between) = &between {
            if arrives {
                return Some(between.formula(formula, source));
            }
            let formula = relocate(source_model, formula, source, target)?;
            Some(between.formula(&formula, target))
        } else if cut {
            Some(
                calc_engine::move_references(model, formula, source, &moving)
                    .unwrap_or_else(|| formula.clone()),
            )
        } else {
            relocate(source_model, formula, source, target)
        }
    };
    let whole_cells = include_metadata && mode == PasteMode::All && !(partial || transpose || values_only);
    let tables = match whole_cells {
        true if cut => crate::tables::cut(host, from, to).map_err(CopyRefusal::Chart)?,
        true => crate::tables::copied(host, source_model, shape, to),
        false => Vec::new(),
    };
    let of_table = |formula: &calc_doc_model::FormulaText, old: &str, new: &str| {
        let text = calc_fml::reference::rename_table(&formula.text().to_string_lossy(), old, new).ok().flatten()?;
        formula.rewritten(calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())).ok()
    };
    // The formulas of a copied table read the copy.
    let formula_text = |source: CellKey, target: CellKey, formula: &calc_doc_model::FormulaText| {
        let table = tables.iter().find(|copied| copied.table.area.contains(target));
        // On the way the table has a name that the other workbook doesn't know.
        let passing = between.is_some() || table.is_some_and(|table| table.old != table.table.display_name);
        let table = table.filter(|_| passing).and_then(|table| Some((of_table(formula, &table.old, PASSING)?, table)));
        let placed = placed_formula(source, target, table.as_ref().map_or(formula, |(formula, _)| formula))?;
        Some(table.and_then(|(_, table)| of_table(&placed, PASSING, &table.table.display_name)).unwrap_or(placed))
    };
    // The trend of each row or column of start values.
    let mut trends: BTreeMap<u32, calc_func::FillTrend> = BTreeMap::new();
    // What continues each row or column of numbers, dates or times.
    let mut fill_lines: BTreeMap<u32, FillLine> = BTreeMap::new();
    // Which start values of each row or column hold something.
    let mut fill_gaps: BTreeMap<u32, Rc<[u32]>> = BTreeMap::new();
    for row in top..=to.last().row() {
        for column in left..=to.last().column() {
            let target = CellKey::new(to.sheet(), row, column).expect("inside the target area");
            let (row_offset, col_offset) = if transpose {
                ((column - left) % source_rows, (row - top) % source_cols)
            } else if partial {
                (
                    (i64::from(row) - i64::from(from.first().row()))
                        .rem_euclid(i64::from(source_rows)) as u32,
                    (i64::from(column) - i64::from(from.first().column()))
                        .rem_euclid(i64::from(source_cols)) as u32,
                )
            } else {
                ((row - top) % source_rows, (column - left) % source_cols)
            };
            let source = shape.source(row_offset, col_offset);
            if matches!(mode, PasteMode::All | PasteMode::Formats) && !splice {
                restyle(&mut edits, target, source_style(source));
            }
            if splice {
                let key = (host.cell_style(target), source_style(source));
                let id = match mixed.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = splice_format(&mut spliced_table, key.0, key.1, spliced_mode);
                        mixed.insert(key, id);
                        id
                    }
                };
                restyle(&mut edits, target, id);
            }
            if !matches!(
                mode,
                PasteMode::All | PasteMode::Values | PasteMode::Formulas
            ) {
                continue;
            }
            let formula = || {
                let filled = snapshot.is_some_and(|snapshot| snapshot.spills.iter().any(|area| area.contains(source)));
                filled || matches!(source_model.cell(source), Some(CellInput::Formula(_)))
            };
            if mode == PasteMode::Values || values_only && formula() {
                let input = snapshot
                    .and_then(|s| s.values.get(&source))
                    .cloned()
                    .unwrap_or(Err(CopyRefusal::UnavailableValue { at: source }))?;
                edits.push(match input {
                    Some(input) => CellEdit::Set { at: target, input },
                    None => CellEdit::Clear {
                        area: GridArea::cell(target),
                    },
                });
                continue;
            }
            if let (
                Some(FillSeries {
                    down,
                    modifier,
                    lists,
                }),
                Some(snapshot),
            ) = (series, snapshot)
            {
                let invert = modifier == FillSeriesModifier::Invert;
                let n = if down { source_rows } else { source_cols };
                let cell_at = |i| {
                    CellKey::new(
                        from.sheet(),
                        if down {
                            from.first().row() + i
                        } else {
                            source.row()
                        },
                        if down {
                            source.column()
                        } else {
                            from.first().column() + i
                        },
                    )
                    .unwrap()
                };
                let offset = if down {
                    i64::from(row) - i64::from(from.first().row())
                } else {
                    i64::from(column) - i64::from(from.first().column())
                };
                // Empty cells among the start values stay a part of the pattern, and what stands in the others goes on
                // from one to the next (Excel 16.0.20729, 1 January 2027: 17, an empty cell and 19 go on with 21, an
                // empty cell and 23).
                // One number with empty cells counts up: 17 and an empty cell go on with 18, an empty cell and 19.
                let trend = matches!(modifier, FillSeriesModifier::LinearTrend | FillSeriesModifier::GrowthTrend);
                let line = if down { source.column() } else { source.row() };
                let seeds: Option<Rc<[u32]>> = (n > 1 && !trend).then(|| {
                    // The result of a formula that stands elsewhere is no empty cell.
                    let filled = |at| snapshot.values.get(&at).is_some_and(|value| !matches!(value, Ok(None)));
                    let held = |at| source_model.cell(at).is_some() || filled(at);
                    let read = || (0..n).filter(|&i| held(cell_at(i))).collect();
                    Rc::clone(fill_gaps.entry(line).or_insert_with(read))
                });
                let seeds = seeds.filter(|seeds| (1..n as usize).contains(&seeds.len()));
                let (n, offset) = match &seeds {
                    Some(seeds) => {
                        let held = seeds.len() as i64;
                        let Ok(rank) = seeds.binary_search(&(offset.rem_euclid(i64::from(n)) as u32)) else {
                            edits.push(CellEdit::Clear { area: GridArea::cell(target) });
                            continue;
                        };
                        (held as u32, offset.div_euclid(i64::from(n)) * held + rank as i64)
                    }
                    None => (n, offset),
                };
                let seed_at = |i: u32| cell_at(seeds.as_ref().map_or(i, |seeds| seeds[i as usize]));
                let number = |i| match source_model.cell(seed_at(i)) {
                    Some(CellInput::Number(n)) => Some(n.get()),
                    _ => None,
                };
                if trend {
                    // Excel AutoFill xlLinearTrend / xlGrowthTrend: least squares over all seeds at
                    // x = 1..n; text seeds are copied (observed 2026-12-03). One seed has no
                    // observation and is refused.
                    let ys = (0..n).map(number).collect::<Option<Vec<f64>>>();
                    let growth = modifier == FillSeriesModifier::GrowthTrend;
                    if n >= 2 && let Some(ys) = &ys && growth && ys.iter().any(|y| *y <= 0.0) {
                        // A growth fit over a seed that is zero or negative leaves 0 after the seeds
                        // (Excel 16.0.20625 AutoFill, ww35 sk31-readings.txt: {2,0}, {-2,-4}, {-2,4}).
                        edits.push(CellEdit::Set {
                            at: target,
                            input: CellInput::Number(FiniteNumber::new(0.0).ok_or(CopyRefusal::Series)?),
                        });
                        continue;
                    }
                    if n >= 2 && let Some(ys) = ys {
                        let trend = match trends.get(&line) {
                            Some(trend) => *trend,
                            None => {
                                let trend = calc_func::FillTrend::fit(&ys, growth, &host.options.numeric)
                                    .ok_or(CopyRefusal::Series)?;
                                trends.insert(line, trend);
                                trend
                            }
                        };
                        let value = i32::try_from(offset).ok().and_then(|steps| trend.value(steps)).ok_or(CopyRefusal::Series)?;
                        edits.push(CellEdit::Set {
                            at: target,
                            input: CellInput::Number(FiniteNumber::new(value).ok_or(CopyRefusal::Series)?),
                        });
                        continue;
                    }
                    // One numeric seed (Excel 16.0.20625 AutoFill, ww35 sk31-readings.txt, 5, 0 and -5):
                    // xlLinearTrend steps by 1 (5, 6, 7), xlGrowthTrend repeats the seed.
                    if n == 1 && let Some(seed) = number(0) {
                        if growth {
                            edits.push(CellEdit::Set {
                                at: target,
                                input: CellInput::Number(FiniteNumber::new(seed).ok_or(CopyRefusal::Series)?),
                            });
                            continue;
                        }
                    }
                }
                // Ctrl turns one number into a series, and everything else into a copy.
                let shown = snapshot.shown.get(&seed_at(0)).copied().unwrap_or(FillShown::Number);
                let ask = match modifier {
                    FillSeriesModifier::Invert => (n == 1 && seeds.is_none() && shown == FillShown::Number).then_some(FillAsk::Series),
                    FillSeriesModifier::Default if seeds.is_some() && n == 1 && shown == FillShown::Number => Some(FillAsk::Series),
                    FillSeriesModifier::Default => Some(FillAsk::Drag),
                    FillSeriesModifier::Ask(ask) => Some(ask),
                    FillSeriesModifier::LinearTrend | FillSeriesModifier::GrowthTrend => Some(FillAsk::Series),
                };
                if let Some(ask) = ask && number(0).is_some() {
                    let read = match fill_lines.get(&line) {
                        Some(read) => *read,
                        None => {
                            let starts = (0..n).map(number).collect::<Option<Vec<f64>>>().ok_or(CopyRefusal::Series)?;
                            let system = if host.declared_date1904() { DateSystem::System1904 } else { DateSystem::System1900 };
                            // One value under a trend is a number, whatever its format.
                            let shown = if matches!(modifier, FillSeriesModifier::LinearTrend) { FillShown::Number } else { shown };
                            let read = FillLine::read(&starts, shown, ask, system, &host.options.numeric)
                                .ok_or(CopyRefusal::Series)?;
                            fill_lines.insert(line, read);
                            read
                        }
                    };
                    let value = i32::try_from(offset).ok().and_then(|steps| read.value(steps)).ok_or(CopyRefusal::Series)?;
                    if let FillValue::Number(value) = value {
                        edits.push(CellEdit::Set {
                            at: target,
                            input: CellInput::Number(FiniteNumber::new(value).ok_or(CopyRefusal::Series)?),
                        });
                        continue;
                    }
                }
                let word = |i| fill_word(source_model.cell(seed_at(i)));
                let lists = FillLists(lists);
                if !invert
                    && let Some(found) =
                        word(0).and_then(|first| lists.find(&first, (n > 1).then(|| word(1))))
                {
                    let (list, first, second) = found;
                    let length = lists.length(list);
                    let step = if n > 1 {
                        (second.ok_or(CopyRefusal::Series)? + length - first) % length
                    } else {
                        1
                    };
                    for i in 0..n {
                        let at = (first + step * i as usize) % length;
                        if !word(i).is_some_and(|word| same_word(&word, lists.word(list, at))) {
                            return Err(CopyRefusal::Series);
                        }
                    }
                    let index = offset.rem_euclid(length as i64) as usize;
                    let word = in_case_of(
                        word(0).as_deref().unwrap_or_default(),
                        lists.word(list, first),
                        lists.word(list, (first + step * index) % length),
                    );
                    let input =
                        CellText::new(calc_doc_model::value::ExcelText::from_utf16_code_units(
                            word.encode_utf16().collect(),
                        ))
                        .ok_or(CopyRefusal::Series)?;
                    edits.push(CellEdit::Set {
                        at: target,
                        input: CellInput::Text(input),
                    });
                    continue;
                }
                if !invert
                    && let Some((prefix, suffix, width, first)) =
                        numbered_text(source_model.cell(seed_at(0)))
                {
                    let step = if n > 1 {
                        numbered_text(source_model.cell(seed_at(1)))
                            .and_then(|(_, _, _, v)| v.checked_sub(first))
                            .ok_or(CopyRefusal::Series)?
                    } else {
                        1
                    };
                    for i in 0..n {
                        let (p, s, _, v) = numbered_text(source_model.cell(seed_at(i)))
                            .ok_or(CopyRefusal::Series)?;
                        if p != prefix
                            || s != suffix
                            || Some(v)
                                != step
                                    .checked_mul(i128::from(i))
                                    .and_then(|v| first.checked_add(v))
                        {
                            return Err(CopyRefusal::Series);
                        }
                    }
                    let value = step
                        .checked_mul(i128::from(offset))
                        .and_then(|v| first.checked_add(v))
                        .filter(|v| *v >= 0)
                        .ok_or(CopyRefusal::Series)?;
                    let mut units = prefix;
                    units.extend(format!("{value:0width$}").encode_utf16());
                    units.extend(suffix);
                    let input = CellText::new(
                        calc_doc_model::value::ExcelText::from_utf16_code_units(units),
                    )
                    .ok_or(CopyRefusal::Series)?;
                    edits.push(CellEdit::Set {
                        at: target,
                        input: CellInput::Text(input),
                    });
                    continue;
                }
            }
            if let Some(array) = legacy.iter().find(|array| array.area().contains(source)) {
                // A legacy array is written once, from its anchor, over its shape.
                if array.anchor() != source {
                    continue;
                }
                let Some(CellInput::Formula(formula)) = source_model.cell(source) else {
                    continue;
                };
                let area = array.area();
                let shift = |at: CellKey| {
                    offset(
                        to.sheet(),
                        at,
                        i64::from(target.row()) - i64::from(source.row()),
                        i64::from(target.column()) - i64::from(source.column()),
                    )
                };
                let placed = GridArea::new(
                    shift(area.first()).ok_or(CopyRefusal::PastTheGrid)?,
                    shift(area.last()).ok_or(CopyRefusal::PastTheGrid)?,
                )
                .expect("both corners are on the target's sheet");
                let formula = formula_text(source, target, formula)
                    .ok_or(CopyRefusal::Unrelocatable { at: source })?;
                edits.push(CellEdit::SetArray {
                    array: ArrayFormula::new(placed, ArrayKind::Legacy),
                    formula,
                });
                continue;
            }
            // The part of an array copied without the rest of it is an array formula of the part's shape. Its
            // formula is moved as far as the part's first cell is from the array's: H1:H2 of
            // {=TRANSPOSE(A1:B2)} in H1:I2 copied to N1 is one array in N1:N2, and E4 of {=A1:A4*B1:B4} in E1:E4
            // filled down is {=A5:A8*B5:B8} (Excel 16.0.20625, engine case fuzz-9415acd874e2a886, steps 19
            // and 20; dc-v3ikr.23).
            if let Some((array, part)) = parts.iter().find(|(array, _)| array.area().contains(source)) {
                let place = shape.project(GridArea::cell(source));
                if place.map(|place| place.first()) != Some(part.first()) {
                    continue;
                }
                let Some(CellInput::Formula(formula)) = source_model.cell(array.anchor()) else {
                    continue;
                };
                let last = offset(
                    to.sheet(),
                    target,
                    i64::from(part.row_count()) - 1,
                    i64::from(part.column_count()) - 1,
                )
                .ok_or(CopyRefusal::PastTheGrid)?;
                let placed = GridArea::new(target, last).expect("both corners are on the target's sheet");
                edits.push(CellEdit::SetArray {
                    array: ArrayFormula::new(placed, ArrayKind::Legacy),
                    formula: formula_text(array.anchor(), target, formula)
                        .ok_or(CopyRefusal::Unrelocatable { at: source })?,
                });
                continue;
            }
            let edit = match source_model.cell(source) {
                Some(CellInput::Formula(formula)) => {
                    let formula = formula_text(source, target, formula)
                        .ok_or(CopyRefusal::Unrelocatable { at: source })?;
                    CellEdit::Set {
                        at: target,
                        input: CellInput::Formula(formula),
                    }
                }
                Some(input) => {
                    if with_texts && let Some(record) = crate::rich_text::copied(source_model, source, foreign) {
                        texts.insert(target, record);
                    }
                    CellEdit::Set { at: target, input: input.clone() }
                }
                // A cell a dynamic array filled holds nothing of its own, so a copy leaves the target empty
                // (dc-qst8n); a fill repeats its value.
                None => match snapshot
                    .filter(|s| {
                        let filled = s.spills.iter().find(|area| area.contains(source));
                        filled.is_none_or(|area| partial && shape.project(GridArea::cell(area.first())).is_none())
                            && !in_legacy(source)
                    })
                    .and_then(|s| s.values.get(&source))
                    .cloned()
                    .transpose()?
                    .flatten()
                {
                    Some(input) if !cut && !arrives => CellEdit::Set { at: target, input },
                    _ => CellEdit::Clear {
                        area: GridArea::cell(target),
                    },
                },
            };
            edits.push(edit);
        }
    }
    if !texts.is_empty() {
        edits.push(CellEdit::TextSources(texts));
    }
    if !tables.is_empty() {
        let mut all = model.definitions().tables().to_vec();
        all.retain(|table| !(cut && tables.iter().any(|moved| moved.old == table.display_name)));
        for copied in tables.iter().cloned() {
            let at = copied.table.area.first();
            all.push(copied.placed(&formula_text).ok_or(CopyRefusal::Unrelocatable { at })?);
        }
        edits.insert(0, CellEdit::Tables(all));
    }
    if let Some(between) = between {
        edits.splice(0..0, between.names());
    }
    if let Some(snapshot) = snapshot.filter(|_| arrives) {
        crate::between_books::cut_arrives(host, source_model, &snapshot.book, named_from, named_to, &mut edits)?;
    }
    if cut {
        move_outside_references(host, named_from, named_to, &moving, definitions, &mut edits).map_err(CopyRefusal::Chart)?;
    }
    // Whole columns take their format to the rows that no worksheet uses.
    let mut bands = false;
    if named_to.row_count() > to.row_count() && !transpose && matches!(spliced_mode, PasteMode::All | PasteMode::Formats) {
        let mut band = |sheet, column, from_row, format| {
            let at = |row| CellKey::new(sheet, row, column).expect("inside the worksheet");
            if host.cell_style(at(from_row)) != format {
                let area = GridArea::new(at(from_row), at(calc_value::MAX_ROWS)).expect("one column");
                spliced_table.runs.assign(calc_doc_model::StyleRun { area, format });
                bands = true;
            }
        };
        let below = if named_from.row_count() > source_rows { named_from.first().row() + source_rows } else { named_from.first().row() };
        let source_at = |column| CellKey::new(from.sheet(), below, column).expect("inside the worksheet");
        if cut {
            for column in from.first().column()..=from.last().column() {
                band(from.sheet(), column, below, 0);
            }
        }
        for column in left..=to.last().column() {
            let source = shape.source(0, (column - left) % source_cols).column();
            band(to.sheet(), column, to.last().row() + 1, source_style(source_at(source)));
        }
        if let Some((whole, _)) = whole && named_to.column_count() > to.column_count() && named_to.column_count() == whole.size().1 {
            let sheet = to.sheet();
            let mut assign = |rows: (u32, u32), columns: (u32, u32), format| {
                let at = |row, column| CellKey::new(sheet, row, column).expect("inside the worksheet");
                let area = GridArea::new(at(rows.0, columns.0), at(rows.1, columns.1)).expect("one worksheet");
                spliced_table.runs.assign(calc_doc_model::StyleRun { area, format });
            };
            let past = to.last().column() + 1;
            let format = |column: u32| source_style(source_at(whole.source(0, column - left).column()));
            let (mut first, end) = (past, named_to.last().column());
            let mut alike = Vec::new();
            for column in past..=end {
                if column == end || format(column + 1) != format(first) {
                    alike.push((first, column));
                    first = column + 1;
                }
            }
            for columns in alike {
                let below = format(columns.0);
                assign((1, calc_value::MAX_ROWS), columns, below);
                for row in top..=to.last().row() {
                    let own = source_style(CellKey::new(from.sheet(), shape.source((row - top) % source_rows, 0).row(), whole.source(0, columns.0 - left).column()).expect("inside the worksheet"));
                    if own != below {
                        assign((row, row), columns, own);
                    }
                }
            }
            bands = true;
        }
    }
    // Whole rows take their format to the columns that no worksheet uses.
    if named_to.column_count() > to.column_count() && named_to.row_count() == to.row_count() && !transpose
        && matches!(spliced_mode, PasteMode::All | PasteMode::Formats)
    {
        let at = |row, column| CellKey::new(to.sheet(), row, column).expect("inside the worksheet");
        let past = |row: u32| {
            let row = shape.source((row - top) % source_rows, 0).row();
            source_style(CellKey::new(from.sheet(), row, calc_value::MAX_COLUMNS).expect("inside the worksheet"))
        };
        let (mut first, end) = (top, to.last().row());
        for row in top..=end {
            let format = past(first);
            if row == end || past(row + 1) != format {
                let area = GridArea::new(at(first, to.last().column() + 1), at(row, named_to.last().column())).expect("one worksheet");
                spliced_table.runs.assign(calc_doc_model::StyleRun { area, format });
                first = row + 1;
            }
        }
        bands = true;
    }
    if !transpose && matches!(mode, PasteMode::All | PasteMode::Formats) && let Some((shape, _)) = whole {
        edits.extend(whole_axes(host, source_model, shape, named_to));
    }
    if bands || spliced_table.cell_formats.len() != styles_before {
        // Replaces a restored-table edit, which the mixed table extends.
        edits.retain(|edit| !matches!(edit, CellEdit::Styles(_)));
        edits.insert(0, CellEdit::Styles(Arc::new(spliced_table)));
    }
    if include_metadata {
        crate::copy_metadata::append(
            host,
            source_model,
            whole.map_or(shape, |(shape, _)| shape),
            named_to,
            if spliced_mode == PasteMode::AllMergingConditionalFormats {
                spliced_mode
            } else {
                mode
            },
            cut,
            transpose,
            &mut edits,
        )?;
        if cut {
            edits.extend(crate::watches::cut(host, named_from, named_to));
        }
    }
    // The pivots draw their own cells; the ordinary cut moves the others.
    if let Some(moved) = pivot {
        let goes_to = |at: CellKey| moved.areas.iter().any(|(_, to)| to.contains(at));
        edits.retain(|edit| match edit {
            CellEdit::Set { at, .. } => !goes_to(*at),
            CellEdit::SetFormat { at, .. } => !goes_to(*at) && !moved.areas.iter().any(|(from, _)| from.contains(*at)),
            CellEdit::Clear { area } => !goes_to(area.first()),
            _ => true,
        });
        let styled = |edits: &[CellEdit]| edits.iter().any(|edit| matches!(edit, CellEdit::Styles(_)));
        if styled(&edits) && styled(&moved.edits) {
            return Err(CopyRefusal::StyleDefinitionsChanged);
        }
        edits.splice(0..0, moved.edits);
    }
    Ok(edits)
}

/// `edits`, a person's paste on a protected sheet, with each cell kept as locked and as hidden as it is: the paste
/// brings the rest of the format (docs/research/protection-2026-12-22, "Format cells" ticked).
pub fn keep_locks(host: &HostState, mut edits: Vec<CellEdit>) -> Vec<CellEdit> {
    let given = edits.iter().rposition(|edit| matches!(edit, CellEdit::Styles(_)));
    let mut table = match given.map(|index| &edits[index]) {
        Some(CellEdit::Styles(table)) => (**table).clone(),
        _ => (**host.styles()).clone(),
    };
    let before = table.cell_formats.len();
    for edit in &mut edits {
        let CellEdit::SetFormat { at, format } = edit else { continue };
        let format_at = |id: u32| table.cell_formats.get(id as usize).cloned().unwrap_or_default();
        let (own, mut pasted) = (format_at(host.cell_style(*at)), format_at(format.unwrap_or(0)));
        if own.protection == pasted.protection {
            continue;
        }
        pasted.protection = own.protection;
        pasted.apply_protection = own.apply_protection;
        let id = table.cell_formats.iter().position(|xf| *xf == pasted).unwrap_or_else(|| {
            table.cell_formats.push(pasted);
            table.cell_formats.len() - 1
        });
        *format = Some(id as u32);
    }
    if table.cell_formats.len() != before {
        let styles = CellEdit::Styles(Arc::new(table));
        match given {
            Some(index) => edits[index] = styles,
            None => edits.insert(0, styles),
        }
    }
    edits
}

/// The cell format that is `dest` with the number format of `source` (and, for all-except-borders, the source's
/// font, fill, alignment and protection too), added to `table` when it is not there yet.
fn splice_format(
    table: &mut calc_doc_model::StyleTable,
    dest: u32,
    source: u32,
    mode: PasteMode,
) -> u32 {
    let own = table
        .cell_formats
        .get(dest as usize)
        .cloned()
        .unwrap_or_default();
    let from = table
        .cell_formats
        .get(source as usize)
        .cloned()
        .unwrap_or_default();
    let mut mixed = own.clone();
    mixed.number_format_id = from.number_format_id;
    mixed.apply_number_format = from.apply_number_format;
    if mode == PasteMode::AllExceptBorders {
        mixed.font_id = from.font_id;
        mixed.fill_id = from.fill_id;
        mixed.xf_id = from.xf_id;
        mixed.quote_prefix = from.quote_prefix;
        mixed.checkbox = from.checkbox;
        mixed.apply_font = from.apply_font;
        mixed.apply_fill = from.apply_fill;
        mixed.apply_alignment = from.apply_alignment;
        mixed.apply_protection = from.apply_protection;
        mixed.alignment = from.alignment;
        mixed.protection = from.protection;
    }
    if mixed == own {
        return dest;
    }
    if let Some(at) = table.cell_formats.iter().position(|xf| *xf == mixed) {
        return at as u32;
    }
    table.cell_formats.push(mixed);
    (table.cell_formats.len() - 1) as u32
}

/// The cells that a sort fills keep the borders they have: only the other formats go along (Excel 16.0.20729).
pub(crate) fn keep_borders(host: &HostState, edits: &mut Vec<CellEdit>) {
    let mut table = (**host.styles()).clone();
    let before = table.cell_formats.len();
    let mut mixed: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for edit in edits.iter_mut() {
        let CellEdit::SetFormat { at, format: Some(style) } = edit else { continue };
        let key = (host.cell_style(*at), *style);
        *style = *mixed.entry(key).or_insert_with(|| {
            let border = |style: u32| table.cell_formats.get(style as usize).and_then(|format| format.border_id).unwrap_or(0);
            if border(key.0) == border(key.1) { key.1 } else { splice_format(&mut table, key.0, key.1, PasteMode::AllExceptBorders) }
        });
    }
    if table.cell_formats.len() > before {
        edits.insert(0, CellEdit::Styles(Arc::new(table)));
    }
}

/// Whether the formula `text` holds `name` as a whole word, both folded as defined names are compared: the formulas
/// worth looking at more closely. A text or another name that holds it as a word counts too.
fn mentions(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.' || c == '\\';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// The built-in AutoFill lists (en-US); a seed matches an entry in any case, and the case of the
/// first seed goes on (Excel 16.0.20625, dc-q4i5y): MON gives TUE, mon gives tue.
const FILL_LISTS: [&[&str]; 4] = [
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    &["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    &[
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ],
];

/// The text a seed holds.
fn fill_word(input: Option<&CellInput>) -> Option<String> {
    match input? {
        CellInput::Text(text) => String::from_utf16(text.text().utf16_code_units()).ok(),
        _ => None,
    }
}

fn same_word(one: &str, other: &str) -> bool {
    one == other || one.to_lowercase() == other.to_lowercase()
}

/// A list's `word` in the case of the first seed, which stands in the list as `own`.
fn in_case_of(seed: &str, own: &str, word: &str) -> String {
    if seed == own {
        word.into()
    } else if seed.starts_with(char::is_lowercase) {
        word.to_lowercase()
    } else if !seed.chars().any(char::is_lowercase) {
        word.to_uppercase()
    } else {
        word.into()
    }
}

/// The built-in lists, then the user's.
#[derive(Clone, Copy)]
struct FillLists<'a>(&'a [Vec<String>]);

impl<'a> FillLists<'a> {
    fn length(self, list: usize) -> usize {
        FILL_LISTS.get(list).map_or_else(
            || self.0[list - FILL_LISTS.len()].len(),
            |words| words.len(),
        )
    }

    fn word(self, list: usize, at: usize) -> &'a str {
        FILL_LISTS.get(list).map_or_else(
            || self.0[list - FILL_LISTS.len()][at].as_str(),
            |words| words[at],
        )
    }

    /// The list that holds the first seed, and the second where there is one, with their positions. When no list
    /// holds both, the first list with the first seed.
    fn find(
        self,
        first: &str,
        second: Option<Option<String>>,
    ) -> Option<(usize, usize, Option<usize>)> {
        let position =
            |list, word: &str| (0..self.length(list)).find(|&at| same_word(self.word(list, at), word));
        let mut found = (0..FILL_LISTS.len() + self.0.len()).filter_map(|list| {
            let second = second
                .as_ref()
                .and_then(|word| position(list, word.as_deref()?));
            Some((list, position(list, first)?, second))
        });
        let alone = found.next()?;
        if second.is_none() || alone.2.is_some() {
            return Some(alone);
        }
        Some(
            found
                .find(|(_, _, second)| second.is_some())
                .unwrap_or(alone),
        )
    }
}

/// The last ASCII digit run, retaining all other UTF-16 units and any leading zero width.
fn numbered_text(input: Option<&CellInput>) -> Option<(Vec<u16>, Vec<u16>, usize, i128)> {
    let CellInput::Text(text) = input? else {
        return None;
    };
    let units = text.text().utf16_code_units();
    let digit = |u: &u16| (u16::from(b'0')..=u16::from(b'9')).contains(u);
    let end = units.iter().rposition(digit)? + 1;
    let start = units[..end]
        .iter()
        .rposition(|u| !digit(u))
        .map_or(0, |i| i + 1);
    let mut number = 0i128;
    for &unit in &units[start..end] {
        number = number
            .checked_mul(10)?
            .checked_add(i128::from(unit - u16::from(b'0')))?;
    }
    let width = if end - start > 1 && units[start] == u16::from(b'0') {
        end - start
    } else {
        0
    };
    Some((
        units[..start].to_vec(),
        units[end..].to_vec(),
        width,
        number,
    ))
}
