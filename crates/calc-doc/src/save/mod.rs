//! Saving: a plan of how each entry is written, then the writing.
//!
//! A plan copies each entry it does not rewrite as its stored bytes (local header, compressed
//! payload and data descriptor), unchanged, and writes a central directory whose records for
//! those entries are the opened ones with only their local header offsets changed. Bytes between
//! entries that no entry stores are not copied, and the receipt counts them
//! ([`SaveReceipt::gap_bytes_dropped`]). An authored save ([`author`]) also rewrites parts:
//! each is serialized and compressed while the plan is prepared, takes its source entry's place in
//! both orders, and gets a new local header and central record; a part it adds is written after
//! the others. A revision whose skin layout differs from the loaded one rewrites or adds the DNA
//! view manifest ([`manifest`]) and adds or removes its blocks' locator names. [`write`] streams
//! the plan to the sink entry by entry.

mod array_metadata;
mod vba_argument_help;
mod external_links;
mod author;
pub(crate) mod chart;
pub(crate) mod conditional;
mod checkboxes;
mod conditional_bars;
pub(crate) mod pivot;
pub(crate) mod shapes;
mod slicers;
mod sparkline;
pub(crate) mod controls;
mod controls_edit;
mod controls_new;
pub use conditional_bars::BarFill;
pub use controls_edit::{ActiveXPlace, ControlCells};
pub use conditional::{
    conditional_rule, conditional_with_dxf, copied_conditional_source, new_condition_rule,
    BarRule, VisualRule, VisualThreshold, icon_count, new_conditional_rule, new_visual_rule, period_formula,
};
pub use validation::copied_validation_source;
mod deleted_sheets;
mod diff;
mod book_settings;
mod custom_xml_parts;
mod queries;
mod document_properties;
mod theme_part;
pub(crate) mod file_form;
mod filter;
pub(crate) use filter::render as filter_xml;
pub(crate) use reader::element_sources;
mod geometry;
mod manifest;
mod merges;
mod outline;
pub(crate) mod header_pictures;
pub(crate) mod page_setup;
pub(crate) mod tab_color;
mod panes;
mod protection;
pub(crate) mod parts;
mod reader;
mod relocate;
pub(crate) mod review;
mod tables;
pub(crate) use author::available_part_name;
mod sheet;
pub(crate) mod sheets;
mod strings;
pub(crate) use sheet::text_sources;
/// Whether Excel's file gives a cell the error `code` as value metadata.
pub(crate) fn rich_error(code: calc_doc_model::value::WorksheetErrorCode) -> bool {
    array_metadata::rich_error_type(code).is_some()
}
pub(crate) mod structural;
mod styles;
mod template_merge;
mod template_styles;
pub(crate) mod validation;
mod scenario;
pub(crate) mod view_part;
pub use template_merge::{merge as merge_template_sheets, rename_sheet as rename_template_sheet};
#[cfg(test)]
mod tests;
pub(crate) mod text;

use crate::error::PartReadError;
use crate::load::LoadedSheet;
use crate::load::manifest::ManifestState;
use crate::opc::Package;
use crate::source::{PackageWrite, SinkError, SourceError};
use crate::zip::crc32::{self, Crc32};
use crate::zip::{self, CENTRAL_LOCAL_OFFSET_AT, Entry, Method};
use calc_doc_model::value::{CellKey, GridArea};
use calc_doc_model::{AuthoredRevision, CachedValue, CellInput, ModelRoot};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

pub use structural::StructuralEdits;
pub use relocate::SaveRelocation;

/// An immutable view of a document, which a save is prepared from: an opened package as it was
/// opened, or a revision of a loaded workbook's model with the records it was loaded with.
#[derive(Clone)]
pub struct DocumentSnapshot {
    package: Arc<Package>,
    edit: Option<Edited>,
}

/// Cache metadata and the selected save-calculation policy. Reopen imports caches unverified.
#[derive(Clone)]
pub(crate) struct CalculationCacheState {
    pub(crate) completed: bool,
    pub(crate) mode: crate::CalcMode,
    pub(crate) calculate_before_save: bool,
}

/// A revision of a loaded workbook's model and what the save rewrites it against.
#[derive(Clone)]
pub(crate) struct Edited {
    workbook_part: String,
    sheets: Arc<[LoadedSheet]>,
    /// Whether and where the loaded package's DNA manifest was read.
    manifest: ManifestState,
    /// The model as loaded.
    base: Arc<ModelRoot>,
    /// The revision to save.
    model: Arc<ModelRoot>,
    /// Supplied cached values selected by the caller's policy; these grant no calculation or
    /// freshness proof. `None` saves without them.
    values: Option<Arc<BTreeMap<CellKey, CachedValue>>>,
    /// The area each array formula's result fills, by anchor
    /// ([`crate::LoadedWorkbook::snapshot_with_results`]).
    spills: Arc<BTreeMap<CellKey, GridArea>>,
    /// The rows and columns inserted and deleted since the load, which the save moves the
    /// package's rows, columns and what lies on them by ([`DocumentSnapshot::with_structural_edits`]).
    structural: Option<StructuralEdits>,
    /// The rewriter of the formulas outside cells (chart series) for sheets renamed or removed
    /// since the load; set by [`DocumentSnapshot::with_structural_edits`] even with no axis edit.
    sheet_rewriter: Option<Arc<dyn calc_doc_model::FormulaRewriter + Send + Sync>>,
    cache_state: Option<CalculationCacheState>,
    /// The formula cells the next calculation takes ([`DocumentSnapshot::with_calculated_again`]); `None` keeps the
    /// marks the file has.
    again: Option<BTreeSet<CellKey>>,
    /// The formula cells left without a value ([`DocumentSnapshot::with_values_left_out`]).
    left_out: BTreeSet<CellKey>,
    /// The numbers among the names of charts, as their cells show them ([`DocumentSnapshot::with_shown_chart_names`]).
    shown_names: BTreeMap<CellKey, String>,
    /// `calcPr` settings an edit changed: (calcOnSave, fullPrecision), each `None` where the file's stands.
    calc_overrides: (Option<bool>, Option<bool>),
    pivot_outputs: Arc<BTreeMap<CellKey, calc_doc_model::value::CalcValue>>,
    /// Custom XML items the save writes (added, or replacing the item of the same namespace).
    custom_xml: Vec<crate::CustomXmlItem>,
    /// The workbook's VBA project as the host changed it since the load
    /// ([`DocumentSnapshot::with_vba_project`]); `None` keeps the package's part.
    vba_project: Option<Arc<[u8]>>,
    /// The ActiveX controls that changed since the load.
    active_x: Arc<ActiveXChanges>,
    /// What the load repaired as Excel does ([`crate::LoadRepair`]); an edited save writes it.
    repairs: Vec<crate::LoadRepair>,
}

impl Edited {
    /// The ActiveX controls of the file that `sheet` holds no more, by the identifiers of their shapes.
    fn active_x_gone(&self, sheet: calc_doc_model::value::SheetId) -> BTreeSet<u32> {
        if self.model.sheet_by_id(sheet).is_none() {
            return BTreeSet::new();
        }
        let now = self.model.definitions().shapes(sheet);
        self.base.definitions().shapes(sheet).iter()
            .filter(|shape| shape.kept.as_deref() == Some("ActiveX control") && !now.iter().any(|held| held.id == shape.id))
            .map(|shape| shape.id)
            .collect()
    }

    /// The ActiveX controls that `sheet` holds and the file does not, as they are now: a control stands where its
    /// drawing object does, which moves with the rows and columns, unless code moved the running control.
    fn active_x_new(&self, sheet: calc_doc_model::value::SheetId) -> Vec<crate::SheetActiveXControl> {
        let now = self.model.definitions().shapes(sheet);
        let mut new: Vec<_> = self.active_x.added.iter()
            .filter(|(own, _)| *own == sheet)
            .filter_map(|(_, control)| {
                let shape = now.iter().find(|shape| shape.id == control.id)?;
                Some(crate::SheetActiveXControl { name: shape.name.clone(), anchor: Some(shape.anchor), edit_as: shape.edit_as.clone(), ..control.clone() })
            })
            .collect();
        for control in &mut new {
            if let Some(state) = control.data_part.as_ref().and_then(|part| self.active_x.states.get(part)) {
                control.data = Some(state.clone());
            }
            if let Some(place) = self.active_x.places.get(&(sheet, control.id)) {
                place.put_on(control);
            }
        }
        new
    }
}

/// The ActiveX controls that changed since the load.
#[derive(Clone, Debug, Default)]
pub struct ActiveXChanges {
    /// Their own state, by the part that holds it ([`crate::SheetActiveXControl::data_part`]).
    pub states: BTreeMap<String, Vec<u8>>,
    /// Where they stand, by sheet and [`crate::SheetActiveXControl::id`].
    pub places: BTreeMap<(calc_doc_model::value::SheetId, u32), ActiveXPlace>,
    /// The ones that are not in the file; each has its name from its drawing object, and doesn't count without one. Of `places` and `states` the later state counts, as for the others.
    pub added: Vec<(calc_doc_model::value::SheetId, crate::SheetActiveXControl)>,
}

