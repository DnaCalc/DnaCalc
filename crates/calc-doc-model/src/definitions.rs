//! What a workbook defines beside its cells' inputs that a calculation reads: array formulas,
//! defined names and tables, and the cells the model holds no input for because their content is
//! not modelled ([`UnloadedCell`]).
//!
//! These are authored facts as the file gave them. None of them holds a calculated value: an
//! array formula's anchor holds its formula text as the cell's [`crate::CellInput`], and the cells
//! of its area that it fills are not inputs at all; what a file cached for them is kept beside the
//! model by the codec, as file caches.

use crate::shared::Shared;
use crate::cache::CachedValue;
use calc_value::{CellKey, GridArea, SheetId};
use std::collections::{BTreeMap, BTreeSet};

/// How a file stored an array formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArrayKind {
    /// A legacy array formula (entered with Ctrl+Shift+Enter): `<f t="array" ref="..">` without
    /// dynamic-array cell metadata. Its area is fixed: every cell of it shows one element of the
    /// result.
    Legacy,
    /// A dynamic-array formula: `<f t="array" ref="..">` on a cell whose `cm` names dynamic-array
    /// properties (`XLDAPR`, `fDynamic="1"`). Its area is the extent the result spilled into when
    /// the file was saved; `collapsed` is the properties' `fCollapsed`.
    Dynamic { collapsed: bool },
}

/// An array formula: its anchor cell holds the formula text, and it fills `area`, whose top-left
/// cell is the anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArrayFormula {
    area: GridArea,
    kind: ArrayKind,
}

impl ArrayFormula {
    pub fn new(area: GridArea, kind: ArrayKind) -> Self {
        ArrayFormula { area, kind }
    }

    /// The cells the formula fills, its anchor first.
    pub fn area(&self) -> GridArea {
        self.area
    }

    /// The cell that holds the formula text.
    pub fn anchor(&self) -> CellKey {
        self.area.first()
    }

    pub fn kind(&self) -> ArrayKind {
        self.kind
    }
}

pub use calc_value::NameScope;

/// A defined name as the workbook part declares it: its name, scope, the formula text it stands
/// for (without a leading `=`, with the file's `_xlfn.` prefixes as written), and the attributes
/// the file gave it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DefinedName {
    pub name: String,
    pub scope: NameScope,
    pub formula: String,
    pub hidden: bool,
    pub comment: Option<String>,
    /// `function`: the name is a macro function name.
    pub function: bool,
    /// `vbProcedure`: the name refers to a VBA procedure.
    pub vb_procedure: bool,
    /// `xlm`: the name refers to an Excel 4.0 macro.
    pub xlm: bool,
}

/// A book the workbook's external references name, as its externalLink part caches it (dc-ylr): a
/// file's formula writes `[1]Sheet1!A1` for cell A1 of sheet Sheet1 of the first such book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalBook {
    /// The main external-link relationship target, without reducing it to a file name.
    pub target: Option<String>,
    /// The file's explicit absolute fallback relationship target, when present.
    pub absolute_target: Option<String>,
    /// The file name of the book the link targets (`Book2.xlsx`), the last part of its
    /// relationship's target, when the part names one: a typed formula names the book by it
    /// (`[Book2.xlsx]Sheet1!A1`).
    pub file_name: Option<String>,
    /// Its sheets, in the order the part lists their names.
    pub sheets: Vec<ExternalSheet>,
    /// The defined names the link lists (`[1]!Rate`, `'[1]Sheet'!Rate`), with what each refers to.
    pub defined_names: Vec<ExternalName>,
    /// The folder of the book as this program knows it, with its last separator, while the book is closed: a formula
    /// then shows it (`='C:\Data\[Book2.xlsx]Sheet1'!A1`).
    pub folder: Option<String>,
    /// The link holds all cells of its sheets, not only the ones that formulas read: a save leaves out the others.
    pub whole: bool,
    /// Which state of the open workbook the formulas are written for, as the session counts them; 0 when none is known.
    /// Not in a file.
    pub positions: u64,
}

impl ExternalBook {
    /// Gives the link another file. Nothing of the new file is cached.
    pub fn retarget(&mut self, target: String) {
        self.file_name = target.rsplit(['/', '\\']).next().map(str::to_owned);
        if self.absolute_target.is_some() {
            self.absolute_target = Some(target.clone());
        }
        self.target = Some(target);
        for sheet in &mut self.sheets {
            sheet.cached = false;
        }
    }
}

/// One defined name of an [`ExternalBook`], as its link part lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalName {
    pub name: String,
    /// The index (in the book's sheet list) of the sheet the name is local to; `None` for a
    /// workbook-level name.
    pub sheet: Option<usize>,
    /// What the name refers to as the link writes it (`='COH'!$A$3:$IV$3`).
    pub refers_to: Option<String>,
}

/// One sheet of an [`ExternalBook`]: its name and the values its link caches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalSheet {
    pub name: String,
    /// The ID the workbook's load issued the sheet (dc-ylr), by which a reference to it names it:
    /// a reference to another workbook is a reference, to a sheet of no workbook the model holds,
    /// whose cells only the link's cache gives. `None` when no ID could be issued.
    pub id: Option<SheetId>,
    /// The link's `sheetDataSet` holds a `sheetData` for the sheet. A cell such a cache does not
    /// hold is blank: Excel 16.0.20527 (2026-10-30, links not updated, the other book absent)
    /// gives `=[1]Sheet1!C1` 0 and `ISBLANK([1]Sheet1!C1)` TRUE where C1 was empty and is not
    /// cached. A sheet without one gives no cell.
    pub cached: bool,
    /// The link's `sheetData` is marked `refreshError`: Excel could not read the book when it last
    /// tried, and a reference to a cell it caches nothing for is #REF!.
    pub refresh_error: bool,
    /// The cached values, by row and column.
    pub cells: BTreeMap<(u32, u32), CachedValue>,
    /// The cells the link caches as blank (a `cell` without a value). Under `refresh_error` they are
    /// blank and not #REF!: a public workbook that Excel saved holds
    /// `=SUM(F57+F74+[1]Second!F57)` as 0 where the link has `<cell r="F57"/>`.
    pub blanks: BTreeSet<(u32, u32)>,
    /// The cells whose formula DNA Calc cannot calculate in the open workbook the link reads. A formula that
    /// reads one cannot be calculated either.
    pub unsupported: BTreeSet<(u32, u32)>,
    /// What SUBTOTAL and AGGREGATE leave out of the sheet while its workbook is open. Not in a file.
    pub left_out: LeftOutOfSubtotals,
}

/// What SUBTOTAL and AGGREGATE leave out of a sheet of another open workbook, as of one of their own (Excel 16.0.20729,
/// 1 January 2027).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOutOfSubtotals {
    /// The cells whose formula calls one of the two, and those that it fills, by row and column.
    pub subtotals: BTreeSet<(u32, u32)>,
    /// The rows hidden by hand.
    pub hidden: BTreeSet<u32>,
    /// The rows that a filter hides.
    pub filtered: BTreeSet<u32>,
}

/// A workbook's connections and data model, as `xl/connections.xml` and `xl/model/item.data` hold
/// them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DataModel {
    /// Every connection's name.
    pub connections: Vec<String>,
    /// The connection to the workbook's own data model.
    pub model_connection: Option<String>,
    /// Numeric connection identity of the workbook's own model, when unique and valid.
    pub model_connection_id: Option<u32>,
    /// Connections outside the workbook model and its worksheet sources.
    pub other_connections: Vec<String>,
    /// Named external OLE DB connections with server OLAP properties.
    pub server_olap_connections: Vec<String>,
    /// The worksheet tables feeding the model, by name.
    pub tables: Vec<String>,
    /// Every table the model part names, whatever feeds it. A model with one that no worksheet
    /// table feeds holds rows the workbook's cells do not.
    pub model_tables: Vec<String>,
    pub measures: Vec<ModelMeasure>,
    /// The relationships the model part holds, by table and column name. `None` when the part's
    /// dimension files did not read as one per table, so the list is unknown (not empty).
    pub relationships: Option<Vec<ModelRelationship>>,
    /// Rows read from the feeding worksheet tables at open or explicit refresh.
    pub snapshot: Option<ModelSnapshot>,
}

/// A model relationship: each row of the many side belongs to the row of the one side holding an
/// equal key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelRelationship {
    pub from_table: String,
    pub from_column: String,
    pub to_table: String,
    pub to_column: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelSnapshot {
    pub tables: Vec<ModelSnapshotTable>,
}

/// Origin of the rows, distinct from cached formula results.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ModelSnapshotProvenance {
    WorksheetTables { revision: u64 },
    DecodedModel { part: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelSnapshotTable {
    pub provenance: ModelSnapshotProvenance,
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<CachedValue>>>,
}

/// A measure of the data model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelMeasure {
    pub name: String,
    /// The DAX after the `=`.
    pub expression: String,
}

const UNNUMBERED: u32 = 1 << 31;

