use crate::grid::{Area, Key, Sheet};
use crate::{AnchorId, Bound, CalcGeneration, ChangeKind, DocId, EntryId, HistoryEntry, RawValue, Revision, Selection, SelectionCause, SourceRef, Stamp, Target, UnderlineStyle, UnitId, ViewId, WatchId, WorkbookId, BorderSide, BorderStroke, FillHandleChoice};
use serde::{Deserialize, Serialize};
use serde_json::Value;




#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provenance {
    Empty,
    Literal,
    Calculated {
        calc: CalcGeneration,
    },
    AsSaved,
    External {
        source: String,
        observed_at: Option<u64>,
    },
    Stale {
        since: Revision,
        cause: StaleCause,
    },
    Refused {
        owner: String,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaleCause {
    ManualMode,
    Calculating,
    CalcFailed,
    Cancelled,
    CircularHold,
    SourceUnavailable,
    UnrefreshedPivotCache { source_revision: Revision },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown<T> {
    pub value: T,
    pub provenance: Provenance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartialWhy {
    Budget,
    Window,
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Coverage {
    Complete,
    Partial {
        done: u64,
        total: Option<u64>,
        why: PartialWhy,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer<T> {
    pub stamp: Stamp,
    pub coverage: Coverage,
    pub body: T,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Evidence<T> {
    Observed {
        observer: String,
        at: Stamp,
        body: T,
    },
    Derived {
        from: Derivation,
        at: Stamp,
        body: T,
    },
    Unavailable {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Derivation {
    Dependencies,
    Contributions,
    Structure,
    FileInventory,
    ExpressionStructure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    pub cells: u64,
    pub nodes: u64,
    pub edges: u64,
    pub bytes: u64,
    pub millis: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Capability {
    Workbook,
    Vba,
    NativeAddins,
    ComRtd,
    NativeFileDialogs,
    ExcelClipboardFormats,
    Printing,
    /// A workbook opens beside the others that are open, and [`Operation::CloseWorkbook`] closes one. Without it the
    /// workbook that opens takes the place of the one on show. New in 1.84.
    WorkbooksBeside,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    RequiresWorkbook {
        reason: String,
        route: crate::FormulaLink,
    },
    NotModelled {
        owner: String,
        what: String,
    },
    NotAvailableHere {
        capability: Capability,
        route: Option<String>,
    },
    Conflict {
        base: Revision,
        conflicts: Vec<Target>,
        /// The inputs at review and at refusal, when both revisions are retained.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        diffs: Vec<ModelWriteDiff>,
    },
    Invalid {
        reason: String,
    },
    StaleSelection,
    ReadOnly,
    Protected(SourceRef),
    Validation {
        target: SourceRef,
        reason: String,
    },
    Excel {
        reason: String,
    },
    OverBudget {
        counts: Budget,
        alternatives: Vec<String>,
    },
    PolicyRefused,
    Irreversible {
        reason: String,
    },
    /// The envelope's framing stamp is not [`crate::SCHEMA_VERSION`].
    SchemaMismatch {
        expected: u32,
        received: u32,
    },
    Transport(String),
    /// A request arrived before [`crate::WorkbookRequest::Hello`]. The host speaks `major.minor`.
    /// A page that gets this is older than its host and should be reloaded.
    HelloRequired {
        major: u32,
        minor: u32,
    },
    /// The two sides speak different contract majors.
    ContractMismatch {
        expected: u32,
        received: u32,
    },
    /// The message holds a variant this connection did not negotiate: it needs contract minor
    /// `minor` and, when named, `feature`.
    NotNegotiated {
        what: String,
        minor: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feature: Option<String>,
    },
    /// An answer or input for a surface was not taken, and resumed nothing.
    SurfaceRefused {
        id: crate::SurfaceId,
        why: crate::SurfaceFault,
    },
    /// The sheet or the workbook's structure is protected with a password, or a file needs one to open, and none
    /// came. Nothing changed.
    PasswordNeeded,
    /// The password is not the one it is protected with. Nothing changed.
    WrongPassword,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub read_only: bool,
    pub supported: Vec<Capability>,
    pub platform_reserved_chords: Vec<String>,
    /// Who the connection acts as, from the host's `connect`. Absent where no connection is
    /// described, as in [`WorkbookSummary`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::Origin>,
    /// What the connection may do with a change, from the host's `connect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<WritePolicy>,
}

impl Refusal {
    /// Whether the refusal means the page and its host are different builds, so reloading the
    /// page is the way forward.
    pub fn offers_reload(&self) -> bool {
        matches!(self, Self::SchemaMismatch { .. } | Self::HelloRequired { .. } | Self::ContractMismatch { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interest {
    Area(Area),
    Areas(Vec<Area>),
    Sheet(Sheet),
    Selection,
    Anchors(Vec<AnchorId>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WorkbookQuery {
    Summary,
    CloseSummary,
    Census {
        scope: SourceRef,
    },
    Inventory {
        kinds: Vec<crate::InventoryKind>,
    },
    Structure {
        scope: SourceRef,
    },
    ReferenceOperands {
        at: Key,
    },
    DataEdge { at: Key, direction: crate::grid::Direction },
    ColumnEntries { at: Key, use_validation: bool },
    /// The list of the PivotTable arrow at `at`: the items of `field`, or of the arrow's first field. New in 1.38.
    PivotItems { at: Key, #[serde(default)] field: Option<u32> },
    /// The calculated items of the PivotTable at `at`, with the items of the row or column field whose label is there.
    /// New in 1.92.
    PivotItemFormulas { at: Key },
    /// The report filters of the PivotTable at `at`, with their items. New in 1.92.
    PivotPages { at: Key },
    /// The texts whose widths decide the columns of the sheet that `ModelChange::ShowPivotDetail` makes. New in 1.40.
    PivotDetail { at: Key },
    /// The texts whose widths decide the columns of the PivotTables that the last change laid out; nothing once
    /// `ModelChange::FitPivotColumns` set them. New in 1.72.
    PivotColumns,
    /// The PivotTable that has the cell `at`, or a report filter there: its fields and where they stand. New in 1.60.
    Pivot { at: Key },
    /// What the PivotTable cell `at` shows and what Sort orders from there. New in 1.64.
    PivotCell { at: Key },
    /// Show Values As of the value field at the place `value` of the PivotTable at `at`. New in 1.64.
    PivotValue { at: Key, value: u32 },
    /// The item whose row or column label is at `at`: whether it is open, and the fields that can go under it. New in 1.40.
    PivotLabel { at: Key },
    InputCandidates {
        scope: SourceRef,
    },
    OutputCandidates {
        scope: SourceRef,
    },
    /// What a page's outputs depend on, back to its inputs (1.13).
    CalculationScope { inputs: Vec<Bound>, outputs: Vec<Bound> },
    Objects { sheet: Sheet },
    ChartImage {
        object: SourceRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comparison: Option<Bound>,
    },
    NumericComparison { bound: Bound },
    Sources,
    PivotFreshness { at: Key },
    Deps {
        of: SourceRef,
        dir: crate::DependencyDirection,
        depth: u16,
        group: crate::DependencyGrouping,
    },
    DependencyAtlas,
    CompareCells { left: Key, right: Key },
    /// The status bar's figures over the selected areas.
    SelectionStats { areas: Vec<Area> },
    Issues {
        scope: SourceRef,
    },
    Contributions {
        at: Key,
    },
    Cells {
        interest: Interest,
    },
    Rows {
        source: SourceRef,
        filter: Vec<RowFilter>,
        sort: Vec<RowSort>,
        window: RowWindow,
    },
    Placement {
        sheet: Sheet,
        kind: PlacementKind,
        shape: Option<PlacementShape>,
        /// Previously declared lanes on this sheet, without their spacers.
        #[serde(default)]
        reserved: Vec<Area>,
    },
    NewSheetPlacement {
        name: String,
        kind: PlacementKind,
        shape: Option<PlacementShape>,
    },
    SpillBlockers { anchor: Key },
    DefinedName { scope: crate::NameScope, name: String },
    /// What a defined name calculates to now, whether or not a cell holds it. `at` is the cell the name is
    /// read from, which matters for a name with relative references and where a sheet has a name of its own
    /// that hides the workbook's; without it the first cell of the scope's sheet, or of the first worksheet.
    NameValue {
        scope: crate::NameScope,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Key>,
    },
    FormulaNames { cells: Vec<Key> },
    Geometry {
        sheet: Sheet,
    },
    /// Wrapped inputs in visible bands with no stored row height.
    AutomaticRowContents { sheet: Sheet },
    AutoFitContents {
        area: Area,
        rows: bool,
        /// Disjoint row or column intervals within the rectangle. Empty means the entire area.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bands: Vec<(u32, u32)>,
    },
    Formula {
        at: Key,
    },
    TrialFor {
        at: Key,
    },
    EvaluateDraftPart {
        at: Key,
        formula: String,
        start: usize,
        len: usize,
        /// Call macros and add-in functions for it, because the person asked for this value. Without it such a part is
        /// refused. New in 1.120.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        calls: bool,
    },
    ExpressionTree {
        at: Key,
    },
    Rules {
        at: Key,
    },
    ValidationSettings {
        selected: Area,
    },
    /// The whole data validation rule of the selected rectangle, as the dialog's three tabs
    /// show it; the rule of cells with none allows any value.
    ValidationRule {
        selected: Area,
    },
    /// What Format Cells shows for these areas, with the active cell's value as its Sample.
    CellFormat {
        areas: Vec<Area>,
        active: Key,
    },
    /// What a person may change in these areas now: typing in the active cell, and formatting the cells.
    EditPermissions {
        areas: Vec<Area>,
        active: Key,
    },
    /// The theme colors a color palette offers in this workbook. New in 1.8.
    ColorPalette,
    /// The table styles that the table at `at`, or a new one, can have. New in 1.27.
    TableStyles { at: Key },
    /// The cell styles that a cell can have. New in 1.27.
    CellStyles { at: Key },
    /// The cells of the visible worksheets that have a comment or a note. New in 1.32.
    ReviewedCells,
    /// The comments of one worksheet with their replies, row by row. New in 1.46.
    Comments { sheet: Sheet },
    /// The cells that Watch Window follows, in tab order, with what they hold. New in 1.48.
    WatchedCells,
    /// The open workbooks that this window can show. New in 1.80.
    OpenWorkbooks,
    /// What Remove Duplicates would do to the table or range that `selected` stands for, compared by `columns`, counted
    /// from its first column (none means all). Without `header` the host judges the first row. New in 1.34.
    DuplicateRows { selected: Area, columns: Vec<u32>, header: Option<bool> },
    /// The cells of a worksheet that break their data validation rules. New in 1.35.
    InvalidCells { sheet: Sheet },
    /// How much a worksheet and the workbook hold. New in 1.35.
    Statistics { sheet: Sheet },
    /// Today's date or the time now, as the region of the workbook types it. New in 1.124.
    NowText { time: bool },
    /// Where the sparkline at `at` and its group take their data; nothing for another cell. New in 1.37.
    SparklineSources { at: Key },
    /// The styles that the sparkline at a cell can have. New in 1.50.
    SparklineStyles { at: Key },
    /// The styles that the PivotTable at a cell can have. New in 1.74.
    PivotStyles { at: Key },
    /// The styles that a chart can have, each with the chart's picture in it. New in 1.99.
    ChartStyles { sheet: Sheet, name: String },
    /// Quick Layout: the layouts of the chart of this name, each with the chart as it would look. New in 1.100.
    ChartLayouts { sheet: Sheet, name: String },
    /// The palettes that a chart can have. New in 1.99.
    ChartColors { sheet: Sheet, name: String },
    /// What the workbook's file states of it as a document: title, author, dates. New in 1.14.
    Properties,
    /// The add-ins of the program. New in 1.45.
    Addins,
    /// The functions of add-ins, VBA code and LAMBDA names that a formula can call. New in 1.88.
    Functions,
    /// What Page Setup shows for a worksheet: every setting, with Excel's default where the
    /// workbook states none.
    PageSetup {
        sheet: Sheet,
    },
    ConditionalRules {
        sheet: Sheet,
    },
    /// Find: the cells that match, in the order the Search box asks for.
    Find {
        #[serde(default)]
        offset: usize,
        scope: crate::FindScope,
        options: crate::FindOptions,
    },
    /// One search step from the active cell, including the match test for Replace.
    FindNext {
        scope: crate::FindScope,
        options: crate::FindOptions,
        active: Key,
    },
    /// Go To Special: the cells of one kind in these areas, or on the sheet for one cell.
    SpecialCells {
        areas: Vec<Area>,
        active: Key,
        kind: crate::SpecialCells,
    },
    /// The active cell's value under a number format the dialog is trying.
    FormatSample {
        at: Key,
        number_format: String,
    },
    CalcState,
    CalcChanges,
    /// Retained evaluator entries from the latest publication of an observed command.
    CalcExecution,
    CalcIteration,
    /// For each formula cell and one cell that it reads: whether the formula gives more or less when that cell's
    /// number goes up a little and the others stay. At most [`MOST_RESPONSES`]. New in 1.117.
    Responses { of: Vec<(Key, Key)> },
    /// What the workbook calculates from and to: the cells a person would change, and the results nothing else is
    /// calculated from. New in 1.118.
    Drivers { scope: SourceRef },
    /// What `results` would show if other cells held other values, once for each of `states`. A cell that a state
    /// leaves out stays as it is. Nothing is written and nothing on the worksheet changes. At most [`MOST_TRIALS`]
    /// results over all states; the answer can hold fewer states than were asked when their time is over. New in 1.118.
    /// Macros and add-in functions are called for it only with `calls`, which is new in 1.120: set it when the person has
    /// asked for values that need them. Otherwise a result that needs one is withheld. They can hear that a person
    /// explores, and some then give no real answer. With `anyway`, new in 1.122, they hear of a search instead.
    Trials {
        states: Vec<Vec<(Key, RawValue)>>,
        results: Vec<Key>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        calls: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        anyway: bool,
    },
    /// Whether [`Self::Trials`] can tell `results` when `inputs` change, and if not, which cells stand in the way.
    /// Without inputs every formula that the results follow from counts. At most [`MOST_DRIVERS`] cells of each. New in
    /// 1.120. With `calls`, new in 1.122, the functions are called once with the values that the cells hold, and the
    /// remark `UnlikeTheSheet` tells when one gives something else than its cell shows.
    FastCalc {
        inputs: Vec<Key>,
        results: Vec<Key>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        calls: bool,
    },
    /// A Goal Seek in turns, for a search that can take long: each answer has the trials of a moment, and the next
    /// question gives `gave` of the answer before. Who stops asking stops the search. Nothing is entered; the change of
    /// the same name does that with the number found. Macros and add-in functions are called. New in 1.122.
    GoalSeek { target: Key, goal: String, changing: Key, gave: Vec<RawValue> },
    /// The scenarios of a worksheet with the values they hold. New in 1.118.
    ScenarioCases { sheet: Sheet },
    ViewPart,
    Notes {
        anchor: Option<AnchorId>,
    },
    History,
    Proposals,
    /// What the person and their agent said, and whether an agent can come in.
    AgentChat,
    /// The page the agent shows beside this workbook, and what follows from the entries the person tries on it. New in 1.126.
    AgentPage { tried: Option<Vec<(String, String)>> },
    Resolve {
        address: String,
    },
    ResolveBound {
        bound: Bound,
    },
    ConsistentBindings {
        reads: Vec<crate::BindingRead>,
    },
    BoundInput {
        bound: Bound,
    },
    PrintPlan {
        source: SourceRef,
    },
    PrintPreview {
        sheet: Sheet,
    },
    PrintIgnoringArea {
        sheet: Sheet,
    },
    PrintSelection {
        sheet: Sheet,
        areas: Vec<Area>,
    },
}

/// The labels and the times of one entry on a notes page. Lines count from 0 in the entry's text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintNoteMarks {
    /// The entry began on an earlier page: the line with the cell's address is not repeated.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continued: bool,
    /// `(line, label)`: "Note:", "Comment:" or "Reply:".
    pub labels: Vec<(u32, String)>,
    /// Lines that are a time in UTC, as ISO 8601 text. The view writes them for its own clock and region.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<u32>,
}

/// A single revision of the paginated worksheet, including repeated title bands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorksheetPrint {
    pub plan: crate::print::PrintPlan,
    /// The saved worksheet print area, independent of temporary print scope and page limits.
    #[serde(default)]
    pub print_area: String,
    /// The last column is the one that the used cells and their text reach, not that of a print area or a selection.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_ends: bool,
    /// Saved whole-row and whole-column bands, even when no page repeats them.
    #[serde(default)]
    pub print_titles: String,
    /// The text of the notes and threads in the printed areas, in the plan's page order and broken into the lines of
    /// the page.
    #[serde(default)]
    pub notes: Vec<String>,
    /// How each text of `notes` stands on its page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub note_marks: Vec<PrintNoteMarks>,
    /// One image per visible chart, clipped to each printed region by the view.
    #[serde(default)]
    pub charts: Vec<(crate::ObjectFrame, crate::ChartImage)>,
    /// Each chart's place among the charts and drawings, as [`crate::ChartObject::layer`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chart_layers: Vec<u32>,
    /// Printable drawings, in drawing order: pictures intersecting the page bodies or repeated titles, and
    /// shapes, text boxes, connectors and groups with an appearance.
    #[serde(default)]
    pub pictures: Vec<crate::DrawingObject>,
    /// The form controls that print, which lie over the drawings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<crate::FormControlObject>,
    /// The notes that stay open on the sheet and print there, over everything else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_notes: Vec<OpenNote>,
    pub settings: crate::print::PageSettings,
    /// The pictures of its headers and footers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header_pictures: Vec<PrintHeaderPicture>,
    /// The workbook's folder with the separator at its end, for the path in a header; empty where none is known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The theme's colors as RRGGBB, for the text of headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub theme: Vec<String>,
    pub geometry: WorksheetGeometry,
    pub cells: CellWindow,
    pub book: String,
    pub sheet: String,
    pub circular_holds: bool,
    pub external_caches: bool,
}

/// The picture of one section of a header or footer, as it prints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrintHeaderPicture {
    /// Its place, as the workbook file names it: `LH`, `CF`, `RHEVEN`, `LFFIRST`.
    pub place: String,
    /// Its size at 96 dots per inch, before the sheet's scale.
    pub width: f64,
    pub height: f64,
    /// An SVG document as a data URL.
    pub image: String,
}

impl WorksheetPrint {
    /// The picture that `&G` shows in `section` (0 left, 1 center, 2 right) of page `index`.
    pub fn header_picture(&self, index: usize, footer: bool, section: usize) -> Option<&PrintHeaderPicture> {
        let pages = if index == 0 && self.settings.flag("headerFooter", "differentFirst", false) {
            "FIRST"
        } else if index % 2 == 1 && self.settings.flag("headerFooter", "differentOddEven", false) {
            "EVEN"
        } else {
            ""
        };
        let place = format!("{}{}{pages}", ["L", "C", "R"].get(section)?, if footer { "F" } else { "H" });
        self.header_pictures.iter().find(|picture| picture.place == place)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetSummary {
    pub sheet: Sheet,
    pub name: String,
    pub visible: bool,
    pub worksheet: bool,
    #[serde(default)]
    pub chart: bool,
    /// Which kind of hidden: `visible` cannot tell Hidden from VeryHidden. `None` from a host of contract 1.2 or before.
    #[serde(default)]
    pub visibility: Option<crate::SheetVisibility>,
    /// The color of the sheet's tab; `None` is No Color. New in 1.8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<TabColor>,
    /// How the sheet's contents are protected; `None` when they are not. New in 1.20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<crate::SheetProtection>,
    /// What may be changed while it is protected (contract 1.59).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edit_ranges: Vec<crate::EditRange>,
}

impl SheetSummary {
    /// Whether Unhide offers this sheet. A very hidden sheet is not offered.
    pub fn can_unhide(&self) -> bool {
        self.visibility.map_or(!self.visible, |visibility| visibility == crate::SheetVisibility::Hidden)
    }
}

/// A color a person chooses. A theme color stays one: it follows the workbook's theme, in Excel too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteColor {
    /// A color of the workbook's theme.
    Theme {
        /// The theme color as files count them: 0 Background 1, 1 Text 1, 2 Background 2, 3 Text 2, 4 to 9
        /// Accent 1 to 6, 10 Hyperlink, 11 Followed Hyperlink.
        index: u8,
        /// How far it moves to black (negative) or white, in parts of 32767.
        tint: i16,
    },
    /// A fixed color, `RRGGBB`.
    Rgb(String),
}

/// The color of a sheet's tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabColor {
    pub color: PaletteColor,
    /// The color to draw, `RRGGBB`.
    pub rgb: String,
}

/// One theme color of the color palette.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSwatch {
    pub color: PaletteColor,
    /// Its place in the theme and its tint, such as "Accent 1, Lighter 40%".
    pub name: String,
    /// The color to draw, `RRGGBB`.
    pub rgb: String,
}

/// The styles that a gallery offers, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleChoices {
    /// The name of the style that is there now.
    pub chosen: Option<String>,
    pub styles: Vec<StyleChoice>,
}

/// One style of a gallery.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleChoice {
    /// The name a change gives it by.
    pub name: String,
    /// The name a person reads.
    pub label: String,
    /// The heading it stands under.
    pub heading: String,
    /// How it looks: a cell style as one cell, a table style as its header and four rows, a sparkline
    /// style as the inks of the line, the negative points, the axis, the markers and the first, last, high and low point,
    /// a chart's palette as six inks.
    pub samples: Vec<StyleSample>,
    /// Its picture as an SVG file, where cells do not say how it looks. New in 1.99.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

/// How a style draws one cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleSample {
    pub fill: Option<[u8; 3]>,
    pub ink: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The colors of the lines over, under and at the right of the cell.
    pub above: Option<[u8; 3]>,
    pub below: Option<[u8; 3]>,
    pub beside: Option<[u8; 3]>,
}

/// The theme colors a color palette offers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPalette {
    /// Rows of ten: the theme colors, then their five tints.
    pub rows: Vec<Vec<ThemeSwatch>>,
}

/// See [`WorkbookSummary::heard_clicks`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeardClicks {
    pub double: bool,
    pub right: bool,
    /// Followed links ([`crate::WorkbookRequest::TellLinkFollowed`]). New in 1.97.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub links: bool,
}

impl HeardClicks {
    fn none(&self) -> bool {
        *self == Self::default()
    }
}

/// The reply to a committed change to the workbook's sheets, or to one with a notice: the stamp it produced, with the sheet and
/// selection the host left this window on. A client shows them as they are and selects nothing itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditReceipt {
    pub stamp: Stamp,
    /// The active sheet: a worksheet or a chart sheet.
    pub sheet: Option<Sheet>,
    /// The selection on it. Its `seq` is the one the frame's selection event carries.
    pub selection: Selection,
    /// What the person should know about what they entered, such as that a linked workbook has to be opened for its values.
    #[serde(default)]
    pub notice: Option<String>,
}

/// Excel's status-bar figures over a selection: Count is the cells that are not empty, the
/// others are over its numbers. Text, logical values and empty cells are not numbers; with an
/// error in the selection Excel shows Count alone, so `errors` says to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionStats {
    pub count: u64,
    pub numbers: u64,
    /// The bits of the sum, the minimum and the maximum of the numbers (binary64).
    pub sum: u64,
    pub min: Option<u64>,
    pub max: Option<u64>,
    pub errors: bool,
    /// Average, Minimum, Maximum and Sum as the status bar shows them (Excel's General format
    /// in the workbook's culture); empty without numbers.
    pub text: SelectionStatsText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionStatsText {
    pub average: String,
    pub min: String,
    pub max: String,
    pub sum: String,
}

impl SelectionStats {
    pub fn sum(&self) -> f64 {
        f64::from_bits(self.sum)
    }

    pub fn average(&self) -> Option<f64> {
        (self.numbers > 0).then(|| self.sum() / self.numbers as f64)
    }
}

/// Excel's settings for circular references. With `enabled` off none is calculated. With it on, the formulas of a
/// circle are calculated again and again: `max_iterations` times at most, or until no value changes by as much as
/// the maximum change. New in 1.115.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IterationChoice {
    pub enabled: bool,
    /// 1 to 32767.
    pub max_iterations: u32,
    /// The maximum change, as the bits of a number that is not negative.
    pub max_change_bits: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbookSummary {
    pub name: String,
    pub sheets: Vec<SheetSummary>,
    /// The chart sheet shown in the connected window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_sheet: Option<Sheet>,
    /// How the workbook's structure is protected; `None` when it is not. New in 1.20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<crate::StructureProtection>,
    /// When the workbook calculates by itself. New in 1.30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calculation: Option<CalculationMode>,
    /// How the workbook calculates circular references. New in 1.115.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iteration: Option<IterationChoice>,
    /// Whose processor's last digits the application calculates. New in 1.67.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processor: Option<ProcessorFacts>,
    /// The version of Excel whose answers the application gives. New in 1.93.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excel_version: Option<ExcelVersionFacts>,
    /// What tables do by themselves after an entry. New in 1.75.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_typing: Option<TableTyping>,
    /// The keys that macros and add-ins have taken (`Application.OnKey`, `xlcOnKey`), in Excel's spelling: `^+k` is
    /// Ctrl+Shift+K. New in 1.82.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macro_keys: Vec<String>,
    /// The clicks that a macro or an add-in listens to: ask with [`crate::WorkbookRequest::TellClick`] before one of them does
    /// anything. New in 1.91.
    #[serde(default, skip_serializing_if = "HeardClicks::none")]
    pub heard_clicks: HeardClicks,
    pub edited: bool,
    pub layout_edited: bool,
    pub date1904: bool,
    pub macros: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_macros: Option<crate::FileMacros>,
    #[serde(default)]
    pub pending_proposals: u64,
    pub capabilities: Capabilities,
}

/// When the workbook calculates by itself. New in 1.30.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalculationMode {
    Automatic,
    /// Excel's Partial: every change but those of data tables.
    ExceptTables,
    Manual,
}

/// Whose processor's last digits calculations have. Excel's own answers differ in the last digit between Intel and
/// AMD, because four of the processor's instructions do. New in 1.67.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Processor {
    /// The one of the computer that calculates, as in Excel.
    This,
    Intel,
    Amd,
}

/// What tables do by themselves after an entry, in every workbook of the application. New in 1.75.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableTyping {
    /// Take in the rows and columns that are typed or pasted beside a table.
    pub grow: bool,
    /// Give a whole column the formula entered in one of its cells.
    pub fill: bool,
}

/// The processor choice of the application now. New in 1.67.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessorFacts {
    pub in_use: Processor,
    /// Whether [`Processor::This`] can be chosen: not in a browser, which does not reach those instructions, nor on a
    /// Mac with an Apple processor, which has none.
    pub this_available: bool,
    /// What is in use until someone chooses: Intel on a Mac with an Apple processor. New in 1.110.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Processor>,
}

/// The Excel version choice of the application now, each version by the name Microsoft gives it: 2611. New in 1.93.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcelVersionFacts {
    pub in_use: u32,
    /// The versions that can be chosen, newest first. The first is the default.
    pub known: Vec<u32>,
}

/// Authored changes compared with the open workbook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseSummary {
    pub has_changes: bool,
    pub changed_inputs: u64,
    pub added_scenarios: u64,
    pub layout_edited: bool,
}

/// The worksheet window's display mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetViewMode {
    Normal,
    PageLayout,
    PageBreakPreview,
}

/// The first row, or column, of every printed page after the first in that direction, with whether the break is stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageBreaks {
    pub rows: Vec<(u32, bool)>,
    pub columns: Vec<(u32, bool)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorksheetGeometry {
    pub rows: Vec<(u32, Option<f64>, bool)>,
    /// The rows that `rows` doesn't name are hidden. New in 1.45.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rows_hidden: bool,
    pub columns: Vec<(u32, u32, Option<f64>, bool)>,
    pub default_row_height: f64,
    pub default_column_width: f64,
    pub default_digit_px: f64,
    /// The face of the workbook's Normal style, which a cell without a face of its own is drawn in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_face: Option<crate::CellFace>,
    pub merges: Vec<Area>,
    pub frozen_rows: u32,
    pub frozen_columns: u32,
    pub zoom: u16,
    pub show_grid_lines: Option<bool>,
    /// The sheet view shows no row and column headings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_headings: bool,
    /// The workbook's drawing visibility when Excel saves `showObjects="none"`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_drawing_objects: bool,
    /// What the Page Layout tab shows of the page setup: orientation, scaling, paper, margins, and whether grid
    /// lines and headings are printed. The other settings are left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Box<crate::PageSettings>>,
    /// The sheet view's outline symbols flag (Ctrl+8); `None` means shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_outline_symbols: Option<bool>,
    /// The sheet view's stored mode (Alt,W,L / P / I); `None` means the file states none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_mode: Option<SheetViewMode>,
    /// In Page Break Preview, the print pagination's page breaks; `None` in every other mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_breaks: Option<PageBreaks>,
    /// Printed worksheet rectangles in print order, excluding repeated titles.
    /// Empty in Normal view or when the sheet has no available pagination.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_bodies: Vec<Area>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_formulas: bool,
    #[serde(default)]
    pub auto_filter_areas: Vec<Area>,
    /// Headers with an applied criterion, including filters that keep every row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filtered_headers: Vec<Key>,
    /// The headers in `auto_filter_areas` without an arrow: a macro hid it, or the header is merged with the one
    /// before. New in 1.111.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_filter_arrows: Vec<Key>,
    /// The cells with a PivotTable's filter arrow. New in 1.38.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pivot_arrows: Vec<Key>,
    /// The areas of the sheet's PivotTables, without their report filters. New in 1.40.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pivot_tables: Vec<Area>,
    /// The name of each PivotTable, and whether it is still empty, in the order of `pivot_tables`. New in 1.62.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pivot_names: Vec<PivotName>,
    /// Each table's full rectangle and its data body, excluding headers and totals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table_bounds: Vec<(Area, Option<Area>)>,
    /// The worksheet's tables, as the Table Design tab shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<TableFacts>,
    /// The cells that offer a list of entries while they are active: cells whose validation has a list, and the
    /// total rows of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry_lists: Vec<Area>,
    /// Outline groups of rows, each with its summary row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_groups: Vec<OutlineBand>,
    /// Outline groups of columns, each with its summary column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub column_groups: Vec<OutlineBand>,
    /// The outline's summary rows are above their detail, not below it. New in 1.51.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub summary_above: bool,
    /// The outline's summary columns are left of their detail, not right of it. New in 1.51.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub summary_left: bool,
}

impl WorksheetGeometry {
    /// The row and column where Ctrl+Home goes: the first ones behind the frozen panes that are not hidden.
    pub fn home(&self) -> (u32, u32) {
        let gone = |size: Option<f64>, hidden: bool| hidden || size == Some(0.0);
        let (first_row, first_column) = (self.frozen_rows + 1, self.frozen_columns + 1);
        let row = if self.rows_hidden {
            self.rows.iter().filter(|row| row.0 >= first_row && !gone(row.1, row.2)).map(|row| row.0).min()
        } else {
            let hidden: std::collections::HashSet<u32> = self.rows.iter().filter(|row| gone(row.1, row.2)).map(|row| row.0).collect();
            (first_row..=calc_value::MAX_ROWS).find(|row| !hidden.contains(row))
        };
        let hidden: Vec<(u32, u32)> = self.columns.iter().filter(|span| gone(span.2, span.3)).map(|span| (span.0, span.1)).collect();
        let column = (first_column..=calc_value::MAX_COLUMNS).find(|at| !hidden.iter().any(|(first, last)| (*first..=*last).contains(at)));
        (row.unwrap_or(first_row), column.unwrap_or(first_column))
    }

    /// The table that holds the cell `at` of this worksheet.
    pub fn table_at(&self, at: Key) -> Option<&TableFacts> {
        self.tables.iter().find(|table| table.area.area().zip(at.cell()).is_some_and(|(area, at)| area.contains(at)))
    }
}

/// A contiguous run of rows or columns at one outline level; its control is on the summary band
/// (0 when the group sits at the edge of the sheet).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineBand {
    pub first: u32,
    pub last: u32,
    pub level: u8,
    pub summary: u32,
    pub collapsed: bool,
}