impl DocumentSnapshot {
    /// Attach pivot output values and formats for worksheet serialization.
    pub fn with_pivot_outputs(
        mut self,
        values: Arc<BTreeMap<CellKey, calc_doc_model::value::CalcValue>>,
    ) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.pivot_outputs = values;
        }
        self
    }

    pub(crate) fn new(package: Arc<Package>) -> Self {
        DocumentSnapshot {
            package,
            edit: None,
        }
    }

    pub(crate) fn edited(
        package: Arc<Package>,
        workbook_part: String,
        sheets: Arc<[LoadedSheet]>,
        manifest: ManifestState,
        base: Arc<ModelRoot>,
        model: Arc<ModelRoot>,
        values: Option<Arc<BTreeMap<CellKey, CachedValue>>>,
        spills: Arc<BTreeMap<CellKey, GridArea>>,
        repairs: Vec<crate::LoadRepair>,
    ) -> Self {
        DocumentSnapshot {
            package,
            edit: Some(Edited {
                workbook_part,
                sheets,
                manifest,
                base,
                model,
                values,
                spills,
                structural: None,
                sheet_rewriter: None,
                cache_state: None,
                again: None,
                left_out: BTreeSet::new(),
                shown_names: BTreeMap::new(),
                calc_overrides: (None, None),
                pivot_outputs: Default::default(),
                custom_xml: Vec::new(),
                vba_project: None,
                active_x: Arc::default(),
                repairs,
            }),
        }
    }

    /// The snapshot of a revision that rows or columns were inserted into or deleted from since
    /// the load: `edits` lists them in order. The save moves the package's rows and cells, and
    /// what names their positions (merged cells, conditional formats, data validations,
    /// hyperlinks, filters, page breaks, views, column spans, comments, notes, drawings, tables,
    /// charts' series and defined names), as Excel's insertion and deletion move them, before it
    /// writes the revision's cells (dc-jhn); what it does not move it refuses
    /// ([`SaveRefusal::StructuralNotMoved`]). The edits' formulas outside cells are rewritten by
    /// their rewriter. A snapshot of a package as opened, or edits that are empty, are left as
    /// they are.
    pub fn with_structural_edits(mut self, edits: StructuralEdits) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.sheet_rewriter = Some(edits.rewriter.clone());
            if !edits.edits().is_empty() {
                edit.structural = Some(edits);
            }
        }
        self
    }

    /// Custom XML items the save writes: each is an item part (with its item properties, its
    /// relationship from the workbook part and its content types) whose document element is in
    /// the item's namespace. An item replaces the package's own item of that namespace, content
    /// only, and is added when the package holds none. A snapshot of a package as opened is left
    /// as it is.
    pub fn with_custom_xml(mut self, items: Vec<crate::CustomXmlItem>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.custom_xml = items;
        }
        self
    }

    /// The workbook's VBA project as the host changed it since the load (a module an edit in the
    /// debugger changed, dc-lgrtp), as the `vbaProject.bin` blob CalcVBA wrote: the save writes
    /// it as the package's project part, whose relationship and content type stay. A package with
    /// no project part refuses the save. `None` keeps the part as loaded; a snapshot of a package
    /// as opened is left as it is.
    pub fn with_vba_project(mut self, project: Option<Arc<[u8]>>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.vba_project = project;
        }
        self
    }

    /// The ActiveX controls that changed since the load. What the save drops with its sheet is left out.
    pub fn with_active_x(mut self, changes: Arc<ActiveXChanges>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.active_x = changes;
        }
        self
    }

    /// The workbook's `calcPr` settings a host changed since the load, written whatever the cache policy:
    /// `calc_on_save` (CalculateBeforeSave) and `full_precision` (`false` is PrecisionAsDisplayed True);
    /// `None` leaves the file's own.
    pub fn with_calculation_overrides(mut self, calc_on_save: Option<bool>, full_precision: Option<bool>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.calc_overrides = (calc_on_save, full_precision);
        }
        self
    }

    /// The formula cells the next calculation takes: those that wait for one, and the volatile ones with all that
    /// read them. Each formula written with a value is marked (`ca`) when it is among them, and not when it isn't.
    pub fn with_calculated_again(mut self, cells: BTreeSet<CellKey>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.again = Some(cells);
        }
        self
    }

    /// The formula cells whose value doesn't stand and isn't supplied. A value that the file has there goes, also where
    /// no cell changed: another definition of a name or a hidden row can be all that did.
    pub fn with_values_left_out(mut self, cells: BTreeSet<CellKey>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.left_out = cells;
        }
        self
    }

    /// The numbers that stand among the texts that name a chart's points, as their cells show them: the chart's part holds
    /// those texts. Without one the names in the part stay as the file has them.
    pub fn with_shown_chart_names(mut self, names: BTreeMap<CellKey, String>) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.shown_names = names;
        }
        self
    }

    /// Attach calculation properties derived from the save's result state.
    pub fn with_calculation_save_state(
        mut self,
        completed: bool,
        mode: crate::CalcMode,
        calculate_before_save: bool,
    ) -> Self {
        if let Some(edit) = self.edit.as_mut() {
            edit.cache_state = Some(CalculationCacheState {
                completed,
                mode,
                calculate_before_save,
            });
        }
        self
    }

    /// Borrow the source OPC package for the snapshot.
    pub fn package(&self) -> &Package {
        &self.package
    }

    /// The model revision the snapshot saves; `None` for an opened package saved as opened.
    pub fn model(&self) -> Option<&Arc<ModelRoot>> {
        self.edit.as_ref().map(|edit| &edit.model)
    }
}

/// SpreadsheetML's workbook kind, identified by its main-part content type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadsheetFormat {
    /// Macro-free XML workbook.
    Xlsx,
    /// Macro-enabled XML workbook.
    Xlsm,
    /// Macro-free XML template.
    Xltx,
    /// Macro-enabled XML template.
    Xltm,
    /// Macro-enabled XML add-in.
    Xlam,
}
impl SpreadsheetFormat {
    /// Whether the package uses a template workbook content type.
    pub fn is_template(self) -> bool {
        matches!(self, Self::Xltx | Self::Xltm)
    }
    /// Whether the output format can carry macros.
    pub fn macro_enabled(self) -> bool {
        matches!(self, Self::Xlsm | Self::Xltm | Self::Xlam)
    }
    /// Return the conventional file extension without its leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Xlsm => "xlsm",
            Self::Xltx => "xltx",
            Self::Xltm => "xltm",
            Self::Xlam => "xlam",
        }
    }
    /// Return the content type for the workbook part.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Xlsx => {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"
            }
            Self::Xlsm => "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
            Self::Xltx => {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml"
            }
            Self::Xltm => "application/vnd.ms-excel.template.macroEnabled.main+xml",
            Self::Xlam => "application/vnd.ms-excel.addin.macroEnabled.main+xml",
        }
    }
    /// Recognize a supported SpreadsheetML main-part content type.
    pub fn from_content_type(content_type: &str) -> Option<Self> {
        [Self::Xlsx, Self::Xlsm, Self::Xltx, Self::Xltm, Self::Xlam]
            .into_iter()
            .find(|f| f.content_type() == content_type)
    }
}

/// The package format a save writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveFormat {
    /// SpreadsheetML (.xlsx/.xlsm), including conversion of XLSB inputs.
    #[default]
    Xml,
    /// Explicit workbook/template conversion; package content is retained.
    Spreadsheet(SpreadsheetFormat),
    /// Preserve an existing XLSB source when the snapshot needs no part rewrites.
    /// Binary authoring remains owned by dc-snz.14.
    Xlsb,
}

impl From<SpreadsheetFormat> for SaveFormat {
    fn from(format: SpreadsheetFormat) -> Self {
        Self::Spreadsheet(format)
    }
}

impl SaveFormat {
    /// The format that the extension of the file `path` stands for. Excel refuses a file of another format under it.
    pub fn of_file(path: &str) -> Option<Self> {
        use SpreadsheetFormat::{Xlam, Xlsm, Xlsx, Xltm, Xltx};
        let (_, extension) = path.rsplit(['/', '\\']).next()?.rsplit_once('.')?;
        if extension.eq_ignore_ascii_case("xlsb") {
            return Some(Self::Xlsb);
        }
        let mut formats = [Xlsx, Xlsm, Xltx, Xltm, Xlam].into_iter();
        formats.find(|format| format.extension().eq_ignore_ascii_case(extension)).map(Self::Spreadsheet)
    }
}

/// The format and bounds a save is planned under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePolicy {
    /// Immutable first-window state captured by the application for this save only.
    pub views: Option<Arc<SaveViews>>,
    /// File format requested for the saved package.
    pub format: SaveFormat,
    /// Source and destination directories for workbook-relative external links on XML Save As.
    pub relocation: Option<SaveRelocation>,
    /// The longest package written, in bytes. A package past 4 GiB - 1 byte, the most a ZIP
    /// archive without ZIP64 records addresses, is refused whatever this says, since this writer
    /// writes no ZIP64 records.
    pub max_package_bytes: u64,
    /// A format without macros leaves the VBA project out. Otherwise saving a workbook that has one is refused.
    pub drop_macros: bool,
    /// The document properties to write; `None` leaves the file's own.
    pub properties: Option<Arc<crate::DocumentProperties>>,
    /// The colors and typefaces of the theme to write; `None` leaves the file's own.
    pub theme: Option<calc_doc_model::ThemeLooks>,
    /// The custom XML items to write; `None` leaves the file's own.
    pub custom_xml_parts: Option<Arc<Vec<crate::CustomXmlPart>>>,
    /// Settings that macros changed; `None` leaves the file's own.
    pub settings: Option<Arc<crate::BookSettings>>,
}

impl Default for SavePolicy {
    fn default() -> Self {
        SavePolicy {
            views: None,
            format: SaveFormat::Xml,
            relocation: None,
            max_package_bytes: u64::from(u32::MAX),
            drop_macros: false,
            properties: None,
            theme: None,
            custom_xml_parts: None,
            settings: None,
        }
    }
}

/// Takes the VBA project out of the package, with the parts that belong to it.
fn leave_macros_out(package: &Package, workbook: &str, out: &mut author::Changes) -> Result<(), SaveRefusal> {
    let mut gone = BTreeSet::new();
    let mut parts = Vec::new();
    for link in package.relationships_of(Some(workbook)).into_iter().flat_map(|links| links.items()) {
        if link.kind == crate::vba::VBA_PROJECT {
            gone.insert(link.id.clone());
            parts.extend(link.resolved.clone());
        }
    }
    parts::remove_relationship_ids(package, out, workbook, &gone)?;
    for part in parts {
        for link in package.relationships_of(Some(&part)).into_iter().flat_map(|links| links.items()) {
            if let Some(name) = &link.resolved {
                controls_edit::remove_part(package, out, name)?;
            }
        }
        controls_edit::remove_part(package, out, &part)?;
        let (folder, file) = part.rsplit_once('/').unwrap_or(("", &part));
        let links = if folder.is_empty() { format!("_rels/{file}.rels") } else { format!("{folder}/_rels/{file}.rels") };
        if package.part(&links).is_some() {
            controls_edit::remove_part(package, out, &links)?;
        }
    }
    Ok(())
}