impl Table {
    /// What tells the column at `index` from the others while columns come, go and are renamed.
    pub fn column_key(&self, index: u32) -> u32 {
        match self.column_ids.get(index as usize) {
            Some(id) if *id != 0 && *id < UNNUMBERED => *id,
            // A file that doesn't number its columns: the place has to do.
            _ => UNNUMBERED | index,
        }
    }
    /// Where the column with that [`Table::column_key`] is now.
    pub fn column_place(&self, key: u32) -> Option<u32> {
        (0..self.columns.len() as u32).find(|index| self.column_key(*index) == key)
    }
    /// The id of a new column, one that no column of this table has had: a record of the file that a deleted column left
    /// goes to no other one.
    pub fn new_column_id(&mut self) -> u32 {
        let last = self.column_ids.iter().copied().fold(self.last_column_id, u32::max);
        self.last_column_id = last.saturating_add(1);
        self.last_column_id
    }
}

/// What fills a table that is not of the sheet's own making (`tableType`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TableSource {
    /// A query over a connection. A defined name of the sheet, usually hidden, has the area that the query fills
    /// (MS-OI29500 2.1.826): the table's columns whose ids stand in `bound`, without a total row.
    Query { range_name: String, bound: Vec<u32> },
    /// The elements of a mapped XML file.
    Xml,
}

/// A table (ListObject) of a sheet, as its table part declares it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Table {
    pub id: u32,
    pub style: TableStyle,
    /// What a person or a macro wrote about the table: the comment, and the title and the description of its alternative
    /// text. Empty where there is none.
    pub words: TableWords,
    pub filter: Option<crate::AutoFilter>,
    pub totals_functions: Vec<Option<String>>,
    pub totals_labels: Vec<Option<String>>,
    /// The formula of each column whose totals function is `custom`. While the total row shows, its cell has the
    /// current one ([`ModelRoot::totals_formula`](crate::ModelRoot::totals_formula)).
    pub totals_formulas: Vec<Option<String>>,
    /// The table's last sort, the first key first. Empty also where the file tells of a sort that can't be read.
    pub sorted: Vec<crate::SortedKey>,
    /// The table has no data rows: the one it shows is empty and stands ready for the first entry (`insertRow`). Ask
    /// [`crate::ModelRoot::table_is_empty`], which also looks at the cells.
    pub insert_row: bool,
    /// Calculated columns and other unmodelled table children retain their source.
    pub opaque: bool,
    /// Column formulas or other records of the file that are not read, so that the table keeps its rows and columns.
    pub axis_opaque: bool,
    /// Calculated-column sources, anchored at the first data row.
    pub column_formulas: Vec<Option<String>>,
    /// For each column, the differential format that rows new in the table get (`dataDxfId`).
    pub column_formats: Vec<Option<u32>>,
    /// For each column, its `id` in the file, by which a slicer names it. Ask [`Table::new_column_id`] for a new one.
    pub column_ids: Vec<u32>,
    /// The highest id that a column has had here.
    pub last_column_id: u32,
    /// Where the rows come from, when not from the sheet itself.
    pub source: Option<TableSource>,
    /// The table's `name`.
    pub name: String,
    /// The table's `displayName`, the name structured references use.
    pub display_name: String,
    /// The table part the table was read from.
    pub part: String,
    pub sheet: SheetId,
    /// The table's `ref`: its header row, data rows and totals row.
    pub area: GridArea,
    /// `headerRowCount`: 1 unless the table has no header row.
    pub header_rows: u32,
    /// `totalsRowCount`: 0 unless the table shows a totals row.
    pub totals_rows: u32,
    /// The columns' names, left to right.
    pub columns: Vec<String>,
}

/// The texts about a table that no cell shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TableWords {
    pub comment: String,
    pub title: String,
    pub description: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TableStyle {
    pub name: Option<String>,
    pub first_column: bool,
    pub last_column: bool,
    pub row_stripes: bool,
    pub column_stripes: bool,
}
impl TableStyle {
    /// The six accent variants of the supported medium band/header preset.
    pub fn medium_accent_theme(&self) -> Option<u32> {
        let name = self.name.as_deref()?;
        let index = name.strip_prefix("TableStyleMedium")?.parse::<u32>().ok()?;
        ((2..=7).contains(&index) && name == format!("TableStyleMedium{index}"))
            .then_some(index + 2)
    }
}

/// Why the model holds no input for a cell that the file gave content. A calculation reads such a
/// cell as not available, never as blank; the codec keeps the cell's bytes for a save.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum UnloadedCell {
    /// A value cell whose value is a rich value (a linked data type, an image in a cell): the
    /// file's `vm` names a rich value of this structure type (`_linkedEntity`, `_webimage`, ...),
    /// which the model does not represent. No bead owns modelling rich values yet.
    RichValue { structure: String },
    /// A value cell whose `vm` could not be followed to a rich value: the reason names the broken
    /// link. No bead owns modelling rich values yet.
    UnresolvedValueMetadata { reason: String },
    /// A cell of a what-if data table (`<f t="dataTable">`). Owner: L3.
    DataTable,
    /// A formula cell of an Excel 4.0 macro sheet (dc-xuw): its formula is written in the macro
    /// language (commands, `RETURN`, `GOTO`), which no engine here runs, so it is not calculated;
    /// what the file cached for it is kept, and the sheet's part is saved as it was read.
    MacroSheet,
    /// A formula cell whose formula Excel's formula entry refuses, by `rule` (dc-mx3x): Excel
    /// opens such a file only by repairing it, which removes the formula and keeps the value the
    /// file cached as a constant (measured on Excel 16.0.20527, 2026-11-07: a stored `IRR()` or
    /// `COUNTBLANK(2)` makes `Workbooks.Open` fail with 0x800A03EC, and with `CorruptLoad`
    /// repair the cell is blank, or holds its cached `<v>`, and `=A1` reads it so). The cell
    /// holds no formula here either: a calculation reads it as blank when the file cached
    /// nothing, and does not read a cached value (`cached`). The codec keeps its bytes.
    RejectedFormula { rule: String, cached: bool },
}

/// A workbook's iterative-calculation settings: the workbook part's `calcPr` attributes
/// `iterate`, `iterateCount` and `iterateDelta` (L3, dc-m3u). With iteration off a circular
/// reference is not calculated; with it on, the formulas on a cycle are calculated over and over,
/// at most `max_iterations` times, until no value changes by `max_change` or more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IterationSettings {
    enabled: bool,
    max_iterations: u32,
    max_change_bits: u64,
}

impl IterationSettings {
    /// Excel's defaults, which a `calcPr` without the attributes means: off, 100 iterations, a
    /// maximum change of 0.001.
    pub const EXCEL_DEFAULT: IterationSettings = IterationSettings {
        enabled: false,
        max_iterations: 100,
        max_change_bits: 0x3f50_624d_d2f1_a9fc,
    };

    pub fn new(enabled: bool, max_iterations: u32, max_change: f64) -> Self {
        IterationSettings {
            enabled,
            max_iterations,
            max_change_bits: max_change.to_bits(),
        }
    }

    pub fn enabled(self) -> bool {
        self.enabled
    }

    pub fn max_iterations(self) -> u32 {
        self.max_iterations
    }

    pub fn max_change(self) -> f64 {
        f64::from_bits(self.max_change_bits)
    }
}

impl Default for IterationSettings {
    fn default() -> Self {
        IterationSettings::EXCEL_DEFAULT
    }
}

/// Which input cells a what-if data table (`TABLE()`) substitutes its row and column values into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataTableInputs {
    /// A one-variable table whose values stand in the row above it (`dtr="1"`): each of its
    /// cells calculates the formula in the column left of the table, in its row, with this cell
    /// set to the value above its column (`TABLE(C1,)`).
    Row(CellKey),
    /// A one-variable table whose values stand in the column left of it (`dtr="0"`): each cell
    /// calculates the formula in the row above the table, in its column, with this cell set to
    /// the value left of its row (`TABLE(,B1)`).
    Column(CellKey),
    /// A two-variable table (`dt2D="1"`): each cell calculates the formula above-left of the
    /// table with `row` set to the value above its column and `column` set to the value left of
    /// its row (`TABLE(B1,C1)`).
    Both { row: CellKey, column: CellKey },
}

/// A what-if data table: the area its results fill and its input cells, as the file's
/// `<f t="dataTable" ref r1 r2 dt2D dtr>` declares them (L3, dc-m3u). Measured on Excel 16.0
/// through COM on 2026-10-23 (`Range.Table`): with B3 `=B1*10+C1` and C1 = 5, `TABLE(,B1)` over
/// B4:B6 beside A4:A6 = 1, 2, 3 gave 15, 25, 35; `TABLE(B1,C1)` over B11:C12 with the formula
/// `=B1*1000+C1` in A10, B10:C10 = 7, 8 and A11:A12 = 1, 2 gave 7001, 8001, 7002, 8002.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DataTable {
    area: GridArea,
    inputs: DataTableInputs,
    /// Whether its first and its second input cell (`r1`, `r2`) were deleted.
    deleted: [bool; 2],
}

impl DataTable {
    /// The most cells the tables of a workbook hold together: a limit of this engine, which works
    /// out each cell on its own.
    pub const CELL_LIMIT: u64 = 1 << 20;

    /// A data table over `area`, whose top-left cell is not in the first row or column (the
    /// values and the formulas stand above and left of it) and which has at most
    /// [`Self::CELL_LIMIT`] cells. `None` otherwise.
    pub fn new(area: GridArea, inputs: DataTableInputs) -> Option<DataTable> {
        (area.first().row() > 1 && area.first().column() > 1 && area.cell_count() <= Self::CELL_LIMIT)
            .then_some(DataTable { area, inputs, deleted: [false; 2] })
    }