/// Displayed contents and the sheet's default height for an AutoFit query.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoFitContents {
    pub default_row_height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_face: Option<crate::CellFace>,
    pub samples: Vec<AutoFitSample>,
}

/// The item whose row or column label is in a cell of a PivotTable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotLabel {
    /// Whether the items under it show; nothing for an item of the innermost field.
    pub expanded: Option<bool>,
    /// For an item of the innermost field, the source fields that can go under it, each with its name.
    pub fields: Vec<(u32, String)>,
}

/// What the columns of a Show Details sheet are fitted to. A sample's `band` is its column, from 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PivotDetailColumns {
    pub headers: AutoFitContents,
    /// The longest texts of each column below its header.
    pub rows: AutoFitContents,
    /// No source row is behind the value, so the table gets one empty row.
    pub empty: bool,
}

/// What the columns of the PivotTables on one worksheet are fitted to. New in 1.72.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PivotColumns {
    pub sheet: Sheet,
    pub contents: AutoFitContents,
}

/// A displayed cell whose contents contribute to the size of a row or column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoFitSample {
    pub band: u32,
    pub text: String,
    pub font: CellFontEffects,
    /// The sample's face where it is not the Normal style's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Box<crate::CellFace>>,
    pub borders: CellBorders,
    /// The current column width in CSS pixels when this sample wraps during row fitting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap_width: Option<f64>,
    /// A conditional format's icon stands beside the text and needs room of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub icon: bool,
    /// The CSS pixels to add to the text's width for a filter arrow in the cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<u32>,
    /// How the text is turned; its sizes then come from [`crate::TurnedText`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<TextTurn>,
    /// Superscript or subscript, which is smaller and asks for a higher row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<CellScript>,
    /// The CSS pixels of a row of one line, where Excel was asked for the font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<f64>,
}