/// Revision-bound workbook and worksheet view settings for save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveViews {
    /// Authored revision to which these settings apply.
    pub revision: u64,
    /// Sheet selected in the workbook view, if any.
    pub active_sheet: Option<calc_doc_model::value::SheetId>,
    /// `workbookPr showObjects` to write; `None` leaves the source's attribute alone.
    pub display_objects: Option<crate::DisplayObjects>,
    /// Saved view settings by sheet identity.
    pub sheets: BTreeMap<calc_doc_model::value::SheetId, crate::SheetView>,
    /// Sheet protection a macro set, by sheet: `Some` writes that `sheetProtection`, `None` removes the sheet's own
    /// (a macro unprotected it). A sheet absent here keeps the protection its source holds.
    pub protections: BTreeMap<calc_doc_model::value::SheetId, Option<SheetProtectionSave>>,
    /// The ranges that may be changed on a protected sheet, for the sheets where they were changed.
    pub edit_ranges: BTreeMap<calc_doc_model::value::SheetId, Vec<crate::EditRange>>,
    /// Structure protection set since the file was opened: `Some(Some(..))` writes that `workbookProtection`,
    /// `Some(None)` removes the file's own, `None` leaves it.
    pub book_protection: Option<Option<crate::BookProtection>>,
}

/// A `sheetProtection` element to write (ECMA-376 18.3.1.85): what `Worksheet.Protect` set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetProtectionSave {
    /// Cells are protected (`sheet`).
    pub contents: bool,
    /// The password hash (`algorithmName`, `hashValue`, `saltValue`, `spinCount`), the drawing-object and scenario flags
    /// and the allowed commands, as a loaded file holds them. Written as given: no hash when `hash` is empty.
    pub file: crate::FileProtection,
}

/// Why [`prepare_save`] refused a snapshot. A refusal is decided before any byte is written: no
/// plan exists, the package the document was opened from is unchanged, and so is the model
/// revision the caller holds.
#[derive(Debug, PartialEq, Eq)]
pub enum SaveRefusal {
    /// The pivot change cannot be serialized by the supported save route.
    PivotNotModelled {
        /// Package part containing the affected pivot data.
        part: String,
        /// Diagnostic describing the unsupported pivot state.
        detail: String,
        /// Work package responsible for the unsupported state.
        owner: &'static str,
    },
    /// The chart change cannot be serialized by the supported save route.
    ChartNotModelled {
        /// Package part containing the affected chart data.
        part: String,
        /// Diagnostic describing the unsupported chart state.
        detail: String,
        /// Work package responsible for the unsupported state.
        owner: &'static str,
    },
    /// The template change cannot be serialized by the supported save route.
    TemplateNotModelled {
        /// Diagnostic describing the unsupported template state.
        detail: String,
        /// Work package responsible for the unsupported state.
        owner: &'static str,
    },
    /// Macro-free output would discard active content. Choose a macro-enabled format.
    MacroLoss {
        /// Work package responsible for preserving the active content.
        owner: &'static str,
    },
    /// The outline change requires an unsupported worksheet rewrite.
    OutlineNotModelled {
        /// Worksheet part containing the affected outline.
        part: String,
        /// Work package responsible for the unsupported outline.
        owner: &'static str,
    },
    /// The workbook or sheet view cannot be written as requested.
    WindowView {
        /// Diagnostic describing the unsupported view.
        detail: String,
        /// Work package responsible for the unsupported view.
        owner: &'static str,
    },
    /// This rectangular style plane still needs too many individual blank-cell XML records.
    /// Row and column defaults have already been compacted; no bytes have been written.
    StyleExpansionNotModelled {
        /// Number of blank cell records that worksheet styles would require.
        cells: u64,
        /// Work package responsible for the unsupported style expansion.
        owner: &'static str,
    },
    /// XLSB output needs the validated original binary package (dc-snz.14).
    BinarySourceRequired,
    /// A binary save would have to write something that it does not know how to write.
    BinaryChangesNotModelled {
        /// What it is, with the part it is in.
        detail: String,
        /// Work package responsible for binary workbook authoring.
        owner: &'static str,
    },
    /// The workbook was opened from an .xlsb file and has this, which only a binary save keeps.
    OnlyInBinary(&'static str),
    /// The snapshot's model is not a revision of the loaded workbook: it is not of the lineage of
    /// the model the load made (a model another load made, of the same file or with the same
    /// sheet IDs, included), or its sheets differ from the loaded ones.
    ForeignModel,
    /// A part the save rewrites could not be read from the source, such as a payload changed
    /// since the package was opened.
    Part {
        /// Package part that could not be read.
        part: String,
        /// Underlying part read error.
        error: PartReadError,
    },
    /// A part the save rewrites is not shaped as this writer rewrites it, such as a workbook part
    /// with two `calcPr` elements.
    InvalidPart {
        /// Package part that failed validation.
        part: String,
        /// Diagnostic explaining why the writer cannot rewrite this part.
        detail: String,
    },
    /// A changed cell lies in the header row or the totals row of a table (ListObject) of its
    /// sheet. The table part records the names of its header row and the functions of its totals
    /// row, which the change could contradict; authoring tables is not built (no bead owns it
    /// yet). A change in a
    /// table's data rows is saved.
    EditInTable {
        /// Worksheet part containing the edited table cell.
        part: String,
        /// Name of the affected table.
        table: String,
        /// Row of the edited cell.
        row: u32,
        /// Column of the edited cell.
        column: u32,
    },
    /// Two sheets of the workbook are this one part, which the save would rewrite for one of them.
    SharedSheetPart {
        /// Worksheet part shared by multiple sheets.
        part: String,
    },
    /// The revision changes a cell, a format or the rows or columns of an Excel 4.0 macro sheet
    /// (`part`), whose part this writer does not rewrite, or inserts or deletes rows or columns
    /// of a workbook with one, whose formulas' references the save cannot move: a macro sheet is
    /// saved as it was read (dc-xuw).
    MacroSheetChanged {
        /// Package part containing the Excel 4.0 macro sheet.
        part: String,
    },
    /// The revision changes a chart sheet or a dialog sheet (`part`; `kind` says which), removes
    /// it, renames/removes any sheet, or inserts/deletes rows or columns of a workbook with one.
    /// Such a sheet opens as an empty sheet. Its opaque parts can refer to other sheets by name,
    /// so a save refuses edits whose references it cannot transform safely.
    PreservedSheetChanged {
        /// Package part containing the preserved sheet.
        part: String,
        /// Kind of preserved sheet.
        kind: &'static str,
    },
    /// A formula the revision sets in a cell (of the worksheet part `part`) is longer than
    /// [`crate::FORMULA_MAX_UTF16_CODE_UNITS`], so [`crate::load`] would refuse the saved package.
    /// [`crate::prepare_edit`] refuses such a formula; this refuses one in a revision made
    /// another way, such as by [`calc_doc_model::ModelRoot::apply`].
    FormulaTooLong {
        /// Worksheet part containing the formula.
        part: String,
        /// Row of the offending formula.
        row: u32,
        /// Column of the offending formula.
        column: u32,
        /// Formula length in UTF-16 code units.
        units: usize,
    },
    /// CalcFml's parser reads a formula the revision sets in a cell (of the worksheet part
    /// `part`) with a diagnostic, as [`crate::prepare_edit`] would refuse it
    /// ([`crate::EditError::FormulaSyntax`]).
    FormulaSyntax {
        /// Worksheet part containing the formula.
        part: String,
        /// Row of the offending formula.
        row: u32,
        /// Column of the offending formula.
        column: u32,
        /// Parser diagnostic for the formula.
        message: String,
    },
    /// The package would be longer than the policy's bound, or than a ZIP archive without ZIP64
    /// records addresses, or hold more entries than one counts.
    PackageTooLarge {
        /// Total bytes planned for the package.
        bytes: u64,
        /// Number of entries planned for the package.
        entries: usize,
        /// Maximum package length in bytes.
        limit: u64,
    },
    /// The revision's skin layout differs from the loaded one, but the package's DNA view manifest
    /// at `part` was not read ([`crate::LayoutWarning`]): the save would have to overwrite a
    /// manifest this codec does not read. A save that leaves the layout as loaded copies the
    /// manifest's parts as they are.
    LayoutNotWritable {
        /// Part containing the manifest that cannot be rewritten.
        part: String,
    },
    /// A block the revision creates has the locator name `name`, which the workbook part `part`
    /// already holds as a workbook-scoped defined name, compared ignoring ASCII case.
    LocatorNameTaken {
        /// Workbook part containing the conflicting defined name.
        part: String,
        /// Locator name already in use.
        name: String,
    },
    /// A value given to save as a cached result (of the worksheet part `part`) is for a cell the
    /// revision holds no formula in.
    ValueWithoutFormula {
        /// Worksheet part containing the supplied value.
        part: String,
        /// Row of the cell without a formula.
        row: u32,
        /// Column of the cell without a formula.
        column: u32,
    },
    /// A formula the revision sets in a cell (of the worksheet part `part`) has no file form
    /// here ([`crate::FileFormError`]): its text is not readable, or it nests deeper than the
    /// converter walks.
    FormulaFileForm {
        /// Worksheet part containing the formula.
        part: String,
        /// Row of the offending formula.
        row: u32,
        /// Column of the offending formula.
        column: u32,
        /// Reason the formula cannot be converted to file form.
        error: crate::FileFormError,
    },
    /// The revision sets an error constant (in a cell of the worksheet part `part`) that a file
    /// can't hold ([`crate::EditError::ErrorConstant`]).
    ErrorConstant {
        /// Worksheet part containing the error constant.
        part: String,
        /// Row of the error constant.
        row: u32,
        /// Column of the error constant.
        column: u32,
        /// Worksheet error code that cannot be written as a constant.
        code: calc_doc_model::value::WorksheetErrorCode,
    },
    /// Rows or columns were inserted or deleted, and the part `part` holds `what`, which names
    /// positions of an edited sheet that the save does not move
    /// ([`DocumentSnapshot::with_structural_edits`]): it would be written where it was.
    StructuralNotMoved {
        /// Package part containing positions affected by the edit.
        part: String,
        /// Description of the positions the writer cannot move.
        what: String,
    },
}

impl fmt::Display for SaveRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PivotNotModelled {
                part,
                detail,
                owner,
            } => write!(f, "{part}: {detail} ({owner})"),
            Self::ChartNotModelled {
                part,
                detail,
                owner,
            } => write!(f, "{part}: {detail} ({owner})"),
            Self::TemplateNotModelled { detail, owner } => {
                write!(f, "{detail} ({owner}); nothing changed")
            }
            Self::WindowView { detail, owner } => write!(f, "{detail} ({owner})"),
            Self::OutlineNotModelled { part, owner } => write!(
                f,
                "Outline metadata in {part} cannot be rewritten ({owner}); no bytes written"
            ),
            Self::StyleExpansionNotModelled { cells, owner } => write!(
                f,
                "Saving this formatting needs {cells} individual blank-cell records; larger style expansion is not modelled ({owner})"
            ),
            Self::MacroLoss { owner } => write!(
                f,
                "VBA or Excel macro sheets would be lost; choose .xlsm or .xltm ({owner})"
            ),
            Self::BinarySourceRequired => {
                f.write_str("Only a workbook that was opened from an .xlsb file can be saved as one (dc-snz.14). Save as .xlsx or .xlsm.")
            }
            Self::BinaryChangesNotModelled { detail, owner } => write!(
                f,
                "This change can't be saved in an .xlsb file yet: {detail} ({owner}). Save as .xlsx or .xlsm to keep it."
            ),
            Self::OnlyInBinary(what) => write!(f, "The workbook has {what} that is only kept in an .xlsb file. Save as .xlsb."),
            Self::ForeignModel => f.write_str("the model is not a revision of the loaded workbook"),
            Self::Part { part, error } => write!(f, "the part {part:?} could not be read: {error}"),
            Self::InvalidPart { part, detail } => {
                write!(f, "the part {part:?} cannot be rewritten: {detail}")
            }
            Self::EditInTable {
                part,
                table,
                row,
                column,
            } => write!(
                f,
                "{part}: the changed cell at row {row} column {column} lies in a header or totals row of the table {table:?}, which is not authored yet"
            ),
            Self::SharedSheetPart { part } => {
                write!(
                    f,
                    "two sheets are the part {part:?}, which the save would rewrite"
                )
            }
            Self::MacroSheetChanged { part } => write!(
                f,
                "the revision changes the Excel 4.0 macro sheet {part:?}, which is saved only as it was read"
            ),
            Self::PreservedSheetChanged { part, kind } => write!(
                f,
                "the revision changes the {kind} {part:?}, which is saved only as it was read"
            ),
            Self::FormulaTooLong {
                part,
                row,
                column,
                units,
            } => write!(
                f,
                "{part}: the formula set at row {row} column {column} is {units} UTF-16 code units, more than {}",
                crate::FORMULA_MAX_UTF16_CODE_UNITS
            ),
            Self::FormulaSyntax {
                part,
                row,
                column,
                message,
            } => write!(
                f,
                "{part}: the parser reads the formula set at row {row} column {column} with a diagnostic: {message}"
            ),
            Self::PackageTooLarge {
                bytes,
                entries,
                limit,
            } => write!(
                f,
                "the package would be {bytes} bytes in {entries} entries, over the limit of {limit} bytes or 65534 entries"
            ),
            Self::LayoutNotWritable { part } => write!(
                f,
                "the layout changed, but the view manifest {part:?} was not read and would be overwritten"
            ),
            Self::ValueWithoutFormula { part, row, column } => write!(
                f,
                "{part}: a calculated value was given for row {row} column {column}, which holds no formula"
            ),
            Self::LocatorNameTaken { part, name } => write!(
                f,
                "{part}: the locator name {name:?} is already a defined name of the workbook"
            ),
            Self::ErrorConstant {
                part,
                row,
                column,
                code,
            } => write!(
                f,
                "{part}: the error {code:?} set at row {row} column {column} is not a constant a file can hold"
            ),
            Self::StructuralNotMoved { part, what } => write!(
                f,
                "{part}: rows or columns were inserted or deleted, and {what} is not moved with them"
            ),
            Self::FormulaFileForm {
                part,
                row,
                column,
                error,
            } => write!(
                f,
                "{part}: the formula set at row {row} column {column} has no file form: {error:?}"
            ),
        }
    }
}

