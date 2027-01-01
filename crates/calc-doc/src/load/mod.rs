//! Loading a workbook: its sheets, from the workbook part and its relationships, and each sheet's
//! cells, into a calc-doc-model [`ModelRoot`] at the document's first revision.
//!
//! The model holds each occupied cell's authored input: a number, a text (shared or inline), a
//! logical, an error or a formula's text. Everything else a cell record carries is kept beside the
//! model, per sheet, in a [`LoadedSheet`]: the cell's style index, and for a formula its shared
//! formula group and its cached result, which is [`FileCached`] with the identity of the sheet's
//! part and never part of the input. Only cells that hold a value or a formula are materialized
//! in the model (a styled cell without either has only its style index beside it), and nothing
//! is allocated for the extent the cells span.
//!
//! Of the workbook part's other elements, the loaded workbook carries the date system its
//! `workbookPr` names ([`DateSystem`]), the calculation mode `calcPr`'s `calcMode` names
//! ([`CalcMode`]) along with its `iterate`, `iterateCount` and `iterateDelta` settings, and its
//! `definedName` elements: a block's locator becomes the block's anchor, while defined names are
//! loaded into the model's definitions (with resolved locators counted as not loaded). Its
//! `externalReference` elements name externalLink parts, whose cached books the definitions hold
//! (`external`, dc-ylr). Other `calcPr` attributes and unmodelled elements of the workbook part
//! are not read.
//!
//! The package's DNA view manifest, when it holds one, is read into the model's skin layout
//! ([`manifest`]): its blocks, each anchored where its locator refers, and its placements in the
//! four views. A manifest that is not read, and a locator that does not resolve, is a
//! [`LayoutWarning`] of the loaded workbook, never a refusal: the cells load as they would
//! without it, and the manifest's parts stay in the package as they are.
//!
//! A loaded workbook keeps the package it was loaded from, so [`LoadedWorkbook::snapshot`] can
//! give a save any revision of its model together with the records the save rewrites from.

pub(crate) mod address;
pub(crate) mod chart;
pub(crate) mod checkboxes;
mod chartex;
pub(crate) mod drawing;
pub(crate) mod conditional;
mod data_model;
pub use data_model::TextQueryTable;
mod error;
pub(crate) mod external;
pub(crate) mod identities;
pub(crate) mod filter;
pub(crate) mod header_pictures;
pub(crate) mod page_setup;
mod tab_color;
pub mod pivot;
pub(crate) mod places;
pub(crate) mod iso_date;
mod properties;
pub(crate) use properties::{custom_properties, document_properties};
pub use theme::theme_file;
pub use properties::{CustomProperty, DocumentProperties, PropertiesError, PropertiesOfFile, PropertyKind};
pub(crate) mod review;
pub use review::{ReviewLink, ReviewNote, SheetReview};
pub(crate) mod geometry;
pub(crate) mod manifest;
pub(crate) mod metadata;
pub(crate) mod outline;
mod scenario;
pub(crate) mod sheet;
pub(crate) mod sheet_names;
mod shift;
pub(crate) mod slicers;
mod sparkline;
pub(crate) mod strings;
pub(crate) mod styles;
pub(crate) mod tables;
pub(crate) mod theme;
pub(crate) mod validation;

pub use chart::{Chart, ChartAnchor, ChartData, ChartPlot, ChartSeries, DrawingPoint, SheetCharts};
pub use calc_doc_model::SheetShapes;
pub use conditional::{
    BarAxis, BarExtension, ColorScale, ConditionalFormat, ConditionalRule, DataBar, IconSet, NO_ICON,
    Threshold,
};
pub use error::{CellError, LoadError};
pub use geometry::{ColumnSpan, RowFormat, SheetGeometry, SheetView, SheetViewMode, SheetZooms};
pub use manifest::LayoutWarning;
pub use places::SheetPlaces;
pub use validation::Validation;

use crate::OpenedDocument;
use crate::error::PartReadError;
use crate::opc::{Package, TargetMode};
use crate::save::{DocumentSnapshot, SaveRefusal};
use crate::xml::{XmlElement, XmlEvent, XmlPart, XmlReader};
use calc_doc_model::value::{CellKey, ExcelText, GridArea, IdAllocator, SheetId};
use calc_doc_model::{
    AuthoredRevision, Definitions, FileCached, IterationSettings, LocatorName, ModelRoot,
    NameScope, RowHidden, SheetEntry, SheetKey, SheetName, SheetVisibility, SkinLayoutEdit,
    SourcePart, StyleTable, WorkbookOp,
};
use manifest::{DefinedName, ManifestState};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The longest formula text loaded, in UTF-16 code units of the text a cell's `<f>` element holds
/// with its `_xHHHH_` escapes decoded (and, for a shared formula's member, after the master's text
/// is moved to it). Microsoft documents a formula-contents limit of 8,192 characters; whether
/// Excel counts the leading `=` or counts UTF-16 code units rather than characters has not been
/// measured here.
pub const FORMULA_MAX_UTF16_CODE_UNITS: usize = 8_192;

pub(crate) const MAIN_NAMESPACE: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONSHIP_ATTRIBUTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const WORKSHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
/// An Excel 4.0 macro sheet, and an international one (dc-xuw).
const MACRO_SHEET: &str = "http://schemas.microsoft.com/office/2006/relationships/xlMacrosheet";
/// A chart sheet and a dialog sheet: Excel opens them, this loader keeps their parts as they are
/// and reads no cell of them.
const CHART_SHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet";
/// [`LoadedSheet::preserved_kind`] of a dialog sheet.
pub(crate) const DIALOG_SHEET_KIND: &str = "dialog sheet";
const DIALOG_SHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/dialogsheet";
const INTERNATIONAL_MACRO_SHEET: &str =
    "http://schemas.microsoft.com/office/2006/relationships/xlIntlMacrosheet";
pub(crate) const SHARED_STRINGS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";
const STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
pub(crate) const THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";

/// A `sheetProtection` element as the file holds it (ECMA-376 18.3.1.85): the password hash and which commands the
/// protection still allows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileProtection {
    /// The password that removes the protection.
    pub password: crate::PasswordHash,
    /// `objects`: drawing objects protected.
    pub objects: bool,
    /// `scenarios`: scenarios protected.
    pub scenarios: bool,
    /// Allowed commands in `Worksheet.Protect` argument order (formatCells, formatColumns, formatRows, insertColumns,
    /// insertRows, insertHyperlinks, deleteColumns, deleteRows, sort, autoFilter, pivotTables); a command is allowed
    /// when its attribute is `0`/`false`.
    pub allow: [bool; 11],
    /// Cells a person cannot select: locked ones (`selectLockedCells`), unlocked ones (`selectUnlockedCells`).
    pub no_select: [bool; 2],
}

/// Cells that may be changed on a protected sheet, with a password or without one: a `protectedRange` element
/// (ECMA-376 18.3.1.71).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditRange {
    /// Its title, unique on its sheet.
    pub name: String,
    pub areas: Vec<GridArea>,
    /// The password that opens it; none lets everyone change its cells.
    pub password: crate::PasswordHash,
    /// `securityDescriptor`: the Windows users who need no password. It is kept, not read.
    pub security: Option<String>,
}

/// The consolidation that a sheet keeps (`dataConsolidate`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consolidation {
    /// The function's name in the file, `sum` where none is stated.
    pub function: String,
    pub top_labels: bool,
    pub left_labels: bool,
    pub start_labels: bool,
    pub links: bool,
    /// The areas it gathers, as the file names them: the sheet and the cells. `None` for one that is named or in
    /// another workbook.
    pub areas: Vec<Option<(String, String)>>,
}

/// One sheet's records beside the model: its part, and the style and formula records of its
/// occupied cells.
#[derive(Clone, Debug)]
pub struct LoadedSheet {
    id: SheetId,
    relationship: String,
    part: Arc<SourcePart>,
    styles: BTreeMap<(u32, u32), u32>,
    last_row: u32,
    row_styles: BTreeMap<u32, u32>,
    column_styles: Vec<(u32, u32, u32)>,
    formulas: BTreeMap<(u32, u32), FormulaRecord>,
    always: BTreeSet<(u32, u32)>,
    value_caches: BTreeMap<(u32, u32), FileCached>,
    geometry: SheetGeometry,
    view: SheetView,
    conditional_formats: Arc<[ConditionalFormat]>,
    macro_sheet: bool,
    /// A chart sheet or a dialog sheet, carried as its part (see [`LoadedSheet::preserved_kind`]).
    preserved: Option<&'static str>,
    protected: bool,
    lotus_evaluation: bool,
    lotus_entry: bool,
    consolidation: Option<Consolidation>,
    /// `sheetPr codeName` as the worksheet reader read it (see [`LoadedWorkbook::vba_document_names`]).
    code_name: Option<Option<String>>,
    protection: Option<FileProtection>,
    edit_ranges: Vec<EditRange>,
    merged_areas: Vec<GridArea>,
    ignored_number_text: Vec<GridArea>,
    validations: Arc<[Validation]>,
    sparklines: Arc<[calc_doc_model::SparklineGroup]>,
    charts: Arc<SheetCharts>,
    pivots: Arc<pivot::SheetPivots>,
    shapes: Arc<SheetShapes>,
    page_setup: calc_doc_model::PageSetup,
    tab_color: Option<calc_doc_model::StyleColor>,
    review: Arc<SheetReview>,
}

/// A control embedded in a worksheet, as the file has it.
#[derive(Clone, Debug, Default)]
pub struct SheetActiveXControl {
    /// The identifier of its shape on the sheet.
    pub id: u32,
    pub hidden: bool,
    /// Identifier used by the worksheet's VBA module.
    pub name: String,
    /// The CLSID of the saved control, when its metadata is readable.
    pub class_id: Option<String>,
    /// The control's own saved state: its class ID and its properties, in a form only its class reads.
    pub data: Option<Vec<u8>>,
    /// The part that holds `data`.
    pub data_part: Option<String>,
    /// The cell its value is kept in.
    pub linked_cell: String,
    /// The cells its list comes from.
    pub list_fill_range: String,
    /// Whether it prints with the sheet.
    pub prints: bool,
    /// Whether its class is loaded when the workbook opens.
    pub auto_load: bool,
    pub anchor: Option<ChartAnchor>,
    /// How it follows its cells, as a drawing's `editAs` says it.
    pub edit_as: Option<String>,
}

impl LoadedSheet {
    /// Empty source metadata for a newly authored worksheet.
    pub(crate) fn empty(id: SheetId, relationship: String, name: String) -> Self {
        Self {
            id,
            relationship,
            part: Arc::new(SourcePart::new(name, 0, 0)),
            styles: BTreeMap::new(),
            last_row: 0,
            row_styles: BTreeMap::new(),
            column_styles: Vec::new(),
            formulas: BTreeMap::new(),
            always: BTreeSet::new(),
            value_caches: BTreeMap::new(),
            geometry: SheetGeometry::default(),
            view: SheetView::default(),
            conditional_formats: Arc::from([]),
            macro_sheet: false,
            preserved: None,
            protected: false,
            lotus_evaluation: false,
            lotus_entry: false,
            consolidation: None,
            code_name: None,
            protection: None,
            merged_areas: Vec::new(),
            edit_ranges: Vec::new(),
            ignored_number_text: Vec::new(),
            validations: Arc::from([]),
            sparklines: Arc::from([]),
            charts: Arc::new(SheetCharts::default()),
            pivots: Arc::new(pivot::SheetPivots::default()),
            shapes: Arc::new(SheetShapes::default()),
            page_setup: Default::default(),
            tab_color: None,
            review: Arc::new(SheetReview::default()),
        }
    }

    /// Whether the sheet has the Lotus evaluation option (`sheetPr transitionEvaluation`, dc-4oy5).
    pub fn lotus_evaluation(&self) -> bool {
        self.lotus_evaluation
    }

    /// Whether formulas are entered on the sheet as in Lotus 1-2-3 (`sheetPr transitionEntry`).
    pub fn lotus_entry(&self) -> bool {
        self.lotus_entry
    }

    /// The consolidation that the file keeps of the sheet (`dataConsolidate`).
    pub fn consolidation(&self) -> Option<&Consolidation> {
        self.consolidation.as_ref()
    }

    /// Whether worksheet protection is enabled. Editing locked/unlocked subsets is not yet modelled.
    pub fn protected(&self) -> bool {
        self.protected
    }
    /// The `sheetProtection` element of the sheet as the file holds it (password hash and Allow* attributes).
    pub fn protection(&self) -> Option<&FileProtection> {
        self.protection.as_ref()
    }
    /// The ranges of the sheet that may be changed while it is protected, where the file has them.
    pub fn edit_ranges(&self) -> &[EditRange] {
        &self.edit_ranges
    }
    /// Imported merged ranges, retained as metadata; ordinary cells remain canonical inputs.
    pub fn merged_areas(&self) -> &[GridArea] {
        &self.merged_areas
    }

    /// Imported ranges whose number-stored-as-text warning the workbook suppresses.
    pub fn ignored_number_text(&self) -> &[GridArea] {
        &self.ignored_number_text
    }

    /// Whether the sheet is an Excel 4.0 macro sheet (dc-xuw): its formula cells are unloaded
    /// ([`calc_doc_model::UnloadedCell::MacroSheet`]) and a save that would change its part is
    /// refused ([`crate::SaveRefusal::MacroSheetChanged`]).
    pub fn is_macro_sheet(&self) -> bool {
        self.macro_sheet
    }