/// How a cell's text is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextTurn {
    /// From -90 to 90, or 255 for letters below each other.
    pub degrees: i16,
    /// The cell holds a number, which asks for two pixels more of the row.
    pub number: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellScript {
    Super,
    Sub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpillExtent {
    Filled(Area),
    Blocked(Area),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpillBlockers {
    pub desired: Area,
    pub blockers: Vec<SpillBlocker>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpillBlocker {
    pub area: Area,
    pub cell_to_move: Option<Key>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkbookCell {
    pub at: Key,
    pub input: String,
    /// The input is a formula eligible for the worksheet's Show Formulas mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub showable_formula: bool,
    pub shown: Shown<crate::RawValue>,
    pub text: String,
    pub spill: Option<SpillExtent>,
    pub style: u32,
    #[serde(default, skip_serializing_if = "CellBorders::is_empty")]
    pub borders: CellBorders,
    #[serde(default, skip_serializing_if = "CellAlignment::is_default")]
    pub alignment: CellAlignment,
    /// Only General may shorten a number to fewer decimals or scientific notation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub general_number: bool,
    /// The number is entered, not calculated, and its format shows it as a date, so the fill handle can continue it by
    /// days, weekdays, months or years. New in 1.94.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub entered_date: bool,
    /// The worksheet's authored Wrap Text setting.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrap_text: bool,
    #[serde(default, skip_serializing_if = "CellFontEffects::is_empty")]
    pub font_effects: CellFontEffects,
    /// The cell's face where it is not the Normal style's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Box<crate::CellFace>>,
    /// The face in this cell's row that reaches lowest, where that is lower than both this cell's and the Normal
    /// style's. Excel stands the bottom-aligned text of a row on one baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_face: Option<Box<crate::CellFace>>,
    /// The stretches of the text that look different from one another, in order and together the whole text. Empty
    /// for a text with one look, which `font_effects`, `face` and `font_color` tell. New in 1.85.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<TextPiece>,
    /// The resolved font color after conditional rules. Automatic uses the view's text color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_color: Option<[u8; 3]>,
    /// The stored solid fill, including on an empty cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid_fill: Option<[u8; 3]>,
    /// A pattern or gradient fill, which a conditional format's colour hides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_art: Option<Box<FillArt>>,
    /// The solid fill produced by the worksheet's conditional formatting, when a rule applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_fill: Option<[u8; 3]>,
    /// What a conditional format draws in the cell beside its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Box<CellMark>>,
    /// The arguments that select this worksheet PivotTable result with GETPIVOTDATA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot_reference: Option<PivotReference>,
    /// A saved hyperlink placed on this worksheet cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<CellHyperlink>,
    /// A worksheet note or thread, including on an otherwise empty cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Box<CellReview>>,
}

/// A stretch of a cell's text with its whole look. New in 1.85.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextPiece {
    pub text: String,
    #[serde(default, skip_serializing_if = "CellFontEffects::is_empty")]
    pub effects: CellFontEffects,
    /// The face where it is not the Normal style's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Box<crate::CellFace>>,
    /// The font color. Automatic uses the view's text color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Smaller and above the line, or under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<TextScript>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextScript {
    Superscript,
    Subscript,
}

/// The data bar and the icon of a cell's conditional formats, and the sparkline in the cell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellMark {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar: Option<DataBar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<CellIcon>,
    /// The rule shows its bar or icon only: the cell's text is not drawn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hides_text: bool,
    /// The small chart in the cell, drawn under its text. New in 1.28.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparkline: Option<Box<Sparkline>>,
    /// The cell shows its logical value as a checkbox, ticked or not. New in 1.55.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkbox: Option<bool>,
    /// The button of a PivotTable's label, or the room for one. New in 1.73.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expander: Option<PivotExpander>,
}

/// What stands before the text of a PivotTable's row or column label. New in 1.73.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotExpander {
    /// A minus sign: the items under it show.
    Expanded,
    /// A plus sign: they are hidden.
    Collapsed,
    /// Nothing, but the text stands as far in as that of the labels with a button.
    Room,
}

impl PivotExpander {
    /// The room before a text with this indent, in pixels at 100% and beside the nine of each step of indent. In
    /// Excel 16.0.20625 every step is as wide as the button's room, 13 pixels, where the table has buttons (dc-2y7n7).
    pub const fn room(indent: u32) -> u32 {
        13 + 4 * indent
    }
}

/// A sparkline with the look of its group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sparkline {
    pub kind: SparklineKind,
    /// The points in order. A cell without a number is an empty point.
    pub values: Vec<Option<f64>>,
    /// Where each point stands between the first date (0) and the last (1); empty for an even spacing. A point
    /// without a date is not drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<Option<f64>>,
    /// The ends of the vertical axis.
    pub min: f64,
    pub max: f64,
    pub empty: EmptyPoints,
    /// The line's weight in points.
    pub weight: f64,
    pub right_to_left: bool,
    pub series: [u8; 3],
    /// The horizontal axis, and the points drawn apart, each with its color. `None` is not drawn apart.
    pub axis: Option<[u8; 3]>,
    pub markers: Option<[u8; 3]>,
    pub negative: Option<[u8; 3]>,
    pub first: Option<[u8; 3]>,
    pub last: Option<[u8; 3]>,
    pub high: Option<[u8; 3]>,
    pub low: Option<[u8; 3]>,
    /// How its group sets the ends `min` and `max`, and whether it shows values in hidden rows and columns.
    #[serde(default, skip_serializing_if = "SparklineEnd::is_each")]
    pub lowest: SparklineEnd,
    #[serde(default, skip_serializing_if = "SparklineEnd::is_each")]
    pub highest: SparklineEnd,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_data: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SparklineKind {
    Line,
    Column,
    WinLoss,
}

/// The points a sparkline can draw apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SparklinePoint {
    Negative,
    /// Every point of a line.
    Markers,
    High,
    Low,
    First,
    Last,
}

/// An end of a sparkline's vertical axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SparklineEnd {
    /// Fitted to each sparkline.
    #[default]
    Each,
    /// The same for all sparklines of the group.
    Group,
    Value(f64),
}

impl SparklineEnd {
    pub fn is_each(&self) -> bool {
        *self == Self::Each
    }
}

/// One change of the groups of sparklines (`ModelChange::EditSparklines`). A reference is text as a person types it on
/// the sheet: `A1:D4`, `=Sales!$A$1:$A$9`, a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SparklineEdit {
    Kind(SparklineKind),
    Show { point: SparklinePoint, on: bool },
    /// The color of the line or the columns (`None`), or of the points drawn apart. Automatic is refused.
    Color { point: Option<SparklinePoint>, color: crate::FormatColor },
    /// The line's weight in points, 0 to 1584.
    Weight(f64),
    /// The horizontal axis is shown.
    Axis(bool),
    RightToLeft(bool),
    Empty(EmptyPoints),
    /// Values in hidden rows and columns are shown.
    HiddenData(bool),
    Lowest(SparklineEnd),
    Highest(SparklineEnd),
    /// The selected sparklines, two or more, become one group; the others stay in theirs.
    Group,
    /// Each selected sparkline becomes a group of its own; the others stay in theirs.
    Ungroup,
    /// The selected sparklines are removed.
    Clear,
    /// The groups of the selected sparklines are removed.
    ClearGroups,
    /// The data of the active cell's sparkline: one row or one column. New in 1.37, as are the ones after it.
    Data(String),
    /// The data and the cells of the active cell's group.
    Place { data: String, cells: String },
    /// The groups show the columns of their data instead of the rows, or the rows again.
    SwitchRowColumn,
    /// The points stand at these dates; an empty text spaces them evenly.
    Dates(String),
    /// Some changes as one.
    Several(Vec<SparklineEdit>),
    /// The colors of a style of the Sparkline Style gallery, by its place from 1 to 36. New in 1.50.
    Style(u8),
}

/// What the Sparkline dialogs show of a cell's sparkline: references as a person types them on its sheet. Those of the
/// group are missing where its sparklines do not lie side by side.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparklineSources {
    pub data: Option<String>,
    pub group_data: Option<String>,
    pub cells: Option<String>,
    pub dates: Option<String>,
    /// The group's data has as many rows as columns, so they can be switched.
    pub square: bool,
}

/// What a sparkline shows for an empty point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmptyPoints {
    Gap,
    Zero,
    /// A line joins the points on both sides.
    Span,
}

/// `fraction` of the cell's width, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DataBar {
    pub fraction: f32,
    pub rgb: [u8; 3],
    pub gradient: bool,
    /// Where zero stands in the cell's width, from 0 to 1, for a bar that starts at an axis.
    #[serde(default)]
    pub axis: Option<f32>,
    /// The color of the dashed axis line; without one no line is drawn.
    #[serde(default)]
    pub axis_rgb: Option<[u8; 3]>,
    /// The bar runs from the axis towards the lower values.
    #[serde(default)]
    pub negative: bool,
    #[serde(default)]
    pub border: Option<[u8; 3]>,
    /// Zero and the lower values stand at the right.
    #[serde(default)]
    pub right_to_left: bool,
}

/// Excel's name of the icon set in the file (`3Arrows`) and the icon in it, 0 for the lowest values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellIcon {
    pub set: String,
    pub index: u8,
}

impl WorkbookCell {
    /// The cell's text is drawn, not replaced by a data bar or an icon.
    pub fn draws_text(&self) -> bool {
        self.mark.as_ref().is_none_or(|mark| !mark.hides_text)
    }

    pub fn display_fill(&self) -> Option<[u8; 3]> {
        self.conditional_fill.or(self.solid_fill)
    }
}

/// The answer to [`WorkbookQuery::DuplicateRows`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateSummary {
    /// The range, its heading row included.
    pub area: Area,
    pub header: bool,
    /// The range is a table, which itself says whether it has headings.
    pub table: bool,
    /// What the first row shows, column by column.
    pub first_row: Vec<String>,
    pub removed: usize,
    pub remaining: usize,
}

/// The cells of a worksheet that break their data validation rules.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvalidCells {
    pub cells: Vec<Key>,
    /// The sheet has more cells with a rule than are checked at once.
    pub truncated: bool,
}

/// Workbook Statistics.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbookStatistics {
    /// The last cell in use of the worksheet.
    pub end: Option<Key>,
    pub sheet: ContentCounts,
    pub sheets: u32,
    pub book: ContentCounts,
}

/// How many things of each kind there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentCounts {
    /// Cells with a constant or a formula.
    pub cells: u32,
    pub tables: u32,
    pub pivots: u32,
    pub formulas: u32,
    pub charts: u32,
    pub images: u32,
    pub controls: u32,
    /// Shapes, text boxes and lines.
    pub objects: u32,
    pub comments: u32,
    pub notes: u32,
}

impl ContentCounts {
    pub fn add(&mut self, other: &Self) {
        let Self { cells, tables, pivots, formulas, charts, images, controls, objects, comments, notes } = *other;
        self.cells += cells;
        self.tables += tables;
        self.pivots += pivots;
        self.formulas += formulas;
        self.charts += charts;
        self.images += images;
        self.controls += controls;
        self.objects += objects;
        self.comments += comments;
        self.notes += notes;
    }
}

/// The cells with a comment or a note, sheet by sheet in tab order and row by row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedCells {
    pub cells: Vec<ReviewedCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedCell {
    pub at: Key,
    /// A comment with replies; otherwise a note.
    pub threaded: bool,
}

/// The open workbooks a person can see, in opening order, without add-ins and hidden ones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWorkbooks {
    pub workbooks: Vec<OpenWorkbook>,
    /// The one on show.
    pub shown: WorkbookId,
}

/// One entry of View, Switch Windows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWorkbook {
    pub workbook: WorkbookId,
    pub name: String,
    /// Whether it has changes that its file does not have.
    pub unsaved: bool,
}

/// The cells that the workbook watches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedCells {
    pub cells: Vec<WatchedCell>,
}

/// One cell of Watch Window: its name when a defined name stands for it, its value as the cell shows it, and its formula.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedCell {
    pub at: Key,
    pub name: Option<String>,
    pub value: String,
    pub formula: Option<String>,
}

/// The comments of one worksheet, row by row. Notes are not among them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetComments {
    pub comments: Vec<SheetComment>,
}

/// One comment with its replies. Without messages the conversation was too long to send.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetComment {
    pub at: Key,
    pub review: CellReview,
}

/// The root and replies in worksheet order. An oversized conversation retains its marker
/// but no partial editable text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellReview {
    pub threaded: bool,
    pub messages: Vec<ReviewMessage>,
    /// The note stands open beside its cell.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// Where the box of a note stands when it is open, and how it looks. `None` for a comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Box<NoteLook>>,
}

/// A note in its box on the sheet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenNote {
    pub at: Key,
    pub text: String,
    pub look: NoteLook,
}

/// The box of a note: its corners, its color and the parts of its text that look different.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteLook {
    pub from: NoteCorner,
    pub to: NoteCorner,
    /// `RRGGBB`, or `none` for a box without a fill. `None` is the color of a new note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<NoteRun>,
}

/// A corner of a note's box in a cell, with the offset in that cell in pixels at 100 %.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteCorner {
    pub cell: Key,
    pub dx: u32,
    pub dy: u32,
}

/// Part of a note's text, from one UTF-16 position to another, that does not look like the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteRun {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
    /// `RRGGBB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// In points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

impl NoteLook {
    pub fn frame(&self) -> crate::ObjectFrame {
        let corner = |corner: NoteCorner| crate::ObjectCorner {
            cell: corner.cell,
            dx: f64::from(corner.dx),
            dy: f64::from(corner.dy),
        };
        crate::ObjectFrame::Cells { from: corner(self.from), to: corner(self.to) }
    }

    pub fn retained_bytes(&self) -> usize {
        256 + 192 * self.runs.len()
    }