impl std::error::Error for SaveRefusal {}

/// An entry whose bytes the plan writes anew: a rewritten part, or one the save adds.
struct Written {
    name: Vec<u8>,
    method: Method,
    crc32: u32,
    size: u32,
    payload: Vec<u8>,
    flags: u16,
    time: u16,
    date: u16,
    made_by: u16,
    internal: u16,
    external: u32,
    comment: Vec<u8>,
}

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The language encoding flag: the name is UTF-8.
const FLAG_UTF8: u16 = 1 << 11;
/// The version of the ZIP specification an entry needs: 2.0, for deflate.
const VERSION_NEEDED: u16 = 20;
/// The DOS date of an added entry: 1980-01-01, the earliest a DOS date holds.
const DOS_DATE_1980: u16 = 0x0021;

impl Written {
    /// `content` compressed by `method`, with its CRC-32 and size; `None` when its size does not
    /// fit a ZIP entry without ZIP64 records.
    fn content(content: &[u8], method: Method) -> Option<(Vec<u8>, u32, u32)> {
        let size = u32::try_from(content.len()).ok()?;
        let payload = match method {
            Method::Stored => content.to_vec(),
            Method::Deflated => miniz_oxide::deflate::compress_to_vec(content, 6),
        };
        Some((payload, crc32::crc32(content), size))
    }

    /// A rewritten part: its source entry's name, timestamps, attributes and comment, and its
    /// compression method, with the new content.
    fn replacing(entry: &Entry, content: &[u8]) -> Option<Written> {
        let record = &entry.central_record;
        let name_len = usize::from(le16(record, 28));
        let extra_len = usize::from(le16(record, 30));
        let comment_len = usize::from(le16(record, 32));
        let comment_at = 46 + name_len + extra_len;
        let (payload, crc32, size) = Self::content(content, entry.method)?;
        Some(Written {
            name: record[46..46 + name_len].to_vec(),
            method: entry.method,
            crc32,
            size,
            payload,
            flags: le16(record, 8) & FLAG_UTF8,
            time: le16(record, 12),
            date: le16(record, 14),
            made_by: le16(record, 4),
            internal: le16(record, 36),
            external: le32(record, 38),
            comment: record[comment_at..comment_at + comment_len].to_vec(),
        })
    }

    /// A part the save adds, deflated.
    fn added(name: &str, content: &[u8]) -> Option<Written> {
        let (payload, crc32, size) = Self::content(content, Method::Deflated)?;
        Some(Written {
            name: name.as_bytes().to_vec(),
            method: Method::Deflated,
            crc32,
            size,
            payload,
            flags: if name.is_ascii() { 0 } else { FLAG_UTF8 },
            time: 0,
            date: DOS_DATE_1980,
            made_by: VERSION_NEEDED,
            internal: 0,
            external: 0,
            comment: Vec::new(),
        })
    }

    fn method_code(&self) -> u16 {
        match self.method {
            Method::Stored => 0,
            Method::Deflated => 8,
        }
    }

    fn local_header(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(30 + self.name.len());
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        for field in [
            VERSION_NEEDED,
            self.flags,
            self.method_code(),
            self.time,
            self.date,
        ] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        for field in [self.crc32, self.payload.len() as u32, self.size] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&(self.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&self.name);
        out
    }

    fn stored_len(&self) -> u64 {
        30 + self.name.len() as u64 + self.payload.len() as u64
    }

    fn central_len(&self) -> u64 {
        46 + self.name.len() as u64 + self.comment.len() as u64
    }

    fn central_record(&self, offset: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.central_len() as usize);
        out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        for field in [
            self.made_by,
            VERSION_NEEDED,
            self.flags,
            self.method_code(),
            self.time,
            self.date,
        ] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        for field in [self.crc32, self.payload.len() as u32, self.size] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        for field in [
            self.name.len() as u16,
            0,
            self.comment.len() as u16,
            0,
            self.internal,
        ] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&self.external.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&self.name);
        out.extend_from_slice(&self.comment);
        out
    }
}

/// The end-of-central-directory record of an archive of `count` entries whose central directory
/// is `size` bytes at `offset`, with the archive's `comment`.
fn end_record(count: u16, size: u32, offset: u32, comment: &[u8]) -> Vec<u8> {
    let mut end = Vec::with_capacity(22 + comment.len());
    end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    end.extend_from_slice(&[0, 0, 0, 0]);
    end.extend_from_slice(&count.to_le_bytes());
    end.extend_from_slice(&count.to_le_bytes());
    end.extend_from_slice(&size.to_le_bytes());
    end.extend_from_slice(&offset.to_le_bytes());
    end.extend_from_slice(&(comment.len() as u16).to_le_bytes());
    end.extend_from_slice(comment);
    end
}

/// A new archive of `entries` (name, content), in order, each written as a save writes a part it
/// adds ([`Written::added`]); `None` when an entry or the archive is too large for a ZIP without
/// ZIP64 records. The package of a new workbook ([`crate::blank_package`]) is made with it, and so
/// are the generated workbooks of `cargo xtask bench --growth`.
pub fn new_archive(entries: &[(&str, &[u8])]) -> Option<Vec<u8>> {
    let written: Vec<Written> = entries
        .iter()
        .map(|(name, content)| Written::added(name, content))
        .collect::<Option<_>>()?;
    archive_of(&written)
}

/// [`new_archive`] of entries made one at a time, so that only their compressed bytes are held
/// together. The first that can't be made ends it.
pub(crate) fn new_archive_from<E>(
    entries: impl Iterator<Item = Result<(String, Vec<u8>), E>>,
) -> Result<Option<Vec<u8>>, E> {
    let mut written = Vec::new();
    for entry in entries {
        let (name, content) = entry?;
        match Written::added(&name, &content) {
            Some(entry) => written.push(entry),
            None => return Ok(None),
        }
    }
    Ok(archive_of(&written))
}

fn archive_of(written: &[Written]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut offsets = Vec::with_capacity(written.len());
    for entry in written {
        offsets.push(u32::try_from(out.len()).ok()?);
        out.extend_from_slice(&entry.local_header());
        out.extend_from_slice(&entry.payload);
    }
    let directory_offset = u32::try_from(out.len()).ok()?;
    for (entry, offset) in written.iter().zip(offsets) {
        out.extend_from_slice(&entry.central_record(offset));
    }
    let directory_size = u32::try_from(out.len()).ok()? - directory_offset;
    let count = u16::try_from(written.len()).ok()?;
    out.extend_from_slice(&end_record(count, directory_size, directory_offset, &[]));
    Some(out)
}