    /// The cells the table's results fill.
    pub fn area(&self) -> GridArea {
        self.area
    }

    pub fn inputs(&self) -> DataTableInputs {
        self.inputs
    }

    /// Its input cells, without deleted ones.
    pub fn input_cells(&self) -> impl Iterator<Item = CellKey> + use<> {
        let cells = match self.inputs {
            DataTableInputs::Row(cell) | DataTableInputs::Column(cell) => [Some(cell), None],
            DataTableInputs::Both { row, column } => [Some(row), Some(column)],
        };
        cells.into_iter().zip(self.deleted).filter(|(_, deleted)| !deleted).filter_map(|(cell, _)| cell)
    }

    /// This table with its first or second input cell deleted, as the file's `del1` and `del2` say: every result is
    /// #REF! then, and [`Self::inputs`] still names the cell that was last there (Excel 16.0.20729, engine case
    /// table-input-deleted).
    pub fn with_deleted(self, deleted: [bool; 2]) -> DataTable {
        DataTable { deleted, ..self }
    }

    pub fn deleted(&self) -> [bool; 2] {
        self.deleted
    }

    /// The results with the row above and the column left of them, which hold the values and the formulas.
    pub fn whole(&self) -> GridArea {
        let first = self.area.first();
        let corner = CellKey::new(first.sheet(), first.row() - 1, first.column() - 1).expect("not in the first row or column");
        GridArea::new(corner, self.area.last()).expect("one sheet")
    }

    /// Its cells, row by row.
    pub fn cells(&self) -> impl Iterator<Item = CellKey> + use<> {
        let (first, last) = (self.area.first(), self.area.last());
        (first.row()..=last.row()).flat_map(move |row| {
            (first.column()..=last.column())
                .filter_map(move |column| CellKey::new(first.sheet(), row, column).ok())
        })
    }

    /// For the cell `at` of the table: the formula cell it calculates, and each input cell with
    /// the cell whose value it is set to. `None` when `at` is not in the table.
    pub fn what_if(&self, at: CellKey) -> Option<(CellKey, Vec<(CellKey, CellKey)>)> {
        if !self.area.contains(at) {
            return None;
        }
        let sheet = at.sheet();
        let (top, left) = (self.area.first().row(), self.area.first().column());
        let cell = |row, column| CellKey::new(sheet, row, column).ok();
        let above = cell(top - 1, at.column())?;
        let beside = cell(at.row(), left - 1)?;
        Some(match self.inputs {
            DataTableInputs::Row(input) => (beside, vec![(input, above)]),
            DataTableInputs::Column(input) => (above, vec![(input, beside)]),
            DataTableInputs::Both { row, column } => (
                cell(top - 1, left - 1)?,
                vec![(row, above), (column, beside)],
            ),
        })
    }

    /// This table after its cells and input cells move by `moved_area` and `moved_cell`; `None` when its cells are
    /// deleted. Without an input cell it stays ([`Self::with_deleted`]).
    pub fn moved(
        &self,
        moved_area: impl Fn(GridArea) -> Option<GridArea>,
        moved_cell: impl Fn(CellKey) -> Option<CellKey>,
    ) -> Option<DataTable> {
        let mut deleted = self.deleted;
        let mut moved = |index: usize, input: CellKey| match moved_cell(input).filter(|_| !self.deleted[index]) {
            Some(moved) => moved,
            None => {
                deleted[index] = true;
                input
            }
        };
        let inputs = match self.inputs {
            DataTableInputs::Row(input) => DataTableInputs::Row(moved(0, input)),
            DataTableInputs::Column(input) => DataTableInputs::Column(moved(0, input)),
            DataTableInputs::Both { row, column } => {
                DataTableInputs::Both { row: moved(0, row), column: moved(1, column) }
            }
        };
        Some(DataTable::new(moved_area(self.area)?, inputs)?.with_deleted(deleted))
    }
}

/// Why a row is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowHidden {
    /// Hidden by hand: SUBTOTAL's function numbers 101 to 111 and AGGREGATE's options leave it
    /// out.
    Manual,
    /// Hidden by a filter (a row of a sheet's or a table's filter range): every SUBTOTAL function
    /// number leaves it out.
    Filtered,
}

/// Array formulas by anchor, and for each sheet a height no array formula there is taller than, so that
/// what holds or meets a cell is looked for only as far above it (dc-h25d7.6). The height may be more than the
/// tallest's: it stays when an array formula goes or shrinks, and is no part of what they are.
#[derive(Clone, Debug, Default)]
struct Arrays {
    by_anchor: BTreeMap<CellKey, ArrayFormula>,
    tallest: BTreeMap<SheetId, u32>,
}

impl Arrays {
    fn insert(&mut self, array: ArrayFormula) {
        let tallest = self.tallest.entry(array.area.sheet()).or_insert(0);
        *tallest = (*tallest).max(array.area.row_count());
        self.by_anchor.insert(array.anchor(), array);
    }

    /// The array formulas anchored from the first row one that reaches `row` can be anchored in, to `last`.
    fn reaching(&self, row: u32, last: CellKey) -> impl DoubleEndedIterator<Item = &ArrayFormula> {
        let sheet = last.sheet();
        let above = self.tallest.get(&sheet).map_or(0, |tallest| tallest - 1);
        let first = CellKey::new(sheet, row.saturating_sub(above).max(1), 1).expect("a row of the grid");
        self.by_anchor.range(first..=last).map(|(_, array)| array)
    }
}

impl PartialEq for Arrays {
    fn eq(&self, other: &Self) -> bool {
        self.by_anchor == other.by_anchor
    }
}

impl Eq for Arrays {}

impl FromIterator<ArrayFormula> for Arrays {
    fn from_iter<I: IntoIterator<Item = ArrayFormula>>(arrays: I) -> Self {
        let mut all = Arrays::default();
        arrays.into_iter().for_each(|array| all.insert(array));
        all
    }
}

/// A workbook's [`ArrayFormula`]s, [`DefinedName`]s, [`Table`]s and [`UnloadedCell`]s, and its
/// hidden rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definitions {
    /// Original rich/phonetic text cell records. Input replacement removes the record;
    /// row movement carries it with the same permutation as the cell input.
    text_sources: Shared<BTreeMap<CellKey, std::sync::Arc<[u8]>>>,
    /// The looks of the file's shared strings that have some, by their index. A record of
    /// `text_sources` may name its string by that index.
    rich_strings: std::sync::Arc<BTreeMap<u32, crate::RichText>>,
    styles: std::sync::Arc<crate::StyleTable>,
    conditional: Shared<BTreeMap<SheetId, Vec<crate::ConditionalRuleSource>>>,
    validations: Shared<BTreeMap<SheetId, Vec<crate::Validation>>>,
    scenarios: Shared<BTreeMap<SheetId, std::sync::Arc<crate::WorksheetScenarios>>>,
    /// Authored merged areas per sheet; a sheet's entry (possibly empty) replaces the imported set.
    merges: Shared<BTreeMap<SheetId, Vec<GridArea>>>,
    /// The cells that Watch Window follows (`cellWatches`), by sheet, in the order they were added.
    watches: BTreeMap<SheetId, Vec<CellKey>>,
    review: Shared<BTreeMap<SheetId, Vec<crate::ReviewNote>>>,
    links: Shared<BTreeMap<SheetId, Vec<crate::ReviewLink>>>,
    page_setups: Shared<BTreeMap<SheetId, crate::PageSetup>>,
    /// Sheet tab colors. A sheet without an entry has No Color.
    tab_colors: BTreeMap<SheetId, crate::StyleColor>,
    charts: BTreeMap<SheetId, std::sync::Arc<[crate::Chart]>>,
    shapes: BTreeMap<SheetId, std::sync::Arc<[crate::Shape]>>,
    controls: BTreeMap<SheetId, std::sync::Arc<[crate::FormControl]>>,
    stackings: BTreeMap<SheetId, std::sync::Arc<[crate::DrawnObject]>>,
    sparklines: BTreeMap<SheetId, std::sync::Arc<[crate::SparklineGroup]>>,
    pivots: std::sync::Arc<crate::pivot::PivotState>,
    data_model: Option<std::sync::Arc<DataModel>>,
    axis_layouts: crate::AxisLayouts,
    panes: BTreeMap<SheetId, crate::PaneLayout>,
    filters: BTreeMap<SheetId, crate::AutoFilter>,
    arrays: Shared<Arrays>,
    names: crate::NameTable,
    tables: Shared<Vec<Table>>,
    unloaded: Shared<BTreeMap<CellKey, UnloadedCell>>,
    hidden_rows: Shared<BTreeMap<(SheetId, u32), RowHidden>>,
    /// The workbook is macro-enabled (`.xlsm`, `.xltm`), so a VBA project may define functions.
    macro_enabled: bool,
    /// Edits to the argument help in the retained workbook part, by procedure name.
    vba_argument_help_edits: BTreeMap<String, Vec<calc_value::ExcelText>>,
    iteration: IterationSettings,
    data_tables: Shared<Vec<DataTable>>,
    /// The workbook's file name (`Book1.xlsx`), when the package's source knows it.
    workbook_name: Option<String>,
    /// The cell formats edits gave cells (dc-09v): each an index into the workbook's cell formats
    /// (a cell's `s`), over the format the file gave the cell.
    formats: Shared<BTreeMap<CellKey, u32>>,
    /// The books the external references name, by their number less one (`[1]` is the first):
    /// each the book its externalLink part caches, or `None` for a link not read.
    external_books: Vec<Option<ExternalBook>>,
}