    /// The text in pieces of one look; `None` for the look of a new note's text.
    pub fn pieces(&self, text: &str) -> Vec<(String, Option<&NoteRun>)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut pieces = Vec::new();
        let mut at = 0;
        let mut push = |from: usize, to: usize, run| {
            if from < to {
                pieces.push((String::from_utf16_lossy(&units[from..to]), run));
            }
        };
        for run in &self.runs {
            let start = (run.start as usize).clamp(at, units.len());
            let end = (run.end as usize).clamp(start, units.len());
            push(at, start, None);
            push(start, end, Some(run));
            at = end;
        }
        push(at, units.len(), None);
        pieces
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewMessage {
    pub author: String,
    pub text: String,
}

impl CellReview {
    pub fn transcript(&self) -> String {
        self.messages.iter().map(|message| format!("{}: {}", message.author, message.text))
            .collect::<Vec<_>>().join("\n")
    }
}

/// The navigation target and tool tip for one workbook hyperlink.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellHyperlink {
    pub target: HyperlinkTarget,
    pub tooltip: Option<String>,
}

/// A location in this workbook or an external address with an optional location in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HyperlinkTarget {
    Internal(String),
    External { address: String, location: Option<String> },
}

/// Semantic reference to a displayed PivotTable value, subtotal or grand total.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotReference {
    pub anchor: Key,
    pub measure: String,
    pub items: Vec<(String, RawValue)>,
}

/// Effective alignment of one worksheet cell, including inherited style properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellAlignment {
    pub horizontal: crate::HorizontalAlignment,
    pub vertical: crate::VerticalAlignment,
    pub indent: u16,
    /// Shrink single-line ink to fit the cell without changing its stored font.
    #[serde(default)]
    pub shrink: bool,
    /// Degrees from -90 to 90, up to the right when positive, or [`CellAlignment::STACKED`]. Zero is level.
    #[serde(default)]
    pub rotation: i16,
}

impl Default for CellAlignment {
    fn default() -> Self {
        Self {
            horizontal: crate::HorizontalAlignment::General,
            vertical: crate::VerticalAlignment::Bottom,
            indent: 0,
            shrink: false,
            rotation: 0,
        }
    }
}