    /// `Some("chart sheet")` or `Some("dialog sheet")` when the sheet is one: it opens as an empty
    /// sheet of the model (so sheet positions and names hold), its part is kept as it was read,
    /// and a save that would change it is refused ([`crate::SaveRefusal::PreservedSheetChanged`]).
    pub fn preserved_kind(&self) -> Option<&'static str> {
        self.preserved
    }

    /// The sheet's data validations as the file states them, in document order (dc-6yw).
    pub fn validations(&self) -> &[Validation] {
        &self.validations
    }

    /// The sheet's sparkline groups as the file states them (dc-zjsg.7).
    pub fn sparklines(&self) -> &[calc_doc_model::SparklineGroup] {
        &self.sparklines
    }

    /// The sheet's charts as the file states them, and how many could not be read (dc-6yw).
    pub fn review(&self) -> &SheetReview {
        &self.review
    }

    /// Saved source definitions; they do not represent a refresh.
    pub fn pivots(&self) -> &pivot::SheetPivots {
        &self.pivots
    }

    /// Borrow the parsed chart and drawing data for this sheet.
    pub fn charts(&self) -> &SheetCharts {
        &self.charts
    }

    /// The sheet's drawing objects other than charts, as the file states them (dc-zjsg.1).
    pub fn shapes(&self) -> &SheetShapes {
        &self.shapes
    }

    /// The sheet's conditional formats as the file states them, in document order (dc-6yw).
    pub fn conditional_formats(&self) -> &[ConditionalFormat] {
        &self.conditional_formats
    }

    /// The sheet's row heights, column widths and hidden rows and columns as the file states
    /// them (dc-09v).
    pub fn geometry(&self) -> &SheetGeometry {
        &self.geometry
    }

    /// The top left and active cells of the sheet's first window as the file states them
    /// (dc-uar).
    pub fn view(&self) -> SheetView {
        self.view
    }

    /// What the file cached for the cell at `row` and `column` when the model holds no input for
    /// it: a cell an array formula fills beside its anchor, or an unloaded cell
    /// ([`calc_doc_model::Definitions`]). Nothing here calculated it.
    pub fn value_cache(&self, row: u32, column: u32) -> Option<&FileCached> {
        self.value_caches.get(&(row, column))
    }

    /// Every such cache, as (row, column, cache), in row-major order.
    pub fn value_caches(&self) -> impl Iterator<Item = (u32, u32, &FileCached)> + '_ {
        self.value_caches
            .iter()
            .map(|(&(row, column), cache)| (row, column, cache))
    }

    /// The sheet's ID in the model.
    pub fn id(&self) -> SheetId {
        self.id
    }

    /// The ID of the workbook part's relationship to the sheet's part (its `r:id`).
    pub fn relationship(&self) -> &str {
        &self.relationship
    }

    /// The sheet's part, which every cached value of the sheet names as its source.
    pub fn part(&self) -> &Arc<SourcePart> {
        &self.part
    }

    /// The style (cell format) index of the cell at `row` and `column`: its `s` attribute, 0 when
    /// it has none or the sheet holds no record of it.
    pub fn style(&self, row: u32, column: u32) -> u32 {
        self.styles
            .get(&(row, column))
            .copied()
            .unwrap_or_else(|| self.default_style(row, column))
    }

    /// The last row the sheet's part has an element for, however empty, except one that only shows a spill; 0 for none.
    pub fn last_row(&self) -> u32 {
        self.last_row
    }

    /// An absent cell inherits its row's custom style, then its column default.
    pub fn default_style(&self, row: u32, column: u32) -> u32 {
        self.row_styles
            .get(&row)
            .copied()
            .or_else(|| {
                self.column_styles
                    .iter()
                    .find(|(a, b, _)| (*a..=*b).contains(&column))
                    .map(|(_, _, s)| *s)
            })
            .unwrap_or(0)
    }
    /// Iterate over row and column default styles.
    pub fn default_styles(&self) -> impl Iterator<Item = calc_doc_model::StyleRun> + '_ {
        use calc_doc_model::value::{CellKey, GridArea, MAX_COLUMNS, MAX_ROWS};
        self.column_styles
            .iter()
            .rev()
            .map(|&(a, b, format)| calc_doc_model::StyleRun {
                area: GridArea::new(
                    CellKey::new(self.id, 1, a).unwrap(),
                    CellKey::new(self.id, MAX_ROWS, b).unwrap(),
                )
                .unwrap(),
                format,
            })
            .chain(self.row_styles.iter().map(|(&row, &format)| {
                calc_doc_model::StyleRun {
                    area: GridArea::new(
                        CellKey::new(self.id, row, 1).unwrap(),
                        CellKey::new(self.id, row, MAX_COLUMNS).unwrap(),
                    )
                    .unwrap(),
                    format,
                }
            }))
    }

    /// Every explicit cell style, including zero overrides of row or column defaults.
    pub fn explicit_styles(&self) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
        self.styles
            .iter()
            .map(|(&(row, column), &style)| (row, column, style))
    }

    /// [`Self::explicit_styles`] of the rows from `first` to `last`.
    pub fn explicit_styles_in_rows(&self, first: u32, last: u32) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
        self.styles.range((first, 0)..=(last, u32::MAX)).map(|(&(row, column), &style)| (row, column, style))
    }

    /// The cells whose explicit style index is not zero, in row-major order. A styled
    /// cell without a value is here and not in the model.
    pub fn styled_cells(&self) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
        self.explicit_styles().filter(|(_, _, style)| *style != 0)
    }

    /// The formula record of the cell at `row` and `column`.
    pub fn formula(&self, row: u32, column: u32) -> Option<&FormulaRecord> {
        self.formulas.get(&(row, column))
    }

    /// Whether the file says that every calculation calculates the formula cell (`<f ca="1">`): Excel marks a
    /// volatile formula and the formulas that read one this way (docs/architecture/VOLATILITY.md, X6 and X7).
    pub fn calculates_always(&self, row: u32, column: u32) -> bool {
        self.always.contains(&(row, column))
    }

    /// Every formula record, as (row, column, record), in row-major order.
    pub fn formulas(&self) -> impl Iterator<Item = (u32, u32, &FormulaRecord)> + '_ {
        self.formulas
            .iter()
            .map(|(&(row, column), record)| (row, column, record))
    }
}

/// What a sheet's record of a formula cell holds beside the formula's text, which is the cell's
/// input in the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaRecord {
    shared: Option<SharedFormula>,
    cache: Option<FileCached>,
}

impl FormulaRecord {
    /// The shared formula group the cell belongs to, as the file wrote it.
    pub fn shared(&self) -> Option<&SharedFormula> {
        self.shared.as_ref()
    }

    /// The result the file stored for the formula, `None` when it stored none.
    pub fn cache(&self) -> Option<&FileCached> {
        self.cache.as_ref()
    }
}

/// A shared formula group as the file wrote it: its index (`si`), the master cell that holds its
/// text, and the area (`ref`) its members lie in. Each member's input is the master's text with
/// its relative references moved to the member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedFormula {
    index: u32,
    master: CellKey,
    area: GridArea,
}

impl SharedFormula {
    /// Return the shared formula index from the worksheet.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// Return the cell holding the shared formula text.
    pub fn master(&self) -> CellKey {
        self.master
    }

    /// Return the region declared by the shared formula master.
    pub fn area(&self) -> GridArea {
        self.area
    }
}

/// What a workbook shows of its drawing objects (`workbookPr showObjects`, ECMA-376 18.2.28;
/// `Workbook.DisplayDrawingObjects`: xlDisplayShapes, xlPlaceholders, xlHide). Excel 16.0.20625 saves
/// nothing for all, `placeholders` for xlPlaceholders and `none` for xlHide (2026-12-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayObjects {
    /// Every object is shown: the attribute is absent.
    #[default]
    All,
    /// Objects show as placeholders.
    Placeholders,
    /// Objects are hidden.
    Hidden,
}
impl DisplayObjects {
    pub(crate) fn from_xml(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "placeholders" => Some(Self::Placeholders),
            "none" => Some(Self::Hidden),
            _ => None,
        }
    }

    /// The attribute value Excel saves, `None` for all.
    pub fn as_xml(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Placeholders => Some("placeholders"),
            Self::Hidden => Some("none"),
        }
    }
}

/// The date system a workbook's serial date numbers count in, from the `date1904` attribute of
/// its workbook part's `workbookPr` element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateSystem {
    /// Serial number 1 is 1 January 1900: `date1904` absent, `0` or `false`.
    Date1900,
    /// Serial number 0 is 1 January 1904: `date1904` is `1` or `true`.
    Date1904,
}

/// How a workbook asks to be recalculated, from the `calcMode` attribute of its workbook part's
/// `calcPr` element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalcMode {
    /// After every change: `calcMode` absent or `auto`.
    #[default]
    Automatic,
    /// After every change, except what-if data tables: `autoNoTable`.
    AutomaticExceptTables,
    /// Only when asked: `manual`.
    Manual,
}

/// A defect Excel repairs when it opens the file, which prompts "We found a problem with some
/// content" and then shows the repaired workbook. The load reads the same result and lists the
/// repair ([`LoadedWorkbook::repairs`]). Measured against Excel in our own session on authored
/// files (`tests/fixtures/reader_tolerance`); a defect Excel refuses is a [`LoadError`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadRepair {
    /// A sheet's `r:id` names no relationship of the workbook part: Excel keeps the sheet, empty,
    /// with its name and visibility, and so does the load. (An empty `r:id=""` is not a repair:
    /// Excel opens it without a prompt as the same empty sheet.)
    SheetRelationshipMissing {
        /// Worksheet whose relationship could not be found.
        sheet: SheetId,
        /// Relationship ID referenced by the workbook.
        id: String,
    },
    /// A plain formula inside the area of an array formula: Excel drops it and shows the array's
    /// result in that cell, and so does the load (the cell is a member of the array).
    FormulaInsideArray {
        /// Sheet containing the invalid cell.
        sheet: SheetId,
        /// Row of the affected cell.
        row: u32,
        /// Column of the affected cell.
        column: u32,
    },
    /// Excel removed a rejected stored formula, keeping a cached scalar or leaving a blank.
    RejectedFormulaValue {
        /// Cell holding the rejected formula.
        at: CellKey,
        /// Rule that rejected the formula or its value.
        rule: String,
    },
    /// A later sheet repeats an earlier sheet's `sheetId` (`id`): Excel keeps both sheets and gives
    /// the later one a new id (`now`), the next above the highest the workbook part declares.
    DuplicateSheetId {
        /// Worksheet assigned a replacement ID.
        sheet: SheetId,
        /// ID declared by the worksheet.
        id: u32,
        /// Replacement ID assigned during load.
        now: u32,
    },
}

/// A loaded workbook: the model root of its sheets, their cells and its skin layout at the
/// document's first revision, each sheet's records beside it, and the package they were read
/// from.
#[derive(Clone, Debug)]
pub struct LoadedWorkbook {
    package: Arc<Package>,
    model: Arc<ModelRoot>,
    workbook_part: String,
    sheets: Arc<[LoadedSheet]>,
    text_connections: Arc<[data_model::TextConnection]>,
    pivot_caches: Arc<pivot::PivotCaches>,
    cell_formats: u32,
    styles: Arc<StyleTable>,
    theme_colors: Arc<[String]>,
    theme_line_widths: Arc<[i64]>,
    theme_formats: Arc<calc_doc_model::ThemeFormats>,
    theme_fonts: Arc<[String; 2]>,
    date_system: DateSystem,
    compatibility_version: u32,
    calc_mode: CalcMode,
    calc_id: Option<u32>,
    calc_on_save: bool,
    full_precision: bool,
    /// `workbookPr showObjects`: what the workbook shows of its drawing objects.
    display_objects: DisplayObjects,
    /// The sheet `<workbookView activeTab>` names (dc-uar).
    active_sheet: Option<SheetId>,
    defined_names_not_loaded: usize,
    defined_names_outside_model: usize,
    manifest: ManifestState,
    layout_warnings: Vec<LayoutWarning>,
    repairs: Vec<LoadRepair>,
    /// The workbook-scoped defined names no layout save removes.
    fixed_names: Vec<String>,
    answers: Arc<Answers>,
}

/// What was read from the file's worksheet parts for one command, for the next: a long list takes seconds to read.
#[derive(Debug, Default)]
struct Answers {
    sortable: Answer<bool>,
    places: Answer<Option<places::SheetPlaces>>,
    /// Whether the part has any hyperlink, read or not.
    linked: Answer<bool>,
}

#[derive(Debug, Default)]
struct Answer<T>(std::sync::Mutex<BTreeMap<SheetId, T>>);

impl<T: Clone> Answer<T> {
    fn of(&self, sheet: SheetId, read: impl FnOnce() -> T) -> T {
        let held = self.0.lock().ok().and_then(|held| held.get(&sheet).cloned());
        held.unwrap_or_else(|| {
            let answer = read();
            if let Ok(mut held) = self.0.lock() {
                held.insert(sheet, answer.clone());
            }
            answer
        })
    }
}

/// Whether `sheet` has formulas that only its part holds.
pub(crate) fn has_unread_formulas(model: &ModelRoot, sheet: SheetId) -> bool {
    model.definitions().unloaded_cells().any(|(at, why)| {
        at.sheet() == sheet
            && matches!(why, calc_doc_model::UnloadedCell::RejectedFormula { .. } | calc_doc_model::UnloadedCell::MacroSheet)
    })
}

impl LoadedWorkbook {
    /// Resolve saved worksheet QueryTables to their supported local text connections.
    /// External bytes are read by the host only when a refresh is requested.
    pub fn text_query_tables(&self) -> Result<Vec<TextQueryTable>, String> {
        let expected = self
            .model
            .definitions()
            .data_model()
            .map_or(0, |model| model.other_connections.len());
        if self.text_connections.len() != expected {
            return Err("Refresh All includes an unsupported external connection".into());
        }
        data_model::text_query_tables(&self.package, &self.sheets, &self.text_connections)
    }

    /// The cells of the saved calculation chain (`xl/calcChain.xml`), in the order the file lists
    /// them (dc-y2o.1); empty when the package has no chain or it cannot be read. An entry's `i`
    /// is the `sheetId` of its sheet and, when left out, the previous entry's (the first entry's
    /// being the first sheet's); an entry of a sheet this load does not have is skipped.
    pub fn calc_chain(&self) -> Vec<CellKey> {
        const CALC_CHAIN: &str =
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain";
        let Ok(Some(part)) = workbook_part_of(&self.package, &self.workbook_part, CALC_CHAIN) else {
            return Vec::new();
        };
        let Ok(xml) = self.package.read_xml(&part) else {
            return Vec::new();
        };
        let mut reader = xml.reader();
        let mut chain = Vec::new();
        let mut current = self.model.sheets().first().map(|s| s.key().get());
        while let Ok(Some(event)) = reader.next_event() {
            let XmlEvent::Start(e) = event else { continue };
            if !e.name.is(MAIN_NAMESPACE, "c") {
                continue;
            }
            if let Some(key) = e.attribute("i").and_then(|text| text.parse::<u32>().ok()) {
                current = Some(key);
            }
            let Some((row, column)) = e.attribute("r").and_then(address::cell) else {
                continue;
            };
            let Some(sheet) = self.model.sheets().iter().find(|s| Some(s.key().get()) == current) else {
                continue;
            };
            if let Ok(at) = CellKey::new(sheet.id(), row, column) {
                chain.push(at);
            }
        }
        chain
    }

    /// Check whether the requested persisted pivot state is supported.
    pub fn check_pivot_state(
        &self,
        state: &calc_doc_model::pivot::PivotState,
    ) -> Result<(), crate::SaveRefusal> {
        crate::save::pivot::check(
            &self.package,
            self.model.definitions().pivots(),
            state,
            &self.workbook_part,
            &self.sheets,
        )
    }

    /// Borrow the workbook's parsed pivot cache metadata.
    pub fn pivot_caches(&self) -> &pivot::PivotCaches {
        &self.pivot_caches
    }
    /// Inspect at most 100,000 saved records and 1,000,000 items, never calculated results.
    pub fn pivot_records(
        &self,
        id: u32,
        max_records: usize,
    ) -> Result<pivot::PivotRecords, pivot::PivotIssue> {
        let cache = self
            .pivot_caches
            .caches
            .get(&id)
            .ok_or_else(|| pivot::PivotIssue {
                part: self.workbook_part.clone(),
                detail: format!("Pivot cache {id} was not read"),
                owner: "dc-8wp",
            })?;
        pivot::read_records(&self.package, cache, max_records)
    }

    /// Preflight the same print-element writer used by Save. `chart_sheet` says that a sheet without a part is one.
    pub fn check_page_setup(
        &self,
        sheet: SheetId,
        chart_sheet: bool,
        old: &calc_doc_model::PageSetup,
        new: &calc_doc_model::PageSetup,
    ) -> Result<(), crate::SaveRefusal> {
        let name = match self.sheet(sheet) {
            Some(sheet) => sheet.part().name(),
            None if chart_sheet => "/chartsheets/new-chart-sheet.xml",
            None => "new-worksheet.xml",
        };
        if self
            .sheets
            .iter()
            .any(|s| s.id() != sheet && s.part().name() == name)
        {
            return Err(crate::SaveRefusal::SharedSheetPart { part: name.into() });
        }
        let xml = crate::save::sheets::read_sheet(&self.package, name)?;
        crate::save::header_pictures::check(name, &new.pictures)?;
        crate::save::page_setup::rewrite(&xml, old, new).map(|_| ())
    }

    /// Preflight the retained chart writer used by authored Save.
    pub fn check_chart_properties(
        &self,
        sheet: SheetId,
        chart: &calc_doc_model::Chart,
    ) -> Result<(), crate::SaveRefusal> {
        if let Some(original) = self
            .model
            .definitions()
            .charts(sheet)
            .iter()
            .find(|old| old.part == chart.part)
        {
            crate::save::chart::check_inside(&chart.part, &original.shapes, &chart.shapes)?;
            if crate::save::chart::content_changed(original, chart) {
                crate::save::chart::source(&self.package, &self.model, original, chart)?;
            }
            if original.anchor != chart.anchor || original.name != chart.name || original.hidden != chart.hidden {
                let source = self.sheet_or_new(sheet, false);
                crate::save::chart::check_frames(&self.package, &self.model, &source, &[(original, chart)], &[], &[], &[])?;
            }
            Ok(())
        } else {
            crate::save::chart::render_new(chart).map(|_| ())
        }
    }

    /// Validate the complete chart set through the same fresh-frame writer as Save.
    pub fn check_chart_set(
        &self,
        sheet: SheetId,
        charts: &[calc_doc_model::Chart],
    ) -> Result<(), crate::SaveRefusal> {
        self.check_chart_set_on(sheet, charts, false)
    }