impl Definitions {
    pub fn vba_argument_help_edits(&self) -> &BTreeMap<String, Vec<calc_value::ExcelText>> {
        &self.vba_argument_help_edits
    }

    pub(crate) fn set_vba_argument_help(&mut self, procedure: String, arguments: Vec<calc_value::ExcelText>) {
        self.vba_argument_help_edits.retain(|held, _| !calc_value::workbook_names_equal(held, &procedure));
        self.vba_argument_help_edits.insert(procedure, arguments);
    }

    pub fn text_sources(&self) -> &BTreeMap<CellKey, std::sync::Arc<[u8]>> {
        &self.text_sources
    }
    pub fn with_text_sources(mut self, sources: BTreeMap<CellKey, std::sync::Arc<[u8]>>) -> Self {
        self.text_sources = sources.into();
        self
    }
    pub fn rich_strings(&self) -> &BTreeMap<u32, crate::RichText> {
        &self.rich_strings
    }
    pub fn with_rich_strings(mut self, strings: BTreeMap<u32, crate::RichText>) -> Self {
        self.rich_strings = std::sync::Arc::new(strings);
        self
    }
    pub fn pivots(&self) -> &std::sync::Arc<crate::pivot::PivotState> {
        &self.pivots
    }
    pub fn data_model(&self) -> Option<&std::sync::Arc<DataModel>> {
        self.data_model.as_ref()
    }
    pub fn with_data_model(mut self, model: Option<DataModel>) -> Self {
        self.data_model = model.map(std::sync::Arc::new);
        self
    }
    pub fn with_shared_data_model(mut self, model: std::sync::Arc<DataModel>) -> Self {
        self.data_model = Some(model);
        self
    }
    pub fn with_pivots(mut self, state: std::sync::Arc<crate::pivot::PivotState>) -> Self {
        self.pivots = state;
        self
    }

    pub fn page_setup(&self, sheet: SheetId) -> crate::PageSetup {
        self.page_setups.get(&sheet).cloned().unwrap_or_default()
    }
    pub fn page_setups(&self) -> impl Iterator<Item = (SheetId, &crate::PageSetup)> {
        self.page_setups.iter().map(|(s, p)| (*s, p))
    }
    pub fn with_page_setup(mut self, sheet: SheetId, setup: crate::PageSetup) -> Self {
        if setup == crate::PageSetup::default() {
            self.page_setups.remove(&sheet);
        } else {
            self.page_setups.insert(sheet, setup);
        }
        self
    }

    /// The color of the sheet's tab as the file states it, or `None` for No Color.
    pub fn tab_color(&self, sheet: SheetId) -> Option<&crate::StyleColor> {
        self.tab_colors.get(&sheet)
    }
    pub fn tab_colors(&self) -> impl Iterator<Item = (SheetId, &crate::StyleColor)> {
        self.tab_colors.iter().map(|(sheet, color)| (*sheet, color))
    }
    pub fn with_tab_color(mut self, sheet: SheetId, color: Option<crate::StyleColor>) -> Self {
        match color {
            Some(color) => self.tab_colors.insert(sheet, color),
            None => self.tab_colors.remove(&sheet),
        };
        self
    }

    pub fn charts(&self, sheet: SheetId) -> &[crate::Chart] {
        self.charts
            .get(&sheet)
            .map(|charts| charts.as_ref())
            .unwrap_or(&[])
    }
    pub fn all_charts(&self) -> impl Iterator<Item = (SheetId, &[crate::Chart])> {
        self.charts
            .iter()
            .map(|(sheet, charts)| (*sheet, charts.as_ref()))
    }
    pub fn with_charts(mut self, sheet: SheetId, charts: Vec<crate::Chart>) -> Self {
        if charts.is_empty() {
            self.charts.remove(&sheet);
        } else {
            self.charts.insert(sheet, charts.into());
        }
        self
    }

    /// The drawing objects of `sheet` other than charts, in drawing order.
    pub fn shapes(&self, sheet: SheetId) -> &[crate::Shape] {
        self.shapes
            .get(&sheet)
            .map(|shapes| shapes.as_ref())
            .unwrap_or(&[])
    }
    pub fn all_shapes(&self) -> impl Iterator<Item = (SheetId, &[crate::Shape])> {
        self.shapes
            .iter()
            .map(|(sheet, shapes)| (*sheet, shapes.as_ref()))
    }
    /// What goes with the tables and columns that `tables` no longer has: the sheets with slicers of theirs, and the
    /// caches that only those slicers used.
    pub fn lost_slicers(&self, tables: &[Table]) -> (Vec<SheetId>, Vec<String>) {
        let (mut sheets, mut lost, mut held) = (Vec::new(), Vec::new(), std::collections::BTreeSet::new());
        for (sheet, shapes) in &self.shapes {
            for slicer in shapes.iter().filter_map(|shape| shape.slicer.as_deref()) {
                if slicer.filters(tables) {
                    held.insert(slicer.cache.clone());
                } else {
                    sheets.push(*sheet);
                    lost.push(slicer.cache.clone());
                }
            }
        }
        sheets.dedup();
        lost.sort();
        lost.dedup();
        lost.retain(|cache| !held.contains(cache));
        (sheets, lost)
    }
    /// Without the slicers of tables and columns that are gone, and without their names.
    pub(crate) fn without_lost_slicers(mut self) -> Self {
        let (sheets, caches) = self.lost_slicers(&self.tables);
        for sheet in sheets {
            let mut shapes = self.shapes(sheet).to_vec();
            shapes.retain(|shape| shape.slicer.as_deref().is_none_or(|slicer| slicer.filters(&self.tables)));
            self = self.with_shapes(sheet, shapes);
        }
        if !caches.is_empty() {
            self.names.retain(|name| !(name.scope == NameScope::Workbook && caches.contains(&name.name)));
        }
        self
    }
    pub fn with_shapes(mut self, sheet: SheetId, shapes: Vec<crate::Shape>) -> Self {
        if shapes.is_empty() {
            self.shapes.remove(&sheet);
        } else {
            self.shapes.insert(sheet, shapes.into());
        }
        self
    }

    /// The order of the objects of `sheet` from the bottom to the top, where this session gave them one: what is not named
    /// was made later and lies over them. Empty where the file's order holds.
    pub fn stacking(&self, sheet: SheetId) -> &[crate::DrawnObject] {
        self.stackings.get(&sheet).map(|order| order.as_ref()).unwrap_or(&[])
    }
    pub fn all_stackings(&self) -> impl Iterator<Item = (SheetId, &[crate::DrawnObject])> {
        self.stackings.iter().map(|(sheet, order)| (*sheet, order.as_ref()))
    }
    pub fn with_stacking(mut self, sheet: SheetId, order: Vec<crate::DrawnObject>) -> Self {
        if order.is_empty() {
            self.stackings.remove(&sheet);
        } else {
            self.stackings.insert(sheet, order.into());
        }
        self
    }
    /// The legacy form controls of `sheet` (dc-e7rzb).
    pub fn controls(&self, sheet: SheetId) -> &[crate::FormControl] {
        self.controls.get(&sheet).map(|controls| controls.as_ref()).unwrap_or(&[])
    }
    pub fn all_controls(&self) -> impl Iterator<Item = (SheetId, &[crate::FormControl])> {
        self.controls.iter().map(|(sheet, controls)| (*sheet, controls.as_ref()))
    }
    pub fn with_controls(mut self, sheet: SheetId, controls: Vec<crate::FormControl>) -> Self {
        if controls.is_empty() {
            self.controls.remove(&sheet);
        } else {
            self.controls.insert(sheet, controls.into());
        }
        self
    }

    /// The sparkline groups of `sheet` as the file states them (dc-zjsg.7).
    pub fn sparklines(&self, sheet: SheetId) -> &[crate::SparklineGroup] {
        self.sparklines.get(&sheet).map(|groups| groups.as_ref()).unwrap_or(&[])
    }
    pub fn all_sparklines(&self) -> impl Iterator<Item = (SheetId, &[crate::SparklineGroup])> {
        self.sparklines.iter().map(|(sheet, groups)| (*sheet, groups.as_ref()))
    }
    pub fn with_sparklines(mut self, sheet: SheetId, groups: Vec<crate::SparklineGroup>) -> Self {
        if groups.is_empty() {
            self.sparklines.remove(&sheet);
        } else {
            self.sparklines.insert(sheet, groups.into());
        }
        self
    }

    pub fn styles(&self) -> &std::sync::Arc<crate::StyleTable> {
        &self.styles
    }
    pub fn with_styles(mut self, styles: std::sync::Arc<crate::StyleTable>) -> Self {
        self.styles = styles;
        self
    }