impl CellAlignment {
    /// The rotation of upright letters stacked from top to bottom.
    pub const STACKED: i16 = 255;

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Authored font effects shown in a worksheet cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CellFontEffects {
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<UnderlineStyle>,
    pub strikethrough: bool,
}

impl CellFontEffects {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The supported strokes on the four sides of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellBorders {
    pub top: Option<CellBorder>,
    pub right: Option<CellBorder>,
    pub bottom: Option<CellBorder>,
    pub left: Option<CellBorder>,
}

impl CellBorders {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellBorder {
    Automatic,
    Rgb([u8; 3]),
    Thick { rgb: Option<[u8; 3]> },
    Double { rgb: Option<[u8; 3]> },
    /// Any other line style. Sent from contract 1.6 on.
    Line { line: crate::BorderLine, rgb: Option<[u8; 3]> },
}

/// A fill that is not one plain colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FillArt {
    /// `ink` draws the pattern and `paper` lies behind it. Black, and nothing, where the file names no colour.
    Pattern { pattern: crate::FillPattern, ink: Option<[u8; 3]>, paper: Option<[u8; 3]> },
    /// Each stop is its place from 0 to 1 and its colour.
    Gradient { shape: GradientShape, stops: Vec<(f32, [u8; 3])> },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GradientShape {
    /// Zero runs from left to right, and the angle grows clockwise.
    Linear { degrees: f32 },
    /// From a focus, placed as fractions of the cell, out to its edges.
    Path { left: f32, top: f32 },
}

/// The original thin-edge type name used by workbook tile callers.
pub type ThinBorder = CellBorder;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellWindow {
    pub areas: Vec<Area>,
    pub cells: Vec<WorkbookCell>,
}

/// An exact match on the raw value in a zero-based source column. Filters are combined with AND.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowFilter {
    pub column: u32,
    pub equals: crate::RawValue,
}

/// One sort key in priority order, using a zero-based source column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowSort {
    pub column: u32,
    pub descending: bool,
}

/// Zero-based offset in the filtered, sorted result and number of rows requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowWindow {
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorksheetRow {
    /// The original, one-based worksheet row, retained across view sort and filter.
    pub row: u32,
    pub cells: Vec<WorkbookCell>,
    /// The worksheet doesn't show the row: a filter or a person hides it.
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowPage {
    /// The source bounds, including table metadata rows where applicable.
    pub bounds: Area,
    pub columns: u32,
    pub headers: Option<Vec<String>>,
    pub totals: Option<Vec<WorkbookCell>>,
    pub source_rows: u32,
    pub matched_rows: u32,
    pub offset: u32,
    pub rows: Vec<WorksheetRow>,
    /// How many of the source's rows of data the worksheet doesn't show.
    #[serde(default)]
    pub hidden_rows: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlacementKind {
    Scalar,
    Array,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementShape {
    pub rows: u32,
    pub columns: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub at: Key,
    pub label: Option<Key>,
    /// Width reserved for this array, from its anchor to the bottom of the sheet.
    pub lane: Option<Area>,
    /// The read dependency for rechecking a proposed write, including lane spacing.
    pub footprint: Area,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub id: String,
    #[serde(default)]
    pub workbook: Option<WorkbookId>,
    pub base: Option<Revision>,
    pub expects: Vec<SourceRef>,
    pub selection_seq: Option<u64>,
    pub label: Option<String>,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Model(ModelChange),
    Presentation(PresentationChange),
}

/// What `ModelChange::Checkboxes` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckboxChange {
    /// Give the cells checkboxes: an empty one becomes FALSE, and any other keeps its value.
    Insert,
    /// Tick every checkbox of the areas.
    Tick,
    /// Clear every checkbox of the areas.
    Untick,
}

/// What `ModelChange::Clear` takes away from the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClearWhat {
    /// Clear All: contents, formats, notes, links, validation and merges.
    All,
    /// Clear Formats: cell formats, conditional formats and merges.
    Formats,
    /// Clear Comments and Notes.
    Notes,
    /// Clear Hyperlinks: the cells keep their text and format.
    Links,
    /// Remove Hyperlinks: the links and the format of the cells that had one.
    LinksAndFormats,
    /// Clear Rules from Selected Cells.
    ConditionalRules,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ModelChange {
    /// Insert or edit one worksheet cell's hyperlink together with its display text.
    SetCellHyperlink {
        at: Key,
        target: HyperlinkTarget,
        display: Option<String>,
        tooltip: Option<String>,
    },
    /// Toggle the Boolean written to the named worksheet checkbox's linked cell.
    ToggleLinkedCheckbox { sheet: Sheet, id: u32 },
    /// Move a current spill anchor or an authored cell blocking its intended footprint.
    MoveSpillCell { anchor: Key, from: Key, to: Key, expected: Stamp },
    Name { scope: crate::NameScope, change: NameChange },
    /// Create a worksheet at the identity returned by NewSheetPlacement at this model revision.
    InsertWorksheet {
        name: String,
        sheet: Sheet,
        /// Make it a hidden sheet, for a view that keeps its cells there. New in 1.49.
        #[serde(default)]
        hidden: bool,
    },
    /// Shift+F11: create a worksheet named "SheetN" before `before`; the host picks the name and the identity.
    InsertWorksheetBefore { before: Sheet },
    /// The New Sheet button after the tabs: create a worksheet named "SheetN" right after `after`.
    InsertWorksheetAfter { after: Sheet },
    /// Change the name of the sheet at this identity through the workbook's normal sheet edit.
    RenameSheet { sheet: Sheet, name: String },
    /// Move the sheet to the one-based `position` of the workbook's sheet order after the move
    /// (the tab menu's Move or Copy, or a dragged tab).
    MoveSheet { sheet: Sheet, position: u32 },
    /// Copy the sheet before the sheet `before`, or to the end (the tab menu's Move or Copy with Create a copy).
    /// The host names the copy "Name (2)" and shows it. A sheet with content a copy cannot hold yet is refused
    /// whole. New in 1.5.
    CopySheet { sheet: Sheet, before: Option<Sheet> },
    /// Set the color of the sheet's tab; `None` is No Color. New in 1.8.
    SetTabColor { sheet: Sheet, color: Option<PaletteColor> },
    /// Delete the sheet (the tab menu's Delete); formulas that read it then read `#REF!`. A preview warns when
    /// the sheet holds anything, and a commit then needs `confirmed`: the person accepted that warning, and a
    /// preview with it warns no more.
    DeleteSheet {
        sheet: Sheet,
        #[serde(default)]
        confirmed: bool,
    },
    /// Hide or unhide the sheet (the tab menu's Hide and Unhide). A very hidden sheet is refused both ways.
    SetSheetHidden { sheet: Sheet, hidden: bool },
    Enter {
        at: Key,
        text: String,
        /// Typed over the cell, not begun with F2 or in the formula bar: a percent cell then adds a percent sign to
        /// a number without one, as Excel does. New in 1.29.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        over: bool,
    },
    /// One field of plain text from another program. Read as if typed, but a leading apostrophe is part of the
    /// text, and `1/2` is a day in every cell. New in 1.24.
    PasteText {
        at: Key,
        text: String,
    },
    /// An external table entry and its inline cell style, committed together.
    EnterStyled {
        at: Key,
        text: String,
        style: crate::clipboard::CellStyle,
    },
    /// Enter one draft across selected cells, relocating formula references from `at`.
    EnterSelection {
        at: Key,
        areas: Vec<Area>,
        text: String,
        /// As in `Enter`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        over: bool,
    },
    /// Confirm an unchanged value copied into a worksheet draft, retaining its exact type.
    EnterLiteral { at: Key, areas: Vec<Area>, value: RawValue },
    /// Enter one legacy array formula over a fixed worksheet rectangle.
    EnterLegacyArray {
        area: Area,
        text: String,
    },
    /// An App input may change a scalar literal only while both binding identities agree.
    ///
    /// The binding is one cell, a defined name for one cell, or a defined name that stands for no cell
    /// and whose whole definition is a constant. For such a name the entry becomes its definition: what
    /// reads as a plain number, TRUE or FALSE is that, anything else is the text. A name has no cell
    /// format, so a date or a percentage is not read. The batch must name the current revision.
    EnterBound {
        bound: Bound,
        text: String,
    },
    /// Advance a bound nonnegative integer control by one, with worksheet validation.
    IncrementBound { bound: Bound },
    /// Insert the changing values of an existing worksheet scenario in one workbook edit.
    ShowScenario { scenario: crate::ScenarioRef },
    /// Capture the current authored literal values in the worksheet's native Scenario Manager.
    SaveScenario {
        scenario: crate::ScenarioRef,
        inputs: Vec<Bound>,
    },
    /// Capture the current literal values in the selected worksheet areas.
    SaveScenarioCells {
        scenario: crate::ScenarioRef,
        areas: Vec<Area>,
    },
    /// Keep these values as a scenario of the worksheet, as Scenario Manager's Add does with the values typed there.
    /// The cells stay as they are. New in 1.118.
    SaveScenarioValues { scenario: crate::ScenarioRef, values: Vec<(Key, RawValue)> },
    /// Rename or remove a native Scenario Manager record, or give it other values.
    EditScenario { scenario: crate::ScenarioRef, change: ScenarioChange },
    /// Restore the exact authored literals from the open workbook to the chosen bound inputs.
    ResetInputs { inputs: Vec<Bound> },
    ClearContents {
        areas: Vec<Area>,
    },
    PasteCopied {
        copy: u64,
        to: Area,
        contents: PasteContents,
    },
    FillRange {
        selected: Area,
        direction: FillDirection,
    },
    /// Formulas > Define Name > Apply Names: in the formulas of `areas`, all on one worksheet, each reference that stands for
    /// the cells of one of `names` becomes that name. With `absolute_only` the relative references stay. New in 1.48.
    ApplyNames { areas: Vec<Area>, names: Vec<String>, absolute_only: bool },
    /// Data > What-If Analysis > Data Table: `area`'s first row and first column hold the values and the formulas, and
    /// the table fills the rest. The values of the first row go into `row_input`, those of the first column into
    /// `column_input`; at least one is given. New in 1.48.
    DataTable { area: Area, row_input: Option<Key>, column_input: Option<Key> },
    /// Watch Window: the cells of `add` are watched too, those of `remove` no longer. New in 1.48.
    Watch { add: Vec<Area>, remove: Vec<Key> },
    /// Home > Fill > Across Worksheets: the cells of `areas`, all on one worksheet, copied to the same place on `sheets`.
    /// New in 1.46.
    FillAcross {
        areas: Vec<Area>,
        sheets: Vec<Sheet>,
        what: crate::FillAcross,
    },
    /// Extends selected seed cells into an adjoining area using the workbook's AutoFill behavior.
    ExtendFill {
        from: Area,
        to: Area,
        #[serde(default)]
        invert_series: bool,
        /// The user's own fill lists, after the built-in days and months.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lists: Vec<Vec<String>>,
    },
    FillSeries {
        selected: Area,
        options: FillSeriesOptions,
        /// The user's own fill lists, which AutoFill knows after the built-in days and months.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lists: Vec<Vec<String>>,
    },
    FlashFill {
        selected: Area,
    },
    SetColumnsHidden {
        sheet: Sheet,
        /// Inclusive first and last column in each band.
        bands: Vec<(u32, u32)>,
        hidden: bool,
    },
    SetRowsHidden {
        sheet: Sheet,
        /// Inclusive first and last row in each band.
        bands: Vec<(u32, u32)>,
        hidden: bool,
    },
    /// Adds or removes one outline level on the rows or columns `first` through `last`.
    GroupBands {
        sheet: Sheet,
        rows: bool,
        first: u32,
        last: u32,
        group: bool,
    },
    /// Collapses (`show` false) or expands the outline group holding the rows or columns `first` through
    /// `last`, or the group whose summary band that is.
    OutlineDetail {
        sheet: Sheet,
        rows: bool,
        first: u32,
        last: u32,
        show: bool,
    },
    /// The outline level buttons: shows groups below `level` (1 through 8) and collapses the rest.
    OutlineLevel {
        sheet: Sheet,
        rows: bool,
        level: u8,
    },
    /// Advanced Filter: copies the records of `list`, whose first row holds the headings, that meet `criteria` to `to`,
    /// or without `to` hides its other rows and shows these. Without `criteria` every record meets them. The first row
    /// of `to` can name the columns to copy.
    AdvancedFilter {
        list: Area,
        criteria: Option<Area>,
        to: Option<Area>,
        /// Leave out a record that shows the same as an earlier one.
        unique: bool,
    },
    /// Removes every outline group of the worksheet's rows and columns. Hidden rows and columns stay hidden.
    ClearOutline { sheet: Sheet },
    /// Groups the rows and columns that the worksheet's summary formulas are about, in place of the groups there are:
    /// those of the formulas in `area`, or of the whole worksheet. New in 1.58.
    AutoOutline { sheet: Sheet, area: Option<Area> },
    /// Puts the summary rows of the worksheet's outline below or above their detail, and the summary columns
    /// right or left of it.
    OutlineSummary { sheet: Sheet, below: bool, right: bool },
    ToggleAutoFilter {
        selected: Area,
    },
    /// Ctrl+T: makes a table over the range (the current region of a single cell) named with the next free "TableN" unless it says a name.
    CreateTable {
        selected: Area,
        /// "My table has headers": unticked, Excel inserts a header row (Column1, Column2, ...) above the range.
        headers: bool,
        /// The name of its style; Excel's default when it is not given. New in 1.27.
        #[serde(default)]
        style: Option<String>,
        /// The table's name, in place of the next free one. New in 1.112.
        #[serde(default)]
        name: Option<String>,
    },
    /// Format as Table on a cell of a table: the table at `at` gets the style `style`. New in 1.27.
    StyleTable {
        at: Key,
        style: String,
    },
    /// The table entries of Home's Insert and Delete menus, on the rows and columns that `selected` covers. New in 1.30.
    /// Since 1.117 a batch may enter cells after a `RowBelow`, so that a new row and what it holds are one step.
    ShiftTable {
        selected: Area,
        shift: TableShift,
    },
    /// Table Design: changes the table that holds `at`. New in 1.41. Since 1.117 a batch may enter cells after a `Resize`.
    ChangeTable { at: Key, change: TableEdit },
    /// Chart Design: changes the one chart of that name on the sheet. New in 1.41.
    ChangeChart { sheet: Sheet, name: String, change: ChartEdit },
    /// The charts, pictures and shapes of these names go. New in 1.41.
    DeleteObjects { sheet: Sheet, names: Vec<String> },
    /// Moves and resizes charts, pictures and shapes: each gets a new frame. New in 1.41.
    PlaceObjects { sheet: Sheet, places: Vec<(String, crate::ObjectFrame)> },
    /// Insert > Shapes, Text Box and Pictures: a new object in front of the others. New in 1.41.
    InsertDrawing { sheet: Sheet, drawing: NewDrawing, frame: crate::ObjectFrame },
    /// Arrange and the Shape Format tab: changes the pictures and shapes of these names. New in 1.41.
    ChangeDrawings { sheet: Sheet, names: Vec<String>, change: DrawingEdit },
    /// Pastes the objects of the page's [`Operation::CopyObjects`] with this number: the top left corner of all of them
    /// at the cell `at`, or without one beside the copied ones. New in 1.51.
    PasteObjects { copy: u64, sheet: Sheet, at: Option<Key> },
    /// Copies the charts, pictures and shapes of these names a little beside them. New in 1.51.
    DuplicateObjects { sheet: Sheet, names: Vec<String> },
    /// Chart Design > Move Chart: the one chart of that name goes to another place. New in 1.51.
    MoveChart { sheet: Sheet, name: String, to: ChartDestination },
    /// Insert > Charts: a new chart over the selected cells (the current region of a single cell), in the middle of
    /// `shown`, the cells the window shows. New in 1.32.
    InsertChart {
        selected: Area,
        chart: ChartChoice,
        shown: Area,
        /// Whether a series is a row of the cells. Without it the cells decide, as in Excel.
        #[serde(default)]
        by_rows: Option<bool>,
    },
    /// F11: a new chart over the selected cells, as [`ModelChange::InsertChart`] takes them, on a new chart sheet before
    /// their worksheet. New in 1.51.
    InsertChartSheet { selected: Area, chart: ChartChoice },
    /// Insert > Sparklines: a sparkline in each cell of `cells` (one row or one column) over its own row or column of
    /// `data`. New in 1.32.
    InsertSparklines {
        data: Area,
        cells: Area,
        kind: SparklineKind,
    },
    /// Excel's Sparkline tab: `change` made to every group with a sparkline in `selected`, one undoable step. `active`
    /// names the group whose settings a new group takes. New in 1.33.
    EditSparklines {
        selected: Vec<Area>,
        active: Key,
        change: SparklineEdit,
    },
    /// Data > What-If Analysis > Goal Seek: `changing` gets the number with which the formula in `target` gives `goal`,
    /// a number as a person types it. Refused when none is found. New in 1.32. With `found`, new in 1.122, nothing is
    /// searched: `changing` gets this number, which the query of the same name has found.
    GoalSeek {
        target: Key,
        goal: String,
        changing: Key,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        found: Option<RawValue>,
    },
    /// Data > Remove Duplicates, with the arguments of [`WorkbookQuery::DuplicateRows`]: of the rows that show the same
    /// in `columns` the first stays, and the rows below move up inside the range. New in 1.34.
    RemoveDuplicates {
        selected: Area,
        columns: Vec<u32>,
        header: Option<bool>,
    },
    /// Data > Subtotal: at each change in the column `by` of the list, whose first row holds labels, a row with
    /// `function` of the rows of that value in each of `columns`, and one row for all of them, with the rows grouped.
    /// Columns count from the list's first. `replace` takes the subtotals that are there out first. New in 1.41.
    Subtotal {
        selected: Area,
        by: u32,
        function: crate::SubtotalFunction,
        columns: Vec<u32>,
        replace: bool,
        page_breaks: bool,
        below: bool,
    },
    /// Remove All in the Subtotal dialog: the subtotals of the list go, with the grouping of its rows. New in 1.41.
    RemoveSubtotals {
        selected: Area,
    },
    /// Data > Text to Columns: what each cell of `column`, one cell wide, shows is cut into fields, which go beside each
    /// other from `to` on, row by row. `reads` says how the fields are read, the rest being general. A cell that would
    /// lose what it holds stops it unless `replace`. New in 1.34.
    SplitText {
        column: Area,
        to: Key,
        split: crate::TextSplit,
        reads: Vec<crate::SplitColumn>,
        replace: bool,
    },
    /// Consolidate: the ranges that `sources` names, brought together from the cell `to` on, by position or by the
    /// labels in their first row or column. New in 1.41.
    Consolidate {
        to: Key,
        sources: Vec<String>,
        function: crate::SubtotalFunction,
        top_labels: bool,
        left_labels: bool,
    },
    /// New Cell Style: a style `name` with `parts` of the format of the cell at `at`. The cell does not get the style.
    /// New in 1.41.
    AddCellStyle {
        at: Key,
        name: String,
        parts: crate::StyleParts,
    },
    /// Cell Styles: the cells get the cell style `style`. New in 1.27.
    ApplyCellStyle {
        areas: Vec<Area>,
        style: String,
    },
    /// Ctrl+Alt+L: apply the filter of the table at `at`, or of its worksheet, to the current values again.
    ReapplyFilter {
        at: Key,
    },
    /// Clear in Sort & Filter: the criteria of the table at `at`, or of its worksheet, go and the filter stays.
    /// New in 1.20.
    ClearFilter { at: Key },
    /// Use the active data cell in a worksheet or table as the filter criterion.
    FilterByCell {
        at: Key,
        by: CellFilter,
    },
    /// Apply value choices to the filter at an exact worksheet or table header.
    SetColumnFilter {
        at: Key,
        values: Vec<String>,
        blank: bool,
        clear: bool,
    },
    /// Insert > PivotTable: an empty PivotTable over the records of `source`, whose first row has the names of the
    /// fields. Its first cell is `to`, or with none A3 of a new worksheet before the sheet of `source`. New in 1.60.
    InsertPivot { source: Area, to: Option<Key> },
    /// As `InsertPivot`, over a table, a defined name or a range as typed in the cell `at`. New in 1.69.
    InsertPivotFrom { source: String, at: Key, to: Option<Key> },
    /// Give the PivotTable at `at` these fields in its four areas. New in 1.60.
    ArrangePivot { at: Key, arrangement: crate::PivotArrangement },
    /// Insert > Slicer: a slicer for each of these columns, counted from 0, of the table at `at`, and from 1.90 of these
    /// fields of the data of the PivotTable at `at`. The first has its corner
    /// at the cell `corner` of the table's sheet, each next one a little lower and to the right. New in 1.81.
    InsertSlicers { at: Key, columns: Vec<u32>, corner: Key },
    /// A click in the slicer `slicer` of PivotTables on `sheet`: they show these items alone (`SlicerItem::item`), or all
    /// when there are none. New in 1.90.
    ChooseSlicerItems { sheet: Sheet, slicer: u32, items: Vec<u32> },
    /// Report Connections: the slicer `slicer` on `sheet` filters the PivotTables with these first cells alone
    /// (`SlicerObject::pivots`). New in 1.90.
    ConnectSlicer { sheet: Sheet, slicer: u32, pivots: Vec<Key> },
    /// Change the layout, the style or the name of the PivotTable at `at`. New in 1.60.
    ChangePivot { at: Key, change: crate::PivotEdit },
    /// Move PivotTable: the first cell of the PivotTable at `at` becomes `to`. New in 1.60.
    MovePivot { at: Key, to: Key },
    /// Move PivotTable to a new worksheet before its own. New in 1.69.
    MovePivotToNewSheet { at: Key },
    /// Delete PivotTable: the PivotTable at `at` and its report filters go off the worksheet. New in 1.70.
    DeletePivot { at: Key },
    /// Show the items of `field` at the positions `shown` (`PivotFilterChoices::items`) and hide its others, from the
    /// PivotTable arrow at `at`. New in 1.38.
    FilterPivot { at: Key, field: u32, shown: Vec<u32> },
    /// Order the items of `field` on its axis, from the PivotTable arrow at `at`. New in 1.43.
    SortPivot { at: Key, field: u32, sort: crate::PivotSort },
    /// Sort from a cell of a PivotTable: from a value, the items of its row by the values of its column; from a label,
    /// the items of its field by their labels. New in 1.64. With `across`, from a value the items of its column by the
    /// values of its row, which is new in 1.86.
    SortPivotFrom {
        at: Key,
        descending: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        across: bool,
    },
    /// Filter `field` by its labels or a value field, from the PivotTable arrow at `at`. The rule takes the place of
    /// the field's other filters, unless the table allows several for a field. None clears all the field's filters.
    /// New in 1.47.
    FilterPivotBy { at: Key, field: u32, rule: Option<crate::PivotRule> },
    /// Filter a column by a condition, its highest or lowest numbers, its average or a date period, at its exact
    /// worksheet or table header.
    FilterColumn {
        at: Key,
        filter: crate::ColumnFilter,
    },
    /// Show the source rows behind the PivotTable value at `at` as a table on a new sheet beside it. `widths` are the
    /// widths of its columns in digits, from `PivotDetailColumns`; a column without one has the ordinary width. New in
    /// 1.40.
    ShowPivotDetail { at: Key, widths: Vec<f64> },
    /// Show or hide the items under the PivotTable label at `at`. New in 1.40.
    ExpandPivotItem { at: Key, expand: bool },
    /// Move, keep or hide the item whose label `at` is, or expand or collapse its whole field. Keep and Hide take the
    /// labels in `areas`. New in 1.83.
    ChangePivotItems { at: Key, areas: Vec<Area>, change: crate::PivotItemEdit },
    /// Group or ungroup the items whose labels are in `areas`, or the whole field of the label at `at`. New in 1.85.
    GroupPivotItems { at: Key, areas: Vec<Area>, edit: crate::PivotGroupEdit },
    /// Add, change and delete calculated fields of the PivotTable at `at`, in this order. It shows the sum of each new
    /// one. New in 1.89.
    CalculatePivotFields { at: Key, fields: Vec<crate::PivotCalculatedField> },
    /// Add, change and delete calculated items of `field` of the PivotTable at `at`, in this order. New in 1.92.
    CalculatePivotItems { at: Key, field: u32, items: Vec<crate::PivotCalculatedField> },
    /// Work out the calculated items of the PivotTable at `at` in this order, by their places in
    /// `PivotItemFormulas::order`; one that is left out goes. New in 1.92.
    OrderPivotFormulas { at: Key, order: Vec<u32> },
    /// List the calculated fields and items of the PivotTable at `at` on a new sheet beside it. New in 1.92.
    ListPivotFormulas { at: Key },
    /// Put a copy of the PivotTable at `at` on a new sheet left of the active one, where its report filter `field` shows
    /// the item at the position `item` (`PivotPages::items`) alone. New in 1.92.
    ShowPivotPage { at: Key, field: u32, item: u32 },
    /// Put a source field (`PivotLabel::fields`) under the PivotTable label at `at`, as the innermost field of the
    /// rows or columns, and show its items under that label only. New in 1.40.
    AddPivotInnerField { at: Key, field: u32 },
    SetValidation {
        selected: Area,
        settings: ValidationSettings,
    },
    /// Page Setup: every setting the dialog changed, for one worksheet, in one edit.
    PageSetup {
        sheet: Sheet,
        settings: Box<crate::PageSettings>,
    },
    /// Replace and Replace All: the found text in each matching entry becomes `replacement`.
    /// `only` limits the change to one cell, as Replace does.
    Replace {
        scope: crate::FindScope,
        options: crate::FindOptions,
        replacement: String,
        only: Option<Key>,
    },
    /// Row Height and Column Width: one size for every row or column of the bands. Heights are
    /// in points and widths in characters of the default font; 0 hides them.
    SetAxisSize {
        sheet: Sheet,
        rows: bool,
        /// Inclusive first and last row or column in each band.
        bands: Vec<(u32, u32)>,
        size: f64,
    },
    /// Whether, and for how long, the workbook calculates circular references: Excel's File > Options > Formulas >
    /// Enable iterative calculation. New in 1.115.
    Iteration(IterationChoice),
    /// Default Width: the width, in characters of the default font, of every column that has none of its own.
    /// New in 1.21.
    DefaultColumnWidth {
        sheet: Sheet,
        width: f64,
    },
    /// Apply content-fit sizes together, preserving each band's visibility.
    FitAxisSizes {
        sheet: Sheet,
        rows: bool,
        /// One-based row or column paired with its height in points or width in characters.
        sizes: Vec<(u32, f64)>,
    },
    /// The widths of a PivotTable's columns after a change, measured from [`WorkbookQuery::PivotColumns`]: each column
    /// with its width in characters. They join the step of that change, so one Undo takes back both. New in 1.72.
    FitPivotColumns { sheet: Sheet, sizes: Vec<(u32, f64)> },
    /// Insert: blank cells at the selected rectangle, or whole rows or columns through it.
    InsertCells {
        selected: Area,
        shift: InsertShift,
    },
    /// Delete: the selected rectangle's cells, or the whole rows or columns through it.
    DeleteCells {
        selected: Area,
        shift: DeleteShift,
    },
    /// Data Validation: the whole rule of the selected rectangle. A rule that allows any value
    /// and carries no message removes the rectangle's rule.
    SetValidationRule {
        selected: Area,
        rule: Box<crate::ValidationRule>,
    },
    AddConditionalRule {
        sheet: Sheet,
        rule: Box<crate::NewConditionalRule>,
    },
    /// The retained conditional rules in priority order, addressed by source index at the base revision.
    ArrangeConditionalRules {
        sheet: Sheet,
        order: Vec<u32>,
    },
    EditConditionalRule {
        sheet: Sheet,
        edit: Box<crate::ConditionalRuleEdit>,
    },
    /// Format Cells: every property the dialog changed, applied to each area in one edit.
    FormatCells {
        areas: Vec<Area>,
        format: Box<crate::CellFormatting>,
    },
    /// Increase or Decrease Indent: each cell steps from its own level. New in 1.12.
    StepIndent { areas: Vec<Area>, more: bool },
    /// Home's Clear menu, except Clear Contents, and Clear Rules from Selected Cells. The areas
    /// are of one worksheet. New in 1.16.
    Clear { areas: Vec<Area>, what: ClearWhat },
    /// Insert > Checkbox, and what Space and a click do to the checkboxes of a range. New in 1.55.
    Checkboxes { areas: Vec<Area>, change: CheckboxChange },
    /// Convert to Comments: every note of the worksheet becomes a comment. New in 1.55.
    ConvertNotes { sheet: Sheet },
    /// Show All Notes: every note of the workbook stays open beside its cell, or none does. New in 1.57.
    ShowAllNotes { shown: bool },
    /// Merge Across: each row of each area becomes one merged cell holding its first value.
    MergeAcross {
        areas: Vec<Area>,
    },
    SetAllBorders {
        selected: Area,
    },
    SetOutlineBorder {
        selected: Area,
    },
    SetThickOutlineBorder {
        selected: Area,
    },
    ClearBorders {
        selected: Area,
    },
    SetSideBorder {
        selected: Area,
        side: BorderSide,
    },
    SetHorizontalBorders {
        selected: Area,
        top: bool,
        bottom: BorderStroke,
    },
    /// Refresh the workbook cache used by the PivotTable at this cell.
    RefreshPivot { at: Key, expected: Stamp },
    /// Sort a selected rectangle by its relative columns, using workbook values.
    SortRows {
        selected: Area,
        keys: Vec<RowSort>,
        header: bool,
        case_sensitive: bool,
        /// The order of each key's texts, first key first. A missing or empty one is the usual order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        orders: Vec<Vec<String>>,
    },
    /// Put the rows that show the same fill, font color or icon as `at` above the others. A single selected cell
    /// stands for the table, filter or region around it.
    SortOnTop {
        selected: Area,
        at: Key,
        by: CellFilter,
    },
    RewriteFormula {
        at: Key,
        expected_old: String,
        new_text: String,
    },
    /// Replace one explicitly chosen scalar reference. Its bounds refer to `expected_old`.
    ReplaceReference {
        at: Key,
        expected_old: String,
        occurrence: crate::OperandSpan,
        with: String,
    },
    /// Replace matching members of one inferred formula run, using `at` as the copy origin.
    RewriteFormulaRun {
        at: Key,
        expected_old: String,
        new_text: String,
        extent: Area,
    },
    /// Cut the selected rectangle to another rectangle of the same size in the workbook.
    MoveRange {
        from: Area,
        to: Area,
        #[serde(default = "alert_before_overwriting_default")]
        alert_before_overwriting: bool,
    },
    /// Copy a worksheet rectangle and translate its relative references.
    CopyRange {
        from: Area,
        to: Area,
        #[serde(default = "alert_before_overwriting_default")]
        alert_before_overwriting: bool,
    },
    /// Copy one range's values or formats, or link its cells, without changing the clipboard.
    CopyRangeContents {
        from: Area,
        to: Area,
        contents: PasteContents,
        #[serde(default = "alert_before_overwriting_default")]
        alert_before_overwriting: bool,
    },
    /// Insert a rectangular move or copy before the destination, shifting cells down or right.
    InsertRange { from: Area, to: Area, shift: InsertShift, copy: bool },
    /// Apply the explicitly chosen Copy Cells or Fill Series path to an adjoining area.
    ExtendFillWithChoice {
        from: Area,
        to: Area,
        choice: FillHandleChoice,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lists: Vec<Vec<String>>,
    },
    /// Add the selected rectangles to the current worksheet print area.
    AddPrintArea { sheet: Sheet, areas: Vec<Area> },
    /// Edit one worksheet annotation at the batch's model revision.
    ReviewCell { at: Key, change: ReviewChange },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewChange {
    NewNote {
        author: String,
        text: String,
        /// The note stays open, as under Show All Notes. New in 1.84.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shown: bool,
    },
    EditNote { text: String },
    /// Leave the note open beside its cell, or close it.
    ShowNote { shown: bool },
    /// Put the note's box at another place on its worksheet, or give it another size. New in 1.84.
    PlaceNote { from: NoteCorner, to: NoteCorner },
    Comment { author: String, text: String, timestamp: String, reply: bool },
}

fn alert_before_overwriting_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationSettings {
    AnyValue,
    List { source: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NameChange {
    Define {
        name: String,
        formula: String,
        /// Omission preserves any existing comment. An empty string clears it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
    },
    DefineFunction { name: String, formula: String },
    Rename { name: String, to: String },
    SetFormula {
        name: String,
        formula: String,
        /// Omission preserves any existing comment. An empty string clears it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
    },
    Remove { name: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellFilter {
    Value,
    Fill,
    Font,
    /// The conditional format's icon.
    Icon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PasteContents {
    Values,
    Formulas,
    AllTransposed,
    Link,
    Special {
        part: PastePart,
        transpose: bool,
        #[serde(default)]
        skip_blanks: bool,
        #[serde(default)]
        arithmetic: Option<PasteArithmetic>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PastePart {
    #[default]
    All,
    Formulas,
    Values,
    Formats,
    Comments,
    Validation,
    AllUsingSourceTheme,
    AllExceptBorders,
    ColumnWidths,
    FormulasAndNumberFormats,
    ValuesAndNumberFormats,
    AllMergingConditionalFormats,
    /// Format Painter: the formats, and on a protected sheet the source's lock with them.
    Painted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PasteArithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
}

/// The charts Insert > Charts offers that a workbook can hold and save.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChartChoice {
    Column,
    ColumnStacked,
    ColumnPercent,
    Bar,
    BarStacked,
    BarPercent,
    Line,
    LineStacked,
    LinePercent,
    Area,
    AreaStacked,
    AreaPercent,
    Pie,
    Doughnut,
    Scatter,
    /// Columns, with the last series as a line on a secondary axis.
    Combo,
    Radar,
    RadarMarkers,
    RadarFilled,
    /// X values, then the Y values and the sizes of each series.
    Bubble,
    /// Three or four columns of prices, the closing one last.
    Stock,
    Treemap,
    Sunburst,
    Histogram,
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
}

/// A new object of a worksheet's drawing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewDrawing {
    /// A shape by the name DrawingML gives its outline, such as `rect` or `ellipse`, and what it is called: "Oval" and
    /// a number.
    Shape { geometry: String, caption: String },
    TextBox,
    /// From the frame's first corner to its last one, or mirrored in it.
    Line {
        start_arrow: bool,
        end_arrow: bool,
        flip_horizontal: bool,
        flip_vertical: bool,
    },
    /// A picture as a `data:` address with its type and its bytes in base64.
    Picture { data_url: String, description: Option<String> },
}

/// What Arrange and the Shape Format tab do to selected pictures and shapes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingEdit {
    BringForward,
    BringToFront,
    SendBackward,
    SendToBack,
    /// Turned clockwise by so many degrees.
    Turn(i16),
    FlipHorizontal,
    FlipVertical,
    Group,
    Ungroup,
    /// The text of one shape or text box, one line for each paragraph.
    Text(String),
    /// The alternative text of one object, a chart too. Empty text takes it away. New in 1.56.
    AltText(String),
    /// The color inside, or none.
    Fill(Option<crate::FormatColor>),
    /// The color of the outline or the line, or none.
    Outline(Option<crate::FormatColor>),
    /// The width of the outline or the line, in quarters of a point.
    OutlineWidth(u16),
    /// How the outline or the line is broken into dashes. New in 1.51.
    OutlineDash(LineDash),
    /// Whether lines and connectors have an arrowhead at their start and at their end. New in 1.51.
    Arrows { start: bool, end: bool },
    /// Two colors inside that run into each other. New in 1.102.
    Blend(crate::ColorBlend),
    /// How the text in the objects looks and where it stands. New in 1.105.
    Font(TextLook),
    /// One of Excel's outer shadows, or none. New in 1.106.
    Shadow(Option<ShadowPlace>),
}

/// Where a shadow falls: the outer shadows of Shape Effects. New in 1.106.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShadowPlace {
    BottomRight,
    Bottom,
    BottomLeft,
    Right,
    Center,
    Left,
    TopRight,
    Top,
    TopLeft,
}

/// How the text of an object looks, and where it stands in it. In a change, what is not there stays as it is; in what
/// the host says of a text, it is not known or differs within the text. New in 1.105.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextLook {
    /// The name of the typeface.
    pub face: Option<String>,
    /// The size in points.
    pub size: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// Its color. `Automatic` is the one it has without a setting.
    pub color: Option<crate::FormatColor>,
    /// Left, centered, right or justified. A chart keeps its texts where they are.
    pub across: Option<crate::HorizontalAlignment>,
    /// At the top, in the middle or at the bottom.
    pub down: Option<crate::VerticalAlignment>,
}

/// The preset dashes of a drawn line, by the names DrawingML gives them. New in 1.51.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineDash {
    Solid,
    SysDot,
    SysDash,
    Dash,
    DashDot,
    LgDash,
    LgDashDot,
    LgDashDotDot,
}

/// What the Chart Design tab does to a chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartEdit {
    Kind(ChartChoice),
    SwitchRowColumn,
    /// The cells the chart is drawn from.
    Source(Area),
    Title(Option<String>),
    AxisTitle { axis: ChartSide, title: Option<String> },
    /// The chart's title and those of its primary axes, all at once.
    Titles { title: Option<String>, horizontal: Option<String>, vertical: Option<String> },
    Axis { axis: ChartSide, shown: bool },
    /// The gridlines that start at this axis.
    Gridlines { axis: ChartSide, minor: bool, shown: bool },
    Legend(Option<LegendPlace>),
    Labels(Option<LabelPlace>),
    /// Change Chart Type > Combo: how each series is drawn and by which axes, in the order of
    /// [`crate::ChartFacts::series`]. New in 1.52.
    Series(Vec<SeriesLook>),
    /// Add Chart Element > Lines. New in 1.58.
    Lines(ChartLines),
    /// Bars between the first and the last series of a line chart. New in 1.58.
    UpDownBars(bool),
    /// Error bars for every series, or none. New in 1.58.
    ErrorBars(Option<ErrorBars>),
    /// One more trendline, or with none all of them go. New in 1.58.
    Trendline(Option<Trendline>),
    /// Format Trendline, of one of the lines of the series at this place, by its number among them. New in 1.104.
    TrendlineFormat { series: u32, line: u32, format: Box<crate::ChartTrendlineFormat> },
    /// Format Error Bars, of the series at this place: those along the values, or the horizontal ones of points. New in
    /// 1.104.
    ErrorBarsFormat { series: u32, horizontal: bool, format: Box<crate::ChartErrorBarsFormat> },
    /// The table of the numbers under the chart, with or without the legend's keys, or none. New in 1.58.
    DataTable(Option<bool>),
    /// A part that was chosen goes. New in 1.98.
    Remove(ChartPart),
    /// The text of a title of the chart or of any of its axes. New in 1.98.
    Text { part: ChartPart, text: String },
    /// What the formula bar takes for a part: `=SERIES(name, labels, values, order)` of a series, with the sizes at the
    /// end in a bubble chart, and `=Sheet1!$A$1` of a title that shows a cell. New in 1.103.
    Formula { part: ChartPart, formula: String },
    /// Select Data: all the series the chart has from now on, in their order. New in 1.99.
    Data(Vec<ChartSeriesEntry>),
    /// The label of one point goes this far to the right and down from where it is, in millionths of the chart's width and
    /// height. New in 1.100.
    MoveLabel { series: u32, point: u32, by: [i32; 2] },
    /// A title, the legend or the plot area stands here from now on: its left edge, top, width and height in millionths
    /// of the chart's width and height. A title keeps its size. New in 1.100.
    Place { part: ChartPart, place: [u32; 4] },
    /// Format Axis, of the axis with this number. New in 1.100.
    AxisFormat { axis: u32, format: Box<crate::ChartAxisFormat> },
    /// Format Data Series, of the series at this place. New in 1.100.
    SeriesFormat { series: u32, format: Box<crate::ChartSeriesFormat> },
    /// Format Data Labels, of the series at this place or of all that show labels. New in 1.100.
    LabelsFormat { series: Option<u32>, format: Box<crate::ChartLabelsFormat> },
    /// All its primary axes at once. New in 1.100.
    Axes(bool),
    /// Takes every gridline away. New in 1.100.
    NoGridlines,
    /// Quick Layout, by the number that [`WorkbookQuery::ChartLayouts`] names. New in 1.100.
    Layout(u8),
    /// Chart Styles, by the number that [`WorkbookQuery::ChartStyles`] names. New in 1.99.
    Style(u16),
    /// Change Colors, by the number that [`WorkbookQuery::ChartColors`] names. New in 1.99.
    Colors(u8),
    /// How a part is drawn, or the chart's area where there is no part. New in 1.99.
    Look { part: Option<ChartPart>, look: ChartLook },
    /// Format Chart Element: these looks of a part all at once, in their order. For the legend also where it stands, and
    /// whether it lies over the plot. New in 1.108.
    PartFormat { part: Option<ChartPart>, looks: Vec<ChartLook>, legend: Option<(LegendPlace, bool)> },
    /// A part, or the whole chart, looks as the chart's style says again. New in 1.99.
    MatchStyle(Option<ChartPart>),
}

/// One thing about how a part of a chart is drawn. New in 1.99.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartLook {
    /// The color inside, or none.
    Fill(Option<crate::FormatColor>),
    /// The color of the line or the outline, or none.
    Outline(Option<crate::FormatColor>),
    /// How wide that is, in quarters of a point.
    OutlineWidth(u16),
    OutlineDash(LineDash),
    /// Two colors inside that run into each other. New in 1.102.
    Blend(crate::ColorBlend),
    /// How the part's text looks. The chart itself gives it to all its texts. New in 1.105.
    Font(TextLook),
    /// A shadow under it, or none. New in 1.106.
    Shadow(Option<ShadowPlace>),
    /// The inside, the color of the line and its width as the chart's style has them. New in 1.108.
    FillAutomatic,
    OutlineAutomatic,
    OutlineWidthAutomatic,
}

impl ChartLook {
    /// What a chart or a part of it takes of a change of drawings.
    pub fn of(edit: &DrawingEdit) -> Option<Self> {
        Some(match edit {
            DrawingEdit::Fill(color) => Self::Fill(*color),
            DrawingEdit::Blend(blend) => Self::Blend(*blend),
            DrawingEdit::Outline(color) => Self::Outline(*color),
            DrawingEdit::OutlineWidth(quarters) => Self::OutlineWidth(*quarters),
            DrawingEdit::OutlineDash(dash) => Self::OutlineDash(*dash),
            DrawingEdit::Font(font) => Self::Font(font.clone()),
            DrawingEdit::Shadow(place) => Self::Shadow(*place),
            _ => return None,
        })
    }
}

/// A series in Select Data. New in 1.99.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeriesEntry {
    /// Its place in [`crate::ChartFacts::series`], or none for a new one.
    pub was: Option<u32>,
    pub texts: crate::ChartSeriesTexts,
    /// The chart draws it. One that a chart filter leaves out keeps its place in the list.
    pub shown: bool,
}

/// A part of a chart that a person can choose. An axis has the number it has in [`crate::ChartFacts::axes`], a series
/// its place in [`crate::ChartFacts::series`]. New in 1.98.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartPart {
    Title,
    Legend,
    /// One line of the legend, by the number of its series, or of its point where the points have the colors.
    LegendEntry(u32),
    PlotArea,
    DataTable,
    Axis(u32),
    AxisTitle(u32),
    Gridlines { axis: u32, minor: bool },
    Series(u32),
    /// One mark of a series, by its place in the series.
    Point { series: u32, point: u32 },
    /// The labels of a series.
    Labels(u32),
    /// The label of one point. New in 1.100.
    Label { series: u32, point: u32 },
    ErrorBars(u32),
    /// One of a series' trendlines, by its place among them.
    Trendline { series: u32, line: u32 },
    DropLines,
    HighLowLines,
    UpDownBars,
}

/// The lines a line or area chart draws from its points. New in 1.58.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChartLines {
    None,
    /// From each point down to the category axis.
    Drop,
    /// From the highest to the lowest point of each category.
    HighLow,
}