    /// [`Self::check_chart_set`] for a sheet that may be a chart sheet a session made (`chart_sheet`), which has no
    /// loaded part: the saver writes it from the model (dc-oxh8w.23).
    pub fn check_chart_set_on(
        &self,
        sheet: SheetId,
        charts: &[calc_doc_model::Chart],
        chart_sheet: bool,
    ) -> Result<(), crate::SaveRefusal> {
        let fail = |detail: &str| crate::SaveRefusal::ChartNotModelled {
            part: "charts".into(),
            detail: detail.into(),
            owner: "dc-zjsg",
        };
        let original = self.model.definitions().charts(sheet);
        // A chart the file holds on another sheet and `charts` holds now was moved here (`Chart.Location`,
        // dc-oxh8w.48): its frame is written over its part. One of `original` that `charts` no longer holds went.
        let elsewhere = |part: &str| {
            self.model
                .definitions()
                .all_charts()
                .any(|(other, held)| other != sheet && held.iter().any(|c| c.part == part))
        };
        let in_original = |part: &str| original.iter().any(|o| o.part == part);
        let kept: Vec<&calc_doc_model::Chart> = charts.iter().filter(|c| in_original(&c.part)).collect();
        let left: Vec<&calc_doc_model::Chart> =
            original.iter().filter(|o| !charts.iter().any(|c| c.part == o.part)).collect();
        let stays: Vec<&calc_doc_model::Chart> = original.iter().filter(|o| !left.iter().any(|l| l.part == o.part)).collect();
        if kept.len() != stays.len() || kept.iter().zip(&stays).any(|(a, b)| a.part != b.part) {
            return Err(fail(
                "Removing or reordering imported chart frames is not modelled",
            ));
        }
        let moved_in: Vec<calc_doc_model::Chart> =
            charts.iter().filter(|c| !in_original(&c.part) && elsewhere(&c.part)).cloned().collect();
        let new: Vec<calc_doc_model::Chart> =
            charts.iter().filter(|c| !in_original(&c.part) && !elsewhere(&c.part)).cloned().collect();
        let removed: Vec<String> = left.iter().map(|c| c.part.clone()).collect();
        let mut anchor_edits = Vec::new();
        for (old, new) in stays.iter().copied().zip(kept.iter().copied()).filter(|(old, new)| old != new) {
            crate::save::chart::check_inside(&new.part, &old.shapes, &new.shapes)?;
            if crate::save::chart::content_changed(old, new) {
                crate::save::chart::source(&self.package, &self.model, old, new)?;
            }
            if old.anchor != new.anchor || old.name != new.name || old.hidden != new.hidden {
                anchor_edits.push((old, new));
            }
        }
        for chart in &moved_in {
            let was = self
                .model
                .definitions()
                .all_charts()
                .flat_map(|(_, held)| held)
                .find(|c| c.part == chart.part);
            if let Some(was) = was
                && crate::save::chart::content_changed(was, chart)
            {
                crate::save::chart::source(&self.package, &self.model, was, chart)?;
            }
        }
        let new = &new[..];
        if !anchor_edits.is_empty() || !new.is_empty() || !moved_in.is_empty() || !removed.is_empty() {
            let source = self.sheet_or_new(sheet, chart_sheet);
            crate::save::chart::check_frames(&self.package, &self.model, &source, &anchor_edits, new, &moved_in, &removed)?;
        }
        Ok(())
    }

    /// Validate the complete drawing-object set through the same writers as Save (dc-zjsg.1, dc-zjsg.4): the file's
    /// own objects as stored, moved, resized or deleted, then the new ones.
    pub fn check_shape_set(
        &self,
        sheet: SheetId,
        shapes: &[calc_doc_model::Shape],
    ) -> Result<(), crate::SaveRefusal> {
        let original = self.model.definitions().shapes(sheet);
        crate::save::chart::check_shapes(&self.package, &self.model, &self.sheet_or_new(sheet, false), original, shapes)
    }

    /// The part that holds the drawing objects of a sheet of the file.
    pub fn drawing_part(&self, sheet: SheetId) -> Option<String> {
        let links = self.package.relationships_of(Some(self.sheet(sheet)?.part().name()))?;
        links.items().iter().find(|link| link.kind.ends_with("/drawing"))?.resolved.clone()
    }