/// One entry of the saved package.
enum Planned {
    /// The source entry at this index, copied as its stored bytes.
    Copy(usize),
    /// Bytes written anew, in place of the source entry at `source` or, for `None`, added.
    Write {
        source: Option<usize>,
        written: Written,
    },
}

impl Planned {
    fn stored_len(&self, entries: &[Entry]) -> u64 {
        match self {
            Planned::Copy(entry) => entries[*entry].span_len(),
            Planned::Write { written, .. } => written.stored_len(),
        }
    }

    fn central_len(&self, entries: &[Entry]) -> u64 {
        match self {
            Planned::Copy(entry) => entries[*entry].central_record.len() as u64,
            Planned::Write { written, .. } => written.central_len(),
        }
    }
}

/// How a snapshot will be written.
pub struct SavePlan {
    package: Arc<Package>,
    /// With what the written workbook is encrypted.
    encryption: Option<crate::encryption::Encryption>,
    /// The saved package's entries, in central directory order.
    entries: Vec<Planned>,
    /// The entries in the order their bytes are written, each with its offset.
    stored: Vec<(usize, u32)>,
    revision: Option<AuthoredRevision>,
    caches_dropped: usize,
    sheets_rewritten_for_caches: usize,
    values_written: usize,
    values_left_to_excel: usize,
}

impl SavePlan {
    /// The number of entries whose stored bytes the plan copies unchanged.
    pub fn copied_entries(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| matches!(entry, Planned::Copy(_)))
            .count()
    }
}

/// What a completed write produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveReceipt {
    /// Number of bytes emitted to the package sink.
    pub bytes_written: u64,
    /// The entries copied as their stored bytes.
    pub entries_copied: usize,
    /// The parts serialized anew: rewritten or added.
    pub parts_written: usize,
    /// The model revision saved; `None` for an opened package saved as opened.
    pub revision: Option<AuthoredRevision>,
    /// The formula cells the edit did not change whose file-cached result the save left out:
    /// after any authored edit, every one the caller gives no value for, since a cached result is
    /// not known to be current. A save with the values the engine calculated
    /// ([`crate::LoadedWorkbook::snapshot_with_results`], calc-host's save) writes them instead.
    pub caches_dropped: usize,
    /// The worksheet parts rewritten that hold no changed cell, only to leave out or replace
    /// their formulas' cached results.
    pub sheets_rewritten_for_caches: usize,
    /// The formula cells written with a supplied cached value; this count grants no freshness
    /// ([`crate::LoadedWorkbook::snapshot_with_values`]).
    pub values_written: usize,
    /// The formula cells of a save with values written without a cached value, for Excel to
    /// calculate when it opens the package (measured: Excel 16.0.20430 calculates an ordinary
    /// formula cell without `<v>` on open, and an array formula without one only under
    /// `fullCalcOnLoad`, which the save then sets, tests/fixtures/d1/excel-open.json): those the
    /// caller gave no value for (a formula it refused) and those whose value is #BUSY!, whose
    /// value metadata is not written.
    pub values_left_to_excel: usize,
    /// The bytes of the opened package that lie before its central directory in no entry's
    /// stored bytes (before the first entry, between entries or after the last), which the save
    /// did not write: it writes each entry's stored bytes, not the bytes around them. No entry
    /// reaches these bytes, so no part loses content, but a byte-level comparison with the opened
    /// package finds them gone: a save of the package as opened is this many bytes shorter.
    pub gap_bytes_dropped: u64,
}

/// Why a write failed. A source that failed a read or no longer holds an entry's stored bytes as
/// opened is found before the first byte is written, by the check [`write()`] makes of every entry
/// it copies, and the sink then holds nothing. A failure after that check (a sink that refuses
/// bytes, or a source that changes or fails while the write runs) leaves an incomplete package in
/// the sink, which must be discarded.
#[derive(Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The backing source failed a read.
    Source(SourceError),
    /// An entry's stored bytes in the source are no longer the bytes that were opened.
    SourceChanged {
        /// Name of the entry whose source changed after planning.
        entry: String,
    },
    /// The sink refused bytes.
    Sink(SinkError),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => write!(f, "the package source failed: {error}"),
            Self::SourceChanged { entry } => write!(
                f,
                "the stored bytes of the entry {entry:?} changed in the source since it was opened"
            ),
            Self::Sink(error) => write!(f, "the sink failed: {error}"),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<SourceError> for WriteError {
    fn from(error: SourceError) -> Self {
        WriteError::Source(error)
    }
}

/// The parts an edited binary save rewrites (dc-snz.14), with the count of formula results
/// written and of those left to Excel: an edit that sets or clears constants (never a formula)
/// is written by replacing the cells' constant or styled blank records (a cleared one by a blank
/// record, its style kept), adding records for new constants ([`crate::xlsb::write::insert_cells`]),
/// and replacing every
/// formula record's cached result with the caller's value
/// ([`crate::xlsb::write::rewrite_cells`]); every other record, the formulas' tokens and the
/// workbook part's name records among them, keeps its bytes. A formula the caller has no value
/// for (one it refused) keeps its record, and the workbook part asks Excel for a full calculation
/// on open (fFullCalcOnLoad), as an XML save leaves such a formula without a value for Excel to
/// calculate. A formula the edit enters (in place of a constant, a blank or a plain formula) is
/// written as a formula record with the tokens [`crate::xlsb::FormulaWriter`] writes for its file
/// form and DNA Calc's result as its cached value, when the encoder writes it and the caller has
/// its value; a dynamic-array formula is not. `None` for an edit beyond that (a formula the
/// encoder does not write, a definition, a structural or sheet change, a spill) and for a save
/// without the caller's values, or, without `results_only`, for one that changes no cell's content.
fn binary_changes(
    original: &Package,
    edit: &Edited,
    results_only: bool,
) -> Option<(BTreeMap<String, Vec<u8>>, usize, usize, bool)> {
    use crate::xlsb::write::{
        CellValue, Content, cell_keys, error_code, full_calc_on_load, insert_cells, rewrite_cells,
    };
    let (base, model) = (&edit.base, &edit.model);
    if edit
        .structural
        .as_ref()
        .is_some_and(|structural| !structural.edits.is_empty())
        || !edit.custom_xml.is_empty()
        || edit.calc_overrides != (None, None)
        || !edit.pivot_outputs.is_empty()
        || (!Arc::ptr_eq(base.definitions(), model.definitions())
            && base.definitions().without_arrays() != model.definitions().without_arrays())
        // An array formula gone is one over its cell alone (the cell's new content is checked
        // below); any other changed or removed array refuses the save.
        || base.definitions().arrays().any(|array| {
            let now = model.definitions().array(array.anchor());
            now != Some(array) && (now.is_some() || array.area().cell_count() != 1)
        })
        || base.sheets() != model.sheets()
        // A spill of more than one cell is written only where it fills the area of an array
        // formula the file holds unchanged: its members' records (formula records holding a
        // PtgExp to the anchor, for a legacy array and a dynamic one alike, features.xlsb D2 and
        // E2) take DNA Calc's values as their cached results.
        || edit.spills.iter().any(|(anchor, area)| {
            area.cell_count() > 1
                && !(base.definitions().array(*anchor).map(|array| array.area()) == Some(*area)
                    && base.definitions().array(*anchor) == model.definitions().array(*anchor))
        })
    {
        return None;
    }
    let values = edit.values.as_ref()?;
    let constant = |input: &CellInput| match input {
        CellInput::Number(number) => Some(CellValue::Number(number.get())),
        CellInput::Text(text) => Some(CellValue::Text(text.text().utf16_code_units().to_vec())),
        CellInput::Logical(value) => Some(CellValue::Logical(*value)),
        CellInput::Error(code) => error_code(code.excel_spelling()).map(CellValue::Error),
        CellInput::Formula(_) => None,
    };
    let result = |value: &CachedValue| match value {
        // A subnormal result is cached as zero, as Excel does (dc-vs2xl.5).
        CachedValue::Number(number) if number.get().is_subnormal() => Some(CellValue::Number(0.0)),
        CachedValue::Number(number) => Some(CellValue::Number(number.get())),
        CachedValue::Text(text) => Some(CellValue::Text(text.text().utf16_code_units().to_vec())),
        CachedValue::Logical(value) => Some(CellValue::Logical(*value)),
        CachedValue::Error(code) => error_code(code.excel_spelling()).map(CellValue::Error),
        CachedValue::Image(_) => None,
    };
    let mut sheets = Vec::with_capacity(edit.sheets.len());
    // Whether the set of formula cells changed: the calculation chain no longer holds.
    let mut formulas_removed = false;
    let mut writer: Option<crate::xlsb::FormulaWriter> = None;
    for sheet in edit.sheets.iter() {
        let mut constants = BTreeMap::new();
        // The sheet's dynamic-array forms (cell metadata index, BrtArrFmla flags) by the function
        // their call names, read once.
        let mut dynamic_forms: Option<BTreeMap<u32, (u32, u8)>> = None;
        for ((row, column), new) in diff::sheet_changes(base, model, sheet.id(), false) {
            let at = CellKey::new(sheet.id(), row, column).ok()?;
            let was_formula = matches!(base.cell(at), Some(CellInput::Formula(_)));
            // A constant before, a plain formula the edit replaced (the part's record says
            // whether it is one), or nothing (the part must hold a styled blank record there);
            // a constant or a formula after, or nothing (written as a blank record).
            match base.cell(at) {
                Some(CellInput::Formula(_)) | None => {}
                Some(old) => {
                    constant(old)?;
                }
            }
            let value = match new {
                Some(CellInput::Formula(formula)) => {
                    let form = file_form::held_file_form(
                        &formula,
                        model,
                        sheet.id(),
                    )
                    .ok()?;
                    if writer.is_none() {
                        writer = Some(crate::xlsb::FormulaWriter::new(original)?);
                    }
                    let writer = writer.as_ref()?;
                    let name = model.sheet_by_id(sheet.id())?.name().text().to_string_lossy();
                    let text = String::from_utf16(&form.text).ok()?;
                    let result = result(values.get(&at)?)?;
                    formulas_removed |= !was_formula;
                    if form.dynamic {
                        // Excel stores it as a dynamic array: written only as one call of a user
                        // function, in the single-cell array form of the sheet's own (a VBA call).
                        if dynamic_forms.is_none() {
                            let part = format!("{}.bin", sheet.part().name().strip_suffix(".xml")?);
                            dynamic_forms = Some(crate::xlsb::write::dynamic_array_forms(
                                &original.read_part(&part).ok()?,
                            ));
                        }
                        let tokens = writer.user_call(&text, &name)?;
                        // The form of the sheet's own call of the same function (its name record).
                        let called = u32::from_le_bytes(tokens.get(1..5)?.try_into().ok()?);
                        let (metadata, flags) = *dynamic_forms.as_ref()?.get(&called)?;
                        Some(Content::Array {
                            tokens,
                            result,
                            metadata,
                            flags,
                        })
                    } else {
                        Some(Content::Formula {
                            tokens: writer.tokens(&text, &name)?,
                            result,
                        })
                    }
                }
                Some(input) => {
                    formulas_removed |= was_formula;
                    Some(Content::Constant(constant(&input)?))
                }
                None => {
                    formulas_removed |= was_formula;
                    None
                }
            };
            constants.insert((row - 1, column - 1), value);
        }
        sheets.push((sheet, constants));
    }
    if sheets.iter().all(|(_, constants)| constants.is_empty())
        && (!results_only || base.layout() != model.layout() || base.view_part() != model.view_part())
    {
        return None;
    }
    // An array formula the edit removed is a single cell the save writes other content in (its
    // metadata and BrtArrFmla records go with it).
    for array in base.definitions().arrays() {
        if model.definitions().array(array.anchor()).is_some() {
            continue;
        }
        let at = array.anchor();
        let replaced = sheets.iter().any(|(sheet, constants)| {
            sheet.id() == at.sheet()
                && matches!(
                    constants.get(&(at.row() - 1, at.column() - 1)),
                    Some(None | Some(Content::Constant(_) | Content::Formula { .. }))
                )
        });
        if !replaced {
            return None;
        }
    }
    // An array formula the edit added, or entered over one of the same cells, is a single cell the save writes in Excel's
    // array form.
    for array in model.definitions().arrays() {
        let at = array.anchor();
        let entered = sheets
            .iter()
            .any(|(sheet, constants)| sheet.id() == at.sheet() && constants.contains_key(&(at.row() - 1, at.column() - 1)));
        if !entered && base.definitions().array(at) == Some(array) {
            continue;
        }
        let written = array.area().cell_count() == 1
            && sheets.iter().any(|(sheet, constants)| {
                sheet.id() == at.sheet()
                    && matches!(
                        constants.get(&(at.row() - 1, at.column() - 1)),
                        Some(Some(Content::Array { .. }))
                    )
            });
        if !written {
            return None;
        }
    }
    let mut parts = BTreeMap::new();
    let (mut written, mut left) = (0, 0);
    for (sheet, constants) in sheets {
        let mut cached = BTreeMap::new();
        // The members of the sheet's spills, past their anchors.
        for (anchor, area) in edit.spills.iter() {
            if anchor.sheet() != sheet.id() || area.cell_count() < 2 {
                continue;
            }
            let (first, last) = (area.first(), area.last());
            for row in first.row()..=last.row() {
                for column in first.column()..=last.column() {
                    let member = CellKey::new(sheet.id(), row, column).ok()?;
                    if member == *anchor || constants.contains_key(&(row - 1, column - 1)) {
                        continue;
                    }
                    match values.get(&member) {
                        Some(value) => {
                            cached.insert((row - 1, column - 1), result(value)?);
                        }
                        None => left += 1,
                    }
                }
            }
        }
        for page in model.pages(sheet.id()).into_iter().flatten() {
            for (row, column, input) in page.iter() {
                // A formula the edit entered is written whole, its result with it.
                if matches!(input, CellInput::Formula(_))
                    && !constants.contains_key(&(row - 1, column - 1))
                {
                    let at = CellKey::new(sheet.id(), row, column).ok()?;
                    match values.get(&at) {
                        Some(value) => {
                            cached.insert((row - 1, column - 1), result(value)?);
                        }
                        None => left += 1,
                    }
                }
            }
        }
        let name = format!("{}.bin", sheet.part().name().strip_suffix(".xml")?);
        let source = original.read_part(&name).ok()?;
        // A cell the part holds a record of has it replaced; a new constant elsewhere is added
        // with the style the sheet gives the cell (its row's or column's).
        let held = cell_keys(&source).ok()?;
        let (replaced, new): (BTreeMap<_, _>, BTreeMap<_, _>) = constants
            .into_iter()
            .partition(|(at, _)| held.contains(at));
        let added: BTreeMap<_, _> = new
            .into_iter()
            .filter_map(|((row, column), value)| {
                Some(((row, column), (value?, sheet.style(row + 1, column + 1))))
            })
            .collect();
        let entered = replaced
            .values()
            .flatten()
            .chain(added.values().map(|(content, _)| content))
            .filter(|content| matches!(content, Content::Formula { .. } | Content::Array { .. }))
            .count();
        let rewritten = rewrite_cells(&source, &replaced, &cached).ok()?;
        let rewritten = insert_cells(&rewritten, &added).ok()?;
        if rewritten != source {
            written += cached.len() + entered;
            parts.insert(name, rewritten);
        }
    }
    if left > 0 {
        let workbook = crate::xlsb::binary_workbook(original)?;
        let source = original.read_part(&workbook).ok()?;
        parts.insert(workbook, full_calc_on_load(&source).ok()?);
    }
    Some((parts, written, left, formulas_removed))
}

