//! Typed workbook queries.
//!
//! [`WorkbookQuery`] is what crosses the wire and [`Answer<Value>`] is what comes back. Neither is
//! what a view writes against. A view names a query type from this module and receives that
//! query's answer type: `session.watch(query::History)` yields `HistoryList`, never JSON to index
//! by field name. The host encodes each answer from the same type, so the two sides cannot drift.

use crate::grid::{Area, Direction, Key, Sheet};
use crate::{PivotDetailColumns, PivotLabel};
use crate::{
    Answer, CellWindow, Contributions, Dependencies, DependencyDirection, DependencyGrouping,
    Evidence, HistoryEntry, Interest, InventoryItem, InventoryKind, Issues,
    Placement as PlacementAnswer, PlacementKind, PlacementShape, Refusal, RowFilter, RowPage,
    RowSort, RowWindow, SourceRef, Sources, Structure, WorkbookQuery, WorkbookSummary,
    WorksheetGeometry,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

pub trait Query: Clone + PartialEq + 'static {
    type Answer: Clone + PartialEq + Serialize + DeserializeOwned + 'static;

    fn request(&self) -> WorkbookQuery;

    /// Encodes an answer body for the wire. The host calls this and nothing else to build a body.
    fn encode(answer: &Self::Answer) -> Result<Value, Refusal> {
        serde_json::to_value(answer).map_err(|error| Refusal::Transport(error.to_string()))
    }

    fn decode(answer: Answer<Value>) -> Result<Answer<Self::Answer>, Refusal> {
        Self::read(&answer)
    }

    /// Decodes an answer that is kept, without a copy of its encoded body.
    fn read(answer: &Answer<Value>) -> Result<Answer<Self::Answer>, Refusal> {
        let body = Self::Answer::deserialize(&answer.body)
            .map_err(|error| Refusal::Transport(format!("unexpected answer: {error}")))?;
        Ok(Answer {
            stamp: answer.stamp,
            coverage: answer.coverage.clone(),
            body,
        })
    }
}