    /// The loaded sheet, or for one a session made, which has no loaded part, the empty part the saver starts from
    /// (dc-oxh8w.23, dc-e0v7r.1).
    fn sheet_or_new(&self, sheet: SheetId, chart_sheet: bool) -> std::borrow::Cow<'_, LoadedSheet> {
        self.sheet(sheet).map_or_else(
            || {
                let folder = if chart_sheet { "chartsheets" } else { "worksheets" };
                std::borrow::Cow::Owned(LoadedSheet::empty(sheet, "dnaCheck".into(), format!("xl/{folder}/dnaCheck.xml")))
            },
            std::borrow::Cow::Borrowed,
        )
    }

    /// Preflight the hyperlink and relationship rewrite used when saving a worksheet.
    pub fn check_sorted_links(
        &self,
        model: &ModelRoot,
        sheet: SheetId,
        links: &[calc_doc_model::ReviewLink],
    ) -> Result<(), crate::SaveRefusal> {
        if let Some(source) = self.sheet(sheet) {
            if links.is_empty() && source.review().links.is_empty() && !self.answers.linked.of(sheet, || {
                self.package.read_xml(source.part().name()).map_or(true, |xml| {
                    std::str::from_utf8(xml.bytes()).map_or(true, |text| text.contains("hyperlink"))
                })
            }) {
                return Ok(());
            }
            let xml = self.package.read_xml(source.part().name()).map_err(|e| {
                crate::SaveRefusal::InvalidPart {
                    part: source.part().name().into(),
                    detail: e.to_string(),
                }
            })?;
            return crate::save::review::check_links(
                &self.package, &xml, &source.review().links, links,
            );
        }
        if links.is_empty() {
            return Ok(());
        }
        let sheets = crate::save::sheets::expanded(
            &self.package, &self.workbook_part, &self.sheets, model,
        );
        let source = sheets
            .iter()
            .find(|entry| entry.id() == sheet && !crate::save::sheets::is_chart_sheet_part(entry.part().name()))
            .ok_or_else(|| crate::SaveRefusal::InvalidPart {
                part: "worksheet".into(),
                detail: "Hyperlinks require an editable worksheet (dc-971p)".into(),
            })?;
        let xml = crate::save::sheets::read_sheet(&self.package, source.part().name())?;
        crate::save::review::check_links(&self.package, &xml, &[], links)
    }
    /// Adopt a validated package extension into the existing authored lineage.
    pub fn adopt_template_lineage(
        &mut self,
        previous: &ModelRoot,
    ) -> Result<(), calc_doc_model::ApplyError> {
        self.model = previous.with_imported_worksheets(&self.model)?;
        self.answers = Arc::default();
        Ok(())
    }
    /// Whether the review drawing is shared.
    pub fn review_drawing_shared(&self, sheet: SheetId) -> bool {
        let Some(sheet) = self.sheet(sheet) else {
            return false;
        };
        let target = header_pictures::sheet_drawing(&self.package, sheet.part().name()).map(|(_, part)| part);
        target.as_ref().is_some_and(|target| {
            self.sheets()
                .iter()
                .filter(|s| {
                    self.package
                        .relationships_of(Some(s.part().name()))
                        .is_some_and(|r| {
                            r.items().iter().any(|r| {
                                r.kind.ends_with("/vmlDrawing")
                                    && r.resolved.as_ref() == Some(target)
                            })
                        })
                })
                .count()
                > 1
        })
    }
    /// Read threaded comment authors by person ID.
    pub fn review_people(&self) -> std::collections::BTreeMap<String, String> {
        review::persons(&self.package)
    }
    /// Whether the source package contains the named part.
    /// Whether only a password opens the file.
    pub fn has_password(&self) -> bool {
        self.package.encryption().is_some_and(|how| !how.is_default())
    }

    pub fn has_part(&self, name: &str) -> bool {
        self.package.part(name).is_some()
    }

    /// The workbook's RibbonX definition, if the package has an internal ribbon relationship.
    pub fn ribbon(&self) -> Result<Option<crate::RibbonDocument>, String> {
        crate::ribbon::of_package(&self.package)
    }
    /// Find an unused part name respecting the supplied reservations.
    pub fn available_part_name(&self, stem: &str, extension: &str, reserved: &[String]) -> String {
        crate::save::available_part_name(
            &self.package,
            &self.workbook_part,
            stem,
            extension,
            reserved,
        )
    }
    /// Find the sheet's note or threaded comment part.
    pub fn review_part(&self, sheet: SheetId, threaded: bool) -> Option<String> {
        let sheet = self.sheet(sheet)?;
        let suffix = if threaded {
            "/threadedComment"
        } else {
            "/comments"
        };
        self.package
            .relationships_of(Some(sheet.part().name()))?
            .items()
            .iter()
            .find(|r| r.kind.ends_with(suffix) && r.mode == crate::opc::TargetMode::Internal)?
            .resolved
            .clone()
    }

    /// What on `sheet` names one of the sheets `names` and would keep the old name when that sheet is renamed or
    /// removed, in words for "... names this sheet"; `None` when nothing does (dc-1nbp.17). Cells, tables, rules,
    /// notes and chart series follow the edit and are no part of the answer.
    pub fn unread_sheet_reference(&self, sheet: SheetId, names: &[String]) -> Option<&'static str> {
        let unread_formulas = has_unread_formulas(&self.model, sheet);
        let definitions = self.model.definitions();
        let rules = definitions.conditional_rules(sheet).iter()
            .filter(|source| crate::conditional_rule(source).is_ok_and(|rule| !rule.has_unheld_extension()))
            .flat_map(|source| source.formulas.iter().chain(&source.threshold_formulas));
        let checks = definitions.validations(sheet).iter().flat_map(|rule| rule.formula1.iter().chain(&rule.formula2));
        let followed = rules.chain(checks).map(|formula| formula.trim().to_owned()).collect();
        sheet_names::on_sheet(&self.package, self.sheet(sheet)?, unread_formulas, &followed, self.all_controls_read(sheet), names)
    }

    /// [`Self::unread_sheet_reference`] for a move of cells: without the links, which keep the address they were given,
    /// and the extension list, whose references [`Self::extension_references`] has.
    pub fn unread_cell_reference(&self, sheet: SheetId, names: &[String]) -> Option<&'static str> {
        let unread_formulas = has_unread_formulas(&self.model, sheet);
        sheet_names::to_cells(&self.package, self.sheet(sheet)?, unread_formulas, names)
    }

    /// [`Self::unread_sheet_reference`] for what belongs to no sheet: the workbook part and the parts it relates to.
    pub fn unread_workbook_sheet_reference(&self, names: &[String]) -> Option<&'static str> {
        sheet_names::in_workbook(&self.package, &self.workbook_part, names)
    }

    /// Whether a timeline, or a slicer that is not read, filters the PivotTable `name`. Neither the model nor the save
    /// follows one whose PivotTable goes.
    pub fn unread_pivot_filter(&self, name: &str) -> bool {
        slicers::unread_filter(&self.package, name)
    }

    /// Whether every control of `sheet`, a Forms or an ActiveX one, was read.
    fn all_controls_read(&self, sheet: SheetId) -> bool {
        let Some(part) = self.sheet(sheet).map(|sheet| sheet.part().name()) else { return false };
        let count = |kind: &str| {
            let links = self.package.relationships_of(Some(part)).into_iter().flat_map(|rels| rels.items());
            links.filter(|rel| rel.kind.rsplit('/').next() == Some(kind)).count()
        };
        let active = self.worksheet_active_x_controls(sheet).iter().filter(|control| control.data.is_some() && control.anchor.is_some()).count();
        count("ctrlProp") == self.model().definitions().controls(sheet).len() && count("control") == active
    }

    /// What the worksheet part of `sheet` holds that no model record carries, in words for "it has ...", so a
    /// copy made from the model can refuse instead of leaving it out. `None` when there is no such content.
    pub fn sheet_content_outside_model(&self, sheet: SheetId) -> Option<&'static str> {
        const UNREAD: &str = "content that could not be read";
        const OBJECTS: &str = "embedded objects or controls";
        let part = self.sheet(sheet)?.part().name();
        let links = || self.package.relationships_of(Some(part)).into_iter().flat_map(|rels| rels.items());
        // Controls that were all read go with the sheet: buttons and the like, and ActiveX controls with their pictures.
        let active = self.worksheet_active_x_controls(sheet).iter().filter(|control| control.data.is_some() && control.anchor.is_some()).count();
        if !self.all_controls_read(sheet) {
            return Some(OBJECTS);
        }
        for rel in links() {
            match rel.kind.rsplit('/').next().unwrap_or("") {
                "ctrlProp" | "control" => {}
                "image" if active > 0 => {}
                // The records behind these are modelled, or are a printer's own settings.
                "comments" | "threadedComment" | "vmlDrawing" | "hyperlink" | "drawing" | "table"
                | "printerSettings" | "customProperty" => {}
                "image" => return Some("a background picture"),
                "slicer" | "timeline" => return Some("slicers or timelines"),
                "pivotTable" => return Some("PivotTables"),
                "queryTable" => return Some("query tables"),
                _ => return Some(OBJECTS),
            }
        }
        let Ok(xml) = self.package.read_xml(part) else {
            return Some(UNREAD);
        };
        let mut reader = xml.reader();
        loop {
            match reader.next_event() {
                Ok(Some(crate::xml::XmlEvent::Start(e))) => match e.name.local.as_str() {
                    "oleObjects" => return Some(OBJECTS),
                    "picture" => return Some("a background picture"),
                    "customSheetViews" => return Some("custom views"),
                    // Without attributes and sources it says what a sheet without one has.
                    "dataConsolidate" if e.attributes.is_empty() => {}
                    "dataConsolidate" | "dataRefs" => return Some("data consolidation settings"),
                    "webPublishItems" => return Some("web publishing settings"),
                    _ => {}
                },
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(_) => return Some(UNREAD),
            }
        }
    }

    /// Whether the cells of `sheet` can be shifted, its imported table parts being plain ones. The caller checks whether
    /// the shift meets a table and, with `pivots_checked`, every pivot table and cache (dc-8wp.16); the pivot parts are
    /// not changed.
    pub fn cell_shift_metadata_supported(&self, sheet: SheetId, pivots_checked: bool) -> bool {
        self.cell_position_metadata_supported(sheet, pivots_checked)
    }

    /// Whether the table parts of `sheet` hold only what a move of the tables' cells takes along.
    pub fn table_position_metadata_supported(&self, sheet: SheetId) -> bool {
        self.sheet(sheet).is_none_or(|sheet| {
            tables::position_metadata_supported(&self.package, sheet.part().name(), sheet.id(), self.model().definitions().tables())
        })
    }

    /// Every formula in the extension lists of the worksheets. `None` where one can't be read.
    pub fn extension_references(&self) -> Option<Vec<String>> {
        places::extension_references(&self.package, self.sheets.iter().map(|sheet| sheet.part().name()))
    }

    /// Every formula of the file's chart parts, those the model doesn't hold among them. `None` where a part can't be
    /// read.
    pub fn chart_references(&self) -> Option<Vec<String>> {
        places::chart_references(&self.package)
    }

    /// The objects and extension settings that stand on cells of `sheet`, by the cells of the file. `None` where one
    /// can't be read.
    pub fn sheet_places(&self, sheet: SheetId) -> Option<places::SheetPlaces> {
        self.answers.places.of(sheet, || {
            self.sheet(sheet).map_or(Some(Default::default()), |loaded| places::read(&self.package, loaded.part().name()))
        })
    }

    fn cell_position_metadata_supported(
        &self,
        sheet: SheetId,
        pivots_checked: bool,
    ) -> bool {
        let Some(sheet) = self.sheet(sheet) else {
            return true;
        };
        let tables_supported =
            tables::position_metadata_supported(&self.package, sheet.part().name(), sheet.id(), self.model().definitions().tables());
        if self
            .package
            .relationships_of(Some(sheet.part().name()))
            .is_some_and(|rels| {
                rels.items().iter().any(|r| {
                    !(tables_supported && r.kind == tables::TABLE)
                        && !(pivots_checked && r.kind.ends_with("/pivotTable"))
                        && !["printerSettings", "image", "customProperty", "hyperlink"]
                            .iter()
                            .any(|kind| r.kind.ends_with(&format!("/{kind}")))
                })
            })
        {
            return false;
        }
        let Ok(xml) = self.package.read_xml(sheet.part().name()) else {
            return false;
        };
        let mut reader = xml.reader();
        loop {
            match reader.next_event() {
                Ok(Some(crate::xml::XmlEvent::Start(e)))
                    if matches!(
                        e.name.local.as_str(),
                        "drawing"
                            | "oleObjects"
                            | "autoFilter"
                            | "sortState"
                            | "extLst"
                            | "protectedRanges"
                            | "ignoredErrors"
                            | "scenarios"
                            | "dataConsolidate"
                            | "customSheetViews"
                            | "cellWatches"
                            | "controls"
                            | "smartTags"
                            | "webPublishItems"
                            | "rowBreaks"
                            | "colBreaks"
                            | "hyperlinks"
                            | "legacyDrawing"
                    ) =>
                {
                    return false;
                }
                Ok(None) => return true,
                Err(_) => return false,
                _ => {}
            }
        }
    }

    /// Source text records follow the canonical row permutation. Unknown cell attributes,
    /// formula storage and positional objects still refuse before mutation.
    ///
    /// `notes` is whether notes move. [`Self::sheet_places`] has what stands on cells and stays.
    pub fn cell_sort_metadata_supported(&self, sheet: SheetId, notes: bool) -> bool {
        if notes && self.check_sorted_note_shapes(sheet, self.model().definitions().review_notes(sheet)).is_err() {
            return false;
        }
        self.answers.sortable.of(sheet, || self.cells_can_be_sorted(sheet))
    }

    fn cells_can_be_sorted(&self, sheet: SheetId) -> bool {
        let Some(sheet) = self.sheet(sheet) else {
            return true;
        };
        if !tables::position_metadata_supported(&self.package, sheet.part().name(), sheet.id(), self.model().definitions().tables()) {
            return false;
        }
        let mut parts = vec![(sheet.part().name().to_owned(), false)];
        if let Some(rels) = self.package.relationships_of(Some(&self.workbook_part)) {
            for rel in rels
                .items()
                .iter()
                .filter(|r| r.kind.ends_with("/sharedStrings"))
            {
                let Some(part) = rel.resolved.as_ref() else {
                    return false;
                };
                parts.push((part.clone(), true));
            }
        }
        let mut metadata = None;
        for (part, strings) in parts {
            let Ok(xml) = self.package.read_xml(&part) else {
                return false;
            };
            // The event reader intentionally skips comments and processing instructions.
            // Replacing cell inputs would discard these original source records.
            let Ok(source) = std::str::from_utf8(xml.bytes()) else {
                return false;
            };
            let mut source = source.trim_start_matches('\u{feff}').trim_start();
            if source.starts_with("<?xml")
                && source
                    .as_bytes()
                    .get(5)
                    .is_some_and(u8::is_ascii_whitespace)
            {
                let Some((_, rest)) = source.split_once("?>") else {
                    return false;
                };
                source = rest;
            }
            if source.contains("<!--") || source.contains("<?") {
                return false;
            }
            let mut reader = xml.reader();
            let mut parents: Vec<String> = Vec::new();
            let mut active = None;
            let mut array = None;
            let mut value_metadata_held = false;
            loop {
                match reader.next_event() {
                    Ok(Some(crate::xml::XmlEvent::Start(e))) => {
                        if e.name.is(MAIN_NAMESPACE, if strings { "si" } else { "c" }) {
                            active = Some(parents.len());
                            // Only the owner accepted by the sheet loader can account for
                            // array storage. A cm on an ordinary cell is still opaque.
                            if !strings {
                                let at = e.attribute("r")
                                    .and_then(address::cell)
                                    .and_then(|(row, col)| CellKey::new(sheet.id(), row, col).ok());
                                array = at.and_then(|at| self.model().definitions().array(at));
                                value_metadata_held = match (at, e.attribute("vm")) {
                                    (Some(at), Some(vm)) => {
                                        if metadata.is_none() {
                                            let Ok(read) = metadata::read(&self.package, &self.workbook_part) else {
                                                return false;
                                            };
                                            metadata = Some(read);
                                        }
                                        let value = vm.trim().parse::<u32>().ok()
                                            .zip(metadata.as_ref())
                                            .map(|(vm, metadata)| metadata.value(vm));
                                        // What the model holds as the cell's error, or as the
                                        // result of its formula. The save writes it anew.
                                        match value {
                                            Some(metadata::ValueMeta::Error(_)) => true,
                                            Some(metadata::ValueMeta::Image(_)) => matches!(
                                                self.model().cell(at),
                                                Some(calc_doc_model::CellInput::Formula(_))
                                            ),
                                            _ => false,
                                        }
                                    }
                                    _ => false,
                                };
                            }
                        }
                        if active.is_some() {
                            let local = e.name.local.as_str();
                            let parent = parents.last().map(String::as_str);
                            let allowed = e.name.namespace.as_deref() == Some(MAIN_NAMESPACE)
                                && match local {
                                    "c" if !strings => e.attributes.iter().all(|a| {
                                        a.name.namespace.is_none()
                                            && (matches!(a.name.local.as_str(), "r" | "s" | "t")
                                                || (a.name.local.as_str() == "vm" && value_metadata_held)
                                                || (a.name.local.as_str() == "cm"
                                                    && array.is_some_and(|owner| matches!(
                                                        owner.kind(), calc_doc_model::ArrayKind::Dynamic { .. }
                                                    )))
                                                || (a.name.local.as_str() == "ph"
                                                    && matches!(
                                                        e.attribute("t"),
                                                        Some("s" | "inlineStr")
                                                    )))
                                    }),
                                    "si" if strings => e.attributes.is_empty(),
                                    "v" | "is" => {
                                        parent == Some("c")
                                            && e.attributes.iter().all(|a| a.name.is("http://www.w3.org/XML/1998/namespace", "space"))
                                    }
                                    "t" => {
                                        matches!(parent, Some("si" | "is" | "r" | "rPh"))
                                            && e.attributes.iter().all(|a| {
                                                a.name.is(
                                                    "http://www.w3.org/XML/1998/namespace",
                                                    "space",
                                                )
                                            })
                                    }
                                    "r" => {
                                        matches!(parent, Some("si" | "is"))
                                            && e.attributes.is_empty()
                                    }
                                    "rPr" => parent == Some("r") && e.attributes.is_empty(),
                                    "rPh" => {
                                        matches!(parent, Some("si" | "is"))
                                            && e.attributes.iter().all(|a| {
                                                a.name.namespace.is_none()
                                                    && matches!(a.name.local.as_str(), "sb" | "eb")
                                            })
                                    }
                                    "phoneticPr" => {
                                        matches!(parent, Some("si" | "is"))
                                            && e.attributes.iter().all(|a| {
                                                a.name.namespace.is_none()
                                                    && matches!(
                                                        a.name.local.as_str(),
                                                        "fontId" | "type" | "alignment"
                                                    )
                                            })
                                    }
                                    "rFont" | "charset" | "family" | "b" | "i" | "strike"
                                    | "outline" | "shadow" | "condense" | "extend" | "color"
                                    | "sz" | "u" | "vertAlign" | "scheme" => {
                                        parent == Some("rPr") && e.attributes.iter().all(|a| {
                                            a.name.namespace.is_none() && if local == "color" {
                                                matches!(a.name.local.as_str(), "auto" | "indexed" | "rgb" | "theme" | "tint")
                                            } else {
                                                a.name.local.as_str() == "val"
                                            }
                                        })
                                    },
                                    // The host checks complete owners and spill movement before
                                    // sorting. Only admit the exact array extent that loaded.
                                    "f" if e.attribute("t") == Some("array") => {
                                        parent == Some("c")
                                            && e.attributes.iter().all(|a| {
                                                a.name.namespace.is_none()
                                                    && matches!(a.name.local.as_str(), "t" | "ref" | "ca" | "aca")
                                            })
                                            && array.is_some_and(|owner| {
                                                let first = owner.anchor();
                                                let last = owner.area().last();
                                                e.attribute("ref").and_then(address::area)
                                                    == Some((first.row(), first.column(), last.row(), last.column()))
                                            })
                                    }
                                    // Shared formulas materialise each member before relocation.
                                    "f" => {
                                        parent == Some("c")
                                            && e.attributes.iter().all(|a| {
                                                a.name.is("http://www.w3.org/XML/1998/namespace", "space") || a.name.namespace.is_none()
                                                    && match (
                                                        e.attribute("t"),
                                                        a.name.local.as_str(),
                                                    ) {
                                                        (Some("shared"), "t") => true,
                                                        (Some("shared"), "si") => {
                                                            a.value.parse::<u32>().is_ok()
                                                        }
                                                        (Some("shared"), "ref") => {
                                                            address::area(&a.value).is_some()
                                                        }
                                                        (Some("normal"), "t") => true,
                                                        // Every calculation takes the cell again. The
                                                        // save says so afresh for each cell.
                                                        (_, "ca") => true,
                                                        _ => false,
                                                    }
                                            })
                                    }
                                    _ => false,
                                };
                            if !allowed {
                                return false;
                            }
                        }
                        parents.push(e.name.local.as_str().to_owned());
                    }
                    Ok(Some(crate::xml::XmlEvent::End(_))) => {
                        parents.pop();
                        if active == Some(parents.len()) {
                            active = None;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => return false,
                    _ => {}
                }
            }
        }
        true
    }

    /// Package reference families that worksheet rename/removal cannot yet rewrite.
    pub fn sheet_reference_metadata_supported(&self) -> bool {
        self.workbook_reference_metadata_supported(false)
    }

    /// [`Self::sheet_reference_metadata_supported`] for an edit whose caller has checked every pivot table and cache
    /// itself (a cell shift beside them, dc-8wp.16): the workbook's pivot cache list does not refuse it.
    pub fn sheet_reference_metadata_supported_beside_pivots(&self) -> bool {
        self.workbook_reference_metadata_supported(true)
    }

    fn workbook_reference_metadata_supported(&self, pivots_checked: bool) -> bool {
        let Ok(xml) = self.package.read_xml(&self.workbook_part) else {
            return false;
        };
        let mut reader = xml.reader();
        let mut extension_depth = 0usize;
        loop {
            match reader.next_event() {
                Ok(Some(crate::xml::XmlEvent::Start(e))) => {
                    if e.name.local == "pivotCaches" && !pivots_checked {
                        return false;
                    }
                    if e.name.local == "extLst" {
                        extension_depth = 1;
                        continue;
                    }
                    if extension_depth > 0 {
                        extension_depth += 1;
                        let known = match e.name.local.as_str() {
                            "ext" => e.name.namespace.as_deref() == Some(MAIN_NAMESPACE),
                            "workbookPr" => {
                                e.name.namespace.as_deref()
                                    == Some(
                                        "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main",
                                    )
                                    && e.attributes
                                        .iter()
                                        .all(|a| a.name.local == "chartTrackingRefBase")
                            }
                            "calcFeatures" | "feature" => {
                                e.name.namespace.as_deref()
                                    == Some(
                                        "http://schemas.microsoft.com/office/spreadsheetml/2018/calcfeatures",
                                    )
                            }
                            "version" => {
                                e.name.namespace.as_deref()
                                    == Some(
                                        "http://schemas.microsoft.com/office/spreadsheetml/2024/workbookCompatibilityVersion",
                                    )
                            }
                            _ => false,
                        };
                        if !known {
                            return false;
                        }
                    }
                }
                Ok(Some(crate::xml::XmlEvent::End(_))) if extension_depth > 0 => {
                    extension_depth -= 1
                }
                Ok(None) => return true,
                Err(_) => return false,
                _ => {}
            }
        }
    }

    /// The workbook's `workbookProtection`, read without changing the package; `None` when it has none. One that
    /// cannot be read protects the structure under a password nobody can give.
    pub fn book_protection(&self) -> Option<crate::BookProtection> {
        let unreadable = || crate::BookProtection {
            structure: true,
            windows: false,
            password: crate::PasswordHash { hash: "?".into(), ..Default::default() },
        };
        let Ok(xml) = self.package.read_xml(&self.workbook_part) else {
            return Some(unreadable());
        };
        let mut reader = xml.reader();
        while let Ok(Some(event)) = reader.next_event() {
            if let crate::xml::XmlEvent::Start(e) = event
                && e.name.is(MAIN_NAMESPACE, "workbookProtection")
            {
                let on = |name: &str| matches!(e.attribute(name), Some("1" | "true"));
                let text = |name: &str| e.attribute(name).unwrap_or_default().to_owned();
                return Some(crate::BookProtection {
                    structure: on("lockStructure"),
                    windows: on("lockWindows"),
                    password: crate::PasswordHash {
                        algorithm: text("workbookAlgorithmName"),
                        hash: text("workbookHashValue"),
                        salt: text("workbookSaltValue"),
                        spin_count: e.attribute("workbookSpinCount").and_then(|v| v.parse().ok()).unwrap_or(0),
                        legacy: text("workbookPassword"),
                    },
                });
            }
        }
        None
    }

    /// An attribute of an element of the workbook part, such as `fileSharing`, as the file has it.
    pub fn workbook_attribute(&self, element: &str, attribute: &str) -> Option<String> {
        let xml = self.package.read_xml(&self.workbook_part).ok()?;
        let mut reader = xml.reader();
        while let Ok(Some(event)) = reader.next_event() {
            if let crate::xml::XmlEvent::Start(own) = event && own.name.is(MAIN_NAMESPACE, element) {
                return own.attribute(attribute).map(str::to_owned);
            }
        }
        None
    }

    /// Whether the file protects the workbook's structure.
    pub fn structure_protected(&self) -> bool {
        self.book_protection().is_some_and(|protection| protection.structure)
    }

    /// Borrow the loaded authored workbook model.
    pub fn model(&self) -> &Arc<ModelRoot> {
        &self.model
    }

    /// The file kind declared by the workbook part, independent of its file name.
    pub fn spreadsheet_format(&self) -> crate::SpreadsheetFormat {
        crate::SpreadsheetFormat::from_content_type(
            self.package
                .part(&self.workbook_part)
                .and_then(|p| p.content_type())
                .unwrap_or(""),
        )
        .expect("load checked the workbook content type")
    }

    /// The workbook part the package's relationships name.
    pub fn workbook_part(&self) -> &str {
        &self.workbook_part
    }

    /// The workbook's VBA project part, as an opaque blob for CalcVBA to read (`calc-vba`):
    /// nothing is decoded, compiled or executed. Normal workbook loading and saving preserve
    /// the part without calling this.
    pub fn vba_project(
        &self,
        policy: &crate::VbaReadPolicy,
    ) -> Result<Option<crate::VbaProjectPart>, crate::VbaReadError> {
        crate::vba::read(&self.package, &self.workbook_part, policy)
    }

    /// The name of the part that holds the VBA project.
    pub fn vba_project_part(&self) -> Result<Option<&str>, crate::VbaReadError> {
        crate::vba::part_name(&self.package, &self.workbook_part)
    }

    /// Presence only; disabled-macro callers do not decode or compile the project.
    pub fn has_vba_project(&self) -> bool {
        crate::vba::has_project(&self.package, &self.workbook_part)
    }

    /// The worksheet's saved ActiveX controls.
    pub fn worksheet_active_x_controls(&self, id: SheetId) -> Vec<SheetActiveXControl> {
        self.sheets.iter().find(|sheet| sheet.id() == id && sheet.preserved.is_none())
            .map_or_else(Vec::new, |sheet| drawing::active_x_controls(&self.package, sheet.part().name()))
    }

    /// Explicit project activation uses the persisted document code names, never
    /// the sheet tab names or a guessed `ThisWorkbook`/`Sheet1` convention.
    pub fn vba_document_names(
        &self,
    ) -> Result<Vec<(String, Option<SheetId>)>, crate::VbaReadError> {
        let mut names = Vec::new();
        if let Some(name) = self.code_name_in(&self.workbook_part, "workbookPr")? {
            names.push((name, None));
        }
        for sheet in self.sheets.iter() {
            // Read only the preserved parts the loader skipped, such as chart sheets.
            // Reopening every sheet part added 10–23 seconds on 44–48 MB workbooks (dc-pun36).
            let name = match &sheet.code_name {
                Some(name) => name.clone(),
                None => self.code_name_in(sheet.part().name(), "sheetPr")?,
            };
            names.extend(name.map(|name| (name, Some(sheet.id()))));
        }
        Ok(names)
    }

    /// The `codeName` of `part`'s first `element` child of its document element, when that comes
    /// before `sheetData` or `sheets`.
    fn code_name_in(&self, part: &str, element: &str) -> Result<Option<String>, crate::VbaReadError> {
        let xml = self
            .package
            .read_xml(part)
            .map_err(crate::VbaReadError::Part)?;
        let mut reader = xml.reader();
        let mut depth = 0u32;
        while let Some(event) = reader
            .next_event()
            .map_err(|e| crate::VbaReadError::CodeName(e.to_string()))?
        {
            match event {
                crate::xml::XmlEvent::Start(e) => {
                    depth += 1;
                    if depth == 2 && e.name.is(MAIN_NAMESPACE, element) {
                        return Ok(e.attribute("codeName").map(str::to_owned));
                    }
                    if depth == 2
                        && (e.name.is(MAIN_NAMESPACE, "sheetData")
                            || e.name.is(MAIN_NAMESPACE, "sheets"))
                    {
                        return Ok(None);
                    }
                    if depth == 2 {
                        reader
                            .skip_element()
                            .map_err(|e| crate::VbaReadError::CodeName(e.to_string()))?;
                        depth -= 1;
                    }
                }
                crate::xml::XmlEvent::End(_) => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
        }
        Ok(None)
    }

    /// Each sheet's records, in workbook order, as the model's sheets are.
    pub fn sheets(&self) -> &[LoadedSheet] {
        &self.sheets
    }

    /// The sheets' records, shared (dc-uar: a host's snapshot of the workbook facts holds them).
    pub fn shared_sheets(&self) -> Arc<[LoadedSheet]> {
        Arc::clone(&self.sheets)
    }

    /// Find a loaded worksheet by stable sheet identity.
    pub fn sheet(&self, id: SheetId) -> Option<&LoadedSheet> {
        self.sheets.iter().find(|sheet| sheet.id == id)
    }

    /// The number of cell formats (`<xf>` elements of `<cellXfs>`) the styles part holds; 0
    /// without a styles part.
    pub fn cell_formats(&self) -> u32 {
        self.cell_formats
    }

    /// The style table the styles part declares; empty without a styles part. A cell's style
    /// index ([`LoadedSheet::style`]) names one of its cell formats.
    pub fn styles(&self) -> &Arc<StyleTable> {
        &self.styles
    }

    /// The theme part's twelve colours as `RRGGBB`, in its colour scheme's order (dk1, lt1, dk2,
    /// lt2, accent1 to accent6, hlink, folHlink); empty without a theme part (dc-6yw).
    pub fn theme_colors(&self) -> &[String] {
        &self.theme_colors
    }

    /// The widths in EMU of the theme's line styles (`a:lnStyleLst`), what a shape's `a:lnRef idx`
    /// 1, 2 and 3 draw with; empty without a theme part (dc-zjsg.2).
    pub fn theme_line_widths(&self) -> &[i64] {
        &self.theme_line_widths
    }

    /// The fills and shadows of the theme's format scheme, which the style of a shape names by number.
    pub fn theme_formats(&self) -> &calc_doc_model::ThemeFormats {
        &self.theme_formats
    }

    /// The theme's Latin typefaces for headings and for text; empty where the theme part gives none (dc-to9xy).
    pub fn theme_fonts(&self) -> &[String; 2] {
        &self.theme_fonts
    }

    /// The date system the workbook part names.
    pub fn date_system(&self) -> DateSystem {
        self.date_system
    }

    /// The workbook's explicit CompatibilityVersion, or 1 when the file predates that setting.
    /// A present version element without setVersion is unknown (0), not an inferred version.
    pub fn compatibility_version(&self) -> u32 {
        self.compatibility_version
    }

    /// The calculation mode the workbook part's `calcPr` names.
    pub fn calc_mode(&self) -> CalcMode {
        self.calc_mode
    }

    /// The version of the calculation engine that calculated the saved values (`calcPr`'s `calcId`), when the
    /// file says it.
    pub fn calc_id(&self) -> Option<u32> {
        self.calc_id
    }

    /// The workbook's CalculateBeforeSave: its `calcPr`'s `calcOnSave`, true where the file does
    /// not say (dc-1nbp.14). Which setting Excel applies across several open workbooks is
    /// experiment E13 of the pro-10 programme; this is the one the file carries.
    pub fn calc_on_save(&self) -> bool {
        self.calc_on_save
    }

    /// The workbook's `calcPr` `fullPrecision`: false is Excel's "Set precision as displayed",
    /// `Workbook.PrecisionAsDisplayed` true. True where the file does not say (CT_CalcPr).
    pub fn full_precision(&self) -> bool {
        self.full_precision
    }

    /// The workbook's `workbookPr showObjects` (`Workbook.DisplayDrawingObjects`); all where the file does not say.
    pub fn display_objects(&self) -> DisplayObjects {
        self.display_objects
    }

    /// The active sheet: the one the first `<workbookView>`'s `activeTab` names (the first sheet
    /// when it names none), `None` when it names no sheet of the workbook (dc-uar).
    pub fn active_sheet(&self) -> Option<SheetId> {
        self.active_sheet
    }

    /// The number of defined names (`definedName` elements) the workbook part holds that are not
    /// a block's locator: every one but the locators that became a block's anchor, so all of them
    /// for a workbook whose DNA view manifest is absent or was not read. Each of these is in the
    /// model's definitions ([`calc_doc_model::Definitions::names`]) unless its `localSheetId`
    /// names no sheet.
    pub fn defined_names_not_loaded(&self) -> usize {
        self.defined_names_not_loaded
    }

    /// The number of defined names the workbook part holds that are no block's locator and that
    /// the model does not hold: those whose `localSheetId` names no sheet. Every other name is in
    /// the model's definitions, where a sheet rename or removal rewrites it.
    pub fn defined_names_outside_model(&self) -> usize {
        self.defined_names_outside_model
    }

    /// The DNA view manifest's item part, whether or not it was read; `None` when the package
    /// holds none. Of several, the first, which [`LoadedWorkbook::layout_warnings`] reports.
    pub fn manifest_part(&self) -> Option<&str> {
        match &self.manifest {
            ManifestState::Absent => None,
            ManifestState::Read { part } | ManifestState::Unread { part } => Some(part),
        }
    }

    /// The custom XML items of the package whose document element is in `namespace`: each item
    /// part's name and its bytes, in the order the package's relationships list them. An
    /// application reads its own settings from such an item ([`crate::CustomXmlItem`]).
    pub fn custom_xml(
        &self,
        namespace: &str,
    ) -> Result<Vec<(String, Vec<u8>)>, crate::PartReadError> {
        crate::custom_xml::parts_in(&self.package, namespace)
            .into_iter()
            .map(|part| self.package.read_part(&part).map(|bytes| (part, bytes)))
            .collect()
    }

    /// The custom properties of the sheet, each a name and a text (`Worksheet.CustomProperties`).
    pub fn sheet_custom_properties(&self, sheet: SheetId) -> Result<Vec<(String, String)>, crate::PartReadError> {
        self.sheet(sheet).map_or_else(|| Ok(Vec::new()), |own| crate::book_settings::custom_properties(&self.package, own.part().name()))
    }

    /// The workbook's connections and query tables (`Workbook.Connections`, `Worksheet.QueryTables`).
    pub fn queries(&self) -> Result<crate::Queries, crate::PartReadError> {
        crate::queries::held(&self.package, &self.workbook_part, &self.sheets)
    }

    /// The workbook's custom views (`Workbook.CustomViews`).
    pub fn custom_views(&self) -> Result<Vec<crate::CustomView>, crate::PartReadError> {
        crate::custom_views::held(&self.package, &self.workbook_part, &self.sheets)
    }

    /// The workbook's custom XML items as `Workbook.CustomXMLParts` lists them, without DNA Calc's own.
    pub fn custom_xml_parts(&self) -> Result<Vec<crate::CustomXmlPart>, crate::PartReadError> {
        Ok(crate::custom_xml::held_parts(&self.package)?.into_iter().map(|held| held.part).collect())
    }

    /// Why the model's layout lacks what the package holds: a manifest that was not read, or a
    /// block whose locator did not resolve. Empty when the layout is all the package holds.
    pub fn layout_warnings(&self) -> &[LayoutWarning] {
        &self.layout_warnings
    }

    /// The defects Excel would have repaired on opening the file, which the load repaired the
    /// way Excel does ([`LoadRepair`]). Empty for a file Excel opens without a prompt.
    pub fn repairs(&self) -> &[LoadRepair] {
        &self.repairs
    }

    /// The refusals a save makes of a sheet's part, judged at edit time (dc-1nbp.12): a row or
    /// column insert or delete of a workbook with a macro sheet (its references cannot be moved)
    /// or with a sheet without a part (its references are not read), and a cell, array or page-setup edit of a macro sheet or of a preserved sheet.
    /// The same refusals, with the same parts, as `author::plan` returns; an edit that leaves the
    /// refused sheets alone is `Ok`.
    fn check_sheet_save(&self, operations: &[WorkbookOp]) -> Result<(), SaveRefusal> {
        let own_sheet = |sheet: SheetId| -> Result<(), SaveRefusal> {
            let Some(sheet) = self.sheet(sheet) else {
                return Ok(());
            };
            if sheet.is_macro_sheet() {
                return Err(SaveRefusal::MacroSheetChanged {
                    part: sheet.part().name().to_owned(),
                });
            }
            if let Some(kind) = sheet.preserved_kind() {
                return Err(SaveRefusal::PreservedSheetChanged {
                    part: sheet.part().name().to_owned(),
                    kind,
                });
            }
            Ok(())
        };
        for operation in operations {
            match operation {
                WorkbookOp::EditAxis(edit) => {
                    if let Some(sheet) = self.sheet(edit.sheet())
                        && let Some(refusal) = crate::save::structural::axis_edit_refusal(
                            &self.package,
                            sheet.part().name(),
                            edit.axis(),
                        )
                    {
                        return Err(refusal);
                    }
                    if let Some(sheet) = self.sheets.iter().find(|sheet| sheet.is_macro_sheet()) {
                        return Err(SaveRefusal::MacroSheetChanged {
                            part: sheet.part().name().to_owned(),
                        });
                    }
                    if let Some(sheet) = self.sheets.iter().find(|sheet| {
                        sheet.preserved_kind().is_some() && !crate::save::structural::follows_other_sheets(sheet)
                    }) {
                        return Err(SaveRefusal::PreservedSheetChanged {
                            part: sheet.part().name().to_owned(),
                            kind: sheet.preserved_kind().unwrap_or_default(),
                        });
                    }
                }
                WorkbookOp::SetCell { at, .. } => own_sheet(at.sheet())?,
                WorkbookOp::Clear { area } => own_sheet(area.sheet())?,
                WorkbookOp::SetArray { array, .. } => own_sheet(array.area().sheet())?,
                WorkbookOp::SetDataTable(table) => own_sheet(table.area().sheet())?,
                // A chart sheet's part takes what it prints with.
                WorkbookOp::SetPageSetup { sheet, .. } => {
                    if self.sheet(*sheet).is_none_or(|sheet| sheet.preserved_kind() != Some("chart sheet")) {
                        own_sheet(*sheet)?;
                    }
                }
                WorkbookOp::SetFormat { at, .. } => own_sheet(at.sheet())?,
                WorkbookOp::SetAxisFormat(edit) => own_sheet(edit.sheet())?,
                WorkbookOp::SetScenarios { sheet, .. } => own_sheet(*sheet)?,
                WorkbookOp::SetTabColor { sheet, .. } => {
                    if let Some(sheet) = self.sheet(*sheet) {
                        crate::save::tab_color::check(sheet)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether a save of this workbook can write the skin layout edits among `operations`,
    /// judged before they are applied, so a caller can refuse a layout edit before it joins cell
    /// edits in one revision: the refusal [`crate::prepare_save`] gives a revision that holds them.
    /// [`SaveRefusal::LayoutNotWritable`] when `operations` hold a layout edit and the package's
    /// DNA view manifest was not read ([`LoadedWorkbook::layout_warnings`]), and
    /// [`SaveRefusal::LocatorNameTaken`] when a block they create would get the locator name of a
    /// workbook-scoped defined name that a save keeps (every one but the hidden locators of the
    /// loaded blocks). `Ok` for operations without a layout edit.
    ///
    /// The judgement is of each edit, not of the revision: edits that leave the layout as loaded
    /// (a block created and removed again) are judged as edits, though a save of that revision
    /// writes no layout. [`crate::prepare_save`] judges the revision and stays the last check; it
    /// also refuses for reasons this does not judge, such as a workbook part it cannot rewrite.
    pub fn check_layout_save(&self, operations: &[WorkbookOp]) -> Result<(), SaveRefusal> {
        self.check_sheet_save(operations)?;
        let mut edits = operations
            .iter()
            .filter_map(|operation| match operation {
                WorkbookOp::EditSkinLayout(edit) => Some(edit),
                _ => None,
            })
            .peekable();
        if edits.peek().is_none() {
            return Ok(());
        }
        if let ManifestState::Unread { part } = &self.manifest {
            return Err(SaveRefusal::LayoutNotWritable { part: part.clone() });
        }
        for edit in edits {
            if let SkinLayoutEdit::CreateBlock { block, .. } = edit {
                let name = LocatorName::for_block(*block);
                if self.fixed_names.iter().any(|fixed| name.is(fixed)) {
                    let part = self
                        .package
                        .part(&self.workbook_part)
                        .map_or(self.workbook_part.as_str(), |part| part.name());
                    return Err(SaveRefusal::LocatorNameTaken {
                        part: part.to_owned(),
                        name: name.as_str().to_owned(),
                    });
                }
            }
        }
        Ok(())
    }

    /// An immutable view of the document at `model`, a revision of this workbook's model, which a
    /// save is prepared from. The caller keeps `model`; a save reads it and never changes it.
    /// [`crate::prepare_save`] writes the cells in which `model` differs from the loaded revision
    /// and refuses a model that is not of the lineage of the model this load made
    /// ([`calc_doc_model::ModelRoot::same_lineage`]), such as one another load made.
    pub fn snapshot(&self, model: &Arc<ModelRoot>) -> DocumentSnapshot {
        DocumentSnapshot::edited(
            Arc::clone(&self.package),
            self.workbook_part.clone(),
            Arc::clone(&self.sheets),
            self.manifest.clone(),
            Arc::clone(&self.model),
            Arc::clone(model),
            None,
            Arc::default(),
            self.repairs.clone(),
        )
    }

    /// [`LoadedWorkbook::snapshot`] with the values a caller calculated for `model`'s formula
    /// cells, which a save of a revision that differs from the loaded one writes as their cached
    /// values (`<v>`, with `t` for a text, a logical or an error). A newer error (#SPILL!, #CALC!
    /// and the others but #BUSY!) is written as Excel writes it: `t="e"`, the `#VALUE!` fallback
    /// as `<v>`, and value metadata (`vm`) naming an `_error` rich value with its `errorType`. A
    /// formula cell without a value here (one the caller refused), and one whose value is #BUSY!,
    /// is written without a cached value. Excel calculates an ordinary formula without one when
    /// it opens the package, but not an array formula, so such a save sets `fullCalcOnLoad` when
    /// it writes an array formula without a value, and when the workbook holds a data table,
    /// whose cached results it keeps (tests/fixtures/d1/excel-open.json). Fresh values that differ
    /// from the loaded caches are written even when the authored revision is unchanged.
    /// [`crate::prepare_save`] refuses a value for a cell that holds no formula
    /// ([`SaveRefusal::ValueWithoutFormula`]).
    pub fn snapshot_with_values(
        &self,
        model: &Arc<ModelRoot>,
        values: BTreeMap<CellKey, calc_doc_model::CachedValue>,
    ) -> DocumentSnapshot {
        self.snapshot_with_results(model, values, BTreeMap::new())
    }

    /// [`LoadedWorkbook::snapshot_with_values`] with the area each array formula's result fills,
    /// by anchor (`spills`): the anchor alone for a result that fills nothing beside it (a single
    /// value, or #SPILL!), the spill range of a dynamic array's result, or a legacy array's fixed
    /// area. An array formula's anchor is written with that area as its `ref`, and `values` may
    /// then hold a value for each cell of the area beside the anchor, which is written as Excel
    /// writes a spilled cell: the value alone, no formula. The spill of an anchor the save does
    /// not write as an array formula (a formula Excel saved as an ordinary one) is not written:
    /// its anchor is left without a cached value, for Excel to calculate on open, and its cells
    /// beside the anchor are not written.
    pub fn snapshot_with_results(
        &self,
        model: &Arc<ModelRoot>,
        values: BTreeMap<CellKey, calc_doc_model::CachedValue>,
        spills: BTreeMap<CellKey, calc_doc_model::value::GridArea>,
    ) -> DocumentSnapshot {
        DocumentSnapshot::edited(
            Arc::clone(&self.package),
            self.workbook_part.clone(),
            Arc::clone(&self.sheets),
            self.manifest.clone(),
            Arc::clone(&self.model),
            Arc::clone(model),
            Some(Arc::new(values)),
            Arc::new(spills),
            self.repairs.clone(),
        )
    }
}

/// A pull over one part's XML events that turns refusals into [`LoadError`]s naming the part.
pub(crate) struct Events<'a> {
    reader: XmlReader<'a>,
    part: &'a str,
}

#[cfg(test)]
thread_local! {
    static COUNTED_READERS: std::cell::Cell<Option<(&'static str, usize)>> =
        const { std::cell::Cell::new(None) };
}

impl<'a> Events<'a> {
    pub(crate) fn new(xml: &'a XmlPart) -> Self {
        #[cfg(test)]
        COUNTED_READERS.with(|readers| {
            if let Some((part, count)) = readers.get()
                && part == xml.name()
            {
                readers.set(Some((part, count + 1)));
            }
        });
        Events {
            reader: xml.reader(),
            part: xml.name(),
        }
    }

    pub(crate) fn part(&self) -> &'a str {
        self.part
    }

    pub(crate) fn invalid(&self, detail: &'static str) -> LoadError {
        LoadError::InvalidPart {
            part: self.part.to_owned(),
            detail,
        }
    }

    pub(crate) fn next(&mut self) -> Result<Option<XmlEvent>, LoadError> {
        self.reader.next_event().map_err(|error| LoadError::Xml {
            part: self.part.to_owned(),
            error,
        })
    }

    /// Reads the document element, refused with `detail` unless it is `local` in `namespace`.
    pub(crate) fn root(
        &mut self,
        namespace: &str,
        local: &str,
        detail: &'static str,
    ) -> Result<XmlElement, LoadError> {
        match self.next()? {
            Some(XmlEvent::Start(root)) if root.name.is(namespace, local) => Ok(root),
            _ => Err(self.invalid(detail)),
        }
    }

    /// Reads past the end of the element whose start tag was just read.
    pub(crate) fn skip(&mut self) -> Result<(), LoadError> {
        self.reader
            .skip_element()
            .map(|_| ())
            .map_err(|error| LoadError::Xml {
                part: self.part.to_owned(),
                error,
            })
    }

    /// The text of the element whose start tag was just read, which holds no element.
    pub(crate) fn text(&mut self) -> Result<String, LoadError> {
        let mut text = String::new();
        loop {
            match self.next()? {
                // The first run of text is taken as it is (dc-dxm), without copying it.
                Some(XmlEvent::Text(more)) if text.is_empty() => text = more,
                Some(XmlEvent::Text(more)) => text.push_str(&more),
                Some(XmlEvent::End(_)) => return Ok(text),
                Some(XmlEvent::Start(_)) => {
                    return Err(self.invalid("an element inside an element that holds text"));
                }
                None => return Err(self.invalid("the part ends inside an element")),
            }
        }
    }

    /// Checks that nothing follows the document element.
    pub(crate) fn end(&mut self) -> Result<(), LoadError> {
        match self.next()? {
            None => Ok(()),
            Some(_) => Err(self.invalid("content after the document element")),
        }
    }
}

pub(crate) fn read_xml(package: &Package, part: &str) -> Result<XmlPart, LoadError> {
    package.read_xml(part).map_err(|error| match error {
        PartReadError::NotAPart { name } => LoadError::MissingPart { part: name },
        error => LoadError::Part {
            part: part.to_owned(),
            error,
        },
    })
}

/// The value of the attribute `local` in the relationships namespace (`r:id`).
pub(crate) fn relationship_attribute<'e>(element: &'e XmlElement, local: &str) -> Option<&'e str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.is(RELATIONSHIP_ATTRIBUTES, local))
        .map(|attribute| attribute.value.as_str())
}

/// One `<sheet>` of the workbook part, before its cells are read.
struct DeclaredSheet {
    name: SheetName,
    key: SheetKey,
    visibility: SheetVisibility,
    relationship: String,
    part: String,
    /// An Excel 4.0 macro sheet rather than a worksheet.
    macro_sheet: bool,
    /// A chart sheet or a dialog sheet.
    preserved: Option<&'static str>,
    /// A sheet whose `r:id` leads to no part (dc-hc85 follow-up): read as an empty sheet.
    no_part: Option<NoPart>,
    /// The `sheetId` this sheet repeated, which Excel repairs by giving the later sheet the next
    /// id above every id the workbook part declares; `key` then holds that new id.
    repeated_key: Option<u32>,
}

/// Why a declared sheet has no part.
enum NoPart {
    /// `r:id=""`, which Excel itself writes for a sheet that is a VBA module (687 sheets of the
    /// Enron corpus) and opens without a prompt.
    EmptyId,
    /// An `r:id` that names no relationship of the workbook part; Excel repairs it to an empty sheet.
    Missing(String),
}

/// The kind a sheet without a part is preserved as: it is carried as nothing, so an edit of it is refused.
const PARTLESS_SHEET: &str = "sheet without a part";

/// The type of the workbook part's relationship `id` and the part it targets.
fn target(package: &Package, workbook: &str, id: &str) -> Result<(String, String), LoadError> {
    let invalid = |detail| LoadError::InvalidPart {
        part: workbook.to_owned(),
        detail,
    };
    let relationship = package
        .relationships_of(Some(workbook))
        .and_then(|relationships| relationships.items().iter().find(|item| item.id == id))
        .ok_or(invalid(
            "a sheet's r:id names no relationship of the workbook part",
        ))?;
    if relationship.mode == TargetMode::External {
        return Err(invalid(
            "a sheet's relationship targets a resource outside the package",
        ));
    }
    let part = relationship
        .resolved
        .clone()
        .ok_or(LoadError::MissingPart {
            part: relationship.target.clone(),
        })?;
    Ok((relationship.kind.clone(), part))
}

/// What is read from the workbook part.
struct WorkbookPart {
    /// The sheets it declares, in workbook order.
    sheets: Vec<DeclaredSheet>,
    date_system: DateSystem,
    compatibility_version: u32,
    calc_mode: CalcMode,
    calc_id: Option<u32>,
    calc_on_save: bool,
    full_precision: bool,
    display_objects: DisplayObjects,
    /// The first `workbookView`'s `activeTab`, 0 when it states none.
    active_tab: usize,
    /// `calcPr`'s `iterate`, `iterateCount` and `iterateDelta`.
    iteration: IterationSettings,
    /// Its `definedName` elements, in order.
    defined_names: Vec<DefinedName>,
    /// The relationship IDs of its `externalReference` elements, in order (dc-ylr).
    external_references: Vec<String>,
}

pub(crate) fn external_link_parts(package: &Package, workbook: &str) -> Result<Vec<Option<String>>, LoadError> {
    let parts = read_workbook(package, workbook)?.external_references;
    let relationships = package.relationships_of(Some(workbook));
    Ok(parts.into_iter().map(|id| {
        external::link_part(relationships?, &id).map(str::to_owned)
    }).collect())
}

/// The text of the `definedName` element whose start tag was just read, with its `_xHHHH_`
/// escapes decoded; the text of an element inside it, which the schema does not give it, is not
/// part of it.
fn defined_name_text(events: &mut Events<'_>) -> Result<String, LoadError> {
    let mut text = String::new();
    loop {
        match events.next()? {
            Some(XmlEvent::Text(more)) => text.push_str(&more),
            Some(XmlEvent::Start(_)) => events.skip()?,
            Some(XmlEvent::End(_)) => return Ok(String::from_utf16_lossy(&strings::decode(&text))),
            None => return Err(events.invalid("the part ends inside definedName")),
        }
    }
}

/// Reads the workbook part: its sheets, its date system and its defined names.
fn read_workbook(package: &Package, workbook: &str) -> Result<WorkbookPart, LoadError> {
    let xml = read_xml(package, workbook)?;
    let mut events = Events::new(&xml);
    events.root(
        MAIN_NAMESPACE,
        "workbook",
        "the document element is not a SpreadsheetML workbook",
    )?;
    let mut declared = Vec::new();
    let mut names: BTreeSet<Vec<u16>> = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut date_system = None;
    let mut compatibility_version = None;
    let mut calc_mode = CalcMode::Automatic;
    let mut calc_id = None;
    let mut calc_on_save = true;
    let mut full_precision = true;
    let mut display_objects = DisplayObjects::All;
    let mut active_tab: Option<usize> = None;
    let mut iteration = IterationSettings::EXCEL_DEFAULT;
    let mut defined_names = Vec::new();
    let mut external_references = Vec::new();
    loop {
        let element = match events.next()? {
            Some(XmlEvent::Start(element)) => element,
            Some(XmlEvent::Text(text)) if text.trim().is_empty() => continue,
            Some(XmlEvent::Text(_)) => return Err(events.invalid("workbook holds text")),
            Some(XmlEvent::End(_)) => break,
            None => return Err(events.invalid("the part ends inside workbook")),
        };
        if element.name.is(MAIN_NAMESPACE, "workbookPr") {
            events.skip()?;
            if date_system.is_some() {
                return Err(events.invalid("a workbook with two workbookPr elements"));
            }
            display_objects = element
                .attribute("showObjects")
                .and_then(DisplayObjects::from_xml)
                .unwrap_or(DisplayObjects::All);
            // An xsd:boolean, whose lexical forms are 0, 1, false and true.
            date_system = Some(match element.attribute("date1904") {
                None | Some("0" | "false") => DateSystem::Date1900,
                Some("1" | "true") => DateSystem::Date1904,
                Some(_) => {
                    return Err(events.invalid("a workbookPr whose date1904 is not a boolean"));
                }
            });
            continue;
        }
        if element.name.is(MAIN_NAMESPACE, "extLst") {
            // MS-XLSX 2.6.259 / 5.42: the qualified version element carries unsigned setVersion.
            // The extension URI is retained in P01/saved-caches.json (cold-app-01.xlsm).
            // Read only the workbook extension's direct child; unrelated vendor XML stays opaque.
            let mut depth = 1usize;
            let mut compatibility_extension = false;
            while depth > 0 {
                match events.next()? {
                    Some(XmlEvent::Start(child)) => {
                        depth += 1;
                        if depth == 2 {
                            compatibility_extension = child.name.is(MAIN_NAMESPACE, "ext")
                                && child.attribute("uri").is_some_and(|uri|
                                    uri.eq_ignore_ascii_case("{D14903EA-33C4-47F7-8F05-3474C54BE107}"));
                        } else if depth == 3 && compatibility_extension && child.name.is(
                            "http://schemas.microsoft.com/office/spreadsheetml/2024/workbookCompatibilityVersion",
                            "version",
                        ) {
                            if compatibility_version.is_some() {
                                return Err(events.invalid("two workbook compatibility versions"));
                            }
                            compatibility_version = Some(match child.attribute("setVersion") {
                                None => 0,
                                Some(value) => value.trim().parse::<u32>().map_err(|_|
                                    events.invalid("setVersion is not an unsigned integer"))?,
                            });
                        }
                    }
                    Some(XmlEvent::End(_)) => depth -= 1,
                    Some(XmlEvent::Text(_)) => {}
                    None => return Err(events.invalid("the part ends inside workbook extensions")),
                }
            }
            continue;
        }
        if element.name.is(MAIN_NAMESPACE, "bookViews") {
            loop {
                match events.next()? {
                    Some(XmlEvent::Start(view)) if view.name.is(MAIN_NAMESPACE, "workbookView") => {
                        if active_tab.is_none() {
                            active_tab = Some(
                                view.attribute("activeTab")
                                    .and_then(|text| text.trim().parse::<usize>().ok())
                                    .unwrap_or(0),
                            );
                        }
                        events.skip()?;
                    }
                    Some(XmlEvent::Start(_)) => events.skip()?,
                    Some(XmlEvent::Text(_)) => {}
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside bookViews")),
                }
            }
            continue;
        }
        if element.name.is(MAIN_NAMESPACE, "calcPr") {
            events.skip()?;
            calc_mode = match element.attribute("calcMode").map(str::trim) {
                None | Some("auto") => CalcMode::Automatic,
                Some("autoNoTable") => CalcMode::AutomaticExceptTables,
                Some("manual") => CalcMode::Manual,
                Some(_) => return Err(events.invalid("a calcPr whose calcMode is not a mode")),
            };
            // One that is no number says nothing about the results, so it doesn't stop the load.
            calc_id = element.attribute("calcId").and_then(|id| id.trim().parse().ok());
            // `calcOnSave` is Excel's CalculateBeforeSave; true where the file does not say (CT_CalcPr).
            calc_on_save = match element.attribute("calcOnSave").map(str::trim) {
                None | Some("1" | "true") => true,
                Some("0" | "false") => false,
                Some(_) => return Err(events.invalid("a calcPr whose calcOnSave is not a boolean")),
            };
            // `fullPrecision` false is Excel's "Set precision as displayed" (PrecisionAsDisplayed).
            full_precision = match element.attribute("fullPrecision").map(str::trim) {
                None | Some("1" | "true") => true,
                Some("0" | "false") => false,
                Some(_) => return Err(events.invalid("a calcPr whose fullPrecision is not a boolean")),
            };
            // L3 (dc-m3u): the iterative-calculation settings, Excel's defaults where absent.
            let defaults = IterationSettings::EXCEL_DEFAULT;
            let enabled = match element.attribute("iterate").map(str::trim) {
                None | Some("0" | "false") => false,
                Some("1" | "true") => true,
                Some(_) => return Err(events.invalid("a calcPr whose iterate is not a boolean")),
            };
            let count = match element.attribute("iterateCount").map(str::trim) {
                None => defaults.max_iterations(),
                Some(text) => text.parse::<u32>().map_err(|_| {
                    events.invalid("a calcPr whose iterateCount is not an unsigned integer")
                })?,
            };
            let delta = match element.attribute("iterateDelta").map(str::trim) {
                None => defaults.max_change(),
                Some(text) => text
                    .parse::<f64>()
                    .ok()
                    .filter(|delta| delta.is_finite())
                    .ok_or_else(|| events.invalid("a calcPr whose iterateDelta is not a number"))?,
            };
            iteration = IterationSettings::new(enabled, count, delta);
            continue;
        }
        if element.name.is(MAIN_NAMESPACE, "definedNames") {
            loop {
                match events.next()? {
                    Some(XmlEvent::Start(name)) if name.name.is(MAIN_NAMESPACE, "definedName") => {
                        defined_names.push(DefinedName {
                            name: name.attribute("name").unwrap_or_default().to_owned(),
                            sheet_scoped: name.attribute("localSheetId").is_some(),
                            hidden: manifest::is_true(name.attribute("hidden")),
                            local_sheet: name
                                .attribute("localSheetId")
                                .and_then(|text| sheet::collapsed(text).parse().ok()),
                            comment: name.attribute("comment").map(str::to_owned),
                            function: manifest::is_true(name.attribute("function")),
                            vb_procedure: manifest::is_true(name.attribute("vbProcedure")),
                            xlm: manifest::is_true(name.attribute("xlm")),
                            text: defined_name_text(&mut events)?,
                        });
                    }
                    Some(XmlEvent::Start(_)) => {
                        return Err(
                            events.invalid("an element other than definedName in definedNames")
                        );
                    }
                    Some(XmlEvent::Text(text)) if text.trim().is_empty() => {}
                    Some(XmlEvent::Text(_)) => {
                        return Err(events.invalid("definedNames holds text"));
                    }
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside definedNames")),
                }
            }
            continue;
        }
        if element.name.is(MAIN_NAMESPACE, "externalReferences") {
            loop {
                match events.next()? {
                    Some(XmlEvent::Start(reference)) => {
                        if reference.name.is(MAIN_NAMESPACE, "externalReference") {
                            external_references.push(
                                relationship_attribute(&reference, "id")
                                    .unwrap_or_default()
                                    .to_owned(),
                            );
                        }
                        events.skip()?;
                    }
                    Some(XmlEvent::Text(_)) => {}
                    Some(XmlEvent::End(_)) => break,
                    None => return Err(events.invalid("the part ends inside externalReferences")),
                }
            }
            continue;
        }
        if !element.name.is(MAIN_NAMESPACE, "sheets") {
            events.skip()?;
            continue;
        }
        loop {
            let sheet = match events.next()? {
                Some(XmlEvent::Start(sheet)) if sheet.name.is(MAIN_NAMESPACE, "sheet") => sheet,
                Some(XmlEvent::Start(_)) => {
                    return Err(events.invalid("an element other than sheet in sheets"));
                }
                Some(XmlEvent::Text(text)) if text.trim().is_empty() => continue,
                Some(XmlEvent::Text(_)) => return Err(events.invalid("sheets holds text")),
                Some(XmlEvent::End(_)) => break,
                None => return Err(events.invalid("the part ends inside sheets")),
            };
            events.skip()?;
            let text = sheet
                .attribute("name")
                .ok_or(events.invalid("a sheet without a name"))?;
            let units = strings::decode(text);
            let name = SheetName::new(ExcelText::from_utf16_code_units(units.clone())).map_err(
                |error| LoadError::InvalidSheetName {
                    name: String::from_utf16_lossy(&units),
                    error,
                },
            )?;
            let folded: Vec<u16> = units
                .iter()
                .map(|&unit| match u8::try_from(unit) {
                    Ok(byte) => u16::from(byte.to_ascii_uppercase()),
                    Err(_) => unit,
                })
                .collect();
            if !names.insert(folded) {
                return Err(LoadError::DuplicateSheetName {
                    name: String::from_utf16_lossy(&units),
                });
            }
            let key: u32 = sheet
                .attribute("sheetId")
                .and_then(|text| text.parse().ok())
                .ok_or(events.invalid("a sheet without a sheetId that is a number"))?;
            // A repeated sheetId is a defect Excel repairs (below), not a refusal.
            let duplicate = !keys.insert(key);
            let visibility = match sheet.attribute("state") {
                None | Some("visible") => SheetVisibility::Visible,
                Some("hidden") => SheetVisibility::Hidden,
                Some("veryHidden") => SheetVisibility::VeryHidden,
                Some(_) => {
                    return Err(
                        events.invalid("a sheet state other than visible, hidden or veryHidden")
                    );
                }
            };
            let relationship = relationship_attribute(&sheet, "id")
                .ok_or(events.invalid("a sheet without an r:id"))?
                .to_owned();
            let no_part = if relationship.is_empty() {
                Some(NoPart::EmptyId)
            } else if package
                .relationships_of(Some(workbook))
                .is_none_or(|relationships| {
                    relationships
                        .items()
                        .iter()
                        .all(|item| item.id != relationship)
                })
            {
                Some(NoPart::Missing(relationship.clone()))
            } else {
                None
            };
            if no_part.is_some() {
                declared.push(DeclaredSheet {
                    name,
                    key: SheetKey::new(key),
                    visibility,
                    relationship,
                    part: String::new(),
                    macro_sheet: false,
                    preserved: Some(PARTLESS_SHEET),
                    no_part,
                    repeated_key: duplicate.then_some(key),
                });
                continue;
            }
            let (kind, part) = target(package, workbook, &relationship)?;
            let macro_sheet = kind == MACRO_SHEET || kind == INTERNATIONAL_MACRO_SHEET;
            let preserved = match kind.as_str() {
                CHART_SHEET => Some("chart sheet"),
                DIALOG_SHEET => Some(DIALOG_SHEET_KIND),
                _ => None,
            };
            if kind != WORKSHEET && !macro_sheet && preserved.is_none() {
                return Err(LoadError::UnsupportedSheet {
                    name: String::from_utf16_lossy(&units),
                    kind,
                });
            }
            declared.push(DeclaredSheet {
                name,
                key: SheetKey::new(key),
                visibility,
                relationship,
                part,
                macro_sheet,
                preserved,
                no_part: None,
                repeated_key: duplicate.then_some(key),
            });
        }
    }
    events.end()?;
    // Excel gives each later sheet that repeats a sheetId the next id above the highest in the
    // workbook part (measured: ids 1, 109, 109 keep 109 for the first and give 110; 1, 1, 5 give 6),
    // taking the sheets in order.
    let mut highest = declared.iter().map(|sheet| sheet.key.get()).max().unwrap_or(0);
    for sheet in declared.iter_mut().filter(|sheet| sheet.repeated_key.is_some()) {
        highest = highest.checked_add(1).ok_or(LoadError::DuplicateSheetKey {
            key: sheet.key.get(),
        })?;
        sheet.key = SheetKey::new(highest);
    }
    Ok(WorkbookPart {
        sheets: declared,
        date_system: date_system.unwrap_or(DateSystem::Date1900),
        compatibility_version: compatibility_version.unwrap_or(1),
        calc_mode,
        calc_id,
        calc_on_save,
        full_precision,
        display_objects,
        active_tab: active_tab.unwrap_or(0),
        iteration,
        defined_names,
        external_references,
    })
}

/// The single part the workbook part's relationships give of type `kind`, if any.
pub(crate) fn workbook_part_of(
    package: &Package,
    workbook: &str,
    kind: &str,
) -> Result<Option<String>, LoadError> {
    let invalid = |detail| LoadError::InvalidPart {
        part: workbook.to_owned(),
        detail,
    };
    let Some(relationships) = package.relationships_of(Some(workbook)) else {
        return Ok(None);
    };
    let mut found = relationships
        .items()
        .iter()
        .filter(|item| item.kind == kind);
    let Some(relationship) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() {
        return Err(invalid(
            "two relationships of one kind that a workbook has once",
        ));
    }
    if relationship.mode == TargetMode::External {
        return Err(invalid(
            "a shared strings or styles relationship targets a resource outside the package",
        ));
    }
    relationship
        .resolved
        .clone()
        .map(Some)
        .ok_or(LoadError::MissingPart {
            part: relationship.target.clone(),
        })
}

/// Loads the workbook of an opened package: its sheets, in workbook order, each with the ID
/// `sheet_ids` issues it, and their cells, into a model root at [`AuthoredRevision::INITIAL`].
/// Refused, with every ID it issued released, when a part it reads is missing, not acceptable XML
/// or not shaped as SpreadsheetML gives it (two `workbookPr` elements or a `date1904` that is not
/// a boolean included), a sheet is not a worksheet or has a name or `sheetId` that is refused, or
/// a cell is refused ([`LoadError`]).
pub fn load(
    document: &OpenedDocument,
    sheet_ids: &mut IdAllocator<SheetId>,
) -> Result<LoadedWorkbook, LoadError> {
    load_preserving_sheet_ids(document, sheet_ids, &Default::default())
}

/// Reload an extended package using the live identities of its existing worksheet keys.
/// Only newly issued worksheet IDs are released if loading fails.
pub fn load_preserving_sheet_ids(
    document: &OpenedDocument,
    sheet_ids: &mut IdAllocator<SheetId>,
    existing: &std::collections::BTreeMap<SheetKey, SheetId>,
) -> Result<LoadedWorkbook, LoadError> {
    let refused = match load_as_it_is(document, sheet_ids, existing) {
        Err(refused) => refused,
        loaded => return loaded,
    };
    // A workbook in a form that Excel reads as another one is loaded, and saved, as that one.
    match in_usual_form(document) {
        Some(document) => load_as_it_is(&document, sheet_ids, existing).map_err(|_| refused),
        None => Err(refused),
    }
}

/// The document [`crate::usual_form`] makes of a refused one.
fn in_usual_form(document: &OpenedDocument) -> Option<OpenedDocument> {
    let package = document.package();
    if document.legacy_source().is_some() || package.original_binary().is_some() {
        return None;
    }
    let relationships = package.relationships_of(None)?;
    let workbook = relationships.items().iter().find(|item| item.kind == OFFICE_DOCUMENT)?.resolved.as_deref()?;
    let bytes = crate::MemorySource::new(crate::usual_form::of(package, workbook).ok()??);
    let bytes = match package.source().name() {
        Some(name) => bytes.named(name),
        None => bytes,
    };
    let rewritten = Package::open(Arc::new(bytes), &crate::OpenPolicy::default()).ok()?;
    Some(OpenedDocument::of(rewritten.with_encryption(package.encryption().cloned())))
}

fn load_as_it_is(
    document: &OpenedDocument,
    sheet_ids: &mut IdAllocator<SheetId>,
    existing: &std::collections::BTreeMap<SheetKey, SheetId>,
) -> Result<LoadedWorkbook, LoadError> {
    let package = document.package();
    let workbook = {
        let detail = |detail| LoadError::Workbook { detail };
        let mut documents = package
            .relationships_of(None)
            .map(|relationships| relationships.items())
            .unwrap_or_default()
            .iter()
            .filter(|item| item.kind == OFFICE_DOCUMENT);
        let relationship = documents
            .next()
            .ok_or(detail("the package has no officeDocument relationship"))?;
        if documents.next().is_some() {
            return Err(detail("the package has two officeDocument relationships"));
        }
        if relationship.mode == TargetMode::External {
            return Err(detail(
                "the officeDocument relationship targets a resource outside the package",
            ));
        }
        relationship
            .resolved
            .clone()
            .ok_or(LoadError::MissingPart {
                part: relationship.target.clone(),
            })?
    };
    let content_type = package
        .part(&workbook)
        .ok_or(LoadError::MissingPart {
            part: workbook.clone(),
        })?
        .content_type();
    if content_type.and_then(crate::SpreadsheetFormat::from_content_type).is_none() {
        return Err(LoadError::NotASpreadsheet {
            part: workbook,
            content_type: content_type.map(str::to_owned),
        });
    }
    let macro_enabled =
        content_type.is_some_and(|content_type| content_type.contains("macroEnabled"));
    let WorkbookPart {
        sheets: declared,
        date_system,
        compatibility_version,
        calc_mode,
        calc_id,
        calc_on_save,
        full_precision,
        display_objects,
        active_tab,
        iteration,
        defined_names,
        external_references,
    } = read_workbook(package, &workbook)?;
    let mut external_books =
        external::read_external_books(package, &workbook, &external_references);
    let shared_strings = match workbook_part_of(package, &workbook, SHARED_STRINGS)? {
        Some(part) => strings::shared_strings(package, &part)?,
        None => Vec::new(),
    };
    let styles = match workbook_part_of(package, &workbook, STYLES)? {
        Some(part) => {
            // Bags that can't be read leave the cells their TRUE and FALSE, as in an Excel without checkboxes.
            let complements = workbook_part_of(package, &workbook, checkboxes::RELATIONSHIP)
                .ok()
                .flatten()
                .and_then(|part| checkboxes::read(package, &part).ok())
                .unwrap_or_default();
            styles::read_styles(package, &part, &complements)?
        }
        None => StyleTable::default(),
    };
    let cell_formats = u32::try_from(styles.cell_formats.len()).unwrap_or(u32::MAX);
    let theme_part = workbook_part_of(package, &workbook, THEME)?;
    let theme_formats = Arc::new(theme::read_formats(package, theme_part.as_deref()));
    let theme = match theme_part {
        Some(part) => theme::read_theme_parts(package, &part)?,
        None => theme::Theme::default(),
    };
    let metadata = metadata::read(package, &workbook)?;
    let (data_model, text_connections) = data_model::read(package, &workbook)?;

    let mut issued = Vec::with_capacity(declared.len());
    let release = |ids: &mut IdAllocator<SheetId>, issued: &[SheetId]| {
        for id in issued {
            ids.release(*id).expect("an ID this load issued is live");
        }
    };
    let mut newly_issued = Vec::new();
    for declared in &declared {
        if let Some(&id) = existing.get(&declared.key) {
            if !sheet_ids.is_live(id) || issued.contains(&id) {
                release(sheet_ids, &newly_issued);
                return Err(LoadError::Workbook {
                    detail: "a retained worksheet identity is unavailable or repeated",
                });
            }
            issued.push(id);
            continue;
        }
        match sheet_ids.issue() {
            Ok(id) => {
                issued.push(id);
                newly_issued.push(id);
            }
            Err(error) => {
                release(sheet_ids, &newly_issued);
                return Err(LoadError::SheetIds(error));
            }
        }
    }
    let context = sheet::Context {
        date1904: date_system == DateSystem::Date1904,
        shared_strings: &shared_strings,
        cell_formats,
        metadata: &metadata,
    };
    let mut sheet_inputs = Vec::with_capacity(declared.len());
    let mut sheets = Vec::with_capacity(declared.len());
    let (mut arrays, mut unloaded, mut tables) = (Vec::new(), Vec::new(), Vec::new());
    let mut auto_filters = Vec::new();
    let mut table_visibility = Vec::new();
    let mut conditional_sources = Vec::new();
    let mut scenarios = Vec::new();
    let mut watches = Vec::new();
    let mut data_tables = Vec::new();
    let mut data_table_cells = 0;
    let mut hidden_rows: Vec<(SheetId, u32, Option<(u32, u32, u32, u32)>)> = Vec::new();
    let mut repairs = Vec::new();
    // The cached chart points every sheet's charts take from (dc-pun36).
    let mut chart_points = chart::PointBudget::default();
    chart_points.older = properties::of_excel_2007(package);
    // Per loaded sheet, in `sheets` order: whether a text cell carries markup, and a value.
    let mut sheet_text_flags: Vec<(bool, bool)> = Vec::new();
    for (index, (declared, &id)) in declared.iter().zip(&issued).enumerate() {
        if let Some(was) = declared.repeated_key {
            repairs.push(LoadRepair::DuplicateSheetId {
                sheet: id,
                id: was,
                now: declared.key.get(),
            });
        }
        let loaded = if declared.no_part.is_some() {
            if let Some(NoPart::Missing(missing)) = &declared.no_part {
                repairs.push(LoadRepair::SheetRelationshipMissing {
                    sheet: id,
                    id: missing.clone(),
                });
            }
            let name = format!("(sheet {} has no part)", index + 1);
            Ok((sheet::partless_sheet(&name), Vec::new()))
        } else if declared.preserved.is_some() {
            sheet::preserved_sheet(package, &declared.part).map(|loaded| (loaded, Vec::new()))
        } else {
            sheet::load_sheet(package, &context, id, &declared.part, declared.macro_sheet)
                .and_then(|loaded| Ok((loaded, tables::read_tables(package, &declared.part, id)?)))
        };
        match loaded {
            Ok((loaded, sheet_tables)) => {
                if !loaded.conditional_sources.is_empty() {
                    conditional_sources.push((id, loaded.conditional_sources));
                }
                watches.push((id, loaded.watches));
                if let Some(records) = loaded.scenarios {
                    scenarios.push((id, records));
                }
                sheet_inputs.push(loaded.inputs);
                repairs.extend(loaded.repairs);
                arrays.extend(loaded.arrays);
                // The tables past the limit stay as the file has them, with their saved values.
                data_tables.extend(loaded.data_tables.iter().copied().take_while(|table| {
                    data_table_cells += table.area().cell_count();
                    data_table_cells <= calc_doc_model::DataTable::CELL_LIMIT
                }));
                hidden_rows.extend(
                    loaded
                        .hidden_rows
                        .iter()
                        .map(|row| (id, *row, loaded.auto_filter)),
                );
                if let Some(mut filter) = loaded.filter {
                    let unknown = |key: &calc_doc_model::SortedKey| key.format().is_some_and(|id| styles.differential_formats.get(id as usize).is_none());
                    filter.unsupported |= filter.sorted.iter().any(unknown);
                    filter.unsupported |= filter.columns.values().any(|c|matches!(c,calc_doc_model::FilterCriteria::Color{dxf_id,..} if styles.differential_formats.get(*dxf_id as usize).is_none()));
                    let manual = loaded.filter_manual;
                    auto_filters.push((id, filter, manual));
                }
                unloaded.extend(loaded.unloaded);
                for (mut table, manual) in sheet_tables {
                    if table.sorted.iter().any(|key| key.format().is_some_and(|id| styles.differential_formats.get(id as usize).is_none())) {
                        table.sorted.clear();
                    }
                    if let Some(f) = &mut table.filter {
                        f.unsupported|=f.columns.values().any(|c|matches!(c,calc_doc_model::FilterCriteria::Color{dxf_id,..}if styles.differential_formats.get(*dxf_id as usize).is_none()));
                        table_visibility.push((id, f.clone(), manual));
                    }
                    tables.push(table);
                }
                sheet_text_flags.push((
                    loaded.text_cell_markup,
                    loaded.text_cell_values,
                ));
                sheets.push(LoadedSheet {
                    id,
                    relationship: declared.relationship.clone(),
                    part: loaded.part,
                    styles: loaded.styles,
                    last_row: loaded.last_row,
                    row_styles: loaded.row_styles,
                    column_styles: loaded.column_styles,
                    formulas: loaded.formulas,
                    always: loaded.always,
                    value_caches: loaded.value_caches,
                    geometry: loaded.geometry,
                    view: loaded.view,
                    conditional_formats: loaded.conditional_formats.into(),
                    macro_sheet: declared.macro_sheet,
                    preserved: declared.preserved,
                    protected: loaded.protected,
                    lotus_evaluation: loaded.lotus_evaluation,
                    lotus_entry: loaded.lotus_entry,
                    consolidation: loaded.consolidation,
                    code_name: loaded.code_name,
                    protection: loaded.protection,
                    merged_areas: loaded.merged_areas,
                    edit_ranges: loaded.edit_ranges,
                    ignored_number_text: loaded.ignored_number_text,
                    validations: loaded.validations.into(),
                    sparklines: loaded.sparklines.into(),
                    // A chart sheet's chart is read from its drawing as a worksheet's are (dc-zjsg.6); the sheet
                    // itself stays preserved.
                    charts: Arc::new(if declared.preserved.is_some_and(|kind| kind != "chart sheet") {
                        SheetCharts::default()
                    } else {
                        chart::read_charts(package, &declared.part, &mut chart_points)
                    }),
                    shapes: Arc::new(if declared.preserved.is_some() {
                        SheetShapes::default()
                    } else {
                        drawing::read_shapes(package, &declared.part)
                    }),
                    pivots: Arc::new(loaded.pivots),
                    page_setup: calc_doc_model::PageSetup {
                        pictures: header_pictures::read(package, &declared.part),
                        ..loaded.page_setup
                    },
                    // A chart or dialog sheet stays preserved, and its tab has a color all the same.
                    tab_color: if declared.preserved.is_some() {
                        tab_color::read_part(package, &declared.part)
                    } else {
                        loaded.tab_color
                    },
                    review: Arc::new(loaded.review),
                });
            }
            Err(error) => {
                release(sheet_ids, &newly_issued);
                return Err(error);
            }
        }
    }
    // dc-ylr: each sheet of another workbook a link caches gets an ID of its own, by which a
    // reference to it names it; one that cannot be issued leaves the sheet without (refused).
    for sheet in external_books
        .iter_mut()
        .flatten()
        .flat_map(|book| book.sheets.iter_mut())
    {
        sheet.id = sheet_ids.issue().ok();
    }
    let named: Vec<(SheetId, &SheetName)> = declared
        .iter()
        .zip(&issued)
        .map(|(declared, &id)| (id, &declared.name))
        .collect();
    let layout = manifest::load_layout(package, &named, &defined_names);
    // Every defined name but a block's locator, which the layout holds, and one whose
    // localSheetId names no sheet.
    let is_locator = |name: &DefinedName| {
        !name.sheet_scoped
            && layout
                .layout
                .blocks()
                .iter()
                .any(|block| block.anchor().is_some() && block.locator().is(&name.name))
    };
    // Excel's own name for a filter keeps the range it was given, while `autoFilter` has the rows taken in from below
    // (Excel 16.0.20729, set 27: `A1:B2` and `A1:B3`). Our record says it where there is one.
    for (sheet, filter, _) in auto_filters.iter_mut().filter(|(_, _, own)| own.is_none()) {
        let given = defined_names.iter().find(|name| {
            name.name.eq_ignore_ascii_case("_xlnm._FilterDatabase")
                && name.local_sheet.is_some_and(|position| issued.get(position as usize) == Some(&*sheet))
        });
        let range = given.and_then(|name| address::area(&name.text.rsplit('!').next()?.replace('$', "")));
        let (first, last) = (filter.area.first(), filter.area.last());
        if let Some((top, left, bottom, right)) = range
            && (top, left, right) == (first.row(), first.column(), last.column())
            && (top..last.row()).contains(&bottom)
        {
            filter.taken_in = last.row() - bottom;
        }
    }
    let names: Vec<calc_doc_model::DefinedName> = defined_names
        .iter()
        .filter(|name| !is_locator(name))
        .filter_map(|name| {
            let scope = match name.local_sheet {
                None if !name.sheet_scoped => NameScope::Workbook,
                None => return None,
                Some(position) => NameScope::Sheet(*issued.get(position as usize)?),
            };
            Some(calc_doc_model::DefinedName {
                name: name.name.clone(),
                scope,
                formula: name.text.clone(),
                hidden: name.hidden,
                comment: name.comment.clone(),
                function: name.function,
                vb_procedure: name.vb_procedure,
                xlm: name.xlm,
            })
        })
        .collect();
    // A name the model does not hold is one whose localSheetId names no sheet.
    let names_outside_model = defined_names
        .iter()
        .filter(|name| !is_locator(name))
        .count()
        - names.len();
    // Each authored filter owns its excluded rows; side-by-side tables share physical hiding.
    for sheet in &sheets {
        let physical = hidden_rows
            .iter()
            .filter(|(id, _, _)| *id == sheet.id)
            .map(|(_, row, _)| *row)
            .collect::<Vec<_>>();
        let peers = auto_filters
            .iter()
            .chain(table_visibility.iter())
            .filter(|(id, _, _)| *id == sheet.id)
            .flat_map(|(_, f, _)| f.filtered_rows.iter().copied())
            .collect::<std::collections::BTreeSet<_>>();
        for (id, f, manual) in auto_filters
            .iter_mut()
            .chain(table_visibility.iter_mut())
            .filter(|(id, _, _)| *id == sheet.id)
        {
            let _ = id;
            *manual =
                filter::visibility(f, manual.take(), &physical, &sheet.geometry, &peers);
        }
    }
    for table in &mut tables {
        if let Some(filter) = &mut table.filter {
            if let Some((_, normalized, _)) = table_visibility
                .iter()
                .find(|(sheet, f, _)| *sheet == table.sheet && f.area == filter.area)
            {
                *filter = normalized.clone();
            }
        }
    }
    // A hidden row below the header of the sheet's filter range or of a table's (whose filter the
    // table part holds) is taken as hidden by the filter; any other hidden row as hidden by hand.
    let hidden_rows: Vec<(SheetId, u32, RowHidden)> = hidden_rows
        .into_iter()
        .map(|(sheet, row, auto_filter)| {
            let _ = auto_filter;
            let in_filter = auto_filters
                .iter()
                .chain(table_visibility.iter())
                .filter(|(s, _, _)| *s == sheet)
                .any(|(_, f, _)| f.filtered_rows.contains(&row));
            let why = if in_filter {
                RowHidden::Filtered
            } else {
                RowHidden::Manual
            };
            (sheet, row, why)
        })
        .collect();
    let mut axis_layouts = calc_doc_model::AxisLayouts::default();
    for sheet in &sheets {
        sheet.geometry.add_to_model(sheet.id, &mut axis_layouts);
    }
    // Remove filter visibility from the manual axis flags. Ordinary imports cannot distinguish
    // both causes; DNA's validated extension restores them independently when it is present.
    for (sheet, filter, manual) in auto_filters.iter().chain(table_visibility.iter()) {
        for row in filter
            .filtered_rows
            .iter()
            .chain(manual.iter().flat_map(|m| m.iter()))
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
        {
            if filter.filtered_rows.contains(&row)
                || manual.as_ref().is_some_and(|m| m.contains(&row))
            {
                let f = axis_layouts
                    .get(*sheet, calc_doc_model::Axis::Rows, row)
                    .with_hidden(manual.as_ref().is_some_and(|m| m.contains(&row)));
                axis_layouts.set(
                    calc_doc_model::AxisFormatEdit::new(*sheet, calc_doc_model::Axis::Rows, row, f)
                        .unwrap(),
                );
            }
        }
    }
    let pivot_caches = Arc::new(pivot::read_caches(package, &workbook));
    let mut pivot_state = calc_doc_model::pivot::PivotState {
        caches: (*pivot_caches).clone(),
        sheets: sheets
            .iter()
            .filter(|s| !s.pivots.tables.is_empty() || !s.pivots.issues.is_empty())
            .map(|s| (s.id, (*s.pivots).clone()))
            .collect(),
    };
    let numbers: Vec<_> = sheets.iter().zip(&declared).map(|(sheet, declared)| (declared.key.get(), sheet.id)).collect();
    slicers::connect(package, &numbers, &mut pivot_state);
    let pivot_state = Arc::new(pivot_state);
    let styles = Arc::new(styles);
    let rich_strings = match workbook_part_of(package, &workbook, SHARED_STRINGS)? {
        Some(part) => crate::rich_text::shared(&read_xml(package, &part)?)?,
        None => Default::default(),
    };
    let decorated: std::collections::BTreeSet<u32> = rich_strings.keys().copied().collect();
    let mut text_sources = BTreeMap::new();
    for ((sheet, declaration), &(markup, values)) in
        sheets.iter().zip(&declared).zip(&sheet_text_flags)
    {
        // A sheet none of whose text cells could be kept is not read again for them (dc-pun36).
        let candidates = markup || (values && !decorated.is_empty());
        if declaration.no_part.is_some()
            || sheet.is_macro_sheet()
            || sheet.preserved_kind().is_some()
            || !candidates
        {
            continue;
        }
        let xml = read_xml(package, sheet.part().name())?;
        text_sources.extend(
            crate::save::text_sources(&xml, sheet.id(), &decorated).map_err(|_| {
                LoadError::InvalidPart {
                    part: sheet.part().name().into(),
                    detail: "text source could not be retained",
                }
            })?,
        );
    }
    let mut definitions = Definitions::new(arrays, names, tables, unloaded)
        .with_text_sources(text_sources)
        .with_rich_strings(rich_strings)
        .with_pivots(pivot_state)
        .with_data_model(data_model)
        .with_styles(Arc::clone(&styles))
        .with_axis_layouts(axis_layouts)
        .with_pane_layouts(
            sheets
                .iter()
                .filter_map(|s| s.view.pane_layout().map(|p| (s.id, p))),
        )
        .with_hidden_rows(hidden_rows)
        .with_macro_enabled(macro_enabled)
        .with_iteration(iteration)
        .with_data_tables(data_tables)
        .with_workbook_name(package.source_name().map(str::to_owned))
        .with_external_books(external_books);
    for (sheet, filter, _) in auto_filters {
        definitions = definitions.with_auto_filter(sheet, Some(filter));
    }
    let outline_edits: Vec<_> = sheets
        .iter()
        .flat_map(|sheet| {
            definitions
                .axis_layouts()
                .bands(sheet.id, calc_doc_model::Axis::Rows)
                .map(move |(i, f)| {
                    calc_doc_model::AxisFormatEdit::new(sheet.id, calc_doc_model::Axis::Rows, i, f)
                        .unwrap()
                })
        })
        .collect();
    definitions = definitions.with_axis_formats(outline_edits);
    for sheet in &sheets {
        definitions = definitions
            .with_review_links(sheet.id, sheet.review.links.clone())
            .with_review_notes(sheet.id, sheet.review.notes.clone())
            .with_page_setup(sheet.id, sheet.page_setup.clone())
            .with_tab_color(sheet.id, sheet.tab_color.clone())
            .with_validations(sheet.id, sheet.validations.to_vec())
            .with_charts(sheet.id, sheet.charts.charts.clone())
            .with_shapes(sheet.id, sheet.shapes.shapes.clone())
            .with_controls(sheet.id, sheet.shapes.controls.clone())
            .with_sparklines(sheet.id, sheet.sparklines.to_vec());
    }
    for (sheet, rules) in conditional_sources {
        definitions = definitions.with_conditional_rules(sheet, rules);
    }
    for (sheet, cells) in watches {
        definitions = definitions.with_watches(sheet, cells);
    }
    for (sheet, records) in scenarios {
        definitions = definitions.with_scenarios(sheet, Some(records));
    }
    let entries = declared
        .into_iter()
        .zip(&issued)
        .map(|(declared, &id)| {
            let kind = if declared.preserved == Some("chart sheet") {
                calc_doc_model::SheetKind::Chart
            } else {
                calc_doc_model::SheetKind::Worksheet
            };
            let lotus = sheets.iter().any(|sheet| sheet.id == id && sheet.lotus_evaluation);
            SheetEntry::new(id, declared.key, declared.name, declared.visibility)
                .with_kind(kind)
                .with_lotus_evaluation(lotus)
        })
        .collect();
    let model = ModelRoot::with_definitions(
        AuthoredRevision::INITIAL,
        entries,
        sheet_inputs.into_iter().flatten(),
        layout.layout,
        definitions,
    )
    .expect(
        "the IDs are distinct, the keys were checked, each cell, anchor and definition lies on a sheet of the load, and each array anchor holds its formula",
    );
    let view_part = crate::save::view_part::read(document.package_arc(), &model);
    let model = if view_part == calc_doc_model::ViewPart::default() {
        model
    } else {
        model.with_view_part(Arc::new(view_part))
    };
    Ok(LoadedWorkbook {
        answers: Arc::default(),
        package: Arc::clone(document.package_arc()),
        model,
        workbook_part: workbook,
        sheets: sheets.into(),
        text_connections: text_connections.into(),
        pivot_caches,
        cell_formats,
        styles,
        theme_colors: theme.colors.into(),
        theme_line_widths: theme.line_widths.into(),
        theme_formats,
        theme_fonts: Arc::new(theme.fonts),
        date_system,
        compatibility_version,
        calc_mode,
        calc_id,
        calc_on_save,
        full_precision,
        display_objects,
        active_sheet: issued.get(active_tab).copied(),
        defined_names_not_loaded: defined_names.len() - layout.locators_resolved,
        defined_names_outside_model: names_outside_model,
        manifest: layout.state,
        layout_warnings: layout.warnings,
        repairs,
        fixed_names: layout.fixed_names,
    })
}
impl LoadedWorkbook {
    /// Preflight the same source-preserving note-box transform the writer will apply. Source
    /// records are matched by identity, so occupied-cell swaps cannot exchange their boxes.
    pub fn check_sorted_note_shapes(
        &self,
        sheet: SheetId,
        notes: &[calc_doc_model::ReviewNote],
    ) -> Result<(), crate::SaveRefusal> {
        let Some(source) = self.sheet(sheet) else {
            return Ok(());
        };
        let invalid = || crate::SaveRefusal::InvalidPart {
            part: source.part().name().into(),
            detail: "The original note drawing cannot follow row sorting (dc-971p)".into(),
        };
        let rels = self.package.relationships_of(Some(source.part().name()));
        let mut drawing = None;
        let pictures = header_pictures::header_drawing(&self.package, source.part().name()).map(|(id, _)| id);
        for suffix in ["/comments", "/threadedComment", "/vmlDrawing"] {
            let relevant = rels
                .map(|r| {
                    r.items()
                        .iter()
                        .filter(|r| r.kind.ends_with(suffix) && Some(&r.id) != pictures.as_ref())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if relevant.len() > 1 {
                return Err(invalid());
            }
            for rel in relevant {
                let Some(target) = rel
                    .resolved
                    .as_ref()
                    .filter(|_| rel.mode == crate::opc::TargetMode::Internal)
                else {
                    return Err(invalid());
                };
                if self.package.part(target).is_none()
                    || self
                        .package
                        .relationships()
                        .iter()
                        .flat_map(|rs| rs.items())
                        .filter(|r| {
                            r.resolved
                                .as_deref()
                                .is_some_and(|p| p.eq_ignore_ascii_case(target))
                        })
                        .count()
                        != 1
                {
                    return Err(invalid());
                }
                if suffix == "/vmlDrawing" {
                    drawing = Some((rel.id.as_str(), target.as_str()));
                }
            }
        }
        let xml = self
            .package
            .read_xml(source.part().name())
            .map_err(|_| invalid())?;
        let mut reader = xml.reader();
        let mut legacy = 0;
        while let Some(event) = reader.next_event().map_err(|_| invalid())? {
            if let crate::xml::XmlEvent::Start(e) = event
                && e.name.is(MAIN_NAMESPACE, "legacyDrawing")
            {
                legacy += 1;
                if drawing.is_none_or(|(id, _)| {
                    e.attributes
                        .iter()
                        .find(|a| a.name.is(RELATIONSHIP_ATTRIBUTES, "id"))
                        .map(|a| a.value.as_str())
                        != Some(id)
                }) {
                    return Err(invalid());
                }
            }
        }
        if legacy != usize::from(drawing.is_some()) {
            return Err(invalid());
        }
        let before = self.model().definitions().review_notes(sheet);
        if let Some((_, drawing)) = drawing {
            let xml = self.package.read_xml(drawing).map_err(|_| invalid())?;
            crate::save::review::check_note_shapes(&xml, before, notes).map(|_| ())
        } else if before.iter().any(|n| {
            !n.source
                .as_ref()
                .is_some_and(calc_doc_model::ReviewSource::threaded)
        }) {
            Err(invalid())
        } else {
            Ok(())
        }
    }
}