/// How long the error bars are, with Excel's own amounts. New in 1.58.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorBars {
    StandardError,
    /// Five percent of each value.
    Percentage,
    /// One standard deviation.
    StandardDeviation,
}

/// A trendline to add to one series of a chart. New in 1.58.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trendline {
    /// The place of the series in [`crate::ChartFacts::series`].
    pub series: u32,
    pub kind: TrendlineKind,
    /// How far it goes on after the last point and before the first, in categories or units of X, and where it crosses
    /// the value axis. Each is a number as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercept: Option<String>,
}

/// New in 1.58.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrendlineKind {
    Exponential,
    Linear,
    Logarithmic,
    /// Of this order, from 2 to 6.
    Polynomial(u32),
    Power,
    /// Over this many points, at least 2.
    MovingAverage(u32),
}

/// How one series of a combination chart is drawn. New in 1.52.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesLook {
    pub kind: SeriesKind,
    /// Its values are read on the axis at the right.
    pub secondary: bool,
}

/// The kinds a series of a combination chart can have. New in 1.52.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SeriesKind {
    Column,
    ColumnStacked,
    ColumnPercent,
    Line,
    LineStacked,
    LinePercent,
    Area,
    AreaStacked,
    AreaPercent,
}

/// A primary axis, by the way it lies in the chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChartSide {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LegendPlace {
    Right,
    Top,
    Left,
    Bottom,
    TopRight,
}