macro_rules! query {
    ($(#[$doc:meta])* $name:ident => $answer:ty, $variant:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name;
        query!(@imp $name, $answer, $variant);
    };
    ($(#[$doc:meta])* $name:ident { $($field:ident : $ty:ty),* } => $answer:ty, $variant:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $(pub $field: $ty),* }
        query!(@imp $name, $answer, $variant);
    };
    (@imp $name:ident, $answer:ty, $variant:expr) => {
        impl Query for $name {
            type Answer = $answer;

            fn request(&self) -> WorkbookQuery {
                let build: fn(&$name) -> WorkbookQuery = $variant;
                build(self)
            }
        }
    };
}

query!(
    /// The workbook's name, state, sheets and what this host can do.
    Summary => WorkbookSummary, |_: &Summary| WorkbookQuery::Summary);
query!(
    /// Opening-to-current workbook edits, read when the operator asks to close.
    CloseSummaryOf => crate::CloseSummary, |_: &CloseSummaryOf| WorkbookQuery::CloseSummary);
query!(
    /// Counts taken without calculating; what `View::fit` decides from.
    CensusOf { scope: SourceRef } => Census, |q: &CensusOf| WorkbookQuery::Census { scope: q.scope.clone() });
query!(
    /// Authored workbook records. An empty kind list includes every supported kind.
    Inventory { kinds: Vec<InventoryKind> } => Vec<InventoryItem>, |q: &Inventory| WorkbookQuery::Inventory { kinds: q.kinds.clone() });
query!(
    /// The authored definition and declared parameters of one scoped name.
    DefinedName { scope: crate::NameScope, name: String } => crate::DefinedNameFacts,
    |q: &DefinedName| WorkbookQuery::DefinedName { scope: q.scope.clone(), name: q.name.clone() }
);
query!(
    /// What a defined name calculates to now, a whole array included. It needs no cell that holds the name.
    NameValue { scope: crate::NameScope, name: String, at: Option<Key> } => crate::DefinedNameValue,
    |q: &NameValue| WorkbookQuery::NameValue { scope: q.scope.clone(), name: q.name.clone(), at: q.at }
);
query!(
    /// Tables and inferred formula runs in the current model.
    StructureOf { scope: SourceRef } => Evidence<Structure>, |q: &StructureOf| WorkbookQuery::Structure { scope: q.scope.clone() });
query!(
    /// The unambiguous scalar references in this exact worksheet formula.
    ReferenceOperandsOf { at: Key } => crate::ReferenceOperands,
    |q: &ReferenceOperandsOf| WorkbookQuery::ReferenceOperands { at: q.at });
query!(
    /// The Excel data-edge destination on the source worksheet, with no selection change.
    DataEdgeFrom { at: Key, direction: Direction } => Key,
    |q: &DataEdgeFrom| WorkbookQuery::DataEdge { at: q.at, direction: q.direction });
query!(
    /// Adjacent column text, or the current cell's validation choices when requested.
    ColumnEntries { at: Key, use_validation: bool } => ColumnEntryChoices,
    |q: &ColumnEntries| WorkbookQuery::ColumnEntries { at: q.at, use_validation: q.use_validation });
query!(
    /// The list of a PivotTable's filter arrow, for one of the arrow's fields.
    PivotItemsAt { at: Key, field: Option<u32> } => PivotFilterChoices,
    |q: &PivotItemsAt| WorkbookQuery::PivotItems { at: q.at, field: q.field });
query!(
    /// The calculated items of the PivotTable at a cell, and the items that their formulas can use.
    PivotItemFormulasAt { at: Key } => Option<crate::PivotItemFormulas>,
    |q: &PivotItemFormulasAt| WorkbookQuery::PivotItemFormulas { at: q.at });
query!(
    /// The report filters of the PivotTable at a cell, with the items that Show Report Filter Pages makes a page for.
    PivotPagesAt { at: Key } => Vec<crate::PivotPages>,
    |q: &PivotPagesAt| WorkbookQuery::PivotPages { at: q.at });
query!(
    /// The PivotTable at a cell, as its tabs and its field list show it.
    PivotAt { at: Key } => Option<crate::PivotFacts>,
    |q: &PivotAt| WorkbookQuery::Pivot { at: q.at });
query!(
    /// What a cell of a PivotTable shows and sorts, or nothing for any other cell.
    PivotCellAt { at: Key } => Option<crate::PivotCell>,
    |q: &PivotCellAt| WorkbookQuery::PivotCell { at: q.at });
query!(
    /// Show Values As of one value field of the PivotTable at a cell.
    PivotValueAt { at: Key, value: u32 } => Option<crate::PivotValueFacts>,
    |q: &PivotValueAt| WorkbookQuery::PivotValue { at: q.at, value: q.value });
query!(
    /// What Show Details needs to know before it makes the sheet, or nothing where Excel does nothing.
    PivotDetailAt { at: Key } => Option<PivotDetailColumns>,
    |q: &PivotDetailAt| WorkbookQuery::PivotDetail { at: q.at });
query!(
    /// The texts that decide the columns of the PivotTables that the last change laid out.
    PivotColumnsToFit => Vec<crate::PivotColumns>,
    |_: &PivotColumnsToFit| WorkbookQuery::PivotColumns);
query!(
    /// The item whose row or column label is at `at`, or nothing for any other cell and where details may not be shown.
    PivotLabelAt { at: Key } => Option<PivotLabel>,
    |q: &PivotLabelAt| WorkbookQuery::PivotLabel { at: q.at });

query!(
    /// Certain signals of worksheet inputs, including workbook validation and protection.
    InputCandidates { scope: SourceRef } => Vec<crate::InputCandidate>,
    |q: &InputCandidates| WorkbookQuery::InputCandidates { scope: q.scope.clone() }
);
query!(
    /// Bound formulas with no readers in the current dependency graph.
    OutputCandidates { scope: SourceRef } => Vec<Key>,
    |q: &OutputCandidates| WorkbookQuery::OutputCandidates { scope: q.scope.clone() }
);
query!(
    /// What a page's outputs depend on, back to its inputs.
    CalculationScopeOf { inputs: Vec<crate::Bound>, outputs: Vec<crate::Bound> } => crate::CalculationScope,
    |q: &CalculationScopeOf| WorkbookQuery::CalculationScope {
        inputs: q.inputs.clone(), outputs: q.outputs.clone(),
    }
);
query!(
    /// Drawing objects and linked controls on a worksheet.
    Objects { sheet: Sheet } => crate::WorksheetObjects,
    |q: &Objects| WorkbookQuery::Objects { sheet: q.sheet });
query!(
    /// The workbook renderer's image of an exact worksheet chart.
    ChartImageOf { object: SourceRef, comparison: Option<crate::Bound> } => crate::ChartImage,
    |q: &ChartImageOf| WorkbookQuery::ChartImage {
        object: q.object.clone(), comparison: q.comparison.clone(),
    }
);
query!(
    /// The active and pinned numeric values for one bound source.
    NumericComparisonOf { bound: crate::Bound } => Option<NumericComparison>,
    |q: &NumericComparisonOf| WorkbookQuery::NumericComparison { bound: q.bound.clone() }
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumericComparison {
    pub baseline: u64,
    pub current: u64,
}
query!(
    /// Workbook link caches, admitted RTD topics and bound volatile cells.
    SourceInventory => Sources, |_: &SourceInventory| WorkbookQuery::Sources);
query!(
    /// Compare a PivotTable's retained cache with its current bound worksheet source.
    PivotFreshnessAt { at: Key } => crate::PivotCacheFacts,
    |q: &PivotFreshnessAt| WorkbookQuery::PivotFreshness { at: q.at });
query!(
/// Edges of the bound workbook graph in the requested direction.
Deps { of: SourceRef, dir: DependencyDirection, depth: u16, group: DependencyGrouping }
    => Evidence<Dependencies>, |q: &Deps| WorkbookQuery::Deps {
        of: q.of.clone(), dir: q.dir, depth: q.depth, group: q.group,
    });
query!(
    /// Summarize bound reads at worksheet granularity.
    DependencyAtlasOf => Evidence<crate::DependencyAtlas>, |_: &DependencyAtlasOf| WorkbookQuery::DependencyAtlas);
query!(
    /// Compare current worksheet values and the two formulas' direct dependency footprints.
    CompareCells { left: Key, right: Key } => Evidence<crate::CellComparison>,
    |q: &CompareCells| WorkbookQuery::CompareCells { left: q.left, right: q.right });
query!(
    /// Excel's status-bar Average, Count, Numerical Count, Minimum, Maximum and Sum of the selection.
    SelectionStatsOf { areas: Vec<Area> } => crate::SelectionStats,
    |q: &SelectionStatsOf| WorkbookQuery::SelectionStats { areas: q.areas.clone() });
query!(
    /// Current worksheet errors and possible roots in the requested scope.
    IssuesIn { scope: SourceRef } => Evidence<Issues>, |q: &IssuesIn| WorkbookQuery::Issues { scope: q.scope.clone() });
query!(
    /// Conditional-aggregate criteria over the whole source, from the current calculation kernel.
    ContributionsAt { at: Key } => Evidence<Contributions>, |q: &ContributionsAt| WorkbookQuery::Contributions { at: q.at });
query!(
    /// The cells of an interest. Watched, it arrives as tiles.
    Cells { interest: Interest } => CellWindow, |q: &Cells| WorkbookQuery::Cells { interest: q.interest.clone() });
query!(
    /// The editable native data-validation settings for the selected rectangle.
    ValidationFor { selected: Area } => crate::ValidationSettings,
    |q: &ValidationFor| WorkbookQuery::ValidationSettings { selected: q.selected });
query!(
    /// What Format Cells shows for the selected areas.
    CellFormatFor { areas: Vec<Area>, active: Key } => crate::CellFormatFacts,
    |q: &CellFormatFor| WorkbookQuery::CellFormat { areas: q.areas.clone(), active: q.active });
query!(
    /// What a person may change in the selected areas now.
    EditPermissionsFor { areas: Vec<Area>, active: Key } => crate::EditPermissions,
    |q: &EditPermissionsFor| WorkbookQuery::EditPermissions { areas: q.areas.clone(), active: q.active });
query!(
    /// The whole data validation rule of the selected rectangle.
    ValidationRuleFor { selected: Area } => crate::ValidationRule,
    |q: &ValidationRuleFor| WorkbookQuery::ValidationRule { selected: q.selected });
query!(
    /// The theme colors a color palette offers.
    PaletteOf {} => crate::ColorPalette, |_: &PaletteOf| WorkbookQuery::ColorPalette);
query!(
    /// The table styles that the table at a cell, or a new one, can have.
    TableStylesAt { at: Key } => crate::StyleChoices, |q: &TableStylesAt| WorkbookQuery::TableStyles { at: q.at });
query!(
    /// Where the sparkline of a cell and its group take their data.
    SparklineSourcesAt { at: Key } => Option<crate::SparklineSources>,
    |q: &SparklineSourcesAt| WorkbookQuery::SparklineSources { at: q.at });
query!(
    /// The styles that the sparkline of a cell can have.
    SparklineStylesAt { at: Key } => crate::StyleChoices, |q: &SparklineStylesAt| WorkbookQuery::SparklineStyles { at: q.at });
query!(
    /// The styles that the PivotTable at a cell can have.
    PivotStylesAt { at: Key } => crate::StyleChoices, |q: &PivotStylesAt| WorkbookQuery::PivotStyles { at: q.at });
query!(
    /// The styles that a chart can have.
    ChartStylesOf { sheet: Sheet, name: String } => crate::StyleChoices,
    |q: &ChartStylesOf| WorkbookQuery::ChartStyles { sheet: q.sheet, name: q.name.clone() });
query!(
    /// The layouts that a chart can have.
    ChartLayoutsOf { sheet: Sheet, name: String } => crate::StyleChoices,
    |q: &ChartLayoutsOf| WorkbookQuery::ChartLayouts { sheet: q.sheet, name: q.name.clone() });
query!(
    /// The palettes that a chart can have.
    ChartColorsOf { sheet: Sheet, name: String } => crate::StyleChoices,
    |q: &ChartColorsOf| WorkbookQuery::ChartColors { sheet: q.sheet, name: q.name.clone() });
query!(
    /// The cell styles that a cell can have.
    CellStylesAt { at: Key } => crate::StyleChoices, |q: &CellStylesAt| WorkbookQuery::CellStyles { at: q.at });
query!(
    /// The cells that have a comment or a note.
    AllReviewedCells {} => crate::ReviewedCells, |_: &AllReviewedCells| WorkbookQuery::ReviewedCells);
query!(
    /// The open workbooks that this window can show.
    OpenWorkbooksOf {} => crate::OpenWorkbooks, |_: &OpenWorkbooksOf| WorkbookQuery::OpenWorkbooks);
query!(
    /// The cells that Watch Window follows.
    WatchedCellsOf {} => crate::WatchedCells, |_: &WatchedCellsOf| WorkbookQuery::WatchedCells);
query!(
    /// The comments of a worksheet with their replies.
    CommentsOf { sheet: Sheet } => crate::SheetComments, |q: &CommentsOf| WorkbookQuery::Comments { sheet: q.sheet });
query!(
    /// The cells of a worksheet that break their data validation rules.
    InvalidCellsOf { sheet: Sheet } => crate::InvalidCells, |q: &InvalidCellsOf| WorkbookQuery::InvalidCells { sheet: q.sheet });
query!(
    /// How much a worksheet and the workbook hold.
    StatisticsOf { sheet: Sheet } => crate::WorkbookStatistics, |q: &StatisticsOf| WorkbookQuery::Statistics { sheet: q.sheet });
query!(
    /// Today's date or the time now, as a person types it.
    NowTextOf { time: bool } => String, |q: &NowTextOf| WorkbookQuery::NowText { time: q.time });
query!(
    /// The duplicate rows of a range.
    DuplicatesIn { selected: Area, columns: Vec<u32>, header: Option<bool> } => crate::DuplicateSummary,
    |q: &DuplicatesIn| WorkbookQuery::DuplicateRows { selected: q.selected, columns: q.columns.clone(), header: q.header });
query!(
    /// What the workbook's file states of it as a document.
    PropertiesOf {} => crate::WorkbookProperties, |_: &PropertiesOf| WorkbookQuery::Properties);
query!(
    /// The add-ins of the program that runs the workbook.
    AddinsOf {} => crate::AddinList, |_: &AddinsOf| WorkbookQuery::Addins);
query!(
    /// The functions that a formula can call beside the built-in ones.
    FunctionsOf {} => crate::FunctionList, |_: &FunctionsOf| WorkbookQuery::Functions);
query!(
    /// What Page Setup shows for a worksheet.
    PageSetupOf { sheet: Sheet } => crate::PageSettings,
    |q: &PageSetupOf| WorkbookQuery::PageSetup { sheet: q.sheet });
query!(
    /// The authored conditional formatting rules on a worksheet, in priority order.
    ConditionalRulesOf { sheet: Sheet } => Vec<crate::ConditionalRuleSummary>,
    |q: &ConditionalRulesOf| WorkbookQuery::ConditionalRules { sheet: q.sheet });
query!(
    /// What Find finds.
    FindIn { offset: usize, scope: crate::FindScope, options: crate::FindOptions } => crate::FindMatches,
    |q: &FindIn| WorkbookQuery::Find { offset: q.offset, scope: q.scope.clone(), options: q.options.clone() });
query!(
    /// One Find Next or Replace step.
    FindNext { scope: crate::FindScope, options: crate::FindOptions, active: Key } => crate::FindStep,
    |q: &FindNext| WorkbookQuery::FindNext { scope: q.scope.clone(), options: q.options.clone(), active: q.active });
query!(
    /// What Go To Special selects.
    SpecialCellsOf { areas: Vec<Area>, active: Key, kind: crate::SpecialCells } => crate::SpecialCellsFound,
    |q: &SpecialCellsOf| WorkbookQuery::SpecialCells { areas: q.areas.clone(), active: q.active, kind: q.kind });
query!(
    /// The Number tab's Sample for a format code that is not applied yet.
    FormatSampleFor { at: Key, number_format: String } => crate::FormatSample,
    |q: &FormatSampleFor| WorkbookQuery::FormatSample { at: q.at, number_format: q.number_format.clone() });
query!(
    /// Intended extent and known physical obstructions of a current blocked spill.
    SpillBlockers { anchor: Key } => crate::SpillBlockers,
    |q: &SpillBlockers| WorkbookQuery::SpillBlockers { anchor: q.anchor }
);
query!(
/// A view window over a rectangular worksheet source and its exact matched row count.
Rows { source: SourceRef, filter: Vec<RowFilter>, sort: Vec<RowSort>, window: RowWindow }
    => RowPage, |q: &Rows| WorkbookQuery::Rows {
        source: q.source.clone(),
        filter: q.filter.clone(),
        sort: q.sort.clone(),
        window: q.window,
    });
query!(
/// A proposed backing cell and its read footprint.
Placement { sheet: Sheet, kind: PlacementKind, shape: Option<PlacementShape>, reserved: Vec<Area> }
    => PlacementAnswer, |q: &Placement| WorkbookQuery::Placement {
        sheet: q.sheet,
        kind: q.kind,
        shape: q.shape,
        reserved: q.reserved.clone(),
    });
query!(
    /// A proposed backing cell on a worksheet to be inserted in the authoring batch.
    NewSheetPlacement { name: String, kind: PlacementKind, shape: Option<PlacementShape> }
    => PlacementAnswer, |q: &NewSheetPlacement| WorkbookQuery::NewSheetPlacement {
        name: q.name.clone(),
        kind: q.kind,
        shape: q.shape,
    });
query!(
    Geometry { sheet: Sheet } => WorksheetGeometry, |q: &Geometry| WorkbookQuery::Geometry { sheet: q.sheet });

query!(
    AutomaticRowContents { sheet: Sheet } => crate::AutoFitContents,
    |q: &AutomaticRowContents| WorkbookQuery::AutomaticRowContents { sheet: q.sheet });
query!(
    AutoFitContentsFor { area: Area, rows: bool, bands: Vec<(u32, u32)> } => crate::AutoFitContents,
    |q: &AutoFitContentsFor| WorkbookQuery::AutoFitContents { area: q.area, rows: q.rows, bands: q.bands.clone() });
query!(
    Formula { at: Key } => FormulaFacts, |q: &Formula| WorkbookQuery::Formula { at: q.at });
query!(
    /// Bound names in the authored formulas of a bounded set of cells.
    FormulaNames { cells: Vec<Key> } => Vec<FormulaNamesOf>,
    |q: &FormulaNames| WorkbookQuery::FormulaNames { cells: q.cells.clone() }
);
query!(
    /// A detached Formula Explorer trial captured at one published workbook generation.
    TrialFor { at: Key } => crate::Trial, |q: &TrialFor| WorkbookQuery::TrialFor { at: q.at });
query!(
    /// Evaluate a selection from an uncommitted formula in its workbook context.
    EvaluateDraftPart { at: Key, formula: String, start: usize, len: usize, calls: bool } => crate::parts::PartValue,
    |q: &EvaluateDraftPart| WorkbookQuery::EvaluateDraftPart {
        at: q.at, formula: q.formula.clone(), start: q.start, len: q.len, calls: q.calls }
);
query!(
    /// A structural view of the authored formula's expressions, in its workbook context.
    ExpressionTree { at: Key } => Evidence<crate::parts::Trace>, |q: &ExpressionTree| WorkbookQuery::ExpressionTree { at: q.at });
query!(
    Rules { at: Key } => CellRules, |q: &Rules| WorkbookQuery::Rules { at: q.at });
query!(
    CalcState => CalcStatus, |_: &CalcState| WorkbookQuery::CalcState);
query!(
    /// Observed formula-result differences in the latest publication.
    CalcChanges => Evidence<Vec<FormulaResultChange>>, |_: &CalcChanges| WorkbookQuery::CalcChanges);
query!(
    CalcExecution => Evidence<ExecutionReport>, |_: &CalcExecution| WorkbookQuery::CalcExecution);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub bands: Vec<ExecutionBand>,
    pub total_entries: u64,
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionBand {
    pub pass: u32,
    pub workers: bool,
    pub cells: Vec<Key>,
}
query!(
    /// The measured final pass of the latest observed iterative publication.
    CalcIteration => Evidence<crate::IterationFacts>, |_: &CalcIteration| WorkbookQuery::CalcIteration);
query!(
    /// How formulas answer to a small rise of one cell each reads, as pairs of the formula's cell and that cell.
    ResponsesOf { of: Vec<(Key, Key)> } => Vec<crate::Response>,
    |q: &ResponsesOf| WorkbookQuery::Responses { of: q.of.clone() });
query!(
    /// The cells a calculation begins with and its last results.
    DriversOf { scope: SourceRef } => crate::Drivers, |q: &DriversOf| WorkbookQuery::Drivers { scope: q.scope.clone() });
query!(
    /// What results would show if other cells held other values: for each state, an answer for each result.
    TrialsOf { states: Vec<Vec<(Key, crate::RawValue)>>, results: Vec<Key>, calls: bool, anyway: bool } => Vec<Vec<crate::TrialAnswer>>,
    |q: &TrialsOf| WorkbookQuery::Trials { states: q.states.clone(), results: q.results.clone(), calls: q.calls, anyway: q.anyway });
query!(
    /// Whether trials can tell some results when other cells change, and which cells stand in the way.
    FastCalcOf { inputs: Vec<Key>, results: Vec<Key>, calls: bool } => crate::FastCalcAnswer,
    |q: &FastCalcOf| WorkbookQuery::FastCalc { inputs: q.inputs.clone(), results: q.results.clone(), calls: q.calls });
query!(
    /// The next trials of a Goal Seek.
    GoalSeekOf { target: Key, goal: String, changing: Key, gave: Vec<crate::RawValue> } => crate::GoalSeekAnswer,
    |q: &GoalSeekOf| WorkbookQuery::GoalSeek { target: q.target, goal: q.goal.clone(), changing: q.changing, gave: q.gave.clone() });
query!(
    /// A worksheet's scenarios with their values.
    ScenarioCasesOf { sheet: Sheet } => Vec<crate::ScenarioCase>, |q: &ScenarioCasesOf| WorkbookQuery::ScenarioCases { sheet: q.sheet });
query!(
    /// Authored notes, optionally limited to a single anchor.
    NotesOf { anchor: Option<crate::AnchorId> } => Vec<crate::AnchoredNote>, |q: &NotesOf| WorkbookQuery::Notes { anchor: q.anchor });
query!(
    /// The workbook's view part: whether this build can read it, and where each anchor is now.
    ViewPartOf => ViewPartFacts, |_: &ViewPartOf| WorkbookQuery::ViewPart);
query!(
    /// The pages a source prints on.
    PrintPlanOf { source: SourceRef } => crate::print::PrintPlan, |q: &PrintPlanOf| WorkbookQuery::PrintPlan { source: q.source.clone() });
query!(
    /// The print plan with the grid's display values and settings at the same revision.
    PrintPreviewOf { sheet: Sheet } => crate::WorksheetPrint, |q: &PrintPreviewOf| WorkbookQuery::PrintPreview { sheet: q.sheet });
query!(
    /// Use the sheet's normal print extent without applying the saved Print_Area.
    PrintIgnoringAreaOf { sheet: Sheet } => crate::WorksheetPrint,
    |q: &PrintIgnoringAreaOf| WorkbookQuery::PrintIgnoringArea { sheet: q.sheet });
query!(
    /// A preview for these cell areas, leaving the worksheet's saved print area unchanged.
    PrintSelectionOf { sheet: Sheet, areas: Vec<Area> } => crate::WorksheetPrint,
    |q: &PrintSelectionOf| WorkbookQuery::PrintSelection { sheet: q.sheet, areas: q.areas.clone() });
query!(
    /// The one history: what Ctrl+Z and Ctrl+Y will do next, newest first.
    History => HistoryList, |_: &History| WorkbookQuery::History);
query!(
    /// The proposals awaiting or recording the operator's decision in this workbook.
    Proposals => Vec<crate::ProposalReview>, |_: &Proposals| WorkbookQuery::Proposals);
query!(
    /// What the person and their agent said in this workbook, and whether an agent can come in.
    AgentChatOf {} => crate::AgentChat, |_: &AgentChatOf| WorkbookQuery::AgentChat);
query!(
    /// The page the agent shows beside this workbook, with what it shows now. `tried` are entries to try, each with its cell;
    /// without them, those the agent began with.
    AgentPageOf { tried: Option<Vec<(String, String)>> } => Option<crate::AgentPage>,
    |q: &AgentPageOf| WorkbookQuery::AgentPage { tried: q.tried.clone() });
query!(
    Resolve { address: String } => SourceRef, |q: &Resolve| WorkbookQuery::Resolve { address: q.address.clone() });
query!(
    /// Resolve both saved identities of a binding against the current workbook.
    ResolveBound { bound: crate::Bound } => SourceRef, |q: &ResolveBound| WorkbookQuery::ResolveBound { bound: q.bound.clone() });
query!(
    /// Capture a set of bound reads against one completed workbook generation.
    ConsistentBindings { reads: Vec<crate::BindingRead> } => crate::BindingSnapshot,
    |q: &ConsistentBindings| WorkbookQuery::ConsistentBindings { reads: q.reads.clone() });
query!(
    /// The authored entry and authority to edit a linked literal, at one workbook revision.
    ///
    /// For a defined name that stands for no cell: the constant it is defined as, writable; or its
    /// formula, never writable.
    BoundInput { bound: crate::Bound } => BoundInputFacts,
    |q: &BoundInput| WorkbookQuery::BoundInput { bound: q.bound.clone() }
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundInputFacts {
    pub input: String,
    pub writable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Census {
    pub formulas: u64,
    pub literals: u64,
    pub sheets: Vec<SheetCensus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaResultChange {
    pub at: Key,
    pub before: FormulaObservation,
    pub after: FormulaObservation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spill_anchor: Option<Key>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<ResultAlias>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultAlias {
    pub name: String,
    pub scope: crate::NameScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaObservation {
    pub value: Option<crate::RawValue>,
    pub origin: ResultOrigin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultOrigin {
    None,
    AsSaved,
    Calculated { tick: u64 },
    ExternalCache { tick: u64 },
    CircularHold { tick: u64 },
    Refused { tick: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetCensus {
    pub sheet: Sheet,
    pub formulas: u64,
    pub literals: u64,
    /// Bounds of the counted cells inside the requested scope.
    pub used: Option<Area>,
    /// Current errors by Excel spelling. Saved, stale and refused results are excluded.
    pub errors: std::collections::BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewPartFacts {
    #[serde(default)]
    pub trail: crate::TrailFacts,
    /// The part was written by a later version: it is kept byte for byte and not read.
    pub opaque: bool,
    /// The author's request, subject to the named view's opening criteria.
    #[serde(default)]
    pub preferred: Option<crate::ViewId>,
    /// A workbook skin is offered to the recipient as a temporary preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<crate::SkinManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_issue: Option<String>,
    pub anchors: Vec<AnchorFacts>,
    #[serde(default)]
    pub documents: Vec<ViewDocumentFacts>,
}

impl ViewPartFacts {
    /// Whether the anchor is bound to something on this sheet.
    pub fn anchor_on(&self, id: crate::AnchorId, sheet: crate::grid::Sheet) -> bool {
        self.anchors.iter().any(|anchor| anchor.id == id && match &anchor.source {
            Some(SourceRef::Object { sheet: held, .. }) => *held == sheet,
            _ => anchor.area.is_some_and(|area| crate::grid::Sheet(area.0.0, area.0.1) == sheet),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewDocumentFacts {
    pub id: crate::DocId,
    pub view: crate::ViewId,
    pub sheet: Option<Sheet>,
    pub schema: u32,
    pub body: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorFacts {
    pub id: crate::AnchorId,
    /// What the anchor is bound to now; `None` when its source no longer exists.
    pub source: Option<SourceRef>,
    /// The first area of that source, when it is on a sheet.
    pub area: Option<Area>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaNamesOf {
    pub at: Key,
    /// Formula text with the workbook's display spelling.
    pub text: String,
    pub links: Vec<FormulaNameLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaNameLink {
    /// The use's start and end in UTF-16 units of FormulaNamesOf.text.
    pub start: usize,
    pub end: usize,
    pub source: SourceRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaFacts {
    /// The cell's entry as the formula bar shows it.
    pub input: String,
    pub formula: bool,
    /// Whether the cell shows percentages: a number typed over it gets a percent sign. New in 1.29.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub percent: bool,
    pub precedents: Vec<Area>,
    /// The exact entry used as the precondition for a formula rewrite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored: Option<String>,
    /// A historical observation from the opened file, independent of the current result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_saved: Option<AsSavedFormula>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsSavedFormula {
    pub entry: String,
    pub value: crate::RawValue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRules {
    /// Why the cell cannot be edited now, if it cannot.
    pub refusal: Option<Refusal>,
    pub validation: Option<String>,
    #[serde(default)]
    pub input_editor: InputEditor,
    /// The cell's data validation doesn't allow it to stay empty ("Ignore blank" is off).
    #[serde(default)]
    pub required: bool,
    /// The input message of the cell's data validation.
    #[serde(default)]
    pub hint: Option<String>,
}

/// A literal editor described by the workbook's validation or a linked form control.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputEditor {
    #[default]
    Field,
    Checkbox,
    Slider { min: i64, max: i64, step: i64 },
    Stepper { min: i64, max: i64, step: i64 },
    Choices(Vec<InputChoice>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputChoice {
    pub label: String,
    /// Excel entry text for this choice, including a text prefix when needed.
    pub entry: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnEntryChoices {
    pub validation: bool,
    /// The entries are written in the validation rule: a choice is entered as if it had been typed.
    /// Otherwise the value itself is entered. New in 1.14.
    #[serde(default)]
    pub typed: bool,
    pub entries: Vec<crate::RawValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<ColumnFilterChoices>,
    /// The functions of a table's total row, where the cell stands in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals: Option<TotalChoices>,
}

/// What a cell in the total row of a table can calculate of its column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotalChoices {
    /// The name of each function and what enters it. None empties the cell.
    pub functions: Vec<(String, String)>,
    /// The function that the cell has.
    pub chosen: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnFilterChoices {
    /// Each displayed value and whether the current filter includes it.
    pub values: Vec<(String, bool)>,
    /// Whether the filter includes blank cells, when a blank appears in the data.
    pub blank: Option<bool>,
    /// What the cells show for each value, where one of them shows its value in another way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// The header's text.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub content: crate::FilterContent,
    /// The fills and the font colors of the data cells. A table's style does not count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<crate::FilterColor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<crate::FilterColor>,
    /// The icons of conditional formats, each with the first cell that shows it. No icon stands for the cells without one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub icons: Vec<(Option<crate::CellIcon>, Key)>,
    /// The place in `icons` of the one the column's filter lets through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u32>,
    /// For each value its year, month and day, with hour, minute and second where a cell of that day has a time. Empty
    /// for a value that is no date, and as a whole for a column without dates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dates: Vec<Vec<u16>>,
    /// Why the colors and icons are unknown, when they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors_unread: Option<String>,
    /// Whether the column has a filter now.
    #[serde(default)]
    pub filtered: bool,
    /// The color of a filter by color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::ChosenColor>,
    /// The column's filter, where it is one of these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<crate::ColumnFilter>,
}

/// What a PivotTable's filter arrow lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PivotFilterChoices {
    /// The fields the arrow filters, each with its name: several for the rows or columns of a compact table.
    pub fields: Vec<(u32, String)>,
    /// The field the items are of.
    pub field: u32,
    /// Each item's position in the field, its text and whether the table shows it.
    pub items: Vec<(u32, String, bool)>,
    /// What the items are, which names the ways to sort them. New in 1.43, as the fields after it.
    #[serde(default)]
    pub content: crate::FilterContent,
    /// How the table orders the items; `None` for a report filter, which has no order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<crate::PivotSort>,
    /// The value fields the items can be sorted by, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<String>,
    /// Whether `FilterPivotBy` can filter the field by its labels. New in 1.47, as the fields after it.
    #[serde(default)]
    pub by_label: bool,
    /// Whether it can filter the field by its dates. New in 1.54.
    #[serde(default)]
    pub by_date: bool,
    /// Whether it can filter the field by a value field.
    #[serde(default)]
    pub by_value: bool,
    /// The filters the field has now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::PivotRule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalcMode {
    Automatic,
    AutomaticExceptTables,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalcActivity {
    /// Every formula is current.
    Done,
    /// Formulas are waiting: until the running calculation ends, or until the person calculates. A workbook with
    /// iterated circular references always waits, as in Excel.
    Pending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcStatus {
    pub mode: CalcMode,
    pub activity: CalcActivity,
    /// The cell Excel names for a circular reference, when one is reported.
    pub circular: Option<Key>,
    /// How much of the calculation in progress is done, in percent; `None` while none runs or is about to. A host from before
    /// this field says nothing.
    #[serde(default)]
    pub running: Option<u8>,
}

impl CalcStatus {
    /// The word the Strip shows, as Excel's status bar does; empty when there is nothing to say.
    pub fn word(&self) -> &'static str {
        match (self.activity, self.circular) {
            (CalcActivity::Pending, _) if self.running.is_some() => "Calculating",
            (CalcActivity::Pending, _) => "Calculate",
            (CalcActivity::Done, Some(_)) => "Circular reference",
            (CalcActivity::Done, None) => "",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryList {
    /// Steps Ctrl+Z takes back, the next one first.
    pub undo: Vec<HistoryEntry>,
    /// Steps Ctrl+Y commits again, the next one first.
    pub redo: Vec<HistoryEntry>,
    /// The depth of each stack. It can exceed the entries listed: a step made outside the skin
    /// interface is undone in order and carries no entry.
    pub undo_depth: u64,
    pub redo_depth: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CalcGeneration, Coverage, Revision, Stamp, WorkbookId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    fn stamp() -> Stamp {
        Stamp {
            workbook: WorkbookId(1),
            model: Revision(2),
            view: Revision(3),
            calc: CalcGeneration(4),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn an_answer_decodes_to_its_query_type_or_refuses() {
        let status = CalcStatus {
            mode: CalcMode::Manual,
            activity: CalcActivity::Pending,
            circular: None,
            running: None,
        };
        let wire = Answer {
            stamp: stamp(),
            coverage: Coverage::Complete,
            body: CalcState::encode(&status).unwrap(),
        };
        let typed = CalcState::decode(wire.clone()).unwrap();
        assert_eq!((typed.stamp, typed.body), (stamp(), status));
        assert_eq!(typed.body.word(), "Calculate");
        // The same bytes are not a history.
        assert!(matches!(History::decode(wire), Err(Refusal::Transport(_))));
        assert_eq!(CalcState.request(), WorkbookQuery::CalcState);
        assert_eq!(
            Resolve {
                address: "Sheet1!A1".into()
            }
            .request(),
            WorkbookQuery::Resolve {
                address: "Sheet1!A1".into()
            }
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_status_word_follows_excel() {
        let status = |mode, activity, circular| CalcStatus {
            mode,
            activity,
            circular,
            running: None,
        };
        let cell = Some(Key(0, 0, 1, 1));
        assert_eq!(
            status(CalcMode::Automatic, CalcActivity::Done, None).word(),
            ""
        );
        assert_eq!(
            status(CalcMode::Automatic, CalcActivity::Pending, cell).word(),
            "Calculate"
        );
        assert_eq!(
            status(CalcMode::Automatic, CalcActivity::Done, cell).word(),
            "Circular reference"
        );
        // "Calculate" asks for F9, and the calculation it starts says that it runs.
        let asked = status(CalcMode::Manual, CalcActivity::Pending, None);
        assert_eq!(asked.word(), "Calculate");
        assert_eq!(CalcStatus { running: Some(0), ..asked }.word(), "Calculating");
    }
}