/// The parts of a binary save written back from the SpreadsheetML ones that `changes` holds, or what in them the
/// writer does not write ([`crate::xlsb::back`]).
fn binary_parts(
    original: &Package,
    converted: &Package,
    edit: &Edited,
    changes: &author::Changes,
) -> Result<crate::xlsb::back::Parts, String> {
    let edits = edit.structural.as_ref().map_or(&[][..], |structural| &structural.edits);
    let of = |sheet: &str| {
        let sheet = edit.model.sheets().iter().find(|held| held.name().text().to_string_lossy() == sheet);
        sheet.and_then(|sheet| structural::SheetMoves::of(edits, sheet.id()))
    };
    let any = |sheet: &str| of(sheet).is_some();
    let area = |sheet: &str, area: crate::xlsb::back::Area| {
        let Some(moves) = of(sheet) else { return Some(area) };
        let (rows, columns) = (area.rows, area.columns);
        let to = moves.area((rows.0 + 1, columns.0 + 1, rows.1 + 1, columns.1 + 1))?;
        Some(crate::xlsb::back::Area { rows: (to.0 - 1, to.2 - 1), columns: (to.1 - 1, to.3 - 1) })
    };
    let plan = crate::xlsb::back::Plan {
        rewritten: &changes.rewritten,
        added: &changes.added,
        removed: &changes.removed,
        content_types: changes.content_types.as_deref(),
        moves: (!edits.is_empty()).then_some(crate::xlsb::back::Moves { area: &area, any: &any }),
    };
    crate::xlsb::back::rewrite(original, converted, &plan, &|part, write| {
        let Some(sheet) = edit.sheets.iter().find(|sheet| sheet.part().name() == part) else {
            // A new sheet: every cell is new.
            return write(&crate::xlsb::back::Source { back: &|_| None, moved: false, formula: &|_| None });
        };
        let formula = |(row, column): (u32, u32)| {
            let at = CellKey::new(sheet.id(), row + 1, column + 1).ok()?;
            let Some(CellInput::Formula(formula)) = edit.model.cell(at) else { return None };
            let form = file_form::held_file_form(formula, &edit.model, sheet.id()).ok()?;
            String::from_utf16(&form.text).ok()
        };
        let moves = structural::SheetMoves::of(edits, sheet.id());
        let back = |at: (u32, u32)| match &moves {
            Some(moves) => moves.back((at.0 + 1, at.1 + 1)).map(|from| (from.0 - 1, from.1 - 1)),
            None => Some(at),
        };
        write(&crate::xlsb::back::Source { back: &back, moved: moves.is_some(), formula: &formula });
    })
}

/// A worksheet part's binary index (MS-XLSB's Binary Index part: where the rows of the sheet
/// part lie, offsets a rewritten part no longer keeps). It only speeds up reading (the converter
/// reads none of it).
const XL_BINARY_INDEX: &str = "http://schemas.microsoft.com/office/2006/relationships/xlBinaryIndex";

/// Whether a save asks for protection or the display of objects, which a binary save writes in records of their own.
fn protects(views: &SaveViews) -> bool {
    !views.protections.is_empty()
        || !views.edit_ranges.is_empty()
        || views.book_protection.is_some()
        || views.display_objects.is_some()
}

/// Writes the document properties and custom XML of a save, which are the same XML parts in both kinds of file.
fn describe(
    package: &Package,
    workbook: &str,
    policy: &SavePolicy,
    changes: &mut author::Changes,
) -> Result<(), SaveRefusal> {
    if let Some(properties) = &policy.properties {
        let held = crate::load::document_properties(package).map_err(|error| SaveRefusal::InvalidPart {
            part: "docProps".into(),
            detail: error.to_string(),
        })?;
        document_properties::write(package, &held, properties, changes)?;
    }
    if let Some(theme) = &policy.theme {
        theme_part::write(package, workbook, theme, changes)?;
    }
    if let Some(items) = &policy.custom_xml_parts {
        custom_xml_parts::write(package, workbook, items, changes)?;
    }
    Ok(())
}

/// Writes the protection and the display of objects that `views` ask for in a binary save's parts.
fn protect_binary(
    original: &Package,
    workbook: &str,
    edit: &Edited,
    views: &SaveViews,
    changes: &mut author::Changes,
) -> Result<(), SaveRefusal> {
    use crate::xlsb::protection;
    panes::validate(views, &edit.model)?;
    let mut rewrite = |part: String, new: &dyn Fn(&[u8]) -> Result<Vec<u8>, String>| {
        let held = match changes.rewritten.remove(&part) {
            Some(bytes) => bytes,
            None => original.read_part(&part).map_err(|error| SaveRefusal::Part { part: part.clone(), error })?,
        };
        let bytes = new(&held).map_err(|detail| SaveRefusal::InvalidPart { part: part.clone(), detail })?;
        changes.rewritten.insert(part, bytes);
        Ok(())
    };
    let sheets: BTreeSet<_> = views.protections.keys().chain(views.edit_ranges.keys()).copied().collect();
    for id in sheets {
        let sheet = edit.sheets.iter().find(|sheet| sheet.id() == id);
        let name = sheet
            .filter(|sheet| sheet.preserved_kind().is_none() && !sheet.is_macro_sheet())
            .and_then(|sheet| sheet.part().name().strip_suffix(".xml"))
            .ok_or_else(|| SaveRefusal::BinaryChangesNotModelled {
                detail: "protection of a sheet of another kind".to_owned(),
                owner: "dc-snz.14",
            })?;
        let own = views.protections.get(&id).map(Option::as_ref);
        let ranges = views.edit_ranges.get(&id).map(Vec::as_slice);
        rewrite(format!("{name}.bin"), &|part| protection::rewrite_sheet(part, own, ranges))?;
    }
    if let Some(own) = &views.book_protection {
        rewrite(workbook.to_owned(), &|part| protection::rewrite_book(part, own.as_ref()))?;
    }
    if let Some(display) = views.display_objects {
        rewrite(workbook.to_owned(), &|part| protection::rewrite_display_objects(part, display))?;
    }
    Ok(())
}