/// Where the values stand beside the points of a chart. Which of these a chart offers depends on its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LabelPlace {
    /// Where the kind of chart puts them by itself.
    Automatic,
    Center,
    InsideEnd,
    InsideBase,
    OutsideEnd,
    BestFit,
    Left,
    Right,
    Above,
    Below,
}

/// What the Table Design tab does to a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableEdit {
    /// Its new name, which the workbook's formulas follow.
    Rename(String),
    /// Its new range. The header row stays where it is and the new range meets the old one.
    Resize(Area),
    /// The table goes, its cells and their contents stay.
    ConvertToRange,
    Set { option: TableOption, on: bool },
}

/// Table Style Options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableOption {
    HeaderRow,
    TotalRow,
    BandedRows,
    FirstColumn,
    LastColumn,
    BandedColumns,
    FilterButton,
}

/// What the worksheet shows of a PivotTable before it has fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotName {
    pub name: String,
    /// No field stands in its rows, columns or values. Its cells hold nothing, and the worksheet draws a frame with
    /// the name over its area.
    pub empty: bool,
}

/// What the Table Design tab shows of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableFacts {
    pub name: String,
    pub area: Area,
    /// The options that are on.
    pub options: Vec<TableOption>,
    /// The names of its columns. New in 1.76.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
}

/// What happens to the rows or columns of a table. The rest of the table's cells move, not the whole worksheet's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableShift {
    /// As many rows or columns as are selected, before them.
    RowsAbove,
    ColumnsLeft,
    /// One row after the last data row, one column after the last.
    RowBelow,
    ColumnRight,
    DeleteRows,
    DeleteColumns,
}

impl TableShift {
    /// The cells that go or are added when `selected` lies in the table `whole` with the data rows `data`.
    /// `None` where Excel does not offer it.
    pub fn cells(self, selected: Area, (whole, data): &(Area, Option<Area>)) -> Option<Area> {
        let data = (*data)?;
        let ends = |area: Area| {
            let Area(a, b) = area;
            ((a.2.min(b.2), a.2.max(b.2)), (a.3.min(b.3), a.3.max(b.3)))
        };
        let ((top, bottom), (left, right)) = ends(selected);
        let ((whole_top, whole_bottom), (first, last)) = ends(*whole);
        let ((data_top, data_bottom), _) = ends(data);
        let in_columns = first <= left && right <= last;
        let on_rows = in_columns && data_top <= top && bottom <= data_bottom;
        let on_columns = in_columns && whole_top <= top && bottom <= whole_bottom;
        if (selected.0.0, selected.0.1) != (whole.0.0, whole.0.1) {
            return None;
        }
        let across = |top, bottom| Area(Key(whole.0.0, whole.0.1, top, first), Key(whole.0.0, whole.0.1, bottom, last));
        let down = |left, right| Area(Key(whole.0.0, whole.0.1, whole_top, left), Key(whole.0.0, whole.0.1, whole_bottom, right));
        match self {
            Self::RowsAbove if on_rows => Some(across(top, bottom)),
            Self::RowBelow if on_rows && bottom == data_bottom => Some(across(bottom + 1, bottom + 1)),
            Self::DeleteRows if on_rows => Some(across(top, bottom)),
            Self::ColumnsLeft if on_columns => Some(down(left, right)),
            Self::ColumnRight if on_columns && right == last => Some(down(right + 1, right + 1)),
            Self::DeleteColumns if on_columns && right - left < last - first => Some(down(left, right)),
            _ => None,
        }
    }

    /// Whether the change adds cells. Otherwise it takes them away.
    pub fn inserts(self) -> bool {
        !matches!(self, Self::DeleteRows | Self::DeleteColumns)
    }

    /// Whether it is about rows. Otherwise it is about columns.
    pub fn rows(self) -> bool {
        matches!(self, Self::RowsAbove | Self::RowBelow | Self::DeleteRows)
    }
}

/// The Insert dialog's four choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertShift {
    Right,
    Down,
    EntireRow,
    EntireColumn,
}

/// The Delete dialog's four choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteShift {
    Left,
    Up,
    EntireRow,
    EntireColumn,
}




#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillDirection {
    Down,
    Right,
    Up,
    Left,
}


/// Options from Classic's Fill Series dialog.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FillSeriesOptions {
    pub in_columns: bool,
    pub kind: FillSeriesKind,
    pub step: f64,
    pub stop: Option<f64>,
    pub trend: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillSeriesKind {
    Linear,
    Growth,
    Date(SeriesDateUnit),
    AutoFill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeriesDateUnit {
    Day,
    Weekday,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PresentationChange {
    CreateDoc {
        doc: DocId,
        #[serde(default)]
        expect_view_rev: Option<Revision>,
        view: ViewId,
        sheet: Option<Sheet>,
        schema: u32,
        body: Value,
    },
    PatchDoc {
        doc: DocId,
        expect_view_rev: Revision,
        body: Value,
    },
    RemoveDoc {
        doc: DocId,
    },
    Trail {
        enabled: bool,
    },
    PreferView {
        view: Option<ViewId>,
        expect_view_rev: Revision,
    },
    /// Save the skin declaration in the workbook's authored presentation.
    KeepSkin {
        skin: Box<crate::SkinManifest>,
        expect_view_rev: Revision,
    },
    /// Keep a reviewed App page whose bindings are resolved against this workbook.
    KeepAppPage {
        doc: DocId,
        page: Box<crate::Page>,
        expect_view_rev: Revision,
    },
    Bind {
        anchor: AnchorId,
        source: SourceRef,
    },
    RemoveAnchor {
        anchor: AnchorId,
    },
    PutNote {
        id: crate::NoteId,
        anchor: AnchorId,
        text: String,
    },
    RemoveNote {
        id: crate::NoteId,
    },
}


#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewDepth {
    WritesOnly,
    WithEffects { budget: Budget },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelWriteDiff {
    pub at: Key,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A changed output from two isolated calculations. Its provenance is local to the preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueEffect {
    pub at: Key,
    pub before: Shown<RawValue>,
    pub after: Shown<RawValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelProperty {
    StyleTable,
    ArrayFormulas,
    MergedCells,
    ConditionalFormatting,
    DataValidation,
    Notes,
    Hyperlinks,
    RichText,
    RowVisibility,
    RowHeights,
    ColumnVisibility,
    ColumnWidths,
    /// Outline groups of rows or columns, or their collapsed state.
    Outline,
    AutoFilter,
    /// Rows or columns were inserted or deleted: cells and what refers to them moved.
    RowsAndColumns,
    /// Print settings, the print area or the print titles.
    PageSetup,
    PivotCache,
    Charts,
    Shapes,
    /// New in 1.32.
    Sparklines,
    /// What-if data tables. New in 1.48.
    DataTables,
    /// The cells that Watch Window follows. New in 1.48.
    WatchedCells,
    /// How circular references are calculated. New in 1.115.
    Iteration,
    /// The workbook's sheet order, a deleted sheet or a sheet's visibility (the tab menu).
    Worksheets,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelPropertyDiff {
    CellMoved { from: Key, to: Key },
    DefinedName {
        scope: crate::NameScope,
        before: Option<DefinedNameText>,
        after: Option<DefinedNameText>,
    },
    AddedScenario {
        scenario: crate::ScenarioRef,
        values: Vec<(Key, String)>,
    },
    EditedScenario { scenario: crate::ScenarioRef, change: ScenarioChange },
    WorksheetInserted { sheet: Sheet, name: String },
    WorksheetRenamed { sheet: Sheet, before: String, after: String },
    CellFormat {
        at: Key,
        before: Option<u32>,
        after: Option<u32>,
    },
    /// Format Cells gives this area a number format. New in 1.31.
    NumberFormat { area: Area, code: String },
    Scope { source: SourceRef, property: ModelProperty },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinedNameText {
    pub name: String,
    pub formula: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScenarioChange {
    Rename { to: String },
    Remove,
    /// Other changing cells and values in place of those it has. New in 1.118.
    Values { values: Vec<(Key, RawValue)> },
}

/// The most [`Driver`]s of each kind that [`WorkbookQuery::Drivers`] tells about.
pub const MOST_DRIVERS: usize = 200;

/// The most results, over all states, that one [`WorkbookQuery::Trials`] asks for.
pub const MOST_TRIALS: usize = 20_000;

/// Where a calculation begins and ends. New in 1.118.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drivers {
    /// Numbers someone typed that formulas read: the named ones first, then those that most formulas read.
    pub inputs: Vec<Driver>,
    /// Formulas with a number that no other number is calculated from: the named ones first, then those that read most.
    pub results: Vec<Driver>,
    /// How many more there are of each.
    pub more_inputs: u64,
    pub more_results: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Driver {
    pub at: Key,
    /// Its defined name.
    pub name: Option<String>,
    /// The text beside or above it.
    pub label: Option<String>,
    /// How many formulas read an input, or how many cells a result reads.
    pub links: u64,
    /// The input's data validation takes whole numbers alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

/// What a cell would show in one state of a [`WorkbookQuery::Trials`]. New in 1.118.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrialAnswer {
    /// Its value, and the text of that value in the cell's number format.
    Shows { value: RawValue, text: String },
    /// It can't be told without a calculation of the workbook, for this reason.
    Withheld { reason: String },
}

/// Whether values can be tried without a calculation of the workbook, and how much one trial works out. New in 1.120.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastCalcAnswer {
    /// What stands in the way, in the order of calculation. None: it is possible, as far as can be known before.
    pub obstacles: Vec<FastCalcNote>,
    /// How many obstacles are left out.
    pub more: u64,
    /// What doesn't stand in the way but matters to some searches.
    pub remarks: Vec<FastCalcNote>,
    /// For one input and one result: why Goal Seek calculates the workbook for each number it tries.
    pub slower_goal_seek: Option<FastCalcNote>,
    /// The formulas that one trial works out, the cells their references name, and the calls of macros and add-in
    /// functions that they write.
    pub formulas: u64,
    pub cells_read: u64,
    pub calls: u64,
}

/// How far a Goal Seek in turns has come. New in 1.122.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalSeekAnswer {
    /// What the formula gave for each trial so far; blank where it gave no number.
    pub gave: Vec<RawValue>,
    /// The number tried so far that came nearest to the goal, and what the formula shows for it.
    pub best: Option<(RawValue, String)>,
    /// How long one trial of this answer took, in thousandths of a second.
    pub millis: u64,
    pub end: Option<GoalSeekEnd>,
}

/// How a Goal Seek in turns ended. New in 1.122.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalSeekEnd {
    Found,
    NotFound,
    /// It can only calculate the workbook for each trial, for this reason: the change `GoalSeek` does that in one go.
    InTheSheet(FastCalcNote),
}

/// A cell that stands in the way of trials, or a remark about one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastCalcNote {
    /// The reason in one word that stays the same, such as `Volatile`; docs/design/fast-calc/SPEC.md, 5.4, has them.
    pub code: String,
    /// The cell whose formula it is.
    pub at: Key,
    pub function: Option<String>,
    /// What a person reads, with the cell's address.
    pub text: String,
    /// Which of the results follow from it, by their places in the question.
    pub results: Vec<u32>,
}

/// A scenario and what it puts in its changing cells. New in 1.118.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioCase {
    pub scenario: crate::ScenarioInfo,
    pub comment: Option<String>,
    pub values: Vec<(Key, RawValue)>,
}

/// The most pairs of cells that one [`WorkbookQuery::Responses`] asks about.
pub const MOST_RESPONSES: usize = 1_000;

/// How a formula answers to a small rise of one cell that it reads. New in 1.117.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    Rises,
    Falls,
    Stays,
    /// The cell or the result is no number, or the formula can't be evaluated a second time.
    Unknown,
}

/// The most values one [`DefinedNameValue`] carries.
pub const MAX_NAME_VALUES: usize = 4096;

/// What a defined name calculates to: one value, or an array by rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinedNameValue {
    pub rows: u32,
    pub columns: u32,
    /// The values by rows, each as a cell that the name spills into would hold it. At most
    /// [`MAX_NAME_VALUES`]: whole rows from the first, as many as fit.
    pub values: Vec<crate::RawValue>,
    /// `values` holds every value of the name.
    pub complete: bool,
    /// The range or spill the name stands for, when it has one. Number formats live there, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinedNameFacts {
    pub definition: DefinedNameText,
    pub parameters: Option<Vec<String>>,
    /// The direct range or spill anchor when the workbook name has a stable address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceRef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub base: Stamp,
    pub writes: Vec<ModelWriteDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<ModelPropertyDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<ValueEffect>,
    pub presentation: Vec<PresentationChange>,
    pub warnings: Vec<String>,
    pub refusal: Option<Refusal>,
}