    pub fn validations(&self, sheet: SheetId) -> &[crate::Validation] {
        self.validations
            .get(&sheet)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Native Scenario Manager records in worksheet order.
    pub fn scenarios(&self, sheet: SheetId) -> Option<&crate::WorksheetScenarios> {
        self.scenarios.get(&sheet).map(std::sync::Arc::as_ref)
    }

    pub fn with_scenarios(mut self, sheet: SheetId, scenarios: Option<crate::WorksheetScenarios>) -> Self {
        if let Some(scenarios) = scenarios {
            self.scenarios.insert(sheet, scenarios.into());
        } else {
            self.scenarios.remove(&sheet);
        }
        self
    }

    pub fn all_scenarios(&self) -> impl Iterator<Item = (SheetId, &crate::WorksheetScenarios)> {
        self.scenarios.iter().map(|(sheet, records)| (*sheet, records.as_ref()))
    }

    pub fn all_validations(&self) -> impl Iterator<Item = (SheetId, &[crate::Validation])> {
        self.validations.iter().map(|(s, v)| (*s, v.as_slice()))
    }
    pub fn with_validations(mut self, sheet: SheetId, rules: Vec<crate::Validation>) -> Self {
        if rules.is_empty() {
            self.validations.remove(&sheet);
        } else {
            self.validations.insert(sheet, rules);
        }
        self
    }

    /// The cells of the sheet that Watch Window follows.
    pub fn watches(&self, sheet: SheetId) -> &[CellKey] {
        self.watches.get(&sheet).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn with_watches(mut self, sheet: SheetId, cells: Vec<CellKey>) -> Self {
        if cells.is_empty() {
            self.watches.remove(&sheet);
        } else {
            self.watches.insert(sheet, cells);
        }
        self
    }

    /// The sheet's authored merged areas, or `None` while the sheet still has its imported set.
    pub fn merges(&self, sheet: SheetId) -> Option<&[GridArea]> {
        self.merges.get(&sheet).map(Vec::as_slice)
    }
    pub fn all_merges(&self) -> impl Iterator<Item = (SheetId, &[GridArea])> {
        self.merges.iter().map(|(s, v)| (*s, v.as_slice()))
    }
    /// Replace the sheet's merged areas; an empty set is kept, as it unmerges the imported ones.
    pub fn with_merges(mut self, sheet: SheetId, areas: Vec<GridArea>) -> Self {
        self.merges.insert(sheet, areas);
        self
    }

    pub fn review_links(&self, sheet: SheetId) -> &[crate::ReviewLink] {
        self.links.get(&sheet).map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn all_review_links(&self) -> impl Iterator<Item = (SheetId, &[crate::ReviewLink])> {
        self.links.iter().map(|(s, links)| (*s, links.as_slice()))
    }
    pub fn with_review_links(mut self, sheet: SheetId, links: Vec<crate::ReviewLink>) -> Self {
        if links.is_empty() {
            self.links.remove(&sheet);
        } else {
            self.links.insert(sheet, links);
        }
        self
    }
    pub fn review_notes(&self, sheet: SheetId) -> &[crate::ReviewNote] {
        self.review.get(&sheet).map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn all_review_notes(&self) -> impl Iterator<Item = (SheetId, &[crate::ReviewNote])> {
        self.review.iter().map(|(s, n)| (*s, n.as_slice()))
    }
    pub fn with_review_notes(mut self, sheet: SheetId, notes: Vec<crate::ReviewNote>) -> Self {
        if notes.is_empty() {
            self.review.remove(&sheet);
        } else {
            self.review.insert(sheet, notes);
        }
        self
    }

    pub fn conditional_rules(&self, sheet: SheetId) -> &[crate::ConditionalRuleSource] {
        self.conditional
            .get(&sheet)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    pub fn all_conditional_rules(
        &self,
    ) -> impl Iterator<Item = (SheetId, &[crate::ConditionalRuleSource])> {
        self.conditional.iter().map(|(s, r)| (*s, r.as_slice()))
    }
    pub fn with_conditional_rules(
        mut self,
        sheet: SheetId,
        mut rules: Vec<crate::ConditionalRuleSource>,
    ) -> Self {
        // A rule that an edit split, or copied, is one more rule from now on.
        let mut held = std::collections::HashSet::new();
        for rule in &mut rules {
            if !held.insert(rule.serial.get()) {
                rule.serial = crate::Serial::new();
            }
        }
        self.conditional.insert(sheet, rules);
        self
    }

    pub fn axis_layouts(&self) -> &crate::AxisLayouts {
        &self.axis_layouts
    }
    pub fn with_axis_layouts(mut self, layouts: crate::AxisLayouts) -> Self {
        self.axis_layouts = layouts;
        self
    }
    pub(crate) fn with_default_row_height(
        mut self,
        sheet: SheetId,
        height: Option<crate::FiniteNumber>,
    ) -> Self {
        self.axis_layouts.set_default_row_height(sheet, height);
        self
    }
    pub(crate) fn with_rows_hidden_by_default(mut self, sheet: SheetId, hidden: bool) -> Self {
        self.axis_layouts.set_rows_hidden_by_default(sheet, hidden);
        if !hidden {
            // A row that a filter let go meanwhile was hidden as the others were.
            let outlined = self.axis_layouts.outlined_sheet(sheet);
            self.hidden_rows.retain(|(held, row), why| {
                *held != sheet || *why == RowHidden::Filtered || outlined.get(sheet, crate::Axis::Rows, *row).hidden()
            });
        }
        self
    }
    pub(crate) fn with_default_column_width(
        mut self,
        sheet: SheetId,
        width: Option<crate::FiniteNumber>,
    ) -> Self {
        self.axis_layouts.set_default_column_width(sheet, width);
        self
    }
    pub fn with_axis_format(self, edit: crate::AxisFormatEdit) -> Self {
        self.with_axis_formats([edit])
    }
    pub fn with_axis_formats(
        mut self,
        edits: impl IntoIterator<Item = crate::AxisFormatEdit>,
    ) -> Self {
        let mut rows = std::collections::BTreeSet::new();
        let mut outline_sheets = std::collections::BTreeSet::new();
        for edit in edits {
            if edit.axis() == crate::Axis::Rows {
                let old = self
                    .axis_layouts
                    .get(edit.sheet(), edit.axis(), edit.index());
                rows.insert((edit.sheet(), edit.index()));
                if old.outline_level() != edit.format().outline_level()
                    || old.collapsed() != edit.format().collapsed()
                    || edit.summary_after().is_some()
                {
                    outline_sheets.insert(edit.sheet());
                }
            }
            self.axis_layouts.set(edit);
        }
        for sheet in outline_sheets {
            rows.extend(
                self.axis_layouts
                    .bands(sheet, crate::Axis::Rows)
                    .map(|(r, _)| (sheet, r)),
            );
            rows.extend(
                self.hidden_rows
                    .range((sheet, 1)..=(sheet, 1048576))
                    .map(|(key, _)| *key),
            );
        }
        if rows.is_empty() {
            return self;
        }
        let outlined = self.axis_layouts.outlined_in(rows.iter().map(|(sheet, _)| *sheet).collect());
        for (sheet, row) in rows {
            if self
                .filters
                .get(&sheet)
                .is_some_and(|f| f.filtered_rows.contains(&row))
                || (self.hidden_rows.get(&(sheet, row)) == Some(&RowHidden::Filtered)
                    && self.tables().iter().any(|t| {
                        t.sheet == sheet && row > t.area.first().row() && row <= t.area.last().row()
                    }))
            {
                self.hidden_rows.insert((sheet, row), RowHidden::Filtered);
            } else if outlined.get(sheet, crate::Axis::Rows, row).hidden() {
                self.hidden_rows.insert((sheet, row), RowHidden::Manual);
            } else {
                self.hidden_rows.remove(&(sheet, row));
            }
        }
        self
    }

    pub fn auto_filter(&self, sheet: SheetId) -> Option<&crate::AutoFilter> {
        self.filters.get(&sheet)
    }
    pub fn auto_filters(&self) -> impl Iterator<Item = (SheetId, &crate::AutoFilter)> {
        self.filters.iter().map(|(s, f)| (*s, f))
    }
    pub fn with_auto_filter(mut self, sheet: SheetId, filter: Option<crate::AutoFilter>) -> Self {
        let outlined = self.axis_layouts.outlined();
        if let Some(old) = self.filters.remove(&sheet) {
            for row in old.filtered_rows {
                let key = (sheet, row);
                if self.tables.iter().filter(|t| t.sheet == sheet).any(|t| {
                    t.filter
                        .as_ref()
                        .is_some_and(|f| f.filtered_rows.contains(&row))
                }) {
                    self.hidden_rows.insert(key, RowHidden::Filtered);
                } else if outlined.get(sheet, crate::Axis::Rows, row).hidden() {
                    self.hidden_rows.insert(key, RowHidden::Manual);
                } else {
                    self.hidden_rows.remove(&key);
                }
            }
        }
        if let Some(filter) = filter {
            for row in &filter.filtered_rows {
                self.hidden_rows.insert((sheet, *row), RowHidden::Filtered);
            }
            self.filters.insert(sheet, filter);
        }
        self
    }
    /// Physical visibility includes filtering; the authored axis table retains manual hiding.
    pub fn visible_axis_layouts(&self) -> crate::AxisLayouts {
        let mut layouts = self.axis_layouts.outlined();
        Self::apply_filter_visibility(&mut layouts, self.hidden_rows.iter());
        layouts
    }

    /// Whether one row or column is hidden, by hand, by a filter or in a collapsed group.
    pub fn band_hidden(&self, sheet: SheetId, axis: crate::Axis, index: u32) -> bool {
        self.bands_hidden(sheet, axis, index, index)[0]
    }

    /// [`Self::band_hidden`] of each row or column from `first` to `last`. The groups are looked for once.
    pub fn bands_hidden(&self, sheet: SheetId, axis: crate::Axis, first: u32, last: u32) -> Vec<bool> {
        let collapsed = std::cell::LazyCell::new(|| {
            let mut groups = self.axis_layouts.outline_groups(sheet, axis);
            groups.retain(|group| group.collapsed);
            groups
        });
        (first..=last)
            .map(|index| {
                let format = self.axis_layouts.get(sheet, axis, index);
                format.hidden()
                    || (axis == crate::Axis::Rows && self.hidden_rows.get(&(sheet, index)) == Some(&RowHidden::Filtered))
                    || (format.outline_level() > 0 && collapsed.iter().any(|group| (group.first..=group.last).contains(&index)))
            })
            .collect()
    }

    /// Physical visibility and dimensions for one sheet.
    pub fn visible_axis_layouts_for(&self, sheet: SheetId) -> crate::AxisLayouts {
        let mut layouts = self.axis_layouts.outlined_sheet(sheet);
        let rows = self
            .hidden_rows
            .range((sheet, 1)..=(sheet, crate::Axis::Rows.size()));
        Self::apply_filter_visibility(&mut layouts, rows);
        layouts
    }

    fn apply_filter_visibility<'a>(
        layouts: &mut crate::AxisLayouts,
        rows: impl Iterator<Item = (&'a (SheetId, u32), &'a RowHidden)>,
    ) {
        for ((sheet, row), why) in rows {
            if *why == RowHidden::Filtered {
                let format = layouts
                    .get(*sheet, crate::Axis::Rows, *row)
                    .with_hidden(true);
                layouts.set(
                    crate::AxisFormatEdit::new(*sheet, crate::Axis::Rows, *row, format)
                        .expect("valid hidden row"),
                );
            }
        }
    }
    pub fn frozen_panes(&self, sheet: SheetId) -> Option<crate::FrozenPanes> {
        match self.pane_layout(sheet) {
            Some(crate::PaneLayout::Frozen(p)) => Some(p),
            _ => None,
        }
    }
    pub fn panes(&self) -> impl Iterator<Item = (SheetId, crate::FrozenPanes)> + '_ {
        self.panes.iter().filter_map(|(&s, &p)| match p {
            crate::PaneLayout::Frozen(p) => Some((s, p)),
            _ => None,
        })
    }
    pub fn with_panes(
        mut self,
        panes: impl IntoIterator<Item = (SheetId, crate::FrozenPanes)>,
    ) -> Self {
        self.panes = panes
            .into_iter()
            .map(|(s, p)| (s, crate::PaneLayout::Frozen(p)))
            .collect();
        self
    }
    pub fn with_frozen_panes(mut self, sheet: SheetId, panes: Option<crate::FrozenPanes>) -> Self {
        if let Some(panes) = panes {
            self.panes.insert(sheet, crate::PaneLayout::Frozen(panes));
        } else {
            self.panes.remove(&sheet);
        }
        self
    }
    pub fn pane_layout(&self, sheet: SheetId) -> Option<crate::PaneLayout> {
        self.panes.get(&sheet).copied()
    }
    pub fn pane_layouts(&self) -> impl Iterator<Item = (SheetId, crate::PaneLayout)> + '_ {
        self.panes.iter().map(|(&s, &p)| (s, p))
    }
    pub fn with_pane_layouts(
        mut self,
        panes: impl IntoIterator<Item = (SheetId, crate::PaneLayout)>,
    ) -> Self {
        self.panes = panes.into_iter().collect();
        self
    }
    pub fn with_pane_layout(mut self, sheet: SheetId, layout: Option<crate::PaneLayout>) -> Self {
        if let Some(layout) = layout {
            self.panes.insert(sheet, layout);
        } else {
            self.panes.remove(&sheet);
        }
        self
    }
    pub fn new(
        arrays: impl IntoIterator<Item = ArrayFormula>,
        names: Vec<DefinedName>,
        tables: Vec<Table>,
        unloaded: impl IntoIterator<Item = (CellKey, UnloadedCell)>,
    ) -> Self {
        Definitions {
            text_sources: Shared::default(),
            rich_strings: Default::default(),
            styles: Default::default(),
            conditional: Shared::default(),
            review: Shared::default(),
            links: Shared::default(),
            charts: BTreeMap::new(),
            shapes: BTreeMap::new(),
            controls: BTreeMap::new(),
            stackings: BTreeMap::new(),
            sparklines: BTreeMap::new(),
            pivots: Default::default(),
            data_model: None,
            page_setups: Shared::default(),
            tab_colors: BTreeMap::new(),
            validations: Shared::default(),
            scenarios: Shared::default(),
            merges: Shared::default(),
            watches: BTreeMap::new(),
            axis_layouts: crate::AxisLayouts::default(),
            panes: BTreeMap::new(),
            filters: BTreeMap::new(),
            arrays: arrays.into_iter().collect(),
            names: crate::NameTable::new(names),
            tables: tables.into(),
            unloaded: unloaded.into_iter().collect(),
            hidden_rows: Shared::default(),
            macro_enabled: false,
            vba_argument_help_edits: BTreeMap::new(),
            iteration: IterationSettings::EXCEL_DEFAULT,
            data_tables: Shared::default(),
            workbook_name: None,
            formats: Shared::default(),
            external_books: Vec::new(),
        }
    }

    /// These definitions with the books the workbook's external references name (dc-ylr).
    /// Takes from `before` what doesn't move with cells: tab colors, the external books, the data model, scenarios
    /// (a sheet with scenarios isn't moved), the watched cells and the argument help.
    pub(crate) fn with_unmoved(mut self, before: &Definitions) -> Self {
        self.tab_colors = before.tab_colors.clone();
        self.external_books = before.external_books.clone();
        self.data_model = before.data_model.clone();
        self.scenarios = before.scenarios.clone();
        self.watches = before.watches.clone();
        self.vba_argument_help_edits = before.vba_argument_help_edits.clone();
        self
    }

    pub fn with_external_books(mut self, books: Vec<Option<ExternalBook>>) -> Self {
        self.external_books = books;
        self
    }

    /// The book `[number]` names (`[1]` the first), `None` when there is none or it was not read.
    pub fn external_book(&self, number: u32) -> Option<&ExternalBook> {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        self.external_books.get(index)?.as_ref()
    }

    pub(crate) fn retarget_external_book(&mut self, number: u32, target: String) {
        self.external_books[number as usize - 1].as_mut().expect("validated external book").retarget(target);
    }

    /// The number of the book whose link targets the file named `file_name` (`[2]` for the
    /// second link), matched without regard to case; the first such link when several do.
    pub fn external_book_named(&self, file_name: &str) -> Option<u32> {
        let wanted = file_name.to_uppercase();
        self.external_books
            .iter()
            .position(|book| {
                book.as_ref()
                    .and_then(|book| book.file_name.as_ref())
                    .is_some_and(|name| name.to_uppercase() == wanted)
            })
            .and_then(|index| u32::try_from(index + 1).ok())
    }

    /// The sheet of another workbook that the load issued `sheet` for (dc-ylr), or `None` when
    /// `sheet` is no such sheet.
    pub fn external_sheet(&self, sheet: SheetId) -> Option<&ExternalSheet> {
        self.external_books
            .iter()
            .flatten()
            .flat_map(|book| book.sheets.iter())
            .find(|held| held.id == Some(sheet))
    }

    /// The books the external references name, each with its number (`[1]` the first); a link
    /// not read is left out.
    pub fn external_books(&self) -> impl Iterator<Item = (u32, &ExternalBook)> {
        self.external_books
            .iter()
            .enumerate()
            .filter_map(|(index, book)| Some((u32::try_from(index + 1).ok()?, book.as_ref()?)))
    }

    /// Whether a reserved external-reference position could not be read from the workbook.
    pub fn has_unread_external_books(&self) -> bool {
        self.external_books.iter().any(Option::is_none)
    }

    /// Each link's number and the file name of the book it targets, for a typed formula's
    /// reference that names the book by file name (dc-ylr). The folder stands before it as far as the link says it: two
    /// links can go to files with one name.
    pub fn external_file_names(&self) -> Vec<(u32, String)> {
        let folder = |book: &ExternalBook| {
            let target = book.target.as_deref().unwrap_or_default();
            let path = target.strip_prefix("file:///").filter(|path| path.get(1..2) == Some(":"));
            let path = path.or_else(|| target.strip_prefix("file://")).unwrap_or(target);
            path[..path.rfind(['/', '\\']).map_or(0, |at| at + 1)].to_owned()
        };
        self.external_books()
            .filter_map(|(number, book)| {
                let place = book.folder.clone().unwrap_or_else(|| folder(book));
                Some((number, place + book.file_name.as_deref()?))
            })
            .collect()
    }

    /// Every link, also the ones whose part was not read.
    pub fn all_external_books(&self) -> &[Option<ExternalBook>] {
        &self.external_books
    }

    /// The books, mutably, for the load to issue their sheets' IDs.
    pub fn external_books_mut(&mut self) -> impl Iterator<Item = &mut ExternalBook> {
        self.external_books.iter_mut().flatten()
    }

    /// These definitions with the cell formats edits gave cells (index into the workbook's cell
    /// formats), in place of those they held.
    pub fn with_formats(mut self, formats: impl IntoIterator<Item = (CellKey, u32)>) -> Self {
        self.formats = formats.into_iter().collect();
        self
    }

    /// The cell format an edit gave `at` ([`crate::WorkbookOp::SetFormat`]); `None` when no edit
    /// did, and the cell keeps the format the file gave it.
    pub fn cell_format(&self, at: CellKey) -> Option<u32> {
        self.formats.get(&at).copied()
    }

    /// The formats that edits gave the cells of a stretch of one row.
    pub fn cell_formats_in(&self, area: calc_value::GridArea) -> impl Iterator<Item = (CellKey, u32)> + '_ {
        self.formats.range(area.first()..=area.last()).map(|(at, format)| (*at, *format))
    }

    /// Every cell format edits gave, in cell order.
    pub fn cell_formats(&self) -> impl Iterator<Item = (CellKey, u32)> + '_ {
        self.formats.iter().map(|(at, format)| (*at, *format))
    }