/// Leaves out the part `source` relates to by `kind` (a rewritten sheet's binary index, the
/// calculation chain), with that relationship and the part's content type; nothing when there is
/// none.
fn drop_related_part(
    original: &Package,
    source: &str,
    kind: &str,
    changes: &mut author::Changes,
) -> Option<()> {
    let Some(part) = crate::load::workbook_part_of(original, source, kind).ok()? else {
        return Some(());
    };
    let relationships = original.relationships_of(Some(source))?;
    let xml = match changes.rewritten.get(relationships.part()) {
        Some(bytes) => crate::xml::XmlPart::new(
            relationships.part().to_owned(),
            bytes.clone(),
            crate::xml::XmlLimits::default(),
        ),
        None => original.read_xml(relationships.part()).ok()?,
    };
    changes.rewritten.insert(
        relationships.part().to_owned(),
        parts::relationships(&xml, Some(kind), &[]).ok()?,
    );
    let types = match changes.content_types.take() {
        Some(bytes) => crate::xml::XmlPart::new(
            crate::opc::CONTENT_TYPES_ENTRY.into(),
            bytes,
            crate::xml::XmlLimits::default(),
        ),
        None => original.content_types_xml().ok()?,
    };
    changes.content_types = Some(parts::content_types(&types, Some(&part), &[]).ok()?);
    if original.part(&part).is_some() {
        changes.removed.push(part);
    }
    Some(())
}

/// The workbook part the package's officeDocument relationship names.
fn workbook_part_named(package: &Package) -> Result<&str, SaveRefusal> {
    package
        .relationships_of(None)
        .and_then(|r| {
            r.items()
                .iter()
                .find(|r| r.kind.ends_with("/officeDocument"))
        })
        .and_then(|r| r.resolved.as_deref())
        .ok_or_else(|| SaveRefusal::InvalidPart {
            part: "_rels/.rels".into(),
            detail: "missing workbook relationship".into(),
        })
}

/// Plans the save of `snapshot` under `policy`. Every entry the save does not rewrite is copied,
/// in the order its bytes were stored. For a revision of a loaded workbook whose cells differ from
/// the loaded ones, the changed worksheet parts, the shared strings, the workbook part and, when
/// the set of formula cells changed, the relationships and content types without the calculation
/// chain are serialized here; for one whose skin layout differs, the view manifest (rewritten, or
/// added with its item properties, its relationships, a relationship from the workbook part and
/// its content types) and the workbook part's locator names; for a snapshot carrying a changed VBA
/// project ([`DocumentSnapshot::with_vba_project`]), the project part. A refusal comes before any
/// of it is written.
pub fn prepare_save(
    snapshot: &DocumentSnapshot,
    policy: &SavePolicy,
) -> Result<SavePlan, SaveRefusal> {
    let converted = &snapshot.package;
    // What a binary save writes beside the cells. The window's position is not written with it, as with changed cells.
    let mut beside = author::Changes::default();
    let binary = converted.original_binary().filter(|_| policy.format == SaveFormat::Xlsb);
    if let Some(original) = binary {
        describe(original, workbook_part_named(original)?, policy, &mut beside)?;
    }
    let protected = policy.views.as_deref().filter(|views| protects(views));
    let alone = binary.is_none() || protected.is_none() && !beside.touches_parts();
    let mut changes = match &snapshot.edit {
        // A binary save keeps the source's records; only an XML one writes held literal-name
        // calls as Excel's XML save does (dc-snz.10).
        Some(edit) => author::plan(
            converted,
            edit,
            policy.views.as_deref().filter(|_| alone),
            policy.format != SaveFormat::Xlsb,
        )?,
        None if policy.views.is_some() => {
            return Err(SaveRefusal::WindowView {
                detail: "Window saving needs a loaded model".into(),
                owner: "dc-971p.16",
            });
        }
        None => author::Changes::default(),
    };
    if policy.format != SaveFormat::Xlsb {
        describe(converted, workbook_part_named(converted)?, policy, &mut changes)?;
    }
    if policy.format != SaveFormat::Xlsb {
        deleted_sheets::write(&mut changes);
    }
    if let Some(settings) = &policy.settings {
        let workbook = workbook_part_named(converted)?;
        let sheets = snapshot.edit.as_ref().map_or_else(Vec::new, |edit| sheets::expanded(converted, workbook, &edit.sheets, &edit.model));
        // The binary format keeps a broken link in its list, as Excel keeps one that a name still uses.
        let settings = match policy.format {
            SaveFormat::Xlsb => &crate::BookSettings { broken_links: BTreeSet::new(), ..settings.as_ref().clone() },
            _ => settings.as_ref(),
        };
        book_settings::write(converted, workbook, settings, &sheets, snapshot.edit.as_ref().map(|edit| edit.model.as_ref()), &mut changes)?;
    }
    if policy.format != SaveFormat::Xlsb
        && let Some(relocation) = &policy.relocation
    {
        relocate::links(converted, &mut changes, relocation)?;
    }
    if policy.format != SaveFormat::Xlsb
        && let Some(what) = crate::xlsb::unread_part(converted, |_| true)
    {
        return Err(SaveRefusal::OnlyInBinary(what));
    }
    if let SaveFormat::Spreadsheet(format) = policy.format {
        let relationship = workbook_part_named(converted)?;
        if !format.macro_enabled() && policy.drop_macros {
            leave_macros_out(converted, relationship, &mut changes)?;
        }
        if !format.macro_enabled()
            && (!policy.drop_macros && crate::vba::has_project(converted, relationship)
                || converted.parts().iter().filter(|p| !changes.removed.iter().any(|gone| gone == p.name())).any(|p| {
                    p.content_type().is_some_and(|t| {
                        t.to_ascii_lowercase().contains("macrosheet")
                            || t.to_ascii_lowercase().contains("vbaproject")
                    })
                }))
        {
            return Err(SaveRefusal::MacroLoss { owner: "dc-bctq" });
        }
        let xml = match changes.content_types.take() {
            Some(bytes) => crate::xml::XmlPart::new(
                crate::opc::CONTENT_TYPES_ENTRY.into(),
                bytes,
                crate::xml::XmlLimits::default(),
            ),
            None => converted
                .content_types_xml()
                .map_err(|error| SaveRefusal::Part {
                    part: crate::opc::CONTENT_TYPES_ENTRY.into(),
                    error,
                })?,
        };
        changes.content_types = Some(parts::content_types(
            &xml,
            Some(relationship),
            &[(relationship, format.content_type())],
        )?);
    }
    let package = match policy.format {
        SaveFormat::Xml | SaveFormat::Spreadsheet(_) => converted,
        SaveFormat::Xlsb => {
            let original = converted
                .original_binary()
                .ok_or(SaveRefusal::BinarySourceRequired)?;
            let refusal = |detail: String| SaveRefusal::BinaryChangesNotModelled { detail, owner: "dc-snz.14" };
            if snapshot.edit.as_ref().is_some_and(|edit| !edit.active_x.places.is_empty()) {
                return Err(refusal("a control that moved".to_owned()));
            }
            if snapshot.edit.as_ref().is_some_and(|edit| edit.sheets.iter().any(|sheet| !edit.active_x_gone(sheet.id()).is_empty())) {
                return Err(refusal("a control that was deleted".to_owned()));
            }
            if snapshot.edit.as_ref().is_some_and(|edit| edit.model.sheets().iter().any(|sheet| !edit.active_x_new(sheet.id()).is_empty())) {
                return Err(refusal("a control that a macro made".to_owned()));
            }
            let mut formulas_removed = false;
            if changes.touches_parts() {
                let edit = snapshot.edit.as_ref().ok_or_else(|| refusal("a changed part".to_owned()))?;
                if let Some((parts, written, left, removed)) = binary_changes(original, edit, !alone) {
                    beside.rewritten.extend(parts);
                    (beside.values_written, beside.values_left_to_excel, formulas_removed) = (written, left, removed);
                } else {
                    let parts = binary_parts(original, converted, edit, &changes).map_err(refusal)?;
                    beside = author::Changes {
                        rewritten: parts.rewritten,
                        added: parts.added,
                        removed: parts.removed,
                        content_types: parts.content_types,
                        values_written: changes.values_written,
                        values_left_to_excel: changes.values_left_to_excel,
                        ..author::Changes::default()
                    };
                    describe(original, workbook_part_named(original)?, policy, &mut beside)?;
                    // The order of calculation speeds Excel up only: Excel makes it anew.
                    formulas_removed = true;
                }
            }
            changes = beside;
            if let Some(relocation) = &policy.relocation {
                relocate::links(original, &mut changes, relocation)?;
            }
            let workbook = workbook_part_named(original)?;
            if let (Some(views), Some(edit)) = (protected, &snapshot.edit) {
                protect_binary(original, workbook, edit, views, &mut changes)?;
            }
            let sheets: Vec<String> =
                changes.rewritten.keys().filter(|name| name.starts_with("xl/worksheets/") && name.ends_with(".bin")).cloned().collect();
            sheets
                .iter()
                .map(|sheet| (sheet.as_str(), XL_BINARY_INDEX))
                // A formula cell gone, the calculation chain goes, as an XML save drops it.
                .chain(formulas_removed.then_some((workbook, author::CALC_CHAIN)))
                .try_for_each(|(source, kind)| drop_related_part(original, source, kind, &mut changes))
                .ok_or_else(|| refusal("a part's relationships".to_owned()))?;
            original
        }
    };
    if let Some(project) = snapshot
        .edit
        .as_ref()
        .and_then(|edit| edit.vba_project.as_ref())
    {
        let workbook = workbook_part_named(package)?;
        let part = crate::vba::part_name(package, workbook)
            .map_err(|error| error.to_string())
            .map_err(|detail| SaveRefusal::InvalidPart {
                part: workbook.to_owned(),
                detail: format!("the changed VBA project cannot be written: {detail}"),
            })?;
        match part {
            // A save without macros has left the part out.
            Some(part) if changes.removed.iter().any(|gone| gone == part) => {}
            Some(part) => {
                changes.rewritten.insert(part.to_owned(), project.to_vec());
            }
            // The first macro of the workbook.
            None if matches!(policy.format, SaveFormat::Xlsb) || matches!(policy.format, SaveFormat::Spreadsheet(format) if format.macro_enabled()) => {
                let part = "xl/vbaProject.bin";
                changes.added.push((part.to_owned(), project.to_vec()));
                parts::ensure_content_type(package, &mut changes, part, crate::vba::VBA_PROJECT_CONTENT_TYPE)?;
                parts::ensure_relationship(package, &mut changes, workbook, crate::vba::VBA_PROJECT, part)?;
            }
            None => {}
        }
    }
    for (part, state) in snapshot.edit.iter().flat_map(|edit| edit.active_x.states.iter()) {
        if package.part(part).is_some() && !changes.removed.contains(part) {
            changes.rewritten.insert(part.clone(), state.clone());
        }
    }
    if let Some(edit) = snapshot.edit.as_ref().filter(|_| policy.format != SaveFormat::Xlsb) {
        for sheet in sheets::expanded(package, &edit.workbook_part, &edit.sheets, &edit.model) {
            let places: BTreeMap<_, _> = edit.active_x.places.iter()
                .filter(|((own, id), _)| *own == sheet.id() && !edit.active_x.added.iter().any(|(at, new)| at == own && new.id == *id))
                .map(|((_, id), place)| (*id, place))
                .collect();
            let part = sheet.part().name();
            if !places.is_empty() && !changes.removed.iter().any(|removed| removed == part) {
                controls_edit::place_active_x(package, part, &places, &mut changes)?;
            }
            let gone = edit.active_x_gone(sheet.id());
            if !gone.is_empty() && !changes.removed.iter().any(|removed| removed == part) {
                controls_edit::drop_active_x(package, &edit.workbook_part, part, &gone, &mut changes)?;
            }
            let new = edit.active_x_new(sheet.id());
            if !new.is_empty() && !changes.removed.iter().any(|removed| removed == part) {
                controls_new::add(package, &edit.workbook_part, part, &new, &mut changes)?;
            }
        }
    }
    let archive = package.archive();
    let mut new_content: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for (name, content) in changes.rewritten {
        let part = package
            .part(&name)
            .expect("a rewritten part is a part of the package");
        new_content.insert(part.entry(), content);
    }
    if let Some(content) = changes.content_types {
        new_content.insert(package.content_types_entry(), content);
    }
    let removed: BTreeSet<usize> = changes
        .removed
        .iter()
        .filter_map(|name| package.part(name).map(|part| part.entry()))
        .collect();
    let too_large = |bytes: u64, entries: usize| SaveRefusal::PackageTooLarge {
        bytes,
        entries,
        limit: policy.max_package_bytes.min(u64::from(u32::MAX)),
    };
    let mut entries = Vec::with_capacity(archive.entries.len() + changes.added.len());
    for (index, entry) in archive.entries.iter().enumerate() {
        if removed.contains(&index) {
            continue;
        }
        entries.push(match new_content.remove(&index) {
            Some(content) => Planned::Write {
                source: Some(index),
                written: Written::replacing(entry, &content)
                    .ok_or_else(|| too_large(content.len() as u64, archive.entries.len()))?,
            },
            None => Planned::Copy(index),
        });
    }
    for (name, content) in &changes.added {
        entries.push(Planned::Write {
            source: None,
            written: Written::added(name, content)
                .ok_or_else(|| too_large(content.len() as u64, archive.entries.len()))?,
        });
    }
    // Entries copied or rewritten keep the order their source's bytes were stored in; added ones
    // follow.
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&index| match &entries[index] {
        Planned::Copy(entry)
        | Planned::Write {
            source: Some(entry),
            ..
        } => (0, u64::from(archive.entries[*entry].local_offset)),
        Planned::Write { source: None, .. } => (1, index as u64),
    });
    let mut offset: u64 = 0;
    let mut placements = Vec::with_capacity(entries.len());
    for index in order {
        placements.push((index, offset));
        offset += entries[index].stored_len(&archive.entries);
    }
    let directory: u64 = entries
        .iter()
        .map(|entry| entry.central_len(&archive.entries))
        .sum();
    let total = offset + directory + 22 + archive.comment.len() as u64;
    let limit = policy.max_package_bytes.min(u64::from(u32::MAX));
    if total > limit || entries.len() >= usize::from(u16::MAX) {
        return Err(too_large(total, entries.len()));
    }
    let stored = placements
        .into_iter()
        .map(|(index, offset)| (index, offset as u32))
        .collect();
    let encryption = match policy.settings.as_ref().and_then(|settings| settings.password.as_ref()).map(|own| own.0.as_str()) {
        None => package.encryption().cloned(),
        Some("") => None,
        Some(password) => Some(crate::encryption::Encryption::with_password(password)),
    };
    Ok(SavePlan {
        encryption,
        package: Arc::clone(package),
        entries,
        stored,
        revision: snapshot.edit.as_ref().map(|edit| edit.model.revision()),
        caches_dropped: changes.caches_dropped,
        sheets_rewritten_for_caches: changes.sheets_rewritten_for_caches,
        values_written: changes.values_written,
        values_left_to_excel: changes.values_left_to_excel,
    })
}