impl Preview {
    pub fn kind(&self) -> Option<ChangeKind> {
        let model_empty = self.writes.is_empty() && self.properties.is_empty();
        match (model_empty, self.presentation.is_empty()) {
            (false, false) => Some(ChangeKind::Both),
            (false, true) => Some(ChangeKind::Model),
            (true, false) => Some(ChangeKind::Presentation),
            (true, true) => None,
        }
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WritePolicy {
    Commit,
    ApplyThenReview,
    Propose,
    Look,
}



/// The agent's proposal identity within an open workbook.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProposalId(pub String);


#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub at: Stamp,
    pub intent: String,
    pub units: Vec<ProposalUnit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposalUnit {
    pub id: UnitId,
    pub needs: Vec<UnitId>,
    pub batch: Batch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposalReview {
    pub id: ProposalId,
    pub at: Stamp,
    pub agent: String,
    pub intent: String,
    pub units: Vec<ProposalUnitReview>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposalUnitReview {
    pub id: UnitId,
    pub needs: Vec<UnitId>,
    pub label: String,
    pub status: ProposalStatus,
    pub writes: Vec<ModelWriteDiff>,
    pub properties: Vec<ModelPropertyDiff>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrailOutcome {
    Accepted,
    Rejected,
    Undone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrailEvent {
    pub timestamp_millis: u64,
    pub agent: String,
    pub proposal: ProposalId,
    pub unit: UnitId,
    pub intent: String,
    pub targets: Vec<String>,
    pub outcome: TrailOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrailFacts {
    pub enabled: bool,
    pub dropped: u64,
    pub events: Vec<TrailEvent>,
}

impl Default for TrailFacts {
    fn default() -> Self {
        Self {
            enabled: true,
            dropped: 0,
            events: Vec::new(),
        }
    }
}

/// Code-free presentation that an agent can offer for temporary preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TryOnPayload {
    Skin(Box<crate::SkinManifest>),
    Page(Box<crate::Page>),
}

/// A look delivered to the workbook operator with its author and source revision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookOffer {
    pub at: Stamp,
    pub agent: String,
    pub proposal: String,
    pub look: TryOnPayload,
}

/// One leading worksheet band to freeze.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FreezeBand {
    TopRow,
    FirstColumn,
}

/// Where Move Chart puts a chart. New in 1.51.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartDestination {
    /// On a new chart sheet with this name.
    NewSheet(String),
    /// As an object on that worksheet.
    Object(Sheet),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Operation {
    Undo,
    Redo,
    Revert(EntryId),
    /// The default: the level of what the person has not decided about. On a page, that of its workbooks.
    SetMacroSecurity(crate::MacroSecurity),
    /// Whether Unguarded macros and add-ins may read and change macro code (`Workbook.VBProject`), on this computer.
    /// New in 1.95.
    SetMacroCodeAccess(bool),
    /// Let the macros of this file run, as far as the program allows. [`Operation::SetWorkbookMacros`] says how far.
    EnableFileMacros { workbook: WorkbookId },
    /// The person's own level for this workbook, one of [`crate::FileMacros::levels`], or `None` for the default. The
    /// program remembers it for the file as it is. `unblock`: the person was told that the file came from the
    /// internet or the network and still wants Unguarded, which is refused without it. New in 1.79.
    SetWorkbookMacros { workbook: WorkbookId, level: Option<crate::MacroSecurity>, unblock: bool },
    /// Whether the macros of this workbook meet Windows paths and stand-ins for Windows' own functions, on a computer
    /// without Windows ([`crate::FileMacros::windows_compatibility`]). It gives no right. New in 1.78.
    SetWindowsCompatibility { workbook: WorkbookId, on: bool },
    RunMacro { approval: u64 },
    /// The person pressed one of [`WorkbookSummary::macro_keys`]: run its macro when the workbook is ready. New in 1.82.
    PressMacroKey { key: String },
    /// Show another of the open workbooks ([`WorkbookQuery::OpenWorkbooks`]) in this window. New in 1.80.
    SwitchWorkbook { to: WorkbookId },
    /// Close an open workbook without saving it. When it is the one on show, the one that was active before it comes on
    /// show, or an empty new one when no other is open. The page has asked about its changes. New in 1.84.
    CloseWorkbook { workbook: WorkbookId },
    /// Use an ActiveX control on a sheet, one whose [`crate::DrawingObject::control`] is there. New in 1.61.
    ControlInput { workbook: WorkbookId, sheet: Sheet, control: String, input: crate::ControlInput },
    /// Use the Forms control or the drawing with the id `object`: change its value, then run its macro. New in 1.63.
    UseObject { workbook: WorkbookId, sheet: Sheet, object: u32, how: crate::ObjectUse },
    RestoreCheckpoint { workbook: WorkbookId, entry: EntryId },
    /// Stage model changes from an agent without changing the workbook.
    Propose(Proposal),
    /// Resolve exactly these pending units as an operator.
    Decide { proposal: ProposalId, accept: Vec<UnitId>, reject: Vec<UnitId> },
    /// Say something in this workbook's conversation, as the person or as an agent.
    Say { text: String },
    /// Let an agent of the person's come in to this workbook, or shut it out.
    AdmitAgent { admit: bool },
    /// How much an agent may read and do in this workbook. It holds at once. New in 1.125.
    SetAgentRules { rules: crate::AgentRules },
    /// Take away the page the agent shows beside this workbook. New in 1.126.
    CloseAgentPage,
    /// Offer a declarative appearance to the workbook operator for temporary preview.
    TryOn { expected: Stamp, look: TryOnPayload },
    Calculate { scope: SourceRef },
    /// Recalculate every workbook formula, retaining the existing dependency bindings.
    CalculateFull,
    /// Rebuild the workbook's dependency bindings and then recalculate every formula.
    CalculateRebuild,
    /// Recalculate the workbook with execution observation on for this command.
    CalculateObserved,
    CancelCalculation,
    /// Formulas > Calculation Options. New in 1.30.
    SetCalculation(CalculationMode),
    /// Calculate as this processor in every workbook of the application, open now or later. No file keeps it.
    /// New in 1.67.
    SetProcessor(Processor),
    /// Give the answers of this version of Excel, one of [`ExcelVersionFacts::known`], in every workbook of the
    /// application, open now or later. No file keeps it. New in 1.93.
    SetExcelVersion(u32),
    /// What tables do by themselves after an entry. No file keeps it, and it leaves no step to undo. New in 1.75.
    SetTableTyping(TableTyping),
    /// Data > Refresh All: every PivotTable reads its source again. New in 1.59.
    RefreshAll { workbook: WorkbookId },
    ToggleGridlines { workbook: WorkbookId, sheet: Sheet },
    /// Show or hide the sheet view's row and column headings. New in 1.24.
    ToggleHeadings { workbook: WorkbookId, sheet: Sheet },
    ToggleFormulas { workbook: WorkbookId, sheet: Sheet },
    /// Alt,W,L / Alt,W,P / Alt,W,I: sets the worksheet view's mode.
    SetSheetView { workbook: WorkbookId, sheet: Sheet, mode: SheetViewMode },
    /// Ctrl+8: hides or shows the outline symbols of the worksheet view.
    ToggleOutlineSymbols { workbook: WorkbookId, sheet: Sheet },
    /// Step the saved zoom of one worksheet independently of the shell's scale.
    StepWorksheetZoom { workbook: WorkbookId, sheet: Sheet, inward: bool },
    /// Set an exact scale on the worksheet's current view.
    SetWorksheetZoom { workbook: WorkbookId, sheet: Sheet, percent: u16 },
    /// Freeze the leading bands before the confirmed active cell, or unfreeze the sheet.
    ToggleFreezePanes {
        workbook: WorkbookId,
        at: Key,
        /// The worksheet viewport has moved away from its leading row or column.
        #[serde(default)]
        off_origin: bool,
    },
    /// Freeze one worksheet band from the leading row or column.
    FreezeLeadingBand {
        workbook: WorkbookId,
        at: Key,
        band: FreezeBand,
        off_origin: bool,
    },
    CopyCells { workbook: WorkbookId, copy: u64, from: Area },
    /// Capture areas that pack into one rectangle, or the same rectangle on
    /// grouped worksheets (one area per sheet, active sheet first).
    CopyAreas { workbook: WorkbookId, copy: u64, from: Vec<Area> },
    /// Hold these charts, pictures and shapes as they are now, numbered with the page's copies, for
    /// [`ModelChange::PasteObjects`]. New in 1.51.
    CopyObjects { workbook: WorkbookId, copy: u64, sheet: Sheet, names: Vec<String> },
    /// Mark one rectangle as cut, numbered with the page's copies, so that macros and other faces see it. The page
    /// moves the cells itself with [`ModelChange::MoveRange`]. The mark ends with the next change to the workbook.
    CutCells { workbook: WorkbookId, copy: u64, from: Area },
    /// Take over the copy someone else marked (a macro's `Range.Copy`, another page's Copy), numbered with this
    /// page's copies, so that [`ModelChange::PasteCopied`] can paste it as it was copied. `from` is the marked area
    /// the page was told; refused when something else, or nothing, is marked by now.
    TakeMarkedCopy {
        workbook: WorkbookId,
        copy: u64,
        from: Area,
        /// The marked cells are in another open workbook. New in 1.95.
        #[serde(default)]
        elsewhere: bool,
    },
    /// Move the cells marked as cut in another open workbook here, from the first cell of `to` on. Both workbooks change,
    /// each with a step of its own to undo.
    PasteCut { workbook: WorkbookId, to: Area },
    /// The page put its copy or cut on the system clipboard. The application's other pages hear it as
    /// [`Event::ClipboardWritten`]. New in 1.121.
    WroteCopy { workbook: WorkbookId, written: WrittenCopy },
    /// End the marked copy or cut, whoever made it. The page can still paste its own last copy, unless `all` is set.
    ClearCopyMark {
        workbook: WorkbookId,
        /// Nothing is left to paste either, as when the person types an entry. New in 1.123.
        #[serde(default)]
        all: bool,
    },
    /// Pin the current publication for these page bindings without editing the workbook.
    PinBaseline { expected: Stamp, bounds: Vec<Bound>, budget: Budget },
    /// Protect a worksheet or the workbook's structure, with the password `credential` names or without one.
    /// `allowed` counts for a sheet only. As in Excel, protecting a sheet empties the Undo and Redo lists, and
    /// protecting the structure leaves them. What is protected already is refused: unprotect it first.
    Protect {
        workbook: WorkbookId,
        target: crate::ProtectionTarget,
        #[serde(default)]
        allowed: crate::SheetAllowance,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<crate::SecretHandle>,
    },
    /// Add a range that may be changed while `sheet` is protected, change the one titled `range`, or take that one away
    /// (`to` left out). A protected sheet refuses. It leaves no step to undo.
    ChangeEditRange {
        workbook: WorkbookId,
        sheet: Sheet,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        range: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<crate::EditRangeChange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<crate::SecretHandle>,
    },
    /// Give the password of the range titled `range`: its cells can be changed until the sheet is protected again or
    /// the workbook is closed. Refused with [`Refusal::WrongPassword`] for another one.
    UnlockRange {
        workbook: WorkbookId,
        sheet: Sheet,
        range: String,
        credential: crate::SecretHandle,
    },
    /// End a protection. Refused with [`Refusal::PasswordNeeded`] or [`Refusal::WrongPassword`] when it has a
    /// password and `credential` does not name the right one.
    Unprotect {
        workbook: WorkbookId,
        target: crate::ProtectionTarget,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<crate::SecretHandle>,
    },
    /// Whether `credential` is the password of the workbook's protected structure. The protection stays. Refused with
    /// [`Refusal::WrongPassword`] for another one. New in 1.119.
    CheckStructurePassword {
        workbook: WorkbookId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<crate::SecretHandle>,
    },
    /// Load, unload or list an add-in of the program. New in 1.45.
    Addin(crate::AddinCommand),
}

impl Operation {
    /// Whether a recovery sends the operation again after a crash. `None` for one that leaves the workbook as it is; `false`
    /// for one that a second run would not repeat exactly, whose outcome only a copy of the workbook brings back.
    pub fn replays(&self) -> Option<bool> {
        Some(match self {
            Operation::Undo
            | Operation::Redo
            | Operation::Revert(_)
            | Operation::Calculate { .. }
            | Operation::CalculateFull
            | Operation::CalculateRebuild
            | Operation::CalculateObserved
            | Operation::SetCalculation(_)
            | Operation::RefreshAll { .. }
            | Operation::ToggleGridlines { .. }
            | Operation::ToggleHeadings { .. }
            | Operation::ToggleFormulas { .. }
            | Operation::ToggleOutlineSymbols { .. }
            | Operation::SetSheetView { .. }
            | Operation::StepWorksheetZoom { .. }
            | Operation::SetWorksheetZoom { .. }
            | Operation::ToggleFreezePanes { .. }
            | Operation::FreezeLeadingBand { .. }
            | Operation::CopyCells { .. }
            | Operation::CopyAreas { .. }
            | Operation::CopyObjects { .. }
            | Operation::TakeMarkedCopy { elsewhere: false, .. } => true,
            // The other workbook is not there in a recovered one.
            Operation::TakeMarkedCopy { elsewhere: true, .. } | Operation::PasteCut { .. } => false,
            // These change the workbook in ways a second run would not repeat exactly.
            Operation::EnableFileMacros { .. } | Operation::SetWorkbookMacros { .. } | Operation::RunMacro { .. } | Operation::PressMacroKey { .. } | Operation::ControlInput { .. } | Operation::UseObject { .. } | Operation::Protect { .. } | Operation::Unprotect { .. } | Operation::ChangeEditRange { .. } | Operation::UnlockRange { .. } | Operation::RestoreCheckpoint { .. } | Operation::Decide { .. } => false,
            // These leave the workbook as it is.
            Operation::SetMacroSecurity(_)
            | Operation::SetMacroCodeAccess(_)
            | Operation::SetWindowsCompatibility { .. }
            | Operation::SwitchWorkbook { .. }
            | Operation::CloseWorkbook { .. }
            | Operation::SetProcessor(_)
            | Operation::SetExcelVersion(_)
            | Operation::SetTableTyping(_)
            | Operation::Propose(_)
            | Operation::Say { .. }
            | Operation::AdmitAgent { .. }
            | Operation::SetAgentRules { .. }
            | Operation::CloseAgentPage
            | Operation::TryOn { .. }
            | Operation::CancelCalculation
            | Operation::CutCells { .. }
            | Operation::WroteCopy { .. }
            | Operation::ClearCopyMark { .. }
            | Operation::Addin(_)
            | Operation::CheckStructurePassword { .. }
            | Operation::PinBaseline { .. } => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Selection {
        selection: Selection,
        cause: SelectionCause,
    },
    History(HistoryEntry),
    MacroView(crate::ViewRequest),
    TryOn(LookOffer),
    /// `Application.StatusBar` changed (text, or `None` for the default status); the runtime's application channel.
    StatusBar { text: Option<String> },
    /// The marked copy (the marching ants) changed: a macro's `Range.Copy`/`Cut`, a page's Copy or Cut, or nothing
    /// marked in this workbook any more (`None`). The runtime's clipboard is the one owner.
    CopyMark { mark: Option<CopyMarkArea> },
    /// What a page of the application put on the system clipboard last, so that every page knows it when it is pasted. It
    /// stays when the mark ends, and is `None` from a new Copy or Cut until its page has written it. New in 1.121.
    ClipboardWritten { written: Option<WrittenCopy> },
    /// Whether a debugger can attach and where a macro is stopped (`surfaces`).
    Debug(crate::DebugFacts),
}

/// A copy or cut on the system clipboard, as the page that made it wrote it there. New in 1.121.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenCopy {
    /// The page's number for it, which is also in its table.
    pub copy: u64,
    /// [`crate::clipboard::text_name`] of its text.
    pub text: String,
    /// Its cells move, so they can be pasted once.
    #[serde(default)]
    pub cut: bool,
}

/// The area a copy or cut marked, in 1-based rows and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyMarkArea {
    pub sheet: crate::grid::Sheet,
    pub top: u32,
    pub left: u32,
    pub bottom: u32,
    pub right: u32,
    pub cut: bool,
    /// The number this connection gave the copy or cut, when it made it. `None` for anyone else's.
    #[serde(default)]
    pub copy: Option<u64>,
    /// The cells are in another open workbook, whose page numbered them `copy` (`None` when a macro marked them).
    /// `sheet` is that workbook's. New in 1.95.
    #[serde(default)]
    pub elsewhere: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Update {
    Ready {
        watch: WatchId,
        coverage: Coverage,
        body: Value,
    },
    Tiles {
        watch: WatchId,
        coverage: Coverage,
        barrier: crate::tiles::TileBarrier,
    },
    Outdated {
        watch: WatchId,
        since: Stamp,
    },
    Refused {
        watch: WatchId,
        reason: Refusal,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub stamp: Stamp,
    pub events: Vec<Event>,
    pub updates: Vec<Update>,
}

pub trait WorkbookPort {
    fn capabilities(&self) -> Capabilities;
    fn ask(&self, query: WorkbookQuery, budget: Budget) -> Result<Answer<Value>, Refusal>;
    fn watch(&self, query: WorkbookQuery, budget: Budget) -> Result<WatchId, Refusal>;
    fn unwatch(&self, watch: WatchId);
    fn select(&self, selection: Selection, client_seq: u64) -> Result<(), Refusal>;
    fn navigate(&self, target: Target) -> Result<(), Refusal>;
    fn preview(&self, batch: &Batch, depth: PreviewDepth) -> Result<Preview, Refusal>;
    fn commit(&self, batch: Batch) -> Result<Stamp, Refusal>;
    fn run(&self, operation: Operation) -> Result<Stamp, Refusal>;
    fn next_frame(&self) -> Result<Option<Frame>, Refusal>;
}

/// The grid and print regions use the same worksheet coordinates at 100% zoom.
pub fn worksheet_metrics(geometry: &WorksheetGeometry) -> crate::metrics::GridMetrics {
    use crate::metrics::{self, SheetBands};
    // The outline gutters, as DNA Calc's geometry counts them: one per level of the deepest
    // group, none while the outline symbols are hidden (dc-1mume).
    let symbols = geometry.show_outline_symbols != Some(false);
    let levels = |groups: &[crate::OutlineBand]| {
        if symbols { groups.iter().map(|group| group.level).max().unwrap_or(0) } else { 0 }
    };
    metrics::sheet_metrics(Some(SheetBands {
        rows: &geometry.rows,
        columns: &geometry.columns,
        rows_hidden: geometry.rows_hidden,
        default_row_height: Some(geometry.default_row_height),
        default_column_width: Some(geometry.default_column_width),
        default_digit_px: Some(geometry.default_digit_px),
        row_outline_levels: levels(&geometry.row_groups),
        column_outline_levels: levels(&geometry.column_groups),
        ..Default::default()
    }))
}

/// What a person may change in a selection now, by the same rules the host applies when the change arrives. A
/// control reads it to grey itself out; the host still checks every write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditPermissions {
    /// The workbook is open read-only on this host.
    pub read_only: bool,
    /// Contents protection applies to the selection's worksheet.
    pub protected: bool,
    /// Typing into the active cell is accepted.
    pub entry: bool,
    /// Formatting the selected cells is accepted.
    pub format: bool,
}