    /// These definitions with `at`'s format set to `format`, or returned to the file's for `None`.
    pub(crate) fn with_format_of(mut self, at: CellKey, format: Option<u32>) -> Self {
        match format {
            Some(format) => {
                self.formats.insert(at, format);
            }
            None => {
                self.formats.remove(&at);
            }
        }
        self
    }

    /// These definitions of the workbook whose file name is `name` (`Book1.xlsx`, without its
    /// folder): INDIRECT's text names this workbook so (`[Book1.xlsx]Sheet1!A1`).
    pub fn with_workbook_name(mut self, name: Option<String>) -> Self {
        self.workbook_name = name;
        self
    }

    /// The workbook's file name ([`Definitions::with_workbook_name`]), `None` when not known.
    pub fn workbook_name(&self) -> Option<&str> {
        self.workbook_name.as_deref()
    }

    /// These definitions with the workbook's what-if data tables.
    pub fn with_data_tables(mut self, data_tables: Vec<DataTable>) -> Self {
        self.data_tables = data_tables.into();
        self
    }

    /// The workbook's what-if data tables ([`DataTable`]).
    pub fn data_tables(&self) -> &[DataTable] {
        &self.data_tables
    }

    /// The data table whose area holds `at`.
    pub fn data_table_containing(&self, at: CellKey) -> Option<&DataTable> {
        self.data_tables
            .iter()
            .find(|table| table.area.contains(at))
    }