struct Counted<'a> {
    out: &'a mut dyn PackageWrite,
    written: u64,
}

impl Counted<'_> {
    fn put(&mut self, bytes: &[u8]) -> Result<(), WriteError> {
        self.out.write_all(bytes).map_err(WriteError::Sink)?;
        self.written += bytes.len() as u64;
        Ok(())
    }
}

/// Reads the stored bytes of every entry the plan copies, in stored order, and checks that each
/// still has the CRC-32 it had when the package was opened.
fn check_copied(plan: &SavePlan) -> Result<(), WriteError> {
    let source = plan.package.source();
    let archive = plan.package.archive();
    for &(index, _) in &plan.stored {
        let Planned::Copy(entry) = &plan.entries[index] else {
            continue;
        };
        let entry = &archive.entries[*entry];
        if zip::span_crc(source, entry)? != entry.span_crc {
            return Err(WriteError::SourceChanged {
                entry: entry.name.clone(),
            });
        }
    }
    Ok(())
}

/// Writes the plan's package to `out`, front to back: each entry's bytes in stored order, copied
/// from the source in chunks or written from the plan, then the central directory and the end
/// record. Before the first byte, every entry the plan copies is read and checked against the
/// CRC-32 its stored bytes had when the package was opened; each is checked again as it is
/// copied.
///
/// A workbook that was opened with a password is written encrypted with the same password, or with the one it has got since.
pub fn write(plan: SavePlan, out: &mut dyn PackageWrite) -> Result<SaveReceipt, WriteError> {
    let Some(encryption) = plan.encryption.clone() else {
        return write_package(plan, out);
    };
    let mut package = Vec::new();
    let mut receipt = write_package(plan, &mut package)?;
    let encrypted = encryption
        .encrypt(&package)
        .ok_or_else(|| SinkError::new("the workbook is too large to be saved with a password"))
        .map_err(WriteError::Sink)?;
    out.write_all(&encrypted).map_err(WriteError::Sink)?;
    receipt.bytes_written = encrypted.len() as u64;
    Ok(receipt)
}

fn write_package(plan: SavePlan, out: &mut dyn PackageWrite) -> Result<SaveReceipt, WriteError> {
    check_copied(&plan)?;
    let package = &plan.package;
    let source = package.source();
    let archive = package.archive();
    let mut sink = Counted { out, written: 0 };
    let mut offsets = vec![0u32; plan.entries.len()];
    for &(index, offset) in &plan.stored {
        offsets[index] = offset;
        match &plan.entries[index] {
            Planned::Copy(entry) => {
                let entry = &archive.entries[*entry];
                let mut crc = Crc32::new();
                zip::each_chunk(
                    source,
                    u64::from(entry.local_offset),
                    entry.span_end,
                    |chunk| {
                        crc.update(chunk);
                        sink.put(chunk)
                    },
                )?;
                if crc.finish() != entry.span_crc {
                    return Err(WriteError::SourceChanged {
                        entry: entry.name.clone(),
                    });
                }
            }
            Planned::Write { written, .. } => {
                sink.put(&written.local_header())?;
                sink.put(&written.payload)?;
            }
        }
    }
    let directory_offset = sink.written;
    for (planned, offset) in plan.entries.iter().zip(&offsets) {
        match planned {
            Planned::Copy(entry) => {
                let mut record = archive.entries[*entry].central_record.clone();
                record[CENTRAL_LOCAL_OFFSET_AT..CENTRAL_LOCAL_OFFSET_AT + 4]
                    .copy_from_slice(&offset.to_le_bytes());
                sink.put(&record)?;
            }
            Planned::Write { written, .. } => sink.put(&written.central_record(*offset))?,
        }
    }
    let directory_size = sink.written - directory_offset;
    // prepare_save refused a package past 4 GiB - 1 byte, so both fit the 32-bit fields.
    sink.put(&end_record(
        plan.entries.len() as u16,
        directory_size as u32,
        directory_offset as u32,
        &archive.comment,
    ))?;
    let entries_copied = plan.copied_entries();
    Ok(SaveReceipt {
        bytes_written: sink.written,
        entries_copied,
        parts_written: plan.entries.len() - entries_copied,
        revision: plan.revision,
        caches_dropped: plan.caches_dropped,
        sheets_rewritten_for_caches: plan.sheets_rewritten_for_caches,
        values_written: plan.values_written,
        values_left_to_excel: plan.values_left_to_excel,
        gap_bytes_dropped: archive.unreferenced_bytes,
    })
}