    /// These definitions with the workbook's iterative-calculation settings.
    pub fn with_iteration(mut self, iteration: IterationSettings) -> Self {
        self.iteration = iteration;
        self
    }

    /// The workbook's iterative-calculation settings ([`IterationSettings`]).
    pub fn iteration(&self) -> IterationSettings {
        self.iteration
    }

    /// These definitions of a macro-enabled workbook (`.xlsm`, `.xltm`) when `macro_enabled`: a
    /// VBA project may then define functions, so a call of a name no function or defined name
    /// holds is not known to be #NAME?.
    pub fn with_macro_enabled(mut self, macro_enabled: bool) -> Self {
        self.macro_enabled = macro_enabled;
        self
    }

    /// Whether the workbook is macro-enabled ([`Definitions::with_macro_enabled`]).
    pub fn macro_enabled(&self) -> bool {
        self.macro_enabled
    }

    /// These definitions with `rows` hidden: each a sheet, a row (1-based) and why it is hidden.
    /// A row not listed is visible. The rows are authored facts, read from the file's `<row
    /// hidden="1">`; structural edits do not move them yet (L3, dc-m3u).
    pub fn with_hidden_rows(
        mut self,
        rows: impl IntoIterator<Item = (SheetId, u32, RowHidden)>,
    ) -> Self {
        self.hidden_rows = rows
            .into_iter()
            .map(|(sheet, row, why)| ((sheet, row), why))
            .collect();
        self
    }

    /// Every hidden row, by sheet and row, with why.
    pub fn hidden_rows_all(&self) -> impl Iterator<Item = (SheetId, u32, RowHidden)> + '_ {
        self.hidden_rows
            .iter()
            .map(|((sheet, row), why)| (*sheet, *row, *why))
    }

    /// The names of `before` as an edit left them: each keeps the identity that a macro or a dependent holds it by.
    pub(crate) fn with_names_of(mut self, before: &Definitions, names: Vec<DefinedName>) -> Self {
        self.names = before.names.replaced(names);
        self
    }
    /// These definitions with `names` as the defined names.
    pub fn with_names(mut self, names: Vec<DefinedName>) -> Self {
        self.names = self.names.replaced(names);
        self
    }

    pub fn name_table(&self) -> &crate::NameTable {
        &self.names
    }

    pub(crate) fn with_name_table(mut self, names: crate::NameTable) -> Self {
        self.names = names;
        self
    }

    /// These definitions without anything of `sheet`: its array formulas, tables, unloaded
    /// cells, hidden rows and the names scoped to it (a removed sheet).
    pub fn without_sheet(mut self, sheet: SheetId) -> Self {
        self.text_sources.retain(|at, _| at.sheet() != sheet);
        self.validations.remove(&sheet);
        self.scenarios.remove(&sheet);
        self.merges.remove(&sheet);
        self.watches.remove(&sheet);
        self.conditional.remove(&sheet);
        self.review.remove(&sheet);
        self.links.remove(&sheet);
        self.charts.remove(&sheet);
        std::sync::Arc::make_mut(&mut self.pivots)
            .sheets
            .remove(&sheet);
        self.page_setups.remove(&sheet);
        self.tab_colors.remove(&sheet);
        if self.styles.runs.iter().any(|r| r.area.sheet() == sheet) {
            let mut styles = (*self.styles).clone();
            styles.runs = styles.runs.without_sheet(sheet).into();
            self.styles = std::sync::Arc::new(styles);
        }
        self.axis_layouts.without_sheet(sheet);
        self.panes.remove(&sheet);
        self.filters.remove(&sheet);
        self.arrays.by_anchor.retain(|at, _| at.sheet() != sheet);
        self.tables.retain(|table| table.sheet != sheet);
        self.unloaded.retain(|at, _| at.sheet() != sheet);
        self.hidden_rows.retain(|(held, _), _| *held != sheet);
        self.names
            .retain(|name| name.scope != NameScope::Sheet(sheet));
        self.data_tables.retain(|table| table.area.sheet() != sheet);
        self.formats.retain(|at, _| at.sheet() != sheet);
        self
    }

    /// The hidden rows of `sheet` from `first` to `last` (both included), in order, with why.
    pub fn hidden_rows(
        &self,
        sheet: SheetId,
        first: u32,
        last: u32,
    ) -> impl Iterator<Item = (u32, RowHidden)> + '_ {
        self.hidden_rows
            .range((sheet, first)..=(sheet, last))
            .map(|((_, row), why)| (*row, *why))
    }

    /// Whether SUBTOTAL and AGGREGATE take every hidden row of `sheet` as filtered, those hidden by hand too: while a
    /// filter of the sheet, its own or a table's, has a condition, wherever its list lies and whether or not it hides
    /// a row. What counts is the filter at the time of the calculation, not when the row was hidden (Excel
    /// 16.0.20729, engine cases ms-filterscope-* and ms-filterresize-hide).
    pub fn hidden_rows_count_as_filtered(&self, sheet: SheetId) -> bool {
        let tables = self.tables.iter().filter(|table| table.sheet == sheet).filter_map(|table| table.filter.as_ref());
        self.filters.get(&sheet).into_iter().chain(tables).any(|filter| !filter.columns.is_empty())
    }

    /// Whether nothing is defined.
    pub fn is_empty(&self) -> bool {
        self.text_sources.is_empty()
            && self.review.is_empty()
            && self.links.is_empty()
            && self.charts.is_empty()
            && self.shapes.is_empty()
            && self.controls.is_empty()
            && self.stackings.is_empty()
            && self.sparklines.is_empty()
            && self.pivots.tables().next().is_none()
            && self.pivots.caches.caches.is_empty()
            && self.page_setups.is_empty()
            && self.tab_colors.is_empty()
            && self.validations.is_empty()
            && self.merges.is_empty()
            && self.watches.is_empty()
            && self.conditional.is_empty()
            && self.axis_layouts.sheets().next().is_none()
            && self.panes.is_empty()
            && self.filters.is_empty()
            && self.arrays.by_anchor.is_empty()
            && self.names.is_empty()
            && self.tables.is_empty()
            && self.unloaded.is_empty()
            && self.hidden_rows.is_empty()
    }

    /// Every array formula, by anchor, in cell order.
    pub fn arrays(&self) -> impl Iterator<Item = &ArrayFormula> {
        self.arrays.by_anchor.values()
    }

    /// These definitions without their array formulas: what an edit that only adds or removes
    /// array formulas leaves equal (an edited binary save compares them so, dc-snz.14).
    pub fn without_arrays(&self) -> Self {
        let mut out = self.clone();
        out.arrays = Shared::default();
        out
    }

    /// The array formula anchored at `anchor`.
    pub fn array(&self, anchor: CellKey) -> Option<&ArrayFormula> {
        self.arrays.by_anchor.get(&anchor)
    }

    /// The array formula whose area holds `at`, its anchor included.
    pub fn array_containing(&self, at: CellKey) -> Option<&ArrayFormula> {
        self.arrays
            .reaching(at.row(), at)
            .rev()
            .find(|array| array.area.contains(at))
    }

    /// The array formulas whose areas meet `area`.
    pub fn arrays_meeting(&self, area: GridArea) -> impl Iterator<Item = &ArrayFormula> {
        let (first, last) = (area.first(), area.last());
        self.arrays
            .reaching(first.row(), last)
            .filter(move |array| {
                let (a, b) = (array.area.first(), array.area.last());
                a.row() <= last.row()
                    && b.row() >= first.row()
                    && a.column() <= last.column()
                    && b.column() >= first.column()
            })
    }

    pub fn names(&self) -> &[DefinedName] {
        self.names.as_slice()
    }

    pub fn with_tables(mut self, tables: Vec<Table>) -> Self {
        let mut rows = std::collections::BTreeSet::new();
        for t in self.tables.iter().chain(tables.iter()) {
            if let Some(f) = &t.filter {
                rows.extend(f.filtered_rows.iter().map(|r| (t.sheet, *r)));
            }
        }
        self.tables = tables.into();
        let outlined = self.axis_layouts.outlined();
        for (sheet, row) in rows {
            let filtered = self
                .filters
                .get(&sheet)
                .is_some_and(|f| f.filtered_rows.contains(&row))
                || self.tables.iter().filter(|t| t.sheet == sheet).any(|t| {
                    t.filter
                        .as_ref()
                        .is_some_and(|f| f.filtered_rows.contains(&row))
                });
            if filtered {
                self.hidden_rows.insert((sheet, row), RowHidden::Filtered);
            } else if outlined.get(sheet, crate::Axis::Rows, row).hidden() {
                self.hidden_rows.insert((sheet, row), RowHidden::Manual);
            } else {
                self.hidden_rows.remove(&(sheet, row));
            }
        }
        self
    }
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    /// Every cell the model holds no input for, with why, in cell order.
    pub fn unloaded_cells(&self) -> impl Iterator<Item = (CellKey, &UnloadedCell)> {
        self.unloaded.iter().map(|(at, why)| (*at, why))
    }

    /// The unloaded cells of `area`, in cell order.
    pub fn unloaded_in(&self, area: GridArea) -> impl Iterator<Item = (CellKey, &UnloadedCell)> {
        self.unloaded
            .range(area.first()..=area.last())
            .filter(move |(at, _)| area.contains(**at))
            .map(|(at, why)| (*at, why))
    }

    pub fn unloaded(&self, at: CellKey) -> Option<&UnloadedCell> {
        self.unloaded.get(&at)
    }

    /// Whether a calculation must read `at` as not available: a cell an array formula fills
    /// other than its anchor, or an unloaded cell. `has_input` says whether the model holds an
    /// input for the cell, which a calculation reads instead.
    pub fn not_available(&self, at: CellKey, has_input: bool) -> bool {
        if has_input {
            return false;
        }
        self.unloaded.contains_key(&at)
            || self
                .array_containing(at)
                .is_some_and(|array| array.anchor() != at)
    }

    pub(crate) fn sheets(&self) -> impl Iterator<Item = SheetId> + '_ {
        self.arrays
            .by_anchor
            .keys()
            .map(|at| at.sheet())
            .chain(self.unloaded.keys().map(|at| at.sheet()))
            .chain(self.tables.iter().map(|table| table.sheet))
            .chain(self.hidden_rows.keys().map(|(sheet, _)| *sheet))
            .chain(self.panes.keys().copied())
            .chain(self.filters.keys().copied())
            .chain(self.links.keys().copied())
            .chain(self.text_sources.keys().map(|at| at.sheet()))
            .chain(self.charts.keys().copied())
            .chain(self.shapes.keys().copied())
            .chain(self.controls.keys().copied())
            .chain(self.stackings.keys().copied())
            .chain(self.sparklines.keys().copied())
            .chain(self.scenarios.keys().copied())
            .chain(self.pivots.sheets.keys().copied())
            .chain(self.page_setups.keys().copied())
            .chain(self.tab_colors.keys().copied())
            .chain(self.axis_layouts.sheets())
            .chain(self.data_tables.iter().map(|table| table.area.sheet()))
            .chain(
                self.names
                    .definitions()
                    .filter_map(|name| match name.scope {
                        NameScope::Sheet(sheet) => Some(sheet),
                        NameScope::Workbook => None,
                    }),
            )
    }

    /// These definitions after cell edits that set or cleared the cells of `edited`: an array formula whose anchor was touched is gone (the anchor now holds what
    /// the edit put there, and the area it filled is free), and so is an unloaded cell that was
    /// touched. A data table of which any cell was touched is gone too. `None` when nothing changed.
    ///
    /// The arrays of `added` and the data tables of `made`, which the edits authored, are then
    /// added. A made table's cells are unloaded cells, as those of a table read from a file.
    pub(crate) fn after_edits(
        &self,
        edited: &[GridArea],
        added: &[ArrayFormula],
        made: &[DataTable],
    ) -> Option<Definitions> {
        let touched = |at: CellKey| edited.iter().any(|area| area.contains(at));
        let met = |table: &DataTable| edited.iter().any(|area| area.intersection(table.area).is_some());
        let tables_gone = self.data_tables.iter().any(met);
        let arrays_gone = self.arrays.by_anchor.keys().any(|at| touched(*at));
        let unloaded_gone = self.unloaded.keys().any(|at| touched(*at));
        let text_gone = self.text_sources.keys().any(|at| touched(*at));
        if !arrays_gone && !unloaded_gone && !text_gone && !tables_gone && added.is_empty() && made.is_empty() {
            return None;
        }
        let mut next = self.clone();
        next.arrays.by_anchor.retain(|at, _| !touched(*at));
        next.unloaded.retain(|at, _| !touched(*at));
        next.text_sources.retain(|at, _| !touched(*at));
        if tables_gone {
            next.data_tables.retain(|table| !met(table));
        }
        for table in made {
            next.data_tables.push(*table);
            next.unloaded.extend(table.cells().map(|at| (at, UnloadedCell::DataTable)));
        }
        for array in added {
            // What is entered in the area a dynamic array filled in the file now stands in its way (dc-v3ikr.16).
            let filled: Vec<CellKey> = next
                .arrays_meeting(array.area())
                .filter(|kept| matches!(kept.kind(), ArrayKind::Dynamic { .. }))
                .map(ArrayFormula::anchor)
                .collect();
            for at in filled {
                if let Some(kept) = next.arrays.by_anchor.get_mut(&at) {
                    kept.area = GridArea::cell(at);
                }
            }
            next.arrays.insert(*array);
        }
        Some(next)
    }
}

#[cfg(test)]
mod array_tests {
    use super::*;
    use calc_value::IdAllocator;

    /// Arrays of every height, on two sheets, before and after edits: what holds a cell and what meets an
    /// area are what a walk over all of them finds.
    #[test]
    fn arrays_are_found_as_a_walk_over_all_finds_them() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let sheets = [ids.issue().unwrap(), ids.issue().unwrap()];
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut below = |n: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u32 % n
        };
        for round in 0..60 {
            let mut array = |tallest: u32| {
                let sheet = sheets[below(2) as usize];
                let (row, column) = (1 + below(40), 1 + below(8));
                let last = CellKey::new(sheet, row + below(tallest), column + below(3)).unwrap();
                let area = GridArea::new(CellKey::new(sheet, row, column).unwrap(), last).unwrap();
                ArrayFormula::new(area, ArrayKind::Legacy)
            };
            let first: Vec<_> = (0..12).map(|_| array(1 + round % 9)).collect();
            let added: Vec<_> = (0..3).map(|_| array(14)).collect();
            let before = Definitions::new(first, vec![], vec![], []);
            let edited = [added[0].area(), added[1].area()];
            let after = before.after_edits(&edited, &added, &[]).unwrap();
            for definitions in [&before, &after] {
                let all: Vec<_> = definitions.arrays().copied().collect();
                assert_eq!(*definitions, Definitions::new(all.clone(), vec![], vec![], []));
                for sheet in sheets {
                    for (row, column) in (1..=58).flat_map(|row| (1..=11).map(move |column| (row, column))) {
                        let at = CellKey::new(sheet, row, column).unwrap();
                        let held = all.iter().rev().find(|array| array.area().contains(at));
                        assert_eq!(definitions.array_containing(at), held);
                        let area = GridArea::new(at, CellKey::new(sheet, row + 3, column + 1).unwrap()).unwrap();
                        let met: Vec<_> =
                            all.iter().filter(|array| array.area().intersection(area).is_some()).collect();
                        assert_eq!(definitions.arrays_meeting(area).collect::<Vec<_>>(), met);
                    }
                }
            }
        }
    }
}
